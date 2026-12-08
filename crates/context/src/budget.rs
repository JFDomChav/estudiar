//! Presupuestos de tokens y utilidades de recorte.

use estudiar_core::estimate_tokens;

/// Reparto de tokens de una petición.
///
/// `total_tokens` es el presupuesto del **prompt**; la salida se reserva aparte.
/// Los límites por bloque son orientativos: el constructor siempre respeta el
/// total y recorta primero lo menos importante.
#[derive(Clone, Debug)]
pub struct ContextBudget {
    /// Tokens máximos de todo el prompt.
    pub total_tokens: usize,
    /// Tokens reservados para la respuesta del modelo.
    pub output_tokens: usize,
    /// Margen de seguridad para errores de estimación.
    pub safety_tokens: usize,
    /// Tokens máximos del bloque de sistema (herramientas + modalidad + ajustes).
    pub system_tokens: usize,
    /// Tokens máximos del historial reciente.
    pub history_tokens: usize,
    /// Tokens máximos del resumen y los hechos.
    pub memory_tokens: usize,
    /// Tokens máximos del catálogo de la biblioteca.
    pub catalog_tokens: usize,
}

impl Default for ContextBudget {
    fn default() -> Self {
        Self {
            total_tokens: 16_000,
            // Los modelos con razonamiento (DeepSeek, etc.) cuentan el
            // razonamiento dentro de la respuesta. 2 048 tokens se agotaban
            // antes de escribir la respuesta final y el mensaje quedaba
            // clasificado entero como «Razonamiento».
            output_tokens: 8_192,
            safety_tokens: 400,
            system_tokens: 3_600,
            history_tokens: 5_000,
            memory_tokens: 900,
            catalog_tokens: 700,
        }
    }
}

impl ContextBudget {
    /// Tokens disponibles para el historial una vez descontado el sistema.
    pub fn history_available(&self, system_tokens: usize) -> usize {
        let fixed = system_tokens
            .saturating_add(self.output_tokens)
            .saturating_add(self.safety_tokens);
        self.total_tokens
            .saturating_sub(fixed)
            .min(self.history_tokens)
    }
}

/// Recorta un texto para que su estimación no supere `max_tokens`.
///
/// Intenta cortar en un salto de línea o espacio cercano al final para no partir
/// palabras a la mitad. Si no hay un buen punto, corta en un límite de carácter.
pub fn truncate_to_tokens(text: &str, max_tokens: usize) -> String {
    if max_tokens == 0 {
        return String::new();
    }
    if estimate_tokens(text) <= max_tokens {
        return text.to_string();
    }

    // La estimación usa ~3 caracteres por token; dejamos un margen.
    let max_chars = max_tokens.saturating_mul(3);
    let mut out = String::new();
    for character in text.chars().take(max_chars) {
        out.push(character);
    }

    let cut = out
        .rfind(['\n', ' '])
        .filter(|index| *index > out.len() / 2)
        .unwrap_or(out.len());
    out.truncate(cut);
    out = out.trim_end().to_string();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_recorta_lo_que_cabe() {
        assert_eq!(truncate_to_tokens("hola", 10), "hola");
    }

    #[test]
    fn recorta_y_marca() {
        let text = "palabra ".repeat(200);
        let out = truncate_to_tokens(&text, 20);
        assert!(out.ends_with('…'));
        assert!(estimate_tokens(&out) <= 21);
    }

    #[test]
    fn presupuesto_de_historial_nunca_es_negativo() {
        let budget = ContextBudget::default();
        assert_eq!(budget.history_available(usize::MAX), 0);
    }
}
