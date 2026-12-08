//! Contratos (traits) que comunican los módulos de la aplicación.
//!
//! Un contrato describe *qué* hace un módulo, nunca *cómo*. Cada crate de
//! infraestructura implementa uno o varios de estos traits, y la capa de
//! aplicación solo conoce los traits, no las implementaciones.

pub mod chat_store;
pub mod key_derivation;
pub mod knowledge;
pub mod llm_provider;
pub mod memory_store;
pub mod modality;
pub mod tool;
pub mod tool_usage;

pub use chat_store::ChatStore;
pub use key_derivation::{EncryptionKey, KeyDerivation, SaltStore};
pub use knowledge::{
    ChunkHit, DocumentEntry, DocumentStatus, KnowledgeBase, MissingDocument, SearchQuery,
    SearchResult,
};
pub use llm_provider::LlmProvider;
pub use memory_store::MemoryStore;
pub use modality::{default_request, Modality, ModalityCommand, ModalityContext, ModalityRegistry};
pub use tool::{
    estimate_tokens, Citation, Tool, ToolCall, ToolCard, ToolContext, ToolOutput, ToolStatus,
};
pub use tool_usage::ToolUsageStore;

/// Almacén completo que usa el motor: historial + memoria + estadísticas.
///
/// Se define como supertrait para que la aplicación pueda compartir una sola
/// instancia de SQLite entre todos los contratos sin duplicar conexiones.
pub trait Store: ChatStore + MemoryStore + ToolUsageStore {}

impl<T: ChatStore + MemoryStore + ToolUsageStore> Store for T {}
