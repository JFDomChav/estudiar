//! Interfaz web local.
//!
//! - [`api`]: contrato JSON entre el navegador y el motor.
//! - [`assets`]: frontend incrustado en el binario.
//! - [`server`]: servidor HTTP en el bucle local.
//! - [`state`]: ciclo de vida del desbloqueo y del motor.

mod api;
mod assets;
mod server;
mod state;

pub use server::run;
