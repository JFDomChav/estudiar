//! División de documentos en fragmentos con offsets de bytes.
//!
//! No guardamos el texto del documento: guardamos rangos `[start, end)` sobre el
//! archivo original. Al recuperar un fragmento, se lee el archivo y se corta ese
//! rango. Así el índice no duplica el contenido.

use estudiar_core::estimate_tokens;

use crate::normalize::term_frequencies;

/// Fragmento listo para indexar.
#[derive(Clone, Debug)]
pub struct ChunkDraft {
    /// Orden dentro del documento.
    pub ordinal: usize,
    /// Ruta de encabezados (`Cálculo > Derivadas`).
    pub heading_path: String,
    /// Byte inicial (incluido).
    pub start: usize,
    /// Byte final (excluido).
    pub end: usize,
    /// Tokens estimados.
    pub tokens: usize,
    /// Frecuencias de términos.
    pub terms: std::collections::BTreeMap<String, u32>,
}

const MAX_CHUNK_TOKENS: usize = 600;

/// Divide un documento en fragmentos.
pub fn chunk_document(text: &str) -> Vec<ChunkDraft> {
    if text.trim().is_empty() {
        return Vec::new();
    }

    let sections = sections(text);
    let mut drafts = Vec::new();
    for (start, end, heading_path) in sections {
        let (start, end) = trim_range(text, start, end);
        if start >= end {
            continue;
        }
        if estimate_tokens(&text[start..end]) <= MAX_CHUNK_TOKENS {
            push_chunk(&mut drafts, text, start, end, &heading_path);
        } else {
            split_section(&mut drafts, text, start, end, &heading_path);
        }
    }

    for (index, draft) in drafts.iter_mut().enumerate() {
        draft.ordinal = index;
    }
    drafts
}

fn sections(text: &str) -> Vec<(usize, usize, String)> {
    let lines = lines_with_offsets(text);
    let mut sections = Vec::new();
    let mut stack: Vec<(usize, String)> = Vec::new();
    let mut section_start = 0usize;

    for line in &lines {
        let Some((level, heading)) = parse_heading(line.text) else {
            continue;
        };
        if line.start > section_start {
            let path = heading_path(&stack);
            sections.push((section_start, line.start, path));
        }
        while stack
            .last()
            .map(|(stack_level, _)| *stack_level >= level)
            .unwrap_or(false)
        {
            stack.pop();
        }
        stack.push((level, heading));
        section_start = line.start;
    }

    if section_start < text.len() {
        sections.push((section_start, text.len(), heading_path(&stack)));
    }
    sections
}

fn heading_path(stack: &[(usize, String)]) -> String {
    stack
        .iter()
        .map(|(_, heading)| heading.as_str())
        .collect::<Vec<_>>()
        .join(" > ")
}

fn split_section(
    out: &mut Vec<ChunkDraft>,
    text: &str,
    start: usize,
    end: usize,
    heading_path: &str,
) {
    let paragraphs = paragraph_ranges(text, start, end);
    let mut chunk_start: Option<usize> = None;
    let mut chunk_end = start;
    let mut tokens = 0usize;

    for (para_start, para_end) in paragraphs {
        let para_tokens = estimate_tokens(&text[para_start..para_end]);
        if para_tokens > MAX_CHUNK_TOKENS {
            if let Some(from) = chunk_start.take() {
                push_chunk(out, text, from, chunk_end, heading_path);
            }
            split_long_range(out, text, para_start, para_end, heading_path);
            tokens = 0;
            continue;
        }

        if chunk_start.is_none() {
            chunk_start = Some(para_start);
            tokens = 0;
        }
        if tokens + para_tokens > MAX_CHUNK_TOKENS {
            if let Some(from) = chunk_start.take() {
                push_chunk(out, text, from, chunk_end, heading_path);
            }
            chunk_start = Some(para_start);
            tokens = 0;
        }
        chunk_end = para_end;
        tokens += para_tokens;
    }

    if let Some(from) = chunk_start {
        push_chunk(out, text, from, chunk_end, heading_path);
    }
}

fn paragraph_ranges(text: &str, start: usize, end: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut para_start: Option<usize> = None;
    let mut para_end = start;
    let mut offset = start;

    for raw in text[start..end].split_inclusive('\n') {
        let line_start = offset;
        let line_end = offset + raw.len();
        if raw.trim().is_empty() {
            if let Some(from) = para_start.take() {
                out.push((from, para_end));
            }
        } else {
            if para_start.is_none() {
                para_start = Some(line_start);
            }
            para_end = line_end;
        }
        offset = line_end;
    }
    if let Some(from) = para_start {
        out.push((from, para_end));
    }
    out
}

