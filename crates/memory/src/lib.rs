//! Memoria de conversación.
//!
//! Cuatro niveles:
//! 1. Hechos fijados (preferencias, objetivos, errores conceptuales).
//! 2. Resumen incremental de lo antiguo.
//! 3. Ventana reciente literal (la construye el motor).
//! 4. Recuperación bajo demanda de mensajes antiguos (futuro `recall`).
//!
//! La compactación se hace en lotes y solo cuando se supera un umbral, para no
//! gastar una llamada al modelo en cada turno.

use std::collections::HashSet;
use std::sync::Arc;

use chrono::Utc;
use serde::Deserialize;
use thiserror::Error;
use uuid::Uuid;

use estudiar_core::{
    estimate_tokens, ChatRequest, ChatTurn, FactKind, LlmError, LlmProvider, MemoryFact, Message,
    Role, SessionId, SessionMemory, Store, StoreError,
};

/// Configuración de la memoria.
#[derive(Clone, Debug)]
pub struct MemoryConfig {
    /// Mensajes nuevos necesarios para compactar.
    pub trigger_messages: usize,
    /// Tokens nuevos necesarios para compactar.
    pub trigger_tokens: usize,
    /// Tokens máximos del resumen.
    pub summary_tokens: u32,
    /// Tokens máximos de entrada por lote de compactación.
    pub max_batch_tokens: usize,
    /// Hechos máximos que se inyectan en el prompt.
    pub max_prompt_facts: usize,
}

impl Default for MemoryConfig {
    fn default() -> Self {
        Self {
            trigger_messages: 8,
            trigger_tokens: 1_200,
            summary_tokens: 700,
            max_batch_tokens: 6_000,
            max_prompt_facts: 8,
        }
    }
}

/// Errores de la memoria.
#[derive(Debug, Error)]
pub enum MemoryError {
    /// Error de persistencia.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// Error del proveedor.
    #[error(transparent)]
    Llm(#[from] LlmError),
    /// Respuesta inválida del compactador.
    #[error("respuesta de memoria inválida: {0}")]
    Invalid(String),
}

/// Gestor de memoria de una conversación.
pub struct MemoryManager {
    store: Arc<dyn Store>,
    llm: Arc<dyn LlmProvider>,
    config: MemoryConfig,
}

impl MemoryManager {
    /// Crea el gestor.
    pub fn new(
        store: Arc<dyn Store>,
        llm: Arc<dyn LlmProvider>,
        config: MemoryConfig,
    ) -> Self {
        Self {
            store,
            llm,
            config,
        }
    }

    /// Configuración activa.
    pub fn config(&self) -> &MemoryConfig {
        &self.config
    }

    /// Compacta si hay suficientes mensajes o tokens nuevos.
    ///
    /// Devuelve `true` si se actualizó la memoria. Los errores se propagan para
    /// que el motor decida si continúa; el flujo normal no debe romperse por un
    /// fallo de compactación.
    pub async fn compact_if_needed(&self, session_id: SessionId) -> Result<bool, MemoryError> {
        let previous = self.store.get_session_summary(session_id)?;
        let from_seq = previous
            .as_ref()
            .map(|summary| summary.through_seq)
            .unwrap_or(0);
        let pending = self
            .store
            .messages_after(session_id, from_seq, Some(400))?;
        if pending.is_empty() {
            return Ok(false);
        }

        let pending_tokens: usize = pending
            .iter()
            .filter(|message| message.role != Role::System)
            .map(|message| estimate_tokens(&message.content))
            .sum();
        if pending.len() < self.config.trigger_messages
            && pending_tokens < self.config.trigger_tokens
        {
            return Ok(false);
        }

        let batch = self.batch(&pending);
        if batch.is_empty() {
            return Ok(false);
        }
        let through_seq = batch.last().map(|message| message.seq).unwrap_or(from_seq);

        let response = self
            .llm
            .chat(self.summary_request(previous.as_ref(), &batch))
            .await?;
        let (summary_text, facts) = parse_summary(&response.content);
        let summary_text = if summary_text.trim().is_empty() {
            fallback_summary(previous.as_ref(), &batch)
        } else {
            summary_text.trim().to_string()
        };

        let summary = SessionMemory {
            session_id,
            through_seq,
            summary: summary_text,
            tokens: estimate_tokens(&response.content) as u32,
            updated_at: Utc::now(),
        };
        self.store.put_session_summary(&summary)?;
        self.store_facts(session_id, through_seq, &facts)?;
        Ok(true)
    }

