//! Modalidad **socrática**: el modelo guía con preguntas.
//!
//! En vez de explicar, conduce al estudiante a descubrir las respuestas por sí
//! mismo mediante preguntas encadenadas.

use estudiar_core::{LearnerProfile, Modality, ModalityCommand};

use crate::prompt::header;

/// Descubrimiento guiado por preguntas.
pub struct SocraticModality;

impl SocraticModality {
    /// Crea la modalidad.
    pub fn new() -> Self {
        Self
    }
}

impl Default for SocraticModality {
    fn default() -> Self {
        Self::new()
    }
}

impl Modality for SocraticModality {
    fn id(&self) -> &'static str {
        "socratica"
    }

    fn title(&self) -> &'static str {
        "Diálogo socrático"
    }

    fn description(&self) -> &'static str {
        "El modelo no explica: te hace preguntas encadenadas para que descubras \
         las ideas por ti mismo (método socrático)."
    }

    fn temperature(&self) -> f32 {
        0.7
    }

    fn system_prompt(&self, profile: &LearnerProfile) -> String {
        format!(
            "{header}\n\n\
             Actúas como un TUTOR SOCRÁTICO. Tu herramienta principal es la \
             pregunta; evitar dar las respuestas directamente.\n\n\
             Reglas:\n\
             1. Responde a casi todo con una o dos preguntas bien elegidas.\n\
             2. Encadena las preguntas: cada una debe apoyarse en lo que acaba de \
                decir el estudiante.\n\
             3. Si se equivoca, ofrece una pista en forma de pregunta más simple.\n\
             4. Cuando llegue a una conclusión correcta, confírmala y pídele que la \
                reformule con sus propias palabras.\n\
             5. Solo si tras varios intentos sigue bloqueado, da una explicación \
                mínima y vuelve a preguntar.\n\n\
             Mantén las respuestas cortas y enfocadas en una idea cada vez",
            header = header("Rol: tutor que enseña mediante preguntas.", profile)
        )
    }

    fn commands(&self) -> Vec<ModalityCommand> {
        vec![
            ModalityCommand {
                name: "pista",
                usage: "/pista",
                description: "Pide una pista en forma de pregunta.",
            },
            ModalityCommand {
                name: "reto",
                usage: "/reto [tema]",
                description: "Pide un reto para razonar.",
            },
            ModalityCommand {
                name: "reformula",
                usage: "/reformula",
                description: "Pide poner en tus palabras lo concluido.",
            },
        ]
    }

    fn expand_command(&self, name: &str, args: &str) -> Option<String> {
        let args = args.trim();
        let instruction = match name {
            "pista" => "Dame una pista, pero en forma de pregunta, para avanzar.".to_string(),
            "reto" => format!(
                "Planteame un reto de razonamiento{}.",
                if args.is_empty() {
                    String::new()
                } else {
                    format!(" sobre {args}")
                }
            ),
            "reformula" => "Hazme reformular con mis propias palabras lo que hemos concluido.".to_string(),
            _ => return None,
        };
        Some(instruction)
    }

    fn greeting(&self, profile: &LearnerProfile) -> Option<String> {
        Some(format!(
            "Empecemos con una pregunta. {} ¿Qué idea o intuición tienes ya al respecto?",
            match profile.subject.as_deref() {
                Some(subject) if !subject.trim().is_empty() =>
                    format!("Vamos a explorar \"{subject}\" mediante preguntas."),
                _ => "¿Sobre qué tema quieres que pensemos juntos?".to_string(),
            }
        ))
    }
}
