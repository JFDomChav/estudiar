//! Detección de llamadas a herramientas en el texto del modelo.
//!
//! El protocolo recomendado es pequeño y determinista:
//!
//! ```text
//! [H:RAG] consulta libre
//! ```
//!
//! La llamada debe ocupar su propia línea. Si el modelo añade una frase corta
//! antes («Voy a revisar tus apuntes») se tolera y se ignora: el modelo suele
//! hacerlo. También se aceptan variantes habituales de otros formatos (dos
//! puntos tras el identificador, bloques de código con una única llamada y
//! llamadas con forma JSON/MCP) para que una salida imperfecta no se confunda
//! con la respuesta final.
//!
//! Si no hay una llamada válida, el mensaje se considera la respuesta final.

use std::sync::OnceLock;

use estudiar_core::ToolCall;
use regex::Regex;
use serde_json::Value;

/// Máximo de llamadas que se aceptan en un mismo turno.
///
/// Es el mismo orden de magnitud que las llamadas paralelas de las APIs de
/// función nativas. Más allá de eso, casi siempre hay un bucle del modelo.
const MAX_CALLS: usize = 4;

/// Líneas de prosa que se toleran antes de una llamada.
///
/// Es un límite bajo a propósito: una respuesta que explica el protocolo no
/// debe ejecutar la herramienta que aparece como ejemplo. Los modelos que
/// necesitan una herramienta suelen escribir como mucho una frase de aviso.
const MAX_PREAMBLE_LINES: usize = 2;

/// Caracteres de prosa que se toleran antes de una llamada.
const MAX_PREAMBLE_CHARS: usize = 400;

/// Resultado del preprocesamiento de una respuesta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParsedOutput {
    /// Respuesta final para el usuario.
    Final(String),
    /// Una o varias llamadas a herramientas (se ejecutan en orden).
    Calls(Vec<ToolCall>),
    /// Empieza como llamada pero no tiene un formato válido.
    Malformed { raw: String, reason: String },
}

/// Parser puro; se puede probar sin red ni modelo.
#[derive(Clone, Debug, Default)]
pub struct ResponseParser;

impl ResponseParser {
    /// Interpreta el texto crudo del modelo.
    pub fn parse(&self, raw: &str) -> ParsedOutput {
        self.parse_with(raw, None)
    }

    /// Interpreta el texto conociendo los identificadores de herramientas que
    /// existen.
    ///
    /// Se usa en el motor para no ejecutar ejemplos JSON/XML de la
    /// documentación: si una llamada estructurada menciona herramientas que no
    /// existen, el mensaje se considera una respuesta normal. Las llamadas con
    /// la sintaxis textual `[H:...]` no se filtran, porque un ID inventado ahí
    /// sí debe corregirse.
    pub fn parse_with(
        &self,
        raw: &str,
        is_known: Option<&dyn Fn(&str) -> bool>,
    ) -> ParsedOutput {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return ParsedOutput::Final(String::new());
        }

        // 1) Formato estructurado (JSON de OpenAI, MCP o variantes).
        if let Some(calls) = parse_structured(trimmed) {
            return accept_structured(calls, raw, is_known);
        }
        if let Some(inner) = strip_outer_tag(trimmed, "tool_call") {
            if let Some(calls) = parse_structured(inner) {
                return accept_structured(calls, raw, is_known);
            }
        }
        if let Some(calls) = parse_xml_tool(trimmed) {
            return accept_structured(calls, raw, is_known);
        }

        // 2) Un bloque de código que contiene solo llamadas también es válido;
        //    uno que contiene explicaciones o ejemplos ya no se toca.
        if let Some(body) = single_fenced_block(trimmed) {
            if let Some(calls) = parse_structured(&body).or_else(|| parse_block(&body)) {
                return accept_structured(calls, raw, is_known);
            }
            return ParsedOutput::Final(raw.trim().to_string());
        }

        let lines: Vec<&str> = trimmed.lines().collect();

        // 3) Busca la primera llamada permitiendo una prosa breve delante.
        //    No se escanea todo el mensaje: una respuesta que *explica* el
        //    protocolo no debe ejecutar nada.
        let mut seen_lines = 0usize;
        let mut seen_chars = 0usize;
        let mut first_call: Option<usize> = None;
        let mut malformed: Option<String> = None;

