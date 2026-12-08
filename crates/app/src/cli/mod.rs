//! Interfaz de línea de órdenes.
//!
//! Está dividida en tres piezas independientes:
//! - [`commands`]: reconocimiento de órdenes con barra (`/...`).
//! - [`render`]: presentación por pantalla.
//! - [`repl`]: el bucle de interacción.

mod commands;
mod render;
mod repl;

pub use repl::run;
