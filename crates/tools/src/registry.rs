//! Registro de herramientas y construcción del bloque de sistema.

use std::sync::Arc;

use estudiar_core::{Tool, ToolCard};

/// Texto fijo del protocolo. No contiene nada dinámico: es el primer bloque del
/// prompt y debería permanecer idéntico entre peticiones.
///
/// La redacción sigue el esquema de las herramientas de función de las APIs
/// modernas y de MCP: nombre estable, propósito, cuándo usarla, argumento y
/// ejemplos. Los ejemplos negativos evitan los errores más frecuentes de los
/// modelos (prosa mezclada con la llamada, JSON, paréntesis, dos puntos...).
pub const PROTOCOL_TEXT: &str = "\
## Protocolo de herramientas

Tienes herramientas para consultar información que no está en la conversación.
Úsalas solo cuando la respuesta dependa de esos datos. Si el conocimiento
general basta, responde directamente sin llamar a ninguna.

### Formato de llamada

La llamada ocupa una línea completa, con este formato exacto:

[H:ID] consulta

Reglas:
1. Escribe la llamada como primera línea del mensaje. Como mucho, una frase
   breve de aviso antes; nunca la respuesta ni varias frases de relleno.
2. Usa el ID del catálogo tal cual (por ejemplo, rag). No inventes IDs.
3. La consulta es texto natural breve: sin JSON, sin Markdown y sin comillas.
4. Normalmente una herramienta por turno. Solo si son independientes puedes
   poner varias llamadas, una por línea.
5. El sistema ejecuta la herramienta y te devuelve el resultado. No inventes ni
   escribas tú el resultado.
6. Puedes encadenar varias rondas: después de cada resultado decide si
   necesitas otra herramienta. No respondas hasta tener datos suficientes o
   hasta confirmar que no hay más información.
7. No repitas la misma llamada con la misma consulta. Si un resultado no basta,
   cambia la consulta o usa otra herramienta.
8. Si la herramienta no devuelve datos, dilo con claridad. No menciones este
   protocolo ni la sintaxis [H:...] en la respuesta final.

Ejemplo correcto:
[H:RAG] regla de la cadena

