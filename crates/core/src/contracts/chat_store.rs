//! Contrato de **persistencia**.
//!
//! Cualquier backend que sepa guardar sesiones y mensajes puede implementar
//! [`ChatStore`]: la implementación incluida usa SQLite cifrada, pero la capa de
//! aplicación no lo sabe.

use crate::domain::{
    CustomModality, Message, NewMessage, NewSession, NewWorkspace, Session, SessionSummary,
    StudySettings, Workspace, WorkspaceSummary,
};
use crate::error::StoreError;
use crate::ids::{SessionId, WorkspaceId};

/// Almacén de sesiones y mensajes.
///
/// Es una interfaz *síncrona* a propósito: los backends locales (SQLite) lo son,
/// y la capa de aplicación decide en qué punto ejecutarla.
pub trait ChatStore: Send + Sync {
    /// Crea una sesión nueva y la devuelve con sus fechas ya asignadas.
    fn create_session(&self, new_session: NewSession) -> Result<Session, StoreError>;

    /// Recupera una sesión por identificador.
    fn get_session(&self, id: SessionId) -> Result<Option<Session>, StoreError>;

    /// Lista todas las sesiones, de la más reciente a la más antigua.
    fn list_sessions(&self) -> Result<Vec<SessionSummary>, StoreError>;

    /// Cambia el título de una sesión.
    fn rename_session(&self, id: SessionId, title: &str) -> Result<(), StoreError>;

    /// Elimina una sesión y todos sus mensajes.
    fn delete_session(&self, id: SessionId) -> Result<(), StoreError>;

    /// Añade un mensaje a una sesión y lo devuelve con su fecha asignada.
    fn append_message(&self, session_id: SessionId, message: NewMessage)
        -> Result<Message, StoreError>;

    /// Devuelve el historial de una sesión en orden cronológico.
    ///
    /// Si `limit` es `Some(n)`, devuelve los `n` mensajes **más recientes**
    /// (pero siempre ordenados del más antiguo al más nuevo).
    fn messages(
        &self,
        session_id: SessionId,
        limit: Option<usize>,
    ) -> Result<Vec<Message>, StoreError>;

    /// Devuelve los mensajes posteriores a `after_seq`, en orden cronológico.
    ///
    /// Se usa para construir la ventana reciente a partir del resumen guardado.
    /// Si `limit` es `Some(n)`, devuelve los `n` **más recientes** de ese tramo.
    fn messages_after(
        &self,
        session_id: SessionId,
        after_seq: i64,
        limit: Option<usize>,
    ) -> Result<Vec<Message>, StoreError>;

    /// Último número de orden de la sesión (0 si no tiene mensajes).
    fn last_seq(&self, session_id: SessionId) -> Result<i64, StoreError>;

    /// Busca mensajes antiguos por texto (para la herramienta `recall`).
    ///
    /// Es una búsqueda simple y local; no sustituye al índice documental.
    fn search_messages(
        &self,
        session_id: SessionId,
        query: &str,
        limit: usize,
    ) -> Result<Vec<Message>, StoreError>;

    /// Cuenta los mensajes de una sesión.
    fn message_count(&self, session_id: SessionId) -> Result<usize, StoreError>;

    /// Cambia la modalidad activa de una conversación.
    fn update_session_modality(
        &self,
        session_id: SessionId,
        modality_id: &str,
    ) -> Result<(), StoreError>;

    /// Lista los forks directos de una conversación principal.
    fn list_forks(&self, parent_session_id: SessionId) -> Result<Vec<SessionSummary>, StoreError>;

    // -- Sesiones (contenedores de chats) -----------------------------------

    /// Crea una sesión nueva y la devuelve.
    fn create_workspace(&self, new_workspace: NewWorkspace) -> Result<Workspace, StoreError>;

    /// Recupera una sesión por identificador.
    fn get_workspace(&self, id: WorkspaceId) -> Result<Option<Workspace>, StoreError>;

    /// Lista todas las sesiones con su número de conversaciones.
    fn list_workspaces(&self) -> Result<Vec<WorkspaceSummary>, StoreError>;

    /// Cambia el título de una sesión.
    fn rename_workspace(&self, id: WorkspaceId, title: &str) -> Result<(), StoreError>;

    /// Elimina una sesión y todas sus conversaciones.
    fn delete_workspace(&self, id: WorkspaceId) -> Result<(), StoreError>;

    // -- Configuración -------------------------------------------------------

    /// Lee la configuración guardada para un ámbito (`global` o `session:<id>`).
    fn get_settings(&self, scope: &str) -> Result<Option<StudySettings>, StoreError>;

    /// Guarda la configuración de un ámbito.
    fn set_settings(&self, scope: &str, settings: &StudySettings) -> Result<(), StoreError>;

    // -- Métodos de estudio personalizados ----------------------------------

    /// Lista los métodos de estudio cargados desde Markdown.
    fn list_custom_modalities(&self) -> Result<Vec<CustomModality>, StoreError>;

    /// Recupera un método de estudio personalizado.
    fn get_custom_modality(&self, id: &str) -> Result<Option<CustomModality>, StoreError>;

    /// Crea o actualiza un método de estudio personalizado.
    fn save_custom_modality(&self, modality: &CustomModality) -> Result<(), StoreError>;

    /// Elimina un método de estudio personalizado.
    fn delete_custom_modality(&self, id: &str) -> Result<(), StoreError>;
}
