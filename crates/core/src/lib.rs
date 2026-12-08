//! Núcleo del proyecto **Estudiar**.
//!
//! Este crate contiene *exclusivamente* el modelo de dominio y los **contratos**
//! (traits) que comunican los módulos. No depende de ninguna infraestructura
//! concreta (HTTP, SQLite, criptografía): esas viven en crates aparte que
//! implementan estos contratos.
//!
//! # Contratos fijos
//!
//! - [`ChatStore`]: persistencia de sesiones y mensajes.
//! - [`LlmProvider`]: acceso a un modelo de lenguaje.
//! - [`Modality`]: comportamiento pedagógico concreto (maestro, socrático, examen...).
//! - [`KeyDerivation`] / [`SaltStore`]: obtención de la clave de cifrado.
//!
//! Gracias a esta separación, cambiar el motor de base de datos, el proveedor de
//! IA o añadir una nueva modalidad no obliga a tocar el resto de la aplicación.

pub mod contracts;
pub mod domain;
pub mod error;
pub mod ids;
pub mod reasoning;

pub use contracts::*;
pub use domain::*;
pub use error::*;
pub use ids::*;
pub use reasoning::*;
