//! Persistencia sobre **SQLite cifrada** (SQLCipher).
//!
//! Implementa el contrato [`estudiar_core::ChatStore`] guardando toda la base de
//! datos cifrada con AES-256. La clave se recibe ya derivada
//! ([`estudiar_core::EncryptionKey`]); este crate no conoce la criptografía de
//! derivación, solo la aplica al abrir la conexión.

mod store;

pub use store::SqliteChatStore;
