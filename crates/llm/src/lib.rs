//! Proveedores de IA tras el contrato [`estudiar_core::LlmProvider`].
//!
//! - [`OpenAiCompatibleProvider`]: cualquier API compatible con OpenAI
//!   (`/chat/completions`), incluida la propia OpenAI, Groq, Ollama, etc.
//! - [`MockProvider`]: respuesta simulada, para desarrollar y probar sin red.

mod config;
mod mock;
mod openai;

pub use config::OpenAiConfig;
pub use mock::MockProvider;
pub use openai::OpenAiCompatibleProvider;