fn split_long_range(
    out: &mut Vec<ChunkDraft>,
    text: &str,
    start: usize,
    end: usize,
    heading_path: &str,
) {
    let max_chars = MAX_CHUNK_TOKENS * 3;
    let mut chunk_start = start;
    let mut last_break = start;
    let mut offset = start;

    for character in text[start..end].chars() {
        let next = offset + character.len_utf8();
        if character == '\n' || character == ' ' {
            last_break = offset;
        }
        if next - chunk_start >= max_chars && last_break > chunk_start {
            push_chunk(out, text, chunk_start, last_break, heading_path);
            chunk_start = last_break + 1;
        }
        offset = next;
    }
    if chunk_start < end {
        push_chunk(out, text, chunk_start, end, heading_path);
    }
}

fn push_chunk(
    out: &mut Vec<ChunkDraft>,
    text: &str,
    start: usize,
    end: usize,
    heading_path: &str,
) {
    let (start, end) = trim_range(text, start, end);
    if start >= end || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
        return;
    }
    let fragment = &text[start..end];
    if fragment.trim().is_empty() {
        return;
    }
    out.push(ChunkDraft {
        ordinal: 0,
        heading_path: heading_path.to_string(),
        start,
        end,
        tokens: estimate_tokens(fragment),
        terms: term_frequencies(fragment),
    });
}

fn trim_range(text: &str, start: usize, end: usize) -> (usize, usize) {
    let start = start.min(text.len());
    let end = end.min(text.len());
    if start >= end || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
        return (start, start);
    }
    let slice = &text[start..end];
    let trimmed_start = start + (slice.len() - slice.trim_start().len());
    let trimmed_end = end - (slice.len() - slice.trim_end().len());
    (trimmed_start, trimmed_end)
}

struct Line<'a> {
    start: usize,
    text: &'a str,
}

fn lines_with_offsets(text: &str) -> Vec<Line<'_>> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    for raw in text.split_inclusive('\n') {
        let content = raw.trim_end_matches(['\r', '\n']);
        out.push(Line {
            start: offset,
            text: content.trim(),
        });
        offset += raw.len();
    }
    out
}

fn parse_heading(line: &str) -> Option<(usize, String)> {
    let level = line.chars().take_while(|character| *character == '#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = line[level..].trim_start();
    if rest.starts_with('#') {
        return None;
    }
    if !line[level..].is_empty() && !line[level..].starts_with(' ') {
        return None;
    }
    Some((level, rest.trim().to_string()))
}

/// Primer encabezado del documento, si lo hay.
pub fn first_heading(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| parse_heading(line.trim()).map(|(_, heading)| heading))
        .filter(|heading| !heading.is_empty())
}

/// Primer párrafo normal (sin encabezados ni bloques de código).
pub fn first_paragraph(text: &str) -> Option<String> {
    let mut paragraph = String::new();
    let mut in_code = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code || line.is_empty() {
            if !paragraph.is_empty() {
                break;
            }
            continue;
        }
        if line.starts_with('#') || line.starts_with('>') || line.starts_with('-') {
            if !paragraph.is_empty() {
                break;
            }
            continue;
        }
        if !paragraph.is_empty() {
            paragraph.push(' ');
        }
        paragraph.push_str(line);
        if paragraph.chars().count() >= 180 {
            break;
        }
    }
    let paragraph = paragraph.trim();
    if paragraph.is_empty() {
        None
    } else {
        Some(paragraph.chars().take(180).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divide_por_encabezados() {
        let text = "# Cálculo\n\n## Derivadas\n\nLa derivada mide el cambio.\n\n## Integrales\n\nLa integral acumula.";
        let chunks = chunk_document(text);
        assert!(chunks.len() >= 2);
        assert!(chunks.iter().any(|chunk| chunk.heading_path.contains("Derivadas")));
        assert!(chunks.iter().any(|chunk| chunk.heading_path.contains("Integrales")));
    }

    #[test]
    fn los_offsets_apuntan_al_texto_correcto() {
        let text = "# Título\n\nPrimer párrafo con contenido.\n\nSegundo párrafo.";
        let chunks = chunk_document(text);
        for chunk in chunks {
            let slice = &text[chunk.start..chunk.end];
            assert!(!slice.is_empty());
            assert!(slice.is_char_boundary(0));
        }
    }

    #[test]
    fn parte_textos_largos() {
        let text = "palabra ".repeat(2_000);
        let chunks = chunk_document(&text);
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|chunk| chunk.tokens <= MAX_CHUNK_TOKENS + 5));
    }

    #[test]
    fn extrae_titulo_y_resumen() {
        let text = "# Álgebra\n\nMatrices y determinantes.\n\nMás texto.";
        assert_eq!(first_heading(text).as_deref(), Some("Álgebra"));
        assert_eq!(first_paragraph(text).as_deref(), Some("Matrices y determinantes."));
    }

    #[test]
    fn no_confunde_un_hashtag_con_un_encabezado() {
        assert!(parse_heading("#hola").is_none());
        assert_eq!(parse_heading("## Tema").unwrap().1, "Tema");
    }
}
