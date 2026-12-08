//! Contrato del **sistema de herramientas**.
//!
//! Una herramienta declara su identificador, una descripción de una línea para
//! el catálogo, una especificación completa (que solo se envía cuando hace
//! falta) y cómo ejecutarse. El motor no conoce herramientas concretas.

use async_trait::async_trait;

use crate::error::ToolError;
use crate::ids::{SessionId, WorkspaceId};

/// Llamada a una herramienta detectada en la respuesta del modelo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCall {
    /// Identificador normalizado (minúsculas).
    pub id: String,
    /// Texto libre que sigue al identificador.
    pub payload: String,
}

/// Resultado de ejecutar una herramienta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolStatus {
    /// La herramienta devolvió datos útiles.
    Ok,
    /// La búsqueda no encontró nada.
    Empty,
    /// La herramienta no pudo completarse.
    Error,
    /// El recurso solicitado ya no existe.
    Missing,
}

impl ToolStatus {
    /// Representación textual usada en el bloque de resultado.
    pub fn as_str(&self) -> &'static str {
        match self {
            ToolStatus::Ok => "ok",
            ToolStatus::Empty => "empty",
            ToolStatus::Error => "error",
            ToolStatus::Missing => "missing",
        }
    }
}

/// Cita devuelta por una herramienta documental.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Citation {
    /// Identificador del documento.
    pub doc_id: String,
    /// Título legible.
    pub title: String,
    /// Sección o ruta de encabezados.
    pub section: String,
}

/// Salida normalizada de una herramienta.
#[derive(Clone, Debug)]
pub struct ToolOutput {
    /// Texto que se inyecta en la segunda llamada.
    pub content: String,
    /// Estado de la ejecución.
    pub status: ToolStatus,
    /// Citas para que el modelo pueda referenciarlas.
    pub citations: Vec<Citation>,
    /// Tokens aproximados del contenido.
    pub tokens: usize,
}

impl ToolOutput {
    /// Construye una salida correcta.
    pub fn ok(content: impl Into<String>, citations: Vec<Citation>, tokens: usize) -> Self {
        Self {
            content: content.into(),
            status: ToolStatus::Ok,
            citations,
            tokens,
        }
    }

    /// Construye una salida vacía.
    pub fn empty(message: impl Into<String>) -> Self {
        let content = message.into();
        let tokens = crate::contracts::tool::estimate_tokens(&content);
        Self {
            content,
            status: ToolStatus::Empty,
            citations: Vec::new(),
            tokens,
        }
    }

    /// Construye una salida de error.
    pub fn error(message: impl Into<String>) -> Self {
        let content = message.into();
        let tokens = crate::contracts::tool::estimate_tokens(&content);
        Self {
            content,
            status: ToolStatus::Error,
            citations: Vec::new(),
            tokens,
        }
    }
}

/// Contexto mínimo que recibe una herramienta.
#[derive(Clone, Debug)]
pub struct ToolContext {
    /// Sesión de estudio (contenedor de chats) a la que pertenece el chat.
    ///
    /// Los documentos y la biblioteca pertenecen a esta sesión, no al chat.
    pub workspace_id: WorkspaceId,
    /// Conversación activa.
    pub session_id: SessionId,
    /// Tema de la conversación, si lo hay.
    pub subject: Option<String>,
}

/// Una herramienta del sistema.
///
/// `execute` es asíncrona para que una herramienta pueda hacer E/S de red sin
/// bloquear el motor. Las herramientas locales pueden resolver de inmediato.
#[async_trait]
pub trait Tool: Send + Sync {
    /// Identificador estable en minúsculas (p. ej. `rag`).
    fn id(&self) -> &str;

    /// Descripción de una línea para el catálogo.
    fn description(&self) -> &str;

    /// Especificación completa (cuándo usarla, sintaxis, límites...).
    fn spec(&self) -> &str;

    /// Si es una herramienta principal, su spec se incluye siempre.
    fn always_hot(&self) -> bool {
        false
    }

    /// Nombres alternativos aceptados (p. ej. `buscar` para `rag`).
    ///
    /// Los modelos a veces traducen el nombre de la herramienta o usan el de
    /// otra API. Aceptar alias evita un turno de corrección; nunca se muestran
    /// en el catálogo, que sigue usando el identificador canónico.
    fn aliases(&self) -> &[&'static str] {
        &[]
    }

    /// Ejecuta la herramienta con el texto libre que escribió el modelo.
    async fn execute(&self, payload: &str, ctx: &ToolContext) -> Result<ToolOutput, ToolError>;
}

/// Ficha mínima de una herramienta para el catálogo.
#[derive(Clone, Debug)]
pub struct ToolCard {
    /// Identificador.
    pub id: String,
    /// Descripción de una línea.
    pub description: String,
    /// Especificación completa.
    pub spec: String,
    /// Si debe ir siempre entre las especificaciones calientes.
    pub always_hot: bool,
}

/// Estimación conservadora de tokens para textos en español.
///
/// Se usa para presupuestos y para el protocolo de herramientas. Es deliberadamente
/// conservadora: sobreestimar es más seguro que pasarse de la ventana.
pub fn estimate_tokens(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    let chars = text.chars().count();
    (chars + 2) / 3 + 1
}
