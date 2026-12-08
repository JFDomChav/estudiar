//! Proveedor compatible con la API de **OpenAI** (`POST /chat/completions`).

use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use estudiar_core::{
    reconcile_reasoning, ChatRequest, ChatResponse, LlmError, LlmProvider, Usage,
};

use crate::config::OpenAiConfig;

/// Cliente para servicios compatibles con OpenAI.
pub struct OpenAiCompatibleProvider {
    client: reqwest::Client,
    config: OpenAiConfig,
}

impl OpenAiCompatibleProvider {
    /// Construye el cliente HTTP a partir de la configuración.
    pub fn new(config: OpenAiConfig) -> Result<Self, LlmError> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(config.timeout_secs.max(1)))
            .build()
            .map_err(|error| LlmError::Config(error.to_string()))?;
        Ok(Self { client, config })
    }
}

#[derive(Clone, Serialize)]
struct ApiMessage<'a> {
    role: &'a str,
    content: &'a str,
}

/// Petición de chat.
///
/// Deliberadamente **no** incluye `tools`, `tool_choice`, `web_search_options`
/// ni ninguna otra opción que active la búsqueda web del proveedor. La aplicación
/// solo usa `/chat/completions`; nunca llama a los endpoints de búsqueda o
/// descarga de DeepSeek (`/tools/search` y `/tools/fetch`), que se facturan
/// aparte.
#[derive(Serialize)]
struct ApiRequest<'a> {
    model: &'a str,
    messages: Vec<ApiMessage<'a>>,
    temperature: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
}

#[derive(Deserialize)]
struct ApiResponse {
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    choices: Vec<ApiChoice>,
    #[serde(default)]
    usage: Option<ApiUsage>,
}

#[derive(Deserialize)]
struct ApiChoice {
    #[serde(default)]
    message: ApiChoiceMessage,
    /// Motivo por el que el proveedor dejó de generar. `length` indica que se
    /// agotó `max_tokens` (en modelos con razonamiento, el presupuesto incluye
    /// el propio razonamiento).
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Deserialize, Default)]
struct ApiChoiceMessage {
    #[serde(default)]
    content: Option<String>,
    /// Razonamiento de DeepSeek y otros proveedores compatibles.
    #[serde(default)]
    reasoning_content: Option<String>,
    /// Algunos servicios usan `reasoning` en lugar de `reasoning_content`.
    #[serde(default)]
    reasoning: Option<String>,
    /// Si apareciera, significaría que el proveedor intentó ejecutar una
    /// herramienta (por ejemplo, búsqueda web); no lo permitimos.
    #[serde(default)]
    tool_calls: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct ApiUsage {
    #[serde(default)]
    prompt_tokens: Option<u32>,
    #[serde(default)]
    completion_tokens: Option<u32>,
    #[serde(default)]
    total_tokens: Option<u32>,
    #[serde(default)]
    prompt_tokens_details: Option<ApiPromptTokensDetails>,
    #[serde(default)]
    prompt_cache_hit_tokens: Option<u32>,
    #[serde(default)]
    prompt_cache_miss_tokens: Option<u32>,
}

#[derive(Deserialize)]
struct ApiPromptTokensDetails {
    #[serde(default)]
    cached_tokens: Option<u32>,
}

/// Contenido de la primera opción, sin normalizar todavía.
#[derive(Clone, Debug, Default)]
struct RawChoice {
    content: Option<String>,
    reasoning: Option<String>,
    finish_reason: Option<String>,
}

impl RawChoice {
    /// Indica si la generación se quedó sin presupuesto antes de producir la
    /// respuesta visible. En ese caso conviene repetir con más tokens.
    fn needs_more_tokens(&self) -> bool {
        self.finish_reason.as_deref() == Some("length")
            && self
                .content
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
    }
}

#[async_trait]
impl LlmProvider for OpenAiCompatibleProvider {
    fn id(&self) -> &str {
        "openai-compatible"
    }