        for (index, line) in lines.iter().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if seen_lines >= MAX_PREAMBLE_LINES || seen_chars > MAX_PREAMBLE_CHARS {
                break;
            }

            if looks_like_tool_prefix(line) {
                if parse_tool_line(line).is_some() {
                    first_call = Some(index);
                    break;
                }
                malformed = Some(
                    "la llamada no tiene el formato «[H:ID] consulta»".to_string(),
                );
                break;
            }

            seen_lines += 1;
            seen_chars += line.chars().count();
        }

        if let Some(index) = first_call {
            let calls = collect_calls(&lines[index..]);
            if !calls.is_empty() {
                return ParsedOutput::Calls(calls);
            }
        }

        if let Some(reason) = malformed {
            return ParsedOutput::Malformed {
                raw: trimmed.to_string(),
                reason,
            };
        }

        ParsedOutput::Final(raw.trim().to_string())
    }
}

fn accept_structured(
    calls: Vec<ToolCall>,
    raw: &str,
    is_known: Option<&dyn Fn(&str) -> bool>,
) -> ParsedOutput {
    if let Some(is_known) = is_known {
        // Si ninguna herramienta del bloque existe, es casi seguro que el
        // modelo solo estaba mostrando un ejemplo (por ejemplo, de MCP).
        if calls.iter().all(|call| !is_known(&call.id)) {
            return ParsedOutput::Final(raw.trim().to_string());
        }
    }
    ParsedOutput::Calls(calls)
}

/// Normaliza un identificador de herramienta.
fn normalize_id(raw: &str) -> Option<String> {
    let id = raw.trim().to_ascii_lowercase();
    if id.is_empty() || id.len() > 32 {
        return None;
    }
    let mut chars = id.chars();
    let first = chars.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    if !chars.all(|character| {
        character.is_ascii_alphanumeric() || character == '_' || character == '-'
    }) {
        return None;
    }
    Some(id)
}

fn alias_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)^\s*\[(?:H|TOOL):\s*([A-Za-z][A-Za-z0-9_-]{0,31})\s*:\s*([^\]]*)\]\s*$",
        )
        .expect("regex de llamada alias")
    })
}

fn bracket_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)^\s*\[(?:H|TOOL):\s*([A-Za-z][A-Za-z0-9_-]{0,31})\s*\]\s*:?\s*(.*?)\s*$",
        )
        .expect("regex de llamada con corchetes")
    })
}

fn bare_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)^\s*H:\s*([A-Za-z][A-Za-z0-9_-]{0,31})\s*(?::\s*|\s+|$)(.*?)\s*$",
        )
        .expect("regex de llamada sin corchetes")
    })
}

fn numbered_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\d{1,3}[.)]\s+").expect("regex de lista numerada"))
}

fn xml_tool_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?is)^\s*<tool(?:_call)?\s+name\s*=\s*["']?([A-Za-z][A-Za-z0-9_-]{0,31})["']?\s*>(.*?)</tool(?:_call)?>\s*$"#,
        )
        .expect("regex de herramienta XML")
    })
}

/// Quita viñetas, numeración, negritas y comillas invertidas de una línea.
fn strip_line_markup(line: &str) -> &str {
    let mut text = line.trim();
    loop {
        let before = text;

        for prefix in ["- ", "* ", "+ ", "> "] {
            if let Some(rest) = text.strip_prefix(prefix) {
                text = rest.trim_start();
            }
        }
        if let Some(found) = numbered_regex().find(text) {
            text = text[found.end()..].trim_start();
        }

        if text.starts_with("**") && text.ends_with("**") && text.chars().count() > 4 {
            text = text[2..text.len() - 2].trim();
        }
        if text.starts_with('`') && text.ends_with('`') && text.chars().count() > 2 {
            text = text[1..text.len() - 1].trim();
        }

        if before == text {
            break;
        }
    }
    text
}

