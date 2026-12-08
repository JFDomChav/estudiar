//! Criptografía de apoyo para la persistencia cifrada.
//!
//! Su única responsabilidad es convertir una **frase de paso** en una clave de
//! 256 bits (con Argon2id) y gestionar la **sal** que hace única esa derivación.
//! El cifrado en sí lo realiza el motor SQLCipher, en `estudiar-store-sqlite`.

pub mod kdf;
pub mod salt;

pub use kdf::Argon2KeyDerivation;
pub use salt::FileSaltStore;
