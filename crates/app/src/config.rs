//! Configuración de la aplicación, tomada de variables de entorno y argumentos.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};

use estudiar_core::LlmProvider;
use estudiar_llm::{MockProvider, OpenAiCompatibleProvider, OpenAiConfig};

const DEFAULT_DB_FILE: &str = "estudiar.db";
const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";
const DEFAULT_MODEL: &str = "gpt-4o-mini";
const DEFAULT_MODALITY: &str = "pedagogia";
const DEFAULT_HOST: &str = "127.0.0.1";
const DEFAULT_PORT: u16 = 7373;

/// Proveedor de IA seleccionado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    /// Respuesta simulada, sin red.
    Mock,
    /// API compatible con OpenAI.
    OpenAi,
}

/// Interfaz con la que arranca la aplicación.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interface {
    /// Interfaz web local, que se abre en el navegador.
    Browser,
    /// Interfaz de línea de órdenes.
    Terminal,
}

/// Parámetros de ejecución.
#[derive(Clone, Debug)]
pub struct AppConfig {
    /// Ruta de la base cifrada.
    pub db_path: PathBuf,
    /// Ruta del fichero de sal.
    pub salt_path: PathBuf,
    /// Directorio de la biblioteca de documentos (referencias e índice).
    pub library_dir: PathBuf,
    /// Presupuesto de tokens del prompt.
    pub context_tokens: usize,
    /// Tokens reservados para la respuesta.
    pub output_tokens: usize,
    /// Rondas máximas de herramientas por turno.
    pub tool_rounds: usize,
    /// Proveedor elegido.
    pub provider: ProviderKind,
    /// URL base del proveedor compatible con OpenAI.
    pub base_url: String,
    /// Clave de API (si aplica).
    pub api_key: Option<String>,
    /// Modelo.
    pub model: String,
    /// Modalidad por defecto (si el identificador no existe, se usa la primera).
    pub default_modality: String,
    /// Frase de paso (si no se indica, se pide de forma interactiva).
    pub passphrase: Option<String>,
    /// Interfaz elegida.
    pub interface: Interface,
    /// Si la interfaz web debe abrir el navegador automáticamente.
    pub open_browser: bool,
    /// Dirección local en la que escucha la interfaz web.
    pub host: String,
    /// Puerto de la interfaz web (`0` = elige uno libre).
    pub port: u16,
}