fn looks_like_tool_prefix(line: &str) -> bool {
    let lower = strip_line_markup(line).to_ascii_lowercase();
    lower.starts_with("[h:")
        || lower.starts_with("[tool:")
        || lower.starts_with("［h:")
        || lower.starts_with("［tool:")
        || lower.starts_with("h:")
        || lower.starts_with("<tool")
}

/// Interpreta una línea de llamada, aceptando las variantes más frecuentes.
fn parse_tool_line(line: &str) -> Option<ToolCall> {
    let stripped = strip_line_markup(line);
    let normalized;
    let line = if stripped.contains('［') || stripped.contains('］') {
        normalized = stripped.replace('［', "[").replace('］', "]");
        normalized.as_str()
    } else {
        stripped
    };

    let captures = alias_regex()
        .captures(line)
        .or_else(|| bracket_regex().captures(line))
        .or_else(|| bare_regex().captures(line))?;

    let id = normalize_id(captures.get(1)?.as_str())?;
    let payload = captures
        .get(2)
        .map(|value| clean_payload(value.as_str()))
        .unwrap_or_default();

    Some(ToolCall { id, payload })
}

/// Limpia el argumento: quita comillas, prefijos tipo `query:` y JSON de
/// envoltorio. Así `[H:RAG] "derivadas"` y `[H:RAG] {"query":"derivadas"}`
/// buscan lo mismo.
pub fn clean_payload(raw: &str) -> String {
    let mut text = raw.trim().to_string();

    loop {
        let before = text.clone();

        text = text
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .trim_matches('`')
            .trim()
            .to_string();

        let lower = text.to_ascii_lowercase();
        for prefix in [
            "query:",
            "consulta:",
            "argumento:",
            "argumentos:",
            "args:",
            "arguments:",
            "input:",
            "payload:",
            "q:",
        ] {
            if lower.starts_with(prefix) {
                text = text[prefix.len()..]
                    .trim_start_matches(['=', ':', ' '])
                    .trim()
                    .to_string();
                break;
            }
        }

        if text.starts_with('(') && text.ends_with(')') && text.chars().count() > 2 {
            text = text[1..text.len() - 1].trim().to_string();
        }

        if before == text {
            break;
        }
    }

    if (text.starts_with('{') && text.ends_with('}'))
        || (text.starts_with('[') && text.ends_with(']'))
    {
        if let Ok(value) = serde_json::from_str::<Value>(&text) {
            if let Some(payload) = payload_from_json(&value) {
                text = payload;
            }
        }
    }

    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn collect_calls(lines: &[&str]) -> Vec<ToolCall> {
    let mut calls = Vec::new();
    let mut index = 0usize;

    while index < lines.len() && calls.len() < MAX_CALLS {
        let line = lines[index].trim();
        if line.is_empty() {
            index += 1;
            continue;
        }
        if line.starts_with("```") {
            break;
        }

        let Some(mut call) = parse_tool_line(line) else {
            break;
        };

        // Algunos modelos ponen la consulta en la línea siguiente.
        if call.payload.is_empty() && index + 1 < lines.len() {
            let next = lines[index + 1].trim();
            if !next.is_empty()
                && !next.starts_with("```")
                && !looks_like_tool_prefix(next)
            {
                call.payload = clean_payload(next);
                index += 1;
            }
        }

        calls.push(call);
        index += 1;
    }

    calls
}

fn parse_block(body: &str) -> Option<Vec<ToolCall>> {
    let mut calls = Vec::new();
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let call = parse_tool_line(line)?;
        calls.push(call);
        if calls.len() >= MAX_CALLS {
            break;
        }
    }
    (!calls.is_empty()).then_some(calls)
}

/// Devuelve el cuerpo si todo el texto es un único bloque de código.
fn single_fenced_block(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.first()?.trim();
    if !first.starts_with("```") {
        return None;
    }

    let mut end = None;
    for (index, line) in lines.iter().enumerate().skip(1) {
        if line.trim().starts_with("```") {
            end = Some(index);
            break;
        }
    }
    let end = end?;
    if lines[end + 1..]
        .iter()
        .any(|line| !line.trim().is_empty())
    {
        return None;
    }

    Some(lines[1..end].join("\n"))
}

