//! Proveedor **simulado**: permite usar y probar la aplicación sin red ni claves.
//!
//! Genera una respuesta con estructura de maestro, reflejando el mensaje del
//! estudiante, para poder validar todo el flujo (persistencia cifrada incluida).

use async_trait::async_trait;

use estudiar_core::{ChatRequest, ChatResponse, LlmError, LlmProvider, Role, Usage};

/// Proveedor de IA que no contacta con ningún servicio externo.
pub struct MockProvider {
    model: String,
}

impl MockProvider {
    /// Crea el proveedor simulado.
    pub fn new() -> Self {
        Self {
            model: "mock-maestro".to_string(),
        }
    }
}

impl Default for MockProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl LlmProvider for MockProvider {
    fn id(&self) -> &str {
        "mock"
    }

    fn model(&self) -> &str {
        &self.model
    }

    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse, LlmError> {
        let last_user = request
            .messages
            .iter()
            .rev()
            .find(|turn| turn.role == Role::User)
            .map(|turn| turn.content.clone())
            .unwrap_or_default();

        let content = format!(
            "[respuesta simulada · no hay un modelo real conectado]\n\n\
             He recibido tu mensaje: «{}».\n\n\
             Como tu maestro, te propongo este plan:\n\
             1. Precisemos el concepto con una definición clara.\n\
             2. Veamos un ejemplo concreto.\n\
             3. Resolvamos un ejercicio juntos y te doy retroalimentación.\n\n\
             Empecemos por el principio: ¿qué crees que significa y qué parte te genera más dudas?",
            truncate(&last_user, 160)
        );

        Ok(ChatResponse {
            content,
            reasoning: None,
            model: self.model.clone(),
            usage: Some(Usage::default()),
        })
    }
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