impl AppConfig {
    /// Lee la configuración del entorno y de los argumentos de línea de órdenes.
    ///
    /// Antes de leer nada carga el fichero `.env` más cercano (sin sobrescribir
    /// las variables que ya existan en el entorno real).
    pub fn from_env() -> Result<Self> {
        // Es habitual ejecutar el binario desde otra carpeta; si no hay `.env`,
        // simplemente se usan las variables del sistema.
        let _ = dotenvy::dotenv();

        let mut db_path: Option<PathBuf> = None;
        let mut provider = env_value("ESTUDIAR_PROVIDER");
        let mut base_url = env_value("ESTUDIAR_BASE_URL");
        let mut model = env_value("ESTUDIAR_MODEL");
        let mut default_modality = env_value("ESTUDIAR_MODALITY");
        let mut interface = Interface::Browser;
        let mut open_browser = !env_flag("ESTUDIAR_NO_BROWSER");
        let mut host = env_value("ESTUDIAR_HOST").unwrap_or_else(|| DEFAULT_HOST.to_string());
        let mut port = env_value("ESTUDIAR_PORT")
            .and_then(|value| value.parse().ok())
            .unwrap_or(DEFAULT_PORT);

        let args: Vec<String> = std::env::args().skip(1).collect();
        let mut index = 0;
        while index < args.len() {
            match args[index].as_str() {
                "--db" => {
                    index += 1;
                    db_path = Some(PathBuf::from(require_value(&args, index, "--db")?));
                }
                "--provider" => {
                    index += 1;
                    provider = Some(require_value(&args, index, "--provider")?.to_string());
                }
                "--base-url" => {
                    index += 1;
                    base_url = Some(require_value(&args, index, "--base-url")?.to_string());
                }
                "--model" => {
                    index += 1;
                    model = Some(require_value(&args, index, "--model")?.to_string());
                }
                "--modality" => {
                    index += 1;
                    default_modality = Some(require_value(&args, index, "--modality")?.to_string());
                }
                "--ui" => interface = Interface::Browser,
                "--cli" => interface = Interface::Terminal,
                "--no-browser" => open_browser = false,
                "--host" => {
                    index += 1;
                    host = require_value(&args, index, "--host")?.to_string();
                }
                "--port" => {
                    index += 1;
                    port = require_value(&args, index, "--port")?
                        .parse()
                        .context("el puerto debe ser un número entre 0 y 65535")?;
                }
                "-h" | "--help" => {
                    print_help();
                    std::process::exit(0);
                }
                other => return Err(anyhow!("argumento no reconocido: {other} (usa --help)")),
            }
            index += 1;
        }

        let db_path = match db_path {
            Some(path) => path,
            None => match env_value("ESTUDIAR_DB") {
                Some(path) => PathBuf::from(path),
                None => default_data_dir()?.join(DEFAULT_DB_FILE),
            },
        };
        let salt_path = salt_path_for(&db_path);
        let library_dir = env_value("ESTUDIAR_LIBRARY")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                db_path
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join("library")
            });
        let context_tokens = env_usize("ESTUDIAR_CONTEXT_TOKENS", 16_000);
        let output_tokens = env_usize("ESTUDIAR_OUTPUT_TOKENS", 8_192);
        // Rondas de herramientas: el motor encadena llamadas hasta que el
        // modelo da una respuesta final. El límite es solo una protección
        // contra bucles; no es el número de herramientas que puede usar.
        let tool_rounds = env_usize("ESTUDIAR_TOOL_ROUNDS", 12);

        let api_key = env_value("ESTUDIAR_API_KEY").or_else(|| env_value("OPENAI_API_KEY"));

        let provider = match provider.as_deref() {
            Some("mock") => ProviderKind::Mock,
            Some("openai") => ProviderKind::OpenAi,
            Some(other) => {
                return Err(anyhow!("proveedor desconocido: {other} (usa 'mock' u 'openai')"))
            }
            None => {
                if api_key.is_some() {
                    ProviderKind::OpenAi
                } else {
                    ProviderKind::Mock
                }
            }
        };

        Ok(Self {
            db_path,
            salt_path,
            library_dir,
            context_tokens,
            output_tokens,
            tool_rounds,
            provider,
            base_url: base_url.unwrap_or_else(|| DEFAULT_BASE_URL.to_string()),
            api_key,
            model: model.unwrap_or_else(|| DEFAULT_MODEL.to_string()),
            default_modality: default_modality.unwrap_or_else(|| DEFAULT_MODALITY.to_string()),
            passphrase: env_value("ESTUDIAR_PASSPHRASE"),
            interface,
            open_browser,
            host,
            port,
        })
    }

    /// Obtiene la frase de paso: del entorno o preguntándola (sin eco).
    pub fn resolve_passphrase(&self) -> Result<String> {
        if let Some(passphrase) = &self.passphrase {
            if passphrase.is_empty() {
                return Err(anyhow!("ESTUDIAR_PASSPHRASE está definida pero vacía"));
            }
            return Ok(passphrase.clone());
        }

        use std::io::IsTerminal;
        if !std::io::stdin().is_terminal() {
            return Err(anyhow!(
                "no hay terminal interactiva: define la variable ESTUDIAR_PASSPHRASE"
            ));
        }

        let passphrase = rpassword::prompt_password("Frase de paso de la base cifrada: ")
            .context("no se pudo leer la frase de paso")?;
        if passphrase.trim().is_empty() {
            return Err(anyhow!("la frase de paso no puede estar vacía"));
        }
        Ok(passphrase)
    }

    /// Construye el proveedor de IA según la configuración.
    pub fn build_provider(&self) -> Result<Box<dyn LlmProvider>> {
        match self.provider {
            ProviderKind::Mock => Ok(Box::new(MockProvider::new())),
            ProviderKind::OpenAi => {
                let api_key = self.api_key.clone().ok_or_else(|| {
                    anyhow!("falta ESTUDIAR_API_KEY o OPENAI_API_KEY para el proveedor 'openai'")
                })?;
                let config = OpenAiConfig {
                    base_url: self.base_url.clone(),
                    api_key,
                    model: self.model.clone(),
                    timeout_secs: 120,
                };
                Ok(Box::new(OpenAiCompatibleProvider::new(config)?))
            }
        }
    }
}

fn require_value<'a>(args: &'a [String], index: usize, flag: &str) -> Result<&'a str> {
    args.get(index)
        .map(|value| value.as_str())
        .ok_or_else(|| anyhow!("falta el valor de {flag}"))
}