fn strip_outer_tag<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    text.trim()
        .strip_prefix(open.as_str())?
        .strip_suffix(close.as_str())
        .map(str::trim)
}

fn parse_xml_tool(text: &str) -> Option<Vec<ToolCall>> {
    let captures = xml_tool_regex().captures(text)?;
    let id = normalize_id(captures.get(1)?.as_str())?;
    let payload = clean_payload(captures.get(2)?.as_str());
    Some(vec![ToolCall { id, payload }])
}

/// Reconoce llamadas con forma JSON (OpenAI, MCP y afines).
fn parse_structured(text: &str) -> Option<Vec<ToolCall>> {
    for candidate in json_candidates(text) {
        if let Ok(value) = serde_json::from_str::<Value>(&candidate) {
            if let Some(calls) = calls_from_json(&value) {
                return Some(calls);
            }
        }
    }
    None
}

fn json_candidates(text: &str) -> Vec<String> {
    let trimmed = text.trim();
    let mut candidates = Vec::new();

    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        candidates.push(trimmed.to_string());
        // Un objeto JSON seguido de una explicación breve.
        if let Some(end) = matching_json_end(trimmed, 0) {
            if end + 1 < trimmed.len() {
                candidates.push(trimmed[..=end].to_string());
            }
        }
    }

    // JSON embebido tras una frase corta, sin bloques de código. No se buscan
    // ejemplos dentro de explicaciones largas: podrían ejecutar una llamada
    // que el modelo solo estaba mostrando como documentación.
    if let Some(start) = trimmed.find(|character| character == '{' || character == '[') {
        let prefix = trimmed[..start].trim();
        let prefix_lines = prefix
            .lines()
            .filter(|line| !line.trim().is_empty())
            .count();
        if !prefix.is_empty()
            && prefix_lines <= 2
            && prefix.chars().count() <= 200
            && !prefix.contains("```")
        {
            if let Some(end) = matching_json_end(trimmed, start) {
                candidates.push(trimmed[start..=end].to_string());
            }
        }
    }

    candidates
}

fn matching_json_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let open = *bytes.get(start)?;
    let close = match open {
        b'{' => b'}',
        b'[' => b']',
        _ => return None,
    };

    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;

    for (index, byte) in bytes.iter().enumerate().skip(start) {
        if in_string {
            if escaped {
                escaped = false;
            } else if *byte == b'\\' {
                escaped = true;
            } else if *byte == b'"' {
                in_string = false;
            }
            continue;
        }

        match *byte {
            b'"' => in_string = true,
            value if value == open => depth += 1,
            value if value == close => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }

    None
}

fn calls_from_json(value: &Value) -> Option<Vec<ToolCall>> {
    match value {
        Value::Array(items) => {
            let calls: Vec<ToolCall> = items
                .iter()
                .filter_map(call_from_json)
                .take(MAX_CALLS)
                .collect();
            (!calls.is_empty()).then_some(calls)
        }
        Value::Object(map) => {
            if let Some(tool_calls) = map.get("tool_calls") {
                return calls_from_json(tool_calls);
            }
            // MCP: {"method":"tools/call","params":{"name":...,"arguments":...}}
            if map.get("method").and_then(Value::as_str) == Some("tools/call") {
                return map
                    .get("params")
                    .and_then(call_from_json)
                    .map(|call| vec![call]);
            }
            call_from_json(value).map(|call| vec![call])
        }
        _ => None,
    }
}

