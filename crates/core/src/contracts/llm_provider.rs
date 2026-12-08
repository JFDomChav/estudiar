//! Contrato del **proveedor de IA**.
//!
//! La aplicación habla siempre este idioma normalizado ([`ChatRequest`] →
//! [`ChatResponse`]). Un crate de infraestructura traduce a la API concreta
//! (por ejemplo, la de OpenAI y compatibles) o simula un modelo.

use async_trait::async_trait;

use crate::domain::{ChatRequest, ChatResponse};
use crate::error::LlmError;

/// Un proveedor de modelo de lenguaje.
#[async_trait]
pub trait LlmProvider: Send + Sync {
    /// Identificador corto del proveedor (p. ej. `openai-compatible`, `mock`).
    fn id(&self) -> &str;

    /// Modelo configurado.
    fn model(&self) -> &str;

    /// Envía una petición y devuelve la respuesta del modelo.
    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse, LlmError>;
}
