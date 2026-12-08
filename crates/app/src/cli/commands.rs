//! Reconocimiento de órdenes con barra.
//!
//! Las órdenes *de aplicación* se reconocen aquí. Cualquier otra orden se
//! delega a la modalidad activa (que decide si la entiende y cómo expandirla).

/// Orden escrita por el usuario.
#[derive(Debug, PartialEq, Eq)]
pub enum SlashCommand<'a> {
    /// Salir de la pantalla actual.
    Exit,
    /// Mostrar la ayuda.
    Help,
    /// Mostrar información de la sesión actual.
    Info,
    /// Volver a listar sesiones.
    Sessions,
    /// Renombrar la sesión actual.
    Rename(&'a str),
    /// Listar modalidades.
    Modalities,
    /// Orden propia de una modalidad (nombre, argumentos).
    Modality(&'a str, &'a str),
}

/// Interpreta la entrada. Devuelve `None` si no es una orden con barra.
pub fn parse(input: &str) -> Option<SlashCommand<'_>> {
    let trimmed = input.trim();
    let rest = trimmed.strip_prefix('/')?;
    let (name, args) = match rest.split_once(char::is_whitespace) {
        Some((name, args)) => (name, args.trim()),
        None => (rest, ""),
    };
    if name.is_empty() {
        return None;
    }

    Some(match name {
        "salir" | "exit" | "quit" | "q" => SlashCommand::Exit,
        "ayuda" | "help" | "h" | "?" => SlashCommand::Help,
        "info" => SlashCommand::Info,
        "sesiones" | "sessions" | "lista" => SlashCommand::Sessions,
        "renombrar" | "rename" => SlashCommand::Rename(args),
        "modalidades" | "modalities" | "mods" => SlashCommand::Modalities,
        other => SlashCommand::Modality(other, args),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconoce_ordenes_conocidas() {
        assert_eq!(parse("/salir"), Some(SlashCommand::Exit));
        assert_eq!(parse("/renombrar Nuevo título"), Some(SlashCommand::Rename("Nuevo título")));
        assert_eq!(parse("/modalidad"), Some(SlashCommand::Modality("modalidad", "")));
        assert_eq!(parse("hola"), None);
    }
}
