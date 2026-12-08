//! Sistema de herramientas: protocolo textual, registro y herramientas incluidas.

pub mod builtin;
pub mod protocol;
pub mod registry;

pub use builtin::rag::RagTool;
pub use builtin::recall::RecallTool;
pub use builtin::web::WebSearchTool;
pub use protocol::{sanitize_untrusted, ParsedOutput, ResponseParser};
pub use registry::{ToolRegistry, PROTOCOL_TEXT};
