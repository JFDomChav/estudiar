//! Contrato de **estadísticas de uso de herramientas**.
//!
//! Se usan para elegir qué especificaciones completas van en el prompt. La
//! selección se hace al arrancar o al abrir una sesión, nunca en mitad de un
//! turno: reordenar el prompt rompería el cache de prefijo.

use crate::error::StoreError;

/// Almacén de contadores de uso.
pub trait ToolUsageStore: Send + Sync {
    /// Suma un uso a una herramienta.
    fn record_tool_use(&self, tool_id: &str) -> Result<(), StoreError>;

    /// Devuelve los identificadores más usados, de mayor a menor.
    fn top_tools(&self, limit: usize) -> Result<Vec<String>, StoreError>;
}