fn env_value(name: &str) -> Option<String> {
    std::env::var(name).ok().map(unquote)
}

/// `dotenvy` quita las comillas, pero `docker --env-file` las deja literales.
/// Se normalizan ambas formas para que la misma configuración funcione en los
/// dos casos.
fn unquote(value: String) -> String {
    let bytes = value.as_bytes();
    if bytes.len() >= 2 {
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'\'' && last == b'\'') || (first == b'"' && last == b'"') {
            return value[1..value.len() - 1].to_string();
        }
    }
    value
}

fn env_usize(name: &str, fallback: usize) -> usize {
    env_value(name)
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(fallback)
}

fn env_flag(name: &str) -> bool {
    match env_value(name) {
        Some(value) => {
            let value = value.trim().to_ascii_lowercase();
            !(value.is_empty() || value == "0" || value == "false" || value == "no")
        }
        None => false,
    }
}

fn default_data_dir() -> Result<PathBuf> {
    match dirs::data_dir() {
        Some(dir) => Ok(dir.join("estudiar")),
        None => Ok(PathBuf::from(".")),
    }
}

fn salt_path_for(db_path: &Path) -> PathBuf {
    let mut name: OsString = db_path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_else(|| OsString::from(DEFAULT_DB_FILE));
    name.push(".salt");
    db_path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::unquote;

    #[test]
    fn quita_comillas_simples_y_dobles() {
        assert_eq!(unquote("'hola'".into()), "hola");
        assert_eq!(unquote("\"hola\"".into()), "hola");
        assert_eq!(unquote("hola".into()), "hola");
        assert_eq!(unquote("'".into()), "'");
        assert_eq!(unquote("-|;}Jd$9F".into()), "-|;}Jd$9F");
    }
}

fn print_help() {
    println!(
        "Estudiar — chat de estudio con persistencia cifrada\n\n\
         USO:\n    estudiar [OPCIONES]\n\n\
         OPCIONES:\n\
         \x20   --ui                 Abre la interfaz web (opción por defecto)\n\
         \x20   --cli                Usa la interfaz de terminal\n\
         \x20   --no-browser         No abre el navegador automáticamente\n\
         \x20   --host <DIRECCIÓN>   Dirección local de la interfaz web (por defecto 127.0.0.1)\n\
         \x20   --port <PUERTO>      Puerto de la interfaz web (0 = uno libre)\n\
         \x20   --db <RUTA>          Ruta de la base cifrada (por defecto en el directorio de datos)\n\
         \x20   --provider <NOMBRE>  Proveedor de IA: 'mock' u 'openai'\n\
         \x20   --base-url <URL>     URL base compatible con OpenAI\n\
         \x20   --model <NOMBRE>     Modelo a usar\n\
         \x20   --modality <ID>      Modalidad por defecto\n\
         \x20   -h, --help           Muestra esta ayuda\n\n\
         VARIABLES DE ENTORNO:\n\
         \x20   ESTUDIAR_DB          Ruta de la base cifrada (equivale a --db)\n\
         \x20   ESTUDIAR_PASSPHRASE  Frase de paso de la base cifrada (si no, se pide en la interfaz)\n\
         \x20   ESTUDIAR_API_KEY     Clave de API (o OPENAI_API_KEY)\n\
         \x20   ESTUDIAR_MODEL       Modelo\n\
         \x20   ESTUDIAR_BASE_URL    URL base compatible con OpenAI\n\
         \x20   ESTUDIAR_MODALITY    Modalidad por defecto\n\
         \x20   ESTUDIAR_PROVIDER    'mock' u 'openai'\n\
         \x20   ESTUDIAR_LIBRARY     Directorio de la biblioteca local\n\
         \x20   ESTUDIAR_CONTEXT_TOKENS  Presupuesto de tokens del prompt\n\
         \x20   ESTUDIAR_OUTPUT_TOKENS   Tokens reservados para la respuesta\n\
         \x20   ESTUDIAR_TOOL_ROUNDS     Rondas máximas de herramientas\n\
         \x20   ESTUDIAR_HOST        Dirección local de la interfaz web\n\
         \x20   ESTUDIAR_PORT        Puerto de la interfaz web\n\
         \x20   ESTUDIAR_NO_BROWSER  Si se define, no abre el navegador\n"
    );
}