    fn model(&self) -> &str {
        &self.config.model
    }

    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse, LlmError> {
        let mut max_tokens = request.max_tokens;
        let mut retried = false;

        loop {
            let parsed = self.send(&request, max_tokens).await?;
            let ApiResponse {
                model,
                choices,
                usage,
            } = parsed;
            let choice = extract_choice(choices)?;

            // Los modelos con razonamiento (por ejemplo, deepseek-flash en modo
            // thinking) cuentan el razonamiento dentro de `max_tokens`. Si el
            // razonamiento consume todo el presupuesto, la respuesta final llega
            // vacía y la interfaz la mostraría entera como «Razonamiento».
            // Repetimos una vez con más espacio antes de darla por perdida.
            if !retried {
                if let Some(next) = bumped_max_tokens(max_tokens, &choice) {
                    eprintln!(
                        "[estudiar] la respuesta se quedó sin tokens durante el razonamiento; \
                         reintentando con max_tokens={next}"
                    );
                    retried = true;
                    max_tokens = Some(next);
                    continue;
                }
            }

            // Si el proveedor filtró la respuesta, no mostramos el
            // razonamiento en su lugar: podría contener el texto filtrado.
            if choice.finish_reason.as_deref() == Some("content_filter")
                && choice
                    .content
                    .as_deref()
                    .map(str::trim)
                    .unwrap_or("")
                    .is_empty()
            {
                return Err(LlmError::InvalidResponse(
                    "el proveedor filtró la respuesta por políticas de contenido".into(),
                ));
            }

            let (content, reasoning) = reconcile_reasoning(
                choice.content.as_deref().unwrap_or(""),
                choice.reasoning.as_deref(),
            );

            let usage = usage.map(|usage| Usage {
                prompt_tokens: usage.prompt_tokens,
                completion_tokens: usage.completion_tokens,
                total_tokens: usage.total_tokens,
                cached_tokens: usage
                    .prompt_tokens_details
                    .as_ref()
                    .and_then(|details| details.cached_tokens)
                    .or(usage.prompt_cache_hit_tokens),
                cache_miss_tokens: usage.prompt_cache_miss_tokens,
            });

            return Ok(ChatResponse {
                content,
                reasoning,
                model: model.unwrap_or_else(|| self.config.model.clone()),
                usage,
            });
        }
    }
}

impl OpenAiCompatibleProvider {
    async fn send(
        &self,
        request: &ChatRequest,
        max_tokens: Option<u32>,
    ) -> Result<ApiResponse, LlmError> {
        let mut messages: Vec<ApiMessage<'_>> = Vec::new();
        if let Some(system) = request.system.as_deref() {
            messages.push(ApiMessage {
                role: "system",
                content: system,
            });
        }
        for turn in &request.messages {
            messages.push(ApiMessage {
                role: turn.role.as_str(),
                content: &turn.content,
            });
        }

        let body = ApiRequest {
            model: &self.config.model,
            messages,
            temperature: request.temperature,
            max_tokens,
        };

        let response = self
            .client
            .post(self.config.chat_completions_url())
            .bearer_auth(&self.config.api_key)
            .json(&body)
            .send()
            .await
            .map_err(|error| LlmError::Transport(error.to_string()))?;

        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|error| LlmError::Transport(error.to_string()))?;

        if !status.is_success() {
            return Err(LlmError::Api {
                status: status.as_u16(),
                message: truncate(&text, 500),
            });
        }

        serde_json::from_str(&text).map_err(|error| {
            LlmError::InvalidResponse(format!("{error}: {}", truncate(&text, 300)))
        })
    }
}

fn extract_choice(choices: Vec<ApiChoice>) -> Result<RawChoice, LlmError> {
    let Some(choice) = choices.into_iter().next() else {
        return Ok(RawChoice::default());
    };

    let ApiChoice {
        message,
        finish_reason,
    } = choice;
    if message
        .tool_calls
        .as_ref()
        .and_then(|calls| calls.as_array())
        .is_some_and(|calls| !calls.is_empty())
    {
        return Err(LlmError::InvalidResponse(
            "el modelo intentó usar herramientas externas (no permitidas)".into(),
        ));
    }

    Ok(RawChoice {
        content: message.content,
        reasoning: message.reasoning_content.or(message.reasoning),
        finish_reason,
    })
}