Ejemplos incorrectos:
- Escribir la respuesta y después la llamada.
- [H:RAG]: consulta (los dos puntos no forman parte del formato).
- [H:RAG](consulta) o [H:RAG] {\"query\": \"...\"}.
- Llamar a una herramienta para saludar o para conocimiento general.

### Catálogo de herramientas
";

/// Registro inmutable de herramientas.
///
/// Las herramientas calientes se fijan al construir el registro. No se
/// reordenan a mitad de conversación: eso invalidaría el prefijo cacheado.
pub struct ToolRegistry {
    tools: Vec<Arc<dyn Tool>>,
    hot: Vec<String>,
    protocol_text: String,
}

impl ToolRegistry {
    /// Crea un registro con las herramientas dadas.
    ///
    /// `hot_count` es el número de herramientas no marcadas `always_hot` cuyas
    /// especificaciones completas se incluyen siempre. Se recomienda 3.
    pub fn new(tools: Vec<Arc<dyn Tool>>, hot_count: usize) -> Self {
        Self::new_with_hot(tools, hot_count, &[])
    }

    /// Crea un registro dando prioridad a una lista de identificadores.
    ///
    /// Se usa para incluir las herramientas más usadas (según las estadísticas
    /// persistidas) en el bloque estable del prompt. Las `always_hot` siempre
    /// entran, aunque superen el límite.
    pub fn new_with_hot(
        tools: Vec<Arc<dyn Tool>>,
        hot_count: usize,
        preferred: &[String],
    ) -> Self {
        let maximum = hot_count.max(1);
        let mut hot: Vec<String> = tools
            .iter()
            .filter(|tool| tool.always_hot())
            .map(|tool| tool.id().to_string())
            .collect();

        for id in preferred {
            if hot.len() >= maximum {
                break;
            }
            if tools.iter().any(|tool| tool.id() == id) && !hot.iter().any(|known| known == id) {
                hot.push(id.clone());
            }
        }
        for tool in &tools {
            if hot.len() >= maximum {
                break;
            }
            if !hot.iter().any(|id| id == tool.id()) {
                hot.push(tool.id().to_string());
            }
        }

        Self {
            tools,
            hot,
            protocol_text: PROTOCOL_TEXT.to_string(),
        }
    }

    /// Registro vacío (útil para pruebas y para el motor sin RAG).
    pub fn empty() -> Self {
        Self::new(Vec::new(), 0)
    }

    /// Busca una herramienta por identificador canónico o alias.
    pub fn get(&self, id: &str) -> Option<Arc<dyn Tool>> {
        let wanted = normalize_tool_id(id);
        self.tools
            .iter()
            .find(|tool| {
                normalize_tool_id(tool.id()) == wanted
                    || tool
                        .aliases()
                        .iter()
                        .any(|alias| normalize_tool_id(alias) == wanted)
            })
            .map(Arc::clone)
    }

    /// Fichas de todas las herramientas, en orden estable.
    pub fn cards(&self) -> Vec<ToolCard> {
        self.tools
            .iter()
            .map(|tool| ToolCard {
                id: tool.id().to_string(),
                description: tool.description().to_string(),
                spec: tool.spec().to_string(),
                always_hot: tool.always_hot(),
            })
            .collect()
    }

    /// Bloque completo que se coloca al principio del sistema.
    pub fn system_block(&self) -> String {
        if self.tools.is_empty() {
            return String::new();
        }

        let mut catalog = self.protocol_text.clone();
        for tool in &self.tools {
            catalog.push_str(&format!("- {}: {}\n", tool.id(), tool.description()));
        }

        let mut specs = String::new();
        for id in &self.hot {
            if let Some(tool) = self.get(id) {
                if tool.spec().trim().is_empty() {
                    continue;
                }
                specs.push_str("\n## Especificación: ");
                specs.push_str(tool.id());
                specs.push('\n');
                specs.push_str(tool.spec().trim());
                specs.push('\n');
            }
        }

        if specs.is_empty() {
            catalog.trim_end().to_string()
        } else {
            format!("{}\n{}", catalog.trim_end(), specs.trim_end())
        }
    }

    /// Catálogo de nombres y descripciones (sin especificaciones).
    pub fn catalog_text(&self) -> String {
        let mut text = String::new();
        for tool in &self.tools {
            text.push_str(&format!("- {}: {}\n", tool.id(), tool.description()));
        }
        text.trim_end().to_string()
    }

    /// Recordatorio compacto para cuando el modelo llama mal a una herramienta.
    ///
    /// Incluye el formato exacto, los IDs válidos y un ejemplo. Es más útil que
    /// repetir el bloque entero del sistema y no rompe el prefijo cacheado.
    pub fn format_hint(&self) -> String {
        let mut hint = String::from("Formato exacto: [H:ID] consulta\nIDs disponibles:\n");
        for tool in &self.tools {
            hint.push_str(&format!("- {}: {}\n", tool.id(), tool.description()));
        }
        if let Some(first) = self.tools.first() {
            hint.push_str(&format!(
                "Ejemplo: [H:{}] una consulta breve\n",
                first.id().to_ascii_uppercase()
            ));
        }
        hint.push_str(
            "No uses JSON, paréntesis, viñetas ni comillas alrededor de la llamada. \
             Escribe una sola línea y espera el resultado.",
        );
        hint
    }

    /// Identificadores de las herramientas calientes.
    pub fn hot_ids(&self) -> &[String] {
        &self.hot
    }

    /// Número de herramientas registradas.
    pub fn len(&self) -> usize {
        self.tools.len()
    }

    /// Indica si no hay herramientas.
    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }
}

/// Normaliza un identificador para comparar sin depender de mayúsculas,
/// espacios ni guiones.
fn normalize_tool_id(id: &str) -> String {
    let mut id = id.trim().to_ascii_lowercase().replace('-', "_");
    if let Some(stripped) = id.strip_suffix("_tool") {
        id = stripped.to_string();
    }
    if let Some(stripped) = id.strip_prefix("tool_") {
        id = stripped.to_string();
    }
    id
}

