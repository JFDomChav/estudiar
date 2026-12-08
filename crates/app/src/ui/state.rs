//! Estado compartido de la interfaz web.
//!
//! La aplicación puede arrancar *bloqueada* (sin haber abierto la base) para
//! pedir la frase de paso desde la propia interfaz. El motor se construye una
//! sola vez y queda disponible para todos los manejadores HTTP.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::Mutex as AsyncMutex;

use crate::bootstrap;
use crate::config::AppConfig;
use crate::engine::ChatEngine;

/// Estado que comparten todos los manejadores.
pub struct UiState {
    /// Configuración de la aplicación (sin secretos derivados).
    pub config: AppConfig,
    engine: Mutex<Option<Arc<ChatEngine>>>,
    first_run: AtomicBool,
    unlock_guard: AsyncMutex<()>,
}

impl UiState {
    /// Crea el estado. La base todavía no se abre.
    pub fn new(config: AppConfig) -> Self {
        let first_run = !config.db_path.exists();
        Self {
            config,
            engine: Mutex::new(None),
            first_run: AtomicBool::new(first_run),
            unlock_guard: AsyncMutex::new(()),
        }
    }

    /// Indica si la base ya está abierta.
    pub fn is_locked(&self) -> bool {
        self.engine().is_none()
    }

    /// Indica si es la primera vez que se usa esta base.
    pub fn first_run(&self) -> bool {
        self.first_run.load(Ordering::SeqCst)
    }

    /// Devuelve el motor si la aplicación ya está desbloqueada.
    pub fn engine(&self) -> Option<Arc<ChatEngine>> {
        self.engine
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().cloned())
    }

    /// Deriva la clave, abre la base y deja el motor listo.
    ///
    /// La derivación de Argon2id es costosa a propósito, así que se ejecuta en
    /// un hilo bloqueante. Los errores se traducen a mensajes pensados para la
    /// interfaz; el detalle queda en la salida de diagnóstico.
    pub async fn unlock(&self, passphrase: &str) -> Result<(), String> {
        if self.engine().is_some() {
            return Ok(());
        }

        // Evita que dos peticiones simultáneas abran la base a la vez.
        let _guard = self.unlock_guard.lock().await;
        if self.engine().is_some() {
            return Ok(());
        }

        let first_run = self.first_run();
        let config = self.config.clone();
        let passphrase = passphrase.to_string();

        let joined = tokio::task::spawn_blocking(move || {
            bootstrap::build_engine(&config, &passphrase)
        })
        .await;

        match joined {
            Ok(Ok(engine)) => {
                if let Ok(mut slot) = self.engine.lock() {
                    *slot = Some(Arc::new(engine));
                }
                self.first_run.store(false, Ordering::SeqCst);
                Ok(())
            }
            Ok(Err(error)) => {
                eprintln!("[estudiar] no se pudo abrir el espacio: {error:#}");
                let detail = format!("{error:#}");
                Err(if first_run {
                    "No pudimos preparar tu espacio. Inténtalo de nuevo.".to_string()
                } else if detail.contains("frase de paso incorrecta") {
                    "No pudimos abrir tus conversaciones con esa contraseña. Revísala e inténtalo de nuevo.".to_string()
                } else {
                    "No pudimos abrir tu espacio. Inténtalo de nuevo en unos instantes.".to_string()
                })
            }
            Err(error) => {
                eprintln!("[estudiar] el desbloqueo se interrumpió: {error}");
                Err("No pudimos abrir tu espacio. Inténtalo de nuevo.".to_string())
            }
        }
    }
}
