//! Derivación de clave con **Argon2id**.
//!
//! Se usa el perfil recomendado por la propia librería: 64 MiB de memoria, 3
//! iteraciones y 1 grado de paralelismo. La sal se gestiona aparte
//! ([`crate::salt`]) para que sea la misma en cada apertura de la base.

use argon2::{Algorithm, Argon2, Params, Version};
use estudiar_core::{CryptoError, EncryptionKey, KeyDerivation};

/// Longitud de la clave derivada, en bytes (256 bits: lo que espera SQLCipher).
pub const KEY_LEN: usize = 32;

/// Coste de memoria de Argon2, en KiB (64 MiB).
const MEMORY_KIB: u32 = 64 * 1024;
/// Número de iteraciones.
const ITERATIONS: u32 = 3;
/// Grado de paralelismo.
const PARALLELISM: u32 = 1;

/// Implementación de [`KeyDerivation`] basada en Argon2id.
pub struct Argon2KeyDerivation {
    argon: Argon2<'static>,
}

impl Argon2KeyDerivation {
    /// Crea el derivador con los parámetros recomendados.
    pub fn new() -> Self {
        let params = Params::new(MEMORY_KIB, ITERATIONS, PARALLELISM, Some(KEY_LEN))
            .expect("los parámetros de Argon2 son válidos por construcción");
        let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        Self { argon }
    }
}

impl Default for Argon2KeyDerivation {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyDerivation for Argon2KeyDerivation {
    fn derive_key(&self, passphrase: &str, salt: &[u8]) -> Result<EncryptionKey, CryptoError> {
        let mut out = [0u8; KEY_LEN];
        self.argon
            .hash_password_into(passphrase.as_bytes(), salt, &mut out)
            .map_err(|error| CryptoError::Derivation(format!("{error:?}")))?;
        Ok(EncryptionKey::from_bytes(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derivacion_determinista() {
        let kdf = Argon2KeyDerivation::new();
        let salt = b"sal-de-prueba-16";
        let a = kdf.derive_key("frase de paso", salt).unwrap();
        let b = kdf.derive_key("frase de paso", salt).unwrap();
        assert_eq!(a.as_bytes(), b.as_bytes());
    }

    #[test]
    fn sal_distinta_produce_clave_distinta() {
        let kdf = Argon2KeyDerivation::new();
        let a = kdf.derive_key("frase de paso", b"sal-uno-12345678").unwrap();
        let b = kdf.derive_key("frase de paso", b"sal-dos-12345678").unwrap();
        assert_ne!(a.as_bytes(), b.as_bytes());
    }
}