impl std::fmt::Debug for ToolRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolRegistry")
            .field("tools", &self.tools.iter().map(|t| t.id()).collect::<Vec<_>>())
            .field("hot", &self.hot)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use estudiar_core::{ToolContext, ToolError, ToolOutput};

    struct FakeTool {
        id: &'static str,
        always_hot: bool,
        aliases: &'static [&'static str],
    }

    impl FakeTool {
        fn new(id: &'static str, always_hot: bool) -> Self {
            Self {
                id,
                always_hot,
                aliases: &[],
            }
        }
    }

    #[async_trait::async_trait]
    impl Tool for FakeTool {
        fn id(&self) -> &str {
            self.id
        }

        fn description(&self) -> &str {
            "herramienta de prueba"
        }

        fn spec(&self) -> &str {
            "Especificación de prueba."
        }

        fn always_hot(&self) -> bool {
            self.always_hot
        }

        fn aliases(&self) -> &[&'static str] {
            self.aliases
        }

        async fn execute(
            &self,
            _payload: &str,
            _ctx: &ToolContext,
        ) -> Result<ToolOutput, ToolError> {
            Ok(ToolOutput::empty("nada"))
        }
    }

    #[test]
    fn el_bloque_empieza_por_el_protocolo() {
        let registry = ToolRegistry::new(vec![Arc::new(FakeTool::new("rag", true))], 3);
        let block = registry.system_block();
        assert!(block.starts_with("## Protocolo de herramientas"));
        assert!(block.contains("- rag: herramienta de prueba"));
        assert!(block.contains("Especificación de prueba."));
        assert!(block.contains("[H:RAG] regla de la cadena"));
        assert!(block.contains("Ejemplos incorrectos"));
    }

    #[test]
    fn prefiere_las_herramientas_mas_usadas() {
        let registry = ToolRegistry::new_with_hot(
            vec![
                Arc::new(FakeTool::new("a", false)),
                Arc::new(FakeTool::new("b", false)),
                Arc::new(FakeTool::new("c", false)),
            ],
            2,
            &["c".to_string()],
        );
        assert_eq!(registry.hot_ids(), &["c".to_string(), "a".to_string()]);
    }

    #[test]
    fn las_calientes_incluyen_las_always_hot_y_no_se_repiten() {
        let registry = ToolRegistry::new(
            vec![
                Arc::new(FakeTool::new("rag", true)),
                Arc::new(FakeTool::new("otra", false)),
            ],
            1,
        );
        assert_eq!(registry.hot_ids(), &["rag".to_string()]);
    }

    #[test]
    fn resuelve_alias_y_normaliza_mayusculas_y_guiones() {
        let registry = ToolRegistry::new(
            vec![Arc::new(FakeTool {
                id: "rag",
                always_hot: false,
                aliases: &["buscar", "search_docs"],
            })],
            1,
        );

        assert_eq!(registry.get("RAG").unwrap().id(), "rag");
        assert_eq!(registry.get("buscar").unwrap().id(), "rag");
        assert_eq!(registry.get("SEARCH-DOCS").unwrap().id(), "rag");
        assert_eq!(registry.get("rag_tool").unwrap().id(), "rag");
        assert_eq!(registry.get("tool_rag").unwrap().id(), "rag");
        assert!(registry.get("otra").is_none());
    }

    #[test]
    fn el_recordatorio_funciona_sin_herramientas() {
        let hint = ToolRegistry::empty().format_hint();
        assert!(hint.contains("Formato exacto"));
        assert!(!hint.contains("Ejemplo: [H:"));
        assert!(ToolRegistry::empty().system_block().is_empty());
    }

    #[test]
    fn el_recordatorio_incluye_formato_ids_y_ejemplo() {
        let registry = ToolRegistry::new(
            vec![
                Arc::new(FakeTool::new("rag", true)),
                Arc::new(FakeTool::new("recall", false)),
            ],
            2,
        );
        let hint = registry.format_hint();
        assert!(hint.contains("Formato exacto: [H:ID] consulta"));
        assert!(hint.contains("- rag:"));
        assert!(hint.contains("- recall:"));
        assert!(hint.contains("Ejemplo: [H:RAG]"));
        assert!(hint.contains("No uses JSON"));
    }
}
