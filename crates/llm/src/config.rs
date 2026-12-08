//! Configuración del proveedor compatible con OpenAI.

/// Parámetros de conexión a una API compatible con OpenAI.
#[derive(Clone, Debug)]
pub struct OpenAiConfig {
    /// URL base del servicio (p. ej. `https://api.openai.com/v1`).
    pub base_url: String,
    /// Clave de API.
    pub api_key: String,
    /// Modelo a usar (p. ej. `gpt-4o-mini`).
    pub model: String,
    /// Tiempo máximo de espera, en segundos.
    pub timeout_secs: u64,
}

impl OpenAiConfig {
    /// URL completa del endpoint de chat.
    pub fn chat_completions_url(&self) -> String {
        format!("{}/chat/completions", self.base_url.trim_end_matches('/'))
    }
}
