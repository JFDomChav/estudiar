//! Errores compartidos por los contratos.
//!
//! Cada módulo define su error de dominio; así los contratos no dependen de
//! detalles de implementación (por ejemplo, `StoreError` no menciona `rusqlite`).

use thiserror::Error;

/// Errores del contrato [`crate::ChatStore`].
#[derive(Debug, Error)]
pub enum StoreError {
    /// La sesión solicitada no existe.
    #[error("sesión no encontrada: {0}")]
    SessionNotFound(String),

    /// Error de la capa de persistencia.
    #[error("error de persistencia: {0}")]
    Backend(String),
}

/// Errores del contrato [`crate::LlmProvider`].
#[derive(Debug, Error)]
pub enum LlmError {
    /// No se pudo establecer comunicación con el proveedor.
    #[error("no se pudo contactar al proveedor: {0}")]
    Transport(String),

    /// La respuesta del proveedor no tiene el formato esperado.
    #[error("respuesta inválida del proveedor: {0}")]
    InvalidResponse(String),

    /// El proveedor devolvió un error HTTP.
    #[error("el proveedor respondió con un error ({status}): {message}")]
    Api {
        /// Código de estado HTTP.
        status: u16,
        /// Mensaje devuelto por el proveedor.
        message: String,
    },

    /// Configuración inválida del proveedor.
    #[error("configuración inválida del proveedor: {0}")]
    Config(String),
}

/// Errores del contrato [`crate::KnowledgeBase`].
#[derive(Debug, Error)]
pub enum RetrievalError {
    /// No se pudo leer o escribir la biblioteca local.
    #[error("error de la biblioteca: {0}")]
    Io(String),

    /// El documento solicitado no existe.
    #[error("documento no encontrado: {0}")]
    NotFound(String),

    /// El documento no es válido (tipo, tamaño, codificación...).
    #[error("documento no válido: {0}")]
    Invalid(String),

    /// Error construyendo o consultando el índice.
    #[error("error del índice: {0}")]
    Index(String),
}

/// Errores al ejecutar una herramienta.
#[derive(Debug, Error)]
pub enum ToolError {
    /// La herramienta no está registrada.
    #[error("herramienta desconocida: {0}")]
    Unknown(String),

    /// Los argumentos no tienen el formato esperado.
    #[error("argumentos inválidos: {0}")]
    InvalidArgs(String),

    /// La herramienta falló durante la ejecución.
    #[error("la herramienta falló: {0}")]
    Failed(String),
}

/// Errores de los contratos de criptografía.
#[derive(Debug, Error)]
pub enum CryptoError {
    /// Falló la derivación de la clave.
    #[error("error al derivar la clave: {0}")]
    Derivation(String),

    /// Error de entrada/salida manipulando el almacén de sal.
    #[error("error de E/S en el almacén de sal: {0}")]
    Io(String),

    /// La sal almacenada no tiene la longitud esperada.
    #[error("longitud de sal inválida: se esperaban {expected} bytes y se encontraron {found}")]
    InvalidSaltLength {
        /// Longitud esperada.
        expected: usize,
        /// Longitud encontrada.
        found: usize,
    },
}

/// Errores del contrato [`crate::Modality`].
#[derive(Debug, Error)]
pub enum ModalityError {
    /// Se pidió una modalidad que no está registrada.
    #[error("modalidad desconocida: {0}")]
    Unknown(String),
}

/// Error de alto nivel usado por la capa de aplicación.
#[derive(Debug, Error)]
pub enum EngineError {
    /// Error de persistencia.
    #[error(transparent)]
    Store(#[from] StoreError),

    /// Error del proveedor de IA.
    #[error(transparent)]
    Llm(#[from] LlmError),

    /// Error de modalidad.
    #[error(transparent)]
    Modality(#[from] ModalityError),

    /// Error de la biblioteca de documentos.
    #[error(transparent)]
    Retrieval(#[from] RetrievalError),

    /// Error de una herramienta.
    #[error(transparent)]
    Tool(#[from] ToolError),

    /// Otro error de la aplicación.
    #[error("{0}")]
    Other(String),
}
