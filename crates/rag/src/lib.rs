//! Biblioteca local de documentos y búsqueda léxica.
//!
//! - Los documentos viven en el sistema de ficheros del usuario.
//! - El manifiesto guarda referencias, metadatos y rangos de bytes.
//! - La búsqueda usa BM25 sobre un índice de términos derivado.
//! - Si un archivo desaparece, se marca como `missing` y se omite del catálogo.

mod chunk;
mod library;
mod library_manager;
mod normalize;

pub use library::{EmptyKnowledge, Library};
pub use library_manager::LibraryManager;
