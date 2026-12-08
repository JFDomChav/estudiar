//! Contrato de la **biblioteca de documentos** (RAG).
//!
//! La aplicación solo sabe que existe un catálogo, que se pueden añadir o quitar
//! documentos por ruta local y que se pueden buscar fragmentos. La implementación
//! incluida vive en el sistema de ficheros y no copia el contenido de los
//! documentos dentro de SQLite.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::RetrievalError;
use crate::ids::WorkspaceId;

/// Estado de un documento de la biblioteca.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DocumentStatus {
    /// La ruta original sigue existiendo y el documento está indexado.
    Active,
    /// La ruta original desapareció. No se menciona salvo que se pregunte por él.
    Missing,
}

impl DocumentStatus {
    /// Representación almacenable.
    pub fn as_str(&self) -> &'static str {
        match self {
            DocumentStatus::Active => "active",
            DocumentStatus::Missing => "missing",
        }
    }

    /// Convierte texto en estado, con `Missing` por defecto.
    pub fn from_str_lossy(value: &str) -> Self {
        match value {
            "active" => DocumentStatus::Active,
            _ => DocumentStatus::Missing,
        }
    }
}

/// Ficha de un documento para el catálogo y la interfaz.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DocumentEntry {
    /// Identificador estable.
    pub id: String,
    /// Título legible.
    pub title: String,
    /// Resumen de una línea.
    pub summary: String,
    /// Materia o tema (opcional).
    pub subject: Option<String>,
    /// Etiquetas libres.
    pub tags: Vec<String>,
    /// Ruta original (referencia, no copia del contenido).
    pub source_path: String,
    /// Estado actual.
    pub status: DocumentStatus,
    /// Número de fragmentos indexados.
    pub chunk_count: usize,
    /// Última actualización del índice.
    pub updated_at: DateTime<Utc>,
}

/// Consulta de búsqueda léxica.
#[derive(Clone, Debug)]
pub struct SearchQuery {
    /// Texto libre.
    pub text: String,
    /// Número máximo de fragmentos.
    pub k: usize,
    /// Presupuesto máximo de tokens para el texto devuelto.
    pub max_tokens: usize,
    /// Materia de la conversación, para dar un pequeño empuje.
    pub subject: Option<String>,
}

/// Fragmento recuperado.
#[derive(Clone, Debug)]
pub struct ChunkHit {
    /// Documento de origen.
    pub doc_id: String,
    /// Título del documento.
    pub doc_title: String,
    /// Ruta de encabezados.
    pub section: String,
    /// Texto del fragmento.
    pub text: String,
    /// Puntuación BM25 (para depuración y orden).
    pub score: f32,
    /// Orden dentro del documento.
    pub ordinal: usize,
}

/// Documento que existía pero cuya ruta ya no está.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingDocument {
    /// Identificador.
    pub id: String,
    /// Título.
    pub title: String,
}

/// Resultado de una búsqueda.
#[derive(Clone, Debug, Default)]
pub struct SearchResult {
    /// Fragmentos encontrados.
    pub hits: Vec<ChunkHit>,
    /// Documentos desaparecidos que coinciden explícitamente con la consulta.
    pub missing: Vec<MissingDocument>,
}

/// Biblioteca local de documentos, organizada por **sesión de estudio**.
///
/// Cada `Workspace` tiene su propia biblioteca. Los chats de una misma sesión
/// comparten todos sus documentos; los documentos no dependen de un chat
/// concreto ni desaparecen al borrar uno.
pub trait KnowledgeBase: Send + Sync {
    /// Lista todos los documentos de la sesión, incluidos los desaparecidos.
    fn documents(&self, workspace: WorkspaceId) -> Result<Vec<DocumentEntry>, RetrievalError>;

    /// Añade o reindexa un documento a partir de una ruta local.
    fn add_path(
        &self,
        workspace: WorkspaceId,
        path: &str,
        subject: Option<String>,
        tags: Vec<String>,
    ) -> Result<DocumentEntry, RetrievalError>;

    /// Elimina un documento del índice (no borra el archivo original).
    fn remove(&self, workspace: WorkspaceId, id: &str) -> Result<(), RetrievalError>;

    /// Vuelve a comprobar todas las rutas y devuelve el estado actualizado.
    fn refresh(&self, workspace: WorkspaceId) -> Result<Vec<DocumentEntry>, RetrievalError>;

    /// Busca fragmentos relevantes dentro de la sesión.
    fn search(
        &self,
        workspace: WorkspaceId,
        query: &SearchQuery,
    ) -> Result<SearchResult, RetrievalError>;

    /// Elimina la biblioteca completa de una sesión.
    ///
    /// Se llama solo al borrar la sesión, nunca al borrar un chat.
    fn remove_workspace(&self, _workspace: WorkspaceId) -> Result<(), RetrievalError> {
        Ok(())
    }
}