    /// Construye el bloque de memoria para el prompt.
    pub fn prompt_block(
        &self,
        session_id: SessionId,
        subject: Option<&str>,
    ) -> Result<String, MemoryError> {
        let summary = self.store.get_session_summary(session_id)?;
        let mut facts = self.store.list_facts("global")?;
        facts.extend(self.store.list_facts(&format!("session:{session_id}"))?);

        if summary.is_none() && facts.is_empty() {
            return Ok(String::new());
        }

        // La selección depende solo del tema de la sesión, no del mensaje
        // actual: así el bloque es estable entre turnos y no rompe el cache de
        // prefijo. Los hechos cambian únicamente al compactar.
        let query: HashSet<String> = words(subject.unwrap_or_default());
        let mut ranked: Vec<(bool, usize, MemoryFact)> = facts
            .into_iter()
            .map(|fact| {
                let score = words(&fact.text)
                    .into_iter()
                    .filter(|word| query.contains(word))
                    .count();
                (fact.pinned, score, fact)
            })
            .collect();
        ranked.sort_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| right.1.cmp(&left.1))
                .then_with(|| right.2.updated_at.cmp(&left.2.updated_at))
        });
        ranked.truncate(self.config.max_prompt_facts);

        let mut block = String::from("<memory>\n");
        if let Some(summary) = &summary {
            if !summary.summary.trim().is_empty() {
                block.push_str("<summary>");
                block.push_str(&sanitize(&summary.summary));
                block.push_str("</summary>\n");
            }
        }
        if !ranked.is_empty() {
            block.push_str("<facts>\n");
            for (_, _, fact) in &ranked {
                block.push_str(&format!(
                    "- [{}] {}\n",
                    fact.kind.as_str(),
                    sanitize(&fact.text)
                ));
            }
            block.push_str("</facts>\n");
        }
        block.push_str("</memory>");
        Ok(block)
    }

    /// Recupera el resumen y los hechos de una conversación (para la interfaz).
    pub fn session_memory(
        &self,
        session_id: SessionId,
    ) -> Result<(Option<SessionMemory>, Vec<MemoryFact>), MemoryError> {
        let summary = self.store.get_session_summary(session_id)?;
        let mut facts = self.store.list_facts(&format!("session:{session_id}"))?;
        let global = self.store.list_facts("global")?;
        facts.extend(global);
        Ok((summary, facts))
    }

    /// Borra resumen y hechos de una conversación.
    pub fn clear(&self, session_id: SessionId) -> Result<(), MemoryError> {
        self.store.clear_session_memory(session_id)?;
        Ok(())
    }

    fn batch<'a>(&self, pending: &'a [Message]) -> Vec<&'a Message> {
        let mut batch = Vec::new();
        let mut tokens = 0usize;
        for message in pending {
            if message.role == Role::System {
                continue;
            }
            let message_tokens = estimate_tokens(&message.content);
            if !batch.is_empty() && tokens + message_tokens > self.config.max_batch_tokens {
                break;
            }
            tokens += message_tokens;
            batch.push(message);
        }
        batch
    }

    fn summary_request(&self, previous: Option<&SessionMemory>, batch: &[&Message]) -> ChatRequest {
        let system = format!(
            "Eres un archivista de estudio. Resume la conversación para que otro tutor \
             pueda continuar sin leerla entera.\n\n\
             Conserva: objetivo del estudiante, nivel, temas tratados, definiciones acordadas, \
             errores o malentendidos, ejercicios pendientes y preferencias.\n\
             No inventes. No incluyas razonamiento interno. No repitas el resumen anterior: \
             intégralo con lo nuevo.\n\
             Devuelve SOLO un objeto JSON con esta forma:\n\
             {{\"summary\":\"texto breve\",\"facts\":[{{\"kind\":\"preference|goal|misconception|decision|fact\",\"text\":\"hecho breve y autocontenido\"}}]}}\n\
             Máximo {} palabras en el resumen y {} hechos.",
            self.config.summary_tokens / 2,
            self.config.max_prompt_facts
        );

        let mut transcript = String::new();
        if let Some(previous) = previous {
            if !previous.summary.trim().is_empty() {
                transcript.push_str("Resumen anterior:\n");
                transcript.push_str(previous.summary.trim());
                transcript.push_str("\n\nMensajes nuevos:\n");
            }
        }
        for message in batch {
            let role = match message.role {
                Role::User => "estudiante",
                Role::Assistant => "tutor",
                Role::System => "sistema",
            };
            transcript.push_str(&format!("[{role}] {}\n", message.content.trim()));
        }

        ChatRequest {
            system: Some(system),
            messages: vec![ChatTurn {
                role: Role::User,
                content: transcript,
            }],
            temperature: 0.2,
            max_tokens: Some(self.config.summary_tokens),
        }
    }

    fn store_facts(
        &self,
        session_id: SessionId,
        through_seq: i64,
        facts: &[FactPayload],
    ) -> Result<(), MemoryError> {
        if facts.is_empty() {
            return Ok(());
        }
        let scope = format!("session:{session_id}");
        let existing = self.store.list_facts(&scope)?;
        let mut by_text: std::collections::HashMap<String, MemoryFact> = existing
            .into_iter()
            .map(|fact| (normalize_fact(&fact.text), fact))
            .collect();

        for payload in facts.iter().take(self.config.max_prompt_facts) {
            let text = payload.text.trim();
            if text.is_empty() {
                continue;
            }
            let normalized = normalize_fact(text);
            let kind = FactKind::from_str_lossy(&payload.kind);
            if let Some(mut fact) = by_text.remove(&normalized) {
                fact.kind = kind;
                fact.text = text.to_string();
                fact.confidence = fact.confidence.max(0.7);
                fact.source_seq = Some(through_seq);
                fact.updated_at = Utc::now();
                self.store.upsert_fact(&fact)?;
            } else {
                let now = Utc::now();
                let fact = MemoryFact {
                    id: Uuid::new_v4().to_string(),
                    scope: scope.clone(),
                    kind,
                    text: text.to_string(),
                    pinned: false,
                    confidence: 0.7,
                    source_session_id: Some(session_id),
                    source_seq: Some(through_seq),
                    created_at: now,
                    updated_at: now,
                };
                self.store.upsert_fact(&fact)?;
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct SummaryPayload {
    #[serde(default)]
    summary: String,
    #[serde(default)]
    facts: Vec<FactPayload>,
}

#[derive(Deserialize, Clone)]
struct FactPayload {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    text: String,
}

fn parse_summary(raw: &str) -> (String, Vec<FactPayload>) {
    let trimmed = raw.trim();
    let Some(start) = trimmed.find('{') else {
        return (trimmed.to_string(), Vec::new());
    };
    let Some(end) = trimmed.rfind('}') else {
        return (trimmed.to_string(), Vec::new());
    };
    let candidate = &trimmed[start..=end];
    match serde_json::from_str::<SummaryPayload>(candidate) {
        Ok(payload) => (payload.summary, payload.facts),
        Err(_) => (trimmed.to_string(), Vec::new()),
    }
}

fn fallback_summary(previous: Option<&SessionMemory>, batch: &[&Message]) -> String {
    let mut out = previous
        .map(|summary| summary.summary.trim().to_string())
        .unwrap_or_default();
    if !out.is_empty() {
        out.push(' ');
    }
    out.push_str("Últimos temas: ");
    let topics: Vec<String> = batch
        .iter()
        .filter(|message| message.role == Role::User)
        .rev()
        .take(4)
        .map(|message| {
            message
                .content
                .chars()
                .take(80)
                .collect::<String>()
                .replace('\n', " ")
        })
        .collect();
    out.push_str(&topics.join(" | "));
    out
}

fn words(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut current = String::new();
    for character in text.chars().flat_map(char::to_lowercase) {
        let folded = match character {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            other => other,
        };
        if folded.is_alphanumeric() {
            current.push(folded);
        } else if current.chars().count() >= 3 {
            out.insert(std::mem::take(&mut current));
        } else {
            current.clear();
        }
    }
    if current.chars().count() >= 3 {
        out.insert(current);
    }
    out
}

fn normalize_fact(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn sanitize(text: &str) -> String {
    text.replace('<', "‹").replace("[H:", "［H:")
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use estudiar_core::{
        ChatResponse, ChatStore, EncryptionKey, MemoryStore, NewMessage, NewSession,
        NewWorkspace, Usage,
    };
    use estudiar_store_sqlite::SqliteChatStore;

    struct FakeLlm {
        response: String,
    }

    #[async_trait]
    impl LlmProvider for FakeLlm {
        fn id(&self) -> &str {
            "fake"
        }

        fn model(&self) -> &str {
            "fake"
        }

        async fn chat(&self, _request: ChatRequest) -> Result<ChatResponse, LlmError> {
            Ok(ChatResponse {
                content: self.response.clone(),
                reasoning: None,
                model: "fake".into(),
                usage: Some(Usage::default()),
            })
        }
    }

    fn setup() -> (Arc<SqliteChatStore>, SessionId, Arc<FakeLlm>) {
        let key = EncryptionKey::from_bytes([3u8; 32]);
        let store = Arc::new(SqliteChatStore::open_in_memory(&key).unwrap());
        let workspace = store
            .create_workspace(NewWorkspace {
                title: "Estudio".into(),
                description: None,
            })
            .unwrap();
        let session = store
            .create_session(NewSession {
                workspace_id: workspace.id,
                parent_session_id: None,
                fork_from_message_id: None,
                fork_quote: None,
                title: "Chat".into(),
                modality_id: "pedagogia".into(),
                subject: Some("cálculo".into()),
                level: estudiar_core::LearnerLevel::Intermediate,
            })
            .unwrap();
        let llm = Arc::new(FakeLlm {
            response: r#"{"summary":"El estudiante practicó derivadas y confundió la regla de la cadena.","facts":[{"kind":"misconception","text":"Confunde la regla de la cadena con la regla del producto."},{"kind":"goal","text":"Quiere dominar derivadas antes del examen."}]}"#.into(),
        });
        (store, session.id, llm)
    }

    #[test]
    fn parsea_json_con_texto_alrededor() {
        let (summary, facts) = parse_summary(
            "Aquí tienes:\n{\"summary\":\"resumen\",\"facts\":[{\"kind\":\"fact\",\"text\":\"dato\"}]}\n",
        );
        assert_eq!(summary, "resumen");
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].text, "dato");
    }

    #[test]
    fn si_el_json_falla_guarda_texto() {
        let (summary, facts) = parse_summary("no es json");
        assert_eq!(summary, "no es json");
        assert!(facts.is_empty());
    }

    #[tokio::test]
    async fn compacta_y_guarda_resumen_y_hechos() {
        let (store, session_id, llm) = setup();
        for index in 0..8 {
            store
                .append_message(
                    session_id,
                    NewMessage::user(format!("mensaje {index} sobre derivadas")),
                )
                .unwrap();
            store
                .append_message(
                    session_id,
                    NewMessage::assistant("respuesta del tutor", Some("pedagogia".into()), None),
                )
                .unwrap();
        }
        let manager = MemoryManager::new(store.clone(), llm, MemoryConfig::default());
        assert!(manager.compact_if_needed(session_id).await.unwrap());
        let summary = store.get_session_summary(session_id).unwrap().unwrap();
        assert!(summary.summary.contains("derivadas"));
        assert_eq!(summary.through_seq, store.last_seq(session_id).unwrap());
        let facts = store.list_facts(&format!("session:{session_id}")).unwrap();
        assert_eq!(facts.len(), 2);
    }

    #[tokio::test]
    async fn no_compacta_si_no_hay_umbral() {
        let (store, session_id, llm) = setup();
        store
            .append_message(session_id, NewMessage::user("hola"))
            .unwrap();
        let manager = MemoryManager::new(store.clone(), llm, MemoryConfig::default());
        assert!(!manager.compact_if_needed(session_id).await.unwrap());
    }

    #[test]
    fn bloque_incluye_resumen_y_hechos() {
        let (store, session_id, llm) = setup();
        let manager = MemoryManager::new(store.clone(), llm, MemoryConfig::default());
        let now = Utc::now();
        store
            .put_session_summary(&SessionMemory {
                session_id,
                through_seq: 4,
                summary: "Resumen de prueba.".into(),
                tokens: 10,
                updated_at: now,
            })
            .unwrap();
        store
            .upsert_fact(&MemoryFact {
                id: "f1".into(),
                scope: format!("session:{session_id}"),
                kind: FactKind::Preference,
                text: "Prefiere ejemplos visuales.".into(),
                pinned: true,
                confidence: 0.9,
                source_session_id: Some(session_id),
                source_seq: Some(4),
                created_at: now,
                updated_at: now,
            })
            .unwrap();
        let block = manager
            .prompt_block(session_id, Some("cálculo"))
            .unwrap();
        assert!(block.contains("Resumen de prueba."));
        assert!(block.contains("Prefiere ejemplos visuales."));
    }
}
