//! Contrato de **memoria a largo plazo**.
//!
//! Guarda el resumen incremental de cada conversación y los hechos durables
//! extraídos de ella. La implementación incluida vive en la misma base cifrada
//! que el resto del historial.

use crate::domain::{MemoryFact, SessionMemory};
use crate::error::StoreError;
use crate::ids::SessionId;

/// Almacén de resúmenes y hechos.
pub trait MemoryStore: Send + Sync {
    /// Recupera el resumen de una conversación.
    fn get_session_summary(
        &self,
        session_id: SessionId,
    ) -> Result<Option<SessionMemory>, StoreError>;

    /// Crea o reemplaza el resumen de una conversación.
    fn put_session_summary(&self, summary: &SessionMemory) -> Result<(), StoreError>;

    /// Lista los hechos de un ámbito (`global`, `workspace:<id>`, `session:<id>`).
    fn list_facts(&self, scope: &str) -> Result<Vec<MemoryFact>, StoreError>;

    /// Crea o actualiza un hecho.
    fn upsert_fact(&self, fact: &MemoryFact) -> Result<(), StoreError>;

    /// Elimina un hecho por identificador.
    fn delete_fact(&self, id: &str) -> Result<(), StoreError>;

    /// Elimina el resumen y los hechos de una conversación.
    fn clear_session_memory(&self, session_id: SessionId) -> Result<(), StoreError>;
}