fn call_from_json(value: &Value) -> Option<ToolCall> {
    let map = value.as_object()?;

    let mut name = map
        .get("name")
        .and_then(Value::as_str)
        .or_else(|| map.get("tool").and_then(Value::as_str))
        .or_else(|| map.get("tool_name").and_then(Value::as_str))
        .map(str::to_string);

    let mut arguments = map
        .get("arguments")
        .or_else(|| map.get("args"))
        .or_else(|| map.get("input"))
        .or_else(|| map.get("parameters"))
        .or_else(|| map.get("payload"));

    if let Some(function) = map.get("function").and_then(Value::as_object) {
        if name.is_none() {
            name = function
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        if arguments.is_none() {
            arguments = function
                .get("arguments")
                .or_else(|| function.get("args"))
                .or_else(|| function.get("input"));
        }
    }

    let id = normalize_id(&name?)?;

    let payload = if let Some(arguments) = arguments {
        payload_from_json(arguments)?
    } else if map.contains_key("query") || map.contains_key("consulta") {
        // Variante «plana»: {"tool":"rag","query":"..."}.
        payload_from_json(value)?
    } else {
        return None;
    };

    Some(ToolCall {
        id,
        payload: clean_payload(&payload),
    })
}

fn payload_from_json(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.starts_with('{') || trimmed.starts_with('[') {
                if let Ok(inner) = serde_json::from_str::<Value>(trimmed) {
                    return payload_from_json(&inner);
                }
            }
            Some(trimmed.to_string())
        }
        Value::Object(map) => {
            for key in [
                "query", "consulta", "q", "text", "search", "keywords", "pattern", "prompt",
                "input",
            ] {
                if let Some(Value::String(text)) = map.get(key) {
                    return Some(text.clone());
                }
            }
            let strings: Vec<&str> = map.values().filter_map(Value::as_str).collect();
            if strings.len() == 1 {
                return Some(strings[0].to_string());
            }
            None
        }
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        Value::Array(_) | Value::Null => None,
    }
}

