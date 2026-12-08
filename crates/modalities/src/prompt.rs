//! Piezas de prompt compartidas por las modalidades.

use estudiar_core::LearnerProfile;

/// Cómo se refiere la modalidad a la persona que estudia.
pub fn subject_line(profile: &LearnerProfile) -> String {
    match profile.subject.as_deref() {
        Some(subject) if !subject.trim().is_empty() => {
            format!("El tema que se está estudiando es: \"{subject}\".")
        }
        _ => "Todavía no hay un tema fijado; ayúdale a elegir uno si hace falta.".to_string(),
    }
}

/// Cabecera común: rol de la modalidad + perfil del estudiante.
pub fn header(role: &str, profile: &LearnerProfile) -> String {
    format!(
        "{role}\n\n\
         - Nivel del estudiante: {}.\n\
         - {}",
        profile.level.label(),
        subject_line(profile),
    )
}
