//! Almacén de **sal** respaldado por un fichero.
//!
//! La sal vive junto a la base de datos (`<nombre>.db-salt`). No es secreta:
//! impide que dos instalaciones con la misma frase de paso generen la misma
//! clave.

use std::fs;
use std::path::{Path, PathBuf};

use estudiar_core::{CryptoError, SaltStore};
use rand::Rng;

/// Longitud de la sal, en bytes.
pub const SALT_LEN: usize = 16;

/// Guarda la sal en un fichero del sistema de archivos.
pub struct FileSaltStore {
    path: PathBuf,
    len: usize,
}

impl FileSaltStore {
    /// Crea el almacén para la ruta indicada, con la longitud por defecto.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            len: SALT_LEN,
        }
    }

    /// Crea el almacén con una longitud de sal concreta.
    pub fn with_len(path: impl Into<PathBuf>, len: usize) -> Self {
        Self {
            path: path.into(),
            len,
        }
    }

    /// Ruta del fichero de sal.
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn generate(&self) -> Result<Vec<u8>, CryptoError> {
        let mut salt = vec![0u8; self.len];
        rand::rng().fill_bytes(&mut salt);
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|error| CryptoError::Io(error.to_string()))?;
            }
        }
        fs::write(&self.path, &salt).map_err(|error| CryptoError::Io(error.to_string()))?;
        Ok(salt)
    }
}

impl SaltStore for FileSaltStore {
    fn load_or_create(&self) -> Result<Vec<u8>, CryptoError> {
        if self.path.exists() {
            let salt = fs::read(&self.path).map_err(|error| CryptoError::Io(error.to_string()))?;
            if salt.len() != self.len {
                return Err(CryptoError::InvalidSaltLength {
                    expected: self.len,
                    found: salt.len(),
                });
            }
            Ok(salt)
        } else {
            self.generate()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crea_y_reutiliza_la_sal() {
        let dir = std::env::temp_dir().join(format!("estudiar-salt-{}", std::process::id()));
        let path = dir.join("db.db-salt");
        let _ = fs::remove_file(&path);

        let store = FileSaltStore::new(&path);
        let first = store.load_or_create().unwrap();
        let second = store.load_or_create().unwrap();
        assert_eq!(first, second);
        assert_eq!(first.len(), SALT_LEN);

        let _ = fs::remove_file(&path);
    }
}
