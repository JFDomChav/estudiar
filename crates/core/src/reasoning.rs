//! Separación entre el razonamiento interno y la respuesta visible.
//!
//! Algunos proveedores devuelven el razonamiento en un campo aparte
//! (`reasoning_content`). Lo normal es que también devuelvan la respuesta final
//! en `content`, pero hay casos reales en los que `content` llega vacío:
//!
//! - La respuesta se agotó antes de empezar porque el razonamiento consumió
//!   todo el presupuesto de tokens (`finish_reason = "length"`).
//! - Un proveedor compatible volcó la respuesta completa dentro del campo de
//!   razonamiento.
//!
//! Si no se corrige, la interfaz muestra todo el mensaje como «Razonamiento» y
//! el estudiante se queda sin respuesta visible. Este módulo concentra la
//! heurística para recuperar la respuesta y conservar, cuando se puede, la parte
//! que sí era razonamiento.

/// Marcas de línea que suelen preceder a la respuesta final dentro de un texto
/// de razonamiento. Se comparan sin distinguir mayúsculas y al principio de la
/// línea (después de espacios).
const FINAL_MARKERS: &[&str] = &[
    "final answer:",
    "final answer",
    "answer:",
    "respuesta final:",
    "respuesta final",
    "respuesta:",
    "solución:",
    "solucion:",
    "conclusión:",
    "conclusion:",
    "## respuesta final",
    "### respuesta final",
    "## respuesta",
    "**respuesta final**",
    "**respuesta**",
    "respuesta final en markdown:",
    "output:",
];

/// Devuelve `(respuesta, razonamiento)` listos para mostrar y guardar.
///
/// Reglas:
/// 1. Si `content` tiene texto, no se toca.
/// 2. Si `content` está vacío y hay razonamiento, se intenta separar la
///    respuesta final por marcas habituales (`Respuesta final:`, `Final Answer:`,
///    etc.). Lo anterior a la marca se conserva como razonamiento.
/// 3. Si no hay marca reconocible, el razonamiento se promociona a respuesta
///    visible: es preferible mostrar algo útil a dejar el mensaje vacío.
pub fn reconcile_reasoning(content: &str, reasoning: Option<&str>) -> (String, Option<String>) {
    let reasoning = reasoning.map(str::trim).filter(|text| !text.is_empty());

    if !content.trim().is_empty() {
        return (
            content.to_string(),
            reasoning.map(ToOwned::to_owned),
        );
    }

    let Some(reasoning) = reasoning else {
        return (String::new(), None);
    };

    if let Some((thinking, answer)) = split_final_answer(reasoning) {
        return (answer, Some(thinking));
    }

    (reasoning.to_string(), None)
}

/// Intenta separar el razonamiento de la respuesta final.
///
/// Devuelve `(razonamiento, respuesta)` si encuentra una marca clara y ambas
/// partes tienen contenido. Se queda con la **última** marca: en una cadena de
/// pensamiento puede haber tanteos intermedios que también digan «respuesta».
fn split_final_answer(text: &str) -> Option<(String, String)> {
    let mut best: Option<(usize, usize)> = None;
    let mut offset = 0usize;

    for line in text.split_inclusive('\n') {
        let line_start = offset;
        offset += line.len();

        let indent = line.len() - line.trim_start().len();
        let trimmed = line.trim_start();
        let lower = trimmed.to_ascii_lowercase();

        // Si varias marcas encajan, nos quedamos con la más larga para no
        // dejar restos como «final:» dentro de la respuesta.
        let marker = FINAL_MARKERS
            .iter()
            .filter(|marker| lower.starts_with(**marker))
            .max_by_key(|marker| marker.len());

        if let Some(marker) = marker {
            // La marca es ASCII, así que los índices de bytes del prefijo
            // coinciden con los del texto original.
            let answer_start = line_start + indent + marker.len();
            best = Some((line_start, answer_start));
        }
    }

    let (thinking_end, answer_start) = best?;
    let thinking = text[..thinking_end].trim();
    let answer = text[answer_start..]
        .trim_start_matches([':', ' ', '\t', '\r', '\n'])
        .trim();

    if thinking.is_empty() || answer.is_empty() {
        return None;
    }

    Some((thinking.to_string(), answer.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conserva_la_respuesta_cuando_ya_existe() {
        let (content, reasoning) =
            reconcile_reasoning("La respuesta.", Some("El razonamiento."));
        assert_eq!(content, "La respuesta.");
        assert_eq!(reasoning.as_deref(), Some("El razonamiento."));
    }

    #[test]
    fn ignora_razonamiento_vacio() {
        let (content, reasoning) = reconcile_reasoning("La respuesta.", Some("   "));
        assert_eq!(content, "La respuesta.");
        assert_eq!(reasoning, None);
    }

    #[test]
    fn promociona_el_razonamiento_si_no_hay_respuesta() {
        let (content, reasoning) = reconcile_reasoning(
            "",
            Some("Primero comparo 9.11 y 9.8.\n\n9.8 es mayor porque 9.80 > 9.11."),
        );
        assert!(content.contains("9.8 es mayor"));
        assert_eq!(reasoning, None);
    }

    #[test]
    fn separa_por_marca_de_respuesta_final() {
        let (content, reasoning) = reconcile_reasoning(
            "   ",
            Some(
                "Comparo los decimales.\n\
                 9.80 tiene más décimas que 9.11.\n\n\
                 Respuesta final: 9.8 es mayor que 9.11.",
            ),
        );
        assert_eq!(content, "9.8 es mayor que 9.11.");
        assert_eq!(
            reasoning.as_deref(),
            Some("Comparo los decimales.\n9.80 tiene más décimas que 9.11.")
        );
    }

    #[test]
    fn separa_marca_inglesa_y_markdown() {
        let (content, reasoning) = reconcile_reasoning(
            "",
            Some("Let me compute.\n\n**Respuesta final**\n\nLa derivada es 2x."),
        );
        assert_eq!(content, "La derivada es 2x.");
        assert_eq!(reasoning.as_deref(), Some("Let me compute."));
    }

    #[test]
    fn usa_la_ultima_marca() {
        let (content, _) = reconcile_reasoning(
            "",
            Some(
                "Tanteo: respuesta: no estoy seguro.\n\
                 Compruebo de nuevo.\n\
                 Respuesta: la opción correcta es B.",
            ),
        );
        assert_eq!(content, "la opción correcta es B.");
    }

    #[test]
    fn no_inventa_separacion_sin_marca() {
        let (content, reasoning) =
            reconcile_reasoning("", Some("Pensamiento sin conclusión clara."));
        assert_eq!(content, "Pensamiento sin conclusión clara.");
        assert_eq!(reasoning, None);
    }

    #[test]
    fn no_promociona_si_la_marca_no_tiene_texto() {
        let (content, reasoning) =
            reconcile_reasoning("", Some("Pensamiento.\n\nRespuesta final:\n"));
        assert_eq!(content, "Pensamiento.\n\nRespuesta final:");
        assert_eq!(reasoning, None);
    }
}
