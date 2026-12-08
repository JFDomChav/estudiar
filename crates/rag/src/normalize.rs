//! Normalización y tokenización para búsqueda léxica en español.

/// Convierte un carácter a su forma sin acento cuando sea posible.
fn fold(character: char) -> char {
    match character {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        other => other,
    }
}

/// Texto en minúsculas y sin acentos, conservando separadores.
pub fn normalize_text(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(fold)
        .collect()
}

/// Palabras vacías habituales del español. Se eliminan del índice y la consulta.
fn is_stopword(word: &str) -> bool {
    matches!(
        word,
        "de" | "la"
            | "el"
            | "los"
            | "las"
            | "un"
            | "una"
            | "unos"
            | "unas"
            | "y"
            | "o"
            | "u"
            | "que"
            | "en"
            | "con"
            | "por"
            | "para"
            | "del"
            | "al"
            | "se"
            | "su"
            | "sus"
            | "es"
            | "son"
            | "como"
            | "mas"
            | "pero"
            | "sin"
            | "sobre"
            | "entre"
            | "lo"
            | "le"
            | "les"
            | "me"
            | "te"
            | "nos"
            | "mi"
            | "mis"
            | "tu"
            | "tus"
            | "este"
            | "esta"
            | "estos"
            | "estas"
            | "ser"
            | "ya"
            | "muy"
            | "hay"
            | "fue"
            | "era"
    )
}

/// Convierte texto libre en términos normalizados.
pub fn tokenize(text: &str) -> Vec<String> {
    let normalized = normalize_text(text);
    let mut terms = Vec::new();
    let mut current = String::new();
    for character in normalized.chars() {
        if character.is_alphanumeric() {
            current.push(character);
        } else if !current.is_empty() {
            if keep_token(&current) {
                terms.push(current.clone());
            }
            current.clear();
        }
    }
    if !current.is_empty() && keep_token(&current) {
        terms.push(current);
    }
    terms
}

fn keep_token(token: &str) -> bool {
    let numeric = token.chars().all(|character| character.is_ascii_digit());
    (token.chars().count() >= 2 || numeric) && !is_stopword(token)
}

/// Cuenta la frecuencia de cada término.
pub fn term_frequencies(text: &str) -> std::collections::BTreeMap<String, u32> {
    let mut out = std::collections::BTreeMap::new();
    for term in tokenize(text) {
        *out.entry(term).or_insert(0) += 1;
    }
    out
}

/// Indica si `haystack` contiene todos los términos de `needle`.
pub fn contains_terms(haystack: &str, needle: &str) -> bool {
    let haystack = normalize_text(haystack);
    let terms = tokenize(needle);
    !terms.is_empty() && terms.iter().all(|term| haystack.contains(term))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normaliza_acentos_y_mayusculas() {
        assert_eq!(normalize_text("Cálculo ÁLGEBRA"), "calculo algebra");
    }

    #[test]
    fn tokeniza_y_quita_palabras_vacias() {
        assert_eq!(
            tokenize("La regla de la cadena, en cálculo."),
            vec!["regla", "cadena", "calculo"]
        );
    }

    #[test]
    fn conserva_numeros() {
        assert_eq!(tokenize("capítulo 12 y 3.4"), vec!["capitulo", "12", "3", "4"]);
    }

    #[test]
    fn contiene_terminos_sin_acentos() {
        assert!(contains_terms("Cálculo diferencial", "calculo"));
        assert!(!contains_terms("Cálculo diferencial", "integral"));
    }
}