/// Calcula un presupuesto mayor cuando la respuesta quedó vacía por `length`.
///
/// Es deliberadamente conservador: un solo reintento, con al menos 8 192 tokens
/// y como máximo 32 768, para no disparar el coste ni pedir límites que muchos
/// proveedores rechazan.
fn bumped_max_tokens(current: Option<u32>, choice: &RawChoice) -> Option<u32> {
    if !choice.needs_more_tokens() {
        return None;
    }
    let current = current?;
    let next = current.saturating_mul(4).max(8_192).min(32_768);
    (next > current).then_some(next)
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(content: Option<&str>, reasoning: Option<&str>, finish: Option<&str>) -> RawChoice {
        RawChoice {
            content: content.map(str::to_string),
            reasoning: reasoning.map(str::to_string),
            finish_reason: finish.map(str::to_string),
        }
    }

    #[test]
    fn la_peticion_no_activa_herramientas_ni_busqueda_web() {
        let body = ApiRequest {
            model: "deepseek-flash",
            messages: vec![ApiMessage {
                role: "user",
                content: "hola",
            }],
            temperature: 0.7,
            max_tokens: None,
        };
        let json = serde_json::to_value(&body).unwrap();

        assert!(json.get("tools").is_none());
        assert!(json.get("tool_choice").is_none());
        assert!(json.get("web_search_options").is_none());
    }

    #[test]
    fn extrae_el_razonamiento_del_mensaje() {
        let raw = r#"{
            "model": "deepseek-flash",
            "choices": [{
                "finish_reason": "stop",
                "message": {
                    "content": "La respuesta final.",
                    "reasoning_content": "Primero comparo los dos números."
                }
            }]
        }"#;
        let parsed: ApiResponse = serde_json::from_str(raw).unwrap();
        let choice = extract_choice(parsed.choices).unwrap();

        assert_eq!(choice.content.as_deref(), Some("La respuesta final."));
        assert_eq!(
            choice.reasoning.as_deref(),
            Some("Primero comparo los dos números.")
        );
        assert_eq!(choice.finish_reason.as_deref(), Some("stop"));
    }

    #[test]
    fn detecta_respuesta_vacia_por_limite_de_tokens() {
        let choice = raw(Some(""), Some("Pienso durante mucho tiempo..."), Some("length"));
        assert!(choice.needs_more_tokens());
        assert_eq!(bumped_max_tokens(Some(2_048), &choice), Some(8_192));
    }

    #[test]
    fn no_reintenta_si_ya_hay_respuesta() {
        let choice = raw(Some("2x"), None, Some("length"));
        assert!(!choice.needs_more_tokens());
        assert_eq!(bumped_max_tokens(Some(2_048), &choice), None);
    }

    #[test]
    fn no_reintenta_sin_limite_explicito() {
        let choice = raw(Some(""), Some("Pensando"), Some("length"));
        assert_eq!(bumped_max_tokens(None, &choice), None);
    }

    #[test]
    fn el_reintento_tiene_tope() {
        let choice = raw(Some(""), Some("Pensando"), Some("length"));
        assert_eq!(bumped_max_tokens(Some(2_048), &choice), Some(8_192));
        assert_eq!(bumped_max_tokens(Some(8_192), &choice), Some(32_768));
        assert_eq!(bumped_max_tokens(Some(32_768), &choice), None);
        assert_eq!(bumped_max_tokens(Some(64_000), &choice), None);
    }

    #[test]
    fn normaliza_respuesta_que_solo_trae_razonamiento() {
        let parsed = raw(None, Some("La derivada de x² es 2x."), Some("stop"));
        let (content, reasoning) = reconcile_reasoning(
            parsed.content.as_deref().unwrap_or(""),
            parsed.reasoning.as_deref(),
        );
        assert_eq!(content, "La derivada de x² es 2x.");
        assert_eq!(reasoning, None);
    }

    #[test]
    fn separa_razonamiento_y_respuesta_si_hay_marca() {
        let parsed = raw(
            Some("  "),
            Some("Calculo la derivada.\n\nRespuesta final: 2x."),
            Some("stop"),
        );
        let (content, reasoning) = reconcile_reasoning(
            parsed.content.as_deref().unwrap_or(""),
            parsed.reasoning.as_deref(),
        );
        assert_eq!(content, "2x.");
        assert_eq!(reasoning.as_deref(), Some("Calculo la derivada."));
    }

    #[test]
    fn rechaza_llamadas_a_herramientas() {
        let raw = r#"{
            "choices": [{
                "message": {
                    "content": "",
                    "tool_calls": [{ "id": "1", "type": "function" }]
                }
            }]
        }"#;
        let parsed: ApiResponse = serde_json::from_str(raw).unwrap();
        let error = extract_choice(parsed.choices).unwrap_err();

        assert!(matches!(error, LlmError::InvalidResponse(_)));
    }
}

