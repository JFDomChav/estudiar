//! Contratos de **cifrado**: derivación de clave y almacén de sal.

use std::fmt;

use zeroize::Zeroize;

/// Clave simétrica de 256 bits usada para cifrar la base de datos.
///
/// El material se borra de memoria al destruirse ([`Zeroize`]) y su `Debug`
/// nunca revela el contenido.
#[derive(Clone, PartialEq, Eq)]
pub struct EncryptionKey([u8; 32]);

impl EncryptionKey {
    /// Construye la clave a partir de 32 bytes.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Acceso de solo lectura a los bytes de la clave.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl Drop for EncryptionKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for EncryptionKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("EncryptionKey(<oculta>)")
    }
}

/// Deriva una clave simétrica a partir de una frase de paso y una sal.
pub trait KeyDerivation: Send + Sync {
    /// Deriva la clave. Debe ser determinista para los mismos `passphrase` y `salt`.
    fn derive_key(&self, passphrase: &str, salt: &[u8]) -> Result<EncryptionKey, crate::error::CryptoError>;
}

/// Obtiene la sal asociada a una base de datos concreta.
pub trait SaltStore: Send + Sync {
    /// Devuelve la sal existente o crea una nueva si aún no existe.
    ///
    /// La sal no es secreta: debe ser estable para poder reabrir la base.
    fn load_or_create(&self) -> Result<Vec<u8>, crate::error::CryptoError>;
}