/// Neutraliza la sintaxis de herramientas dentro de texto no confiable
/// (documentos, resultados, citas) para que el modelo no la copie.
pub fn sanitize_untrusted(text: &str) -> String {
    text.replace("[H:", "［H:")
        .replace("[TOOL:", "［TOOL:")
        .replace("</", "< /")
        .replace("<rag_result", "< rag_result")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(id: &str, payload: &str) -> ParsedOutput {
        ParsedOutput::Calls(vec![ToolCall {
            id: id.into(),
            payload: payload.into(),
        }])
    }

    #[test]
    fn detecta_llamada_canonica() {
        assert_eq!(
            ResponseParser.parse("[H:RAG] regla de la cadena"),
            call("rag", "regla de la cadena")
        );
    }

    #[test]
    fn detecta_alias_con_dos_puntos() {
        assert_eq!(
            ResponseParser.parse("[H:RAG:derivadas]"),
            call("rag", "derivadas")
        );
    }

    #[test]
    fn tolera_dos_puntos_tras_el_corchete() {
        assert_eq!(
            ResponseParser.parse("[H:RAG]: derivadas"),
            call("rag", "derivadas")
        );
        assert_eq!(
            ResponseParser.parse("[H:RAG] : derivadas"),
            call("rag", "derivadas")
        );
    }

    #[test]
    fn tolera_prosa_breve_antes_de_la_llamada() {
        assert_eq!(
            ResponseParser.parse(
                "Voy a revisar tus apuntes para responder con precisión.\n\
                 [H:RAG] regla de la cadena"
            ),
            call("rag", "regla de la cadena")
        );
    }

    #[test]
    fn tolera_vinetas_negritas_y_codigo_en_la_linea() {
        assert_eq!(
            ResponseParser.parse("- **[H:RAG] derivadas**"),
            call("rag", "derivadas")
        );
        assert_eq!(
            ResponseParser.parse("`[H:RAG] derivadas`"),
            call("rag", "derivadas")
        );
        assert_eq!(
            ResponseParser.parse("1. [H:RAG] derivadas"),
            call("rag", "derivadas")
        );
    }

    #[test]
    fn tolera_id_sin_corchetes_y_mayusculas() {
        assert_eq!(
            ResponseParser.parse("h:rag derivadas"),
            call("rag", "derivadas")
        );
        assert_eq!(
            ResponseParser.parse("[TOOL:RAG] derivadas"),
            call("rag", "derivadas")
        );
    }

    #[test]
    fn tolera_consulta_en_la_linea_siguiente() {
        assert_eq!(
            ResponseParser.parse("[H:RAG]\nregla de la cadena"),
            call("rag", "regla de la cadena")
        );
    }

    #[test]
    fn acepta_varias_llamadas_seguidas() {
        assert_eq!(
            ResponseParser.parse("[H:RAG] derivadas\n[H:RECALL] clase anterior"),
            ParsedOutput::Calls(vec![
                ToolCall {
                    id: "rag".into(),
                    payload: "derivadas".into(),
                },
                ToolCall {
                    id: "recall".into(),
                    payload: "clase anterior".into(),
                },
            ])
        );
    }

    #[test]
    fn permite_corchetes_en_la_consulta_canonica() {
        assert_eq!(
            ResponseParser.parse("[H:RAG] intervalo [0,1]"),
            call("rag", "intervalo [0,1]")
        );
    }

    #[test]
    fn limpia_comillas_y_prefijos_del_argumento() {
        assert_eq!(
            ResponseParser.parse("[H:RAG] \"derivadas\""),
            call("rag", "derivadas")
        );
        assert_eq!(
            ResponseParser.parse("[H:RAG] query: derivadas"),
            call("rag", "derivadas")
        );
        assert_eq!(
            ResponseParser.parse("[H:RAG](derivadas)"),
            call("rag", "derivadas")
        );
    }

    #[test]
    fn extrae_la_consulta_de_un_json_de_argumentos() {
        assert_eq!(
            ResponseParser.parse(r#"[H:RAG] {"query": "regla de la cadena"}"#),
            call("rag", "regla de la cadena")
        );
    }

    #[test]
    fn acepta_llamada_json_estilo_openai() {
        let raw = r#"{"tool_calls":[{"type":"function","function":{"name":"rag","arguments":"{\"query\":\"derivadas\"}"}}]}"#;
        assert_eq!(ResponseParser.parse(raw), call("rag", "derivadas"));
    }

    #[test]
    fn acepta_llamada_json_plana_y_mcp() {
        assert_eq!(
            ResponseParser.parse(r#"{"tool":"rag","query":"derivadas"}"#),
            call("rag", "derivadas")
        );
        assert_eq!(
            ResponseParser::default().parse(
                r#"{"method":"tools/call","params":{"name":"rag","arguments":{"query":"derivadas"}}}"#
            ),
            call("rag", "derivadas")
        );
    }

    #[test]
    fn acepta_json_tras_una_frase_corta() {
        assert_eq!(
            ResponseParser.parse(
                "Uso la herramienta:\n\
                 {\"name\":\"rag\",\"arguments\":{\"query\":\"derivadas\"}}"
            ),
            call("rag", "derivadas")
        );
    }

    #[test]
    fn una_explicacion_larga_con_ejemplo_mcp_no_ejecuta_nada() {
        let text = "MCP define las llamadas con un método y unos parámetros.\n\
                    El método estándar es tools/call.\n\
                    Por ejemplo:\n\
                    ```json\n\
                    {\"method\":\"tools/call\",\"params\":{\"name\":\"rag\",\"arguments\":{\"query\":\"x\"}}}\n\
                    ```\n\
                    Así se pediría el dato al servidor.";
        assert_eq!(
            ResponseParser.parse(text),
            ParsedOutput::Final(text.into())
        );
    }

    #[test]
    fn no_ejecuta_un_ejemplo_json_de_una_herramienta_desconocida() {
        let text = r#"{"name":"get_weather","arguments":{"location":"Madrid"}}"#;
        let known = |id: &str| id == "rag" || id == "recall";
        assert_eq!(
            ResponseParser.parse_with(text, Some(&known)),
            ParsedOutput::Final(text.into())
        );
    }

    #[test]
    fn ejecuta_una_llamada_json_de_una_herramienta_conocida() {
        let text = r#"{"name":"rag","arguments":{"query":"derivadas"}}"#;
        let known = |id: &str| id == "rag";
        assert_eq!(
            ResponseParser.parse_with(text, Some(&known)),
            call("rag", "derivadas")
        );
    }

    #[test]
    fn un_id_textual_desconocido_sigue_siendo_una_llamada() {
        let known = |id: &str| id == "rag";
        assert_eq!(
            ResponseParser.parse_with("[H:INVENTADA] consulta", Some(&known)),
            call("inventada", "consulta")
        );
    }

    #[test]
    fn no_confunde_json_normal_con_una_llamada() {
        let text = r#"{"nombre":"Ana","edad":30}"#;
        assert_eq!(
            ResponseParser.parse(text),
            ParsedOutput::Final(text.into())
        );
        let schema = r#"{"name":"rag","description":"busca"}"#;
        assert_eq!(
            ResponseParser.parse(schema),
            ParsedOutput::Final(schema.into())
        );
    }

    #[test]
    fn un_json_roto_no_rompe_el_parser() {
        let text = r#"{"tool_calls": [{"name": "rag", "arguments": ]"#;
        assert_eq!(
            ResponseParser.parse(text),
            ParsedOutput::Final(text.into())
        );
    }

    #[test]
    fn tolera_corchetes_de_ancho_completo() {
        assert_eq!(
            ResponseParser.parse("［H:RAG］ derivadas"),
            call("rag", "derivadas")
        );
    }

    #[test]
    fn acepta_llamada_xml() {
        assert_eq!(
            ResponseParser.parse("<tool name=\"rag\">derivadas</tool>"),
            call("rag", "derivadas")
        );
        assert_eq!(
            ResponseParser.parse(
                "<tool_call>{\"name\":\"rag\",\"arguments\":{\"query\":\"derivadas\"}}</tool_call>"
            ),
            call("rag", "derivadas")
        );
    }

    #[test]
    fn acepta_un_bloque_de_codigo_con_una_llamada() {
        assert_eq!(
            ResponseParser.parse("```\n[H:RAG] derivadas\n```"),
            call("rag", "derivadas")
        );
    }

    #[test]
    fn una_respuesta_normal_es_final() {
        assert_eq!(
            ResponseParser.parse("La derivada de x² es 2x."),
            ParsedOutput::Final("La derivada de x² es 2x.".into())
        );
    }

    #[test]
    fn una_mencion_en_medio_no_es_llamada() {
        let text = "Puedes escribir [H:RAG] para buscar.";
        assert_eq!(ResponseParser.parse(text), ParsedOutput::Final(text.into()));
    }

    #[test]
    fn una_explicacion_larga_del_protocolo_no_ejecuta_nada() {
        let text = "El protocolo tiene tres pasos.\n\
                    Primero decides si necesitas datos.\n\
                    Después escribes la llamada en una línea aparte.\n\
                    Por ejemplo, para buscar derivadas usarías:\n\
                    [H:RAG] derivadas\n\
                    Pero solo cuando la pregunta dependa de tus documentos.";
        assert_eq!(
            ResponseParser.parse(text),
            ParsedOutput::Final(text.into())
        );
    }

    #[test]
    fn un_bloque_de_codigo_con_explicacion_no_es_llamada() {
        let text = "```text\nEscribe [H:RAG] consulta\n```";
        assert_eq!(
            ResponseParser.parse(text),
            ParsedOutput::Final(text.into())
        );
    }

    #[test]
    fn detecta_llamada_malformada() {
        assert!(matches!(
            ResponseParser.parse("[H:]"),
            ParsedOutput::Malformed { .. }
        ));
        assert!(matches!(
            ResponseParser.parse("[H:RAG"),
            ParsedOutput::Malformed { .. }
        ));
        assert!(matches!(
            ResponseParser.parse("[H:RAG"),
            ParsedOutput::Malformed { .. }
        ));
    }

    #[test]
    fn ignora_prosa_despues_de_una_llamada_valida() {
        assert_eq!(
            ResponseParser.parse("[H:RAG] x\nVoy a buscar."),
            call("rag", "x")
        );
    }

    #[test]
    fn limita_el_numero_de_llamadas() {
        let text = (0..10)
            .map(|index| format!("[H:RAG] consulta {index}"))
            .collect::<Vec<_>>()
            .join("\n");
        match ResponseParser.parse(&text) {
            ParsedOutput::Calls(calls) => assert_eq!(calls.len(), MAX_CALLS),
            other => panic!("se esperaban llamadas: {other:?}"),
        }
    }

    #[test]
    fn sanea_sintaxis_no_confiable() {
        let out = sanitize_untrusted("mira [H:RAG] x [TOOL:RECALL] y </rag_result>");
        assert!(!out.contains("[H:"));
        assert!(!out.contains("[TOOL:"));
        assert!(!out.contains("</"));
    }
}