#[cfg(test)]
mod http_tests {
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    use super::*;
    use estudiar_core::{ChatTurn, Role};

    async fn read_request(socket: &mut TcpStream) -> String {
        let mut data = Vec::new();
        let mut buffer = [0u8; 4096];

        loop {
            let read = socket.read(&mut buffer).await.expect("leer petición");
            if read == 0 {
                break;
            }
            data.extend_from_slice(&buffer[..read]);

            let Some(header_end) = data.windows(4).position(|window| window == b"\r\n\r\n") else {
                continue;
            };
            let headers = String::from_utf8_lossy(&data[..header_end]).to_ascii_lowercase();
            let content_length = headers
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            if data.len() >= header_end + 4 + content_length {
                break;
            }
        }

        String::from_utf8_lossy(&data).to_string()
    }

    async fn respond(socket: &mut TcpStream, body: &str) {
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        socket
            .write_all(head.as_bytes())
            .await
            .expect("escribir cabeceras");
        socket
            .write_all(body.as_bytes())
            .await
            .expect("escribir cuerpo");
    }

    fn body_of(request: &str) -> String {
        request
            .split_once("\r\n\r\n")
            .map(|(_, body)| body.to_string())
            .unwrap_or_default()
    }

    #[tokio::test]
    async fn reintenta_con_mas_tokens_cuando_la_respuesta_se_corta() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = Arc::clone(&requests);

        let server = tokio::spawn(async move {
            for attempt in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let request = read_request(&mut socket).await;
                seen.lock().unwrap().push(body_of(&request));

                let body = if attempt == 0 {
                    r#"{"model":"m","choices":[{"finish_reason":"length","message":{"content":"","reasoning_content":"Pienso durante mucho tiempo."}}]}"#
                } else {
                    r#"{"model":"m","choices":[{"finish_reason":"stop","message":{"content":"La respuesta final.","reasoning_content":"Ya lo tengo."}}]}"#
                };
                respond(&mut socket, body).await;
            }
        });

        let provider = OpenAiCompatibleProvider::new(OpenAiConfig {
            base_url: format!("http://{address}/v1"),
            api_key: "test".into(),
            model: "m".into(),
            timeout_secs: 5,
        })
        .unwrap();

        let response = provider
            .chat(ChatRequest {
                system: None,
                messages: vec![ChatTurn {
                    role: Role::User,
                    content: "pregunta".into(),
                }],
                temperature: 0.0,
                max_tokens: Some(2_048),
            })
            .await
            .unwrap();

        server.await.unwrap();

        assert_eq!(response.content, "La respuesta final.");
        assert_eq!(response.reasoning.as_deref(), Some("Ya lo tengo."));

        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].contains("\"max_tokens\":2048"));
        assert!(requests[1].contains("\"max_tokens\":8192"));
    }

    #[tokio::test]
    async fn no_reintenta_si_el_proveedor_deja_la_respuesta_en_reasoning() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let _ = read_request(&mut socket).await;
            let body = r#"{"model":"m","choices":[{"finish_reason":"stop","message":{"content":"","reasoning_content":"La derivada de x² es 2x."}}]}"#;
            respond(&mut socket, body).await;
        });

        let provider = OpenAiCompatibleProvider::new(OpenAiConfig {
            base_url: format!("http://{address}/v1"),
            api_key: "test".into(),
            model: "m".into(),
            timeout_secs: 5,
        })
        .unwrap();

        let response = provider
            .chat(ChatRequest {
                system: None,
                messages: vec![ChatTurn {
                    role: Role::User,
                    content: "pregunta".into(),
                }],
                temperature: 0.0,
                max_tokens: Some(2_048),
            })
            .await
            .unwrap();

        server.await.unwrap();

        assert_eq!(response.content, "La derivada de x² es 2x.");
        assert_eq!(response.reasoning, None);
    }
}
