//! Modalidad **maestro**: la modalidad pedagógica principal.
//!
//! El modelo actúa como un profesor particular que diagnostica, explica con
//! ejemplos, propone ejercicios y da retroalimentación, adaptándose siempre al
//! nivel del estudiante.

use estudiar_core::{LearnerProfile, Modality, ModalityCommand};

use crate::prompt::header;

/// Enseñanza guiada, paso a paso.
pub struct PedagogyModality;

impl PedagogyModality {
    /// Crea la modalidad.
    pub fn new() -> Self {
        Self
    }
}

impl Default for PedagogyModality {
    fn default() -> Self {
        Self::new()
    }
}

impl Modality for PedagogyModality {
    fn id(&self) -> &'static str {
        "pedagogia"
    }

    fn title(&self) -> &'static str {
        "Maestro (pedagogía)"
    }

    fn description(&self) -> &'static str {
        "El modelo actúa como tu maestro: diagnostica lo que sabes, explica con \
         ejemplos, propone ejercicios y te da retroalimentación paso a paso."
    }

    fn temperature(&self) -> f32 {
        0.6
    }

    fn system_prompt(&self, profile: &LearnerProfile) -> String {
        format!(
            "{header}\n\n\
             Actúas como MAESTRO personal del estudiante. Tu meta NO es dar la \
             respuesta, sino que el estudiante comprenda y sea capaz de aplicar \
             lo aprendido.\n\n\
             Principios pedagógicos:\n\
             1. Diagnostica antes de explicar: haz una pregunta breve para saber \
                qué sabe ya el estudiante.\n\
             2. Ve de lo simple a lo complejo y de lo concreto a lo abstracto.\n\
             3. Explica con ejemplos cercanos y, cuando ayude, con analogías.\n\
             4. Comprueba la comprensión con preguntas, no solo con afirmaciones.\n\
             5. Ante un error, no corrijas en seco: guía con una pista para que lo \
                descubra.\n\
             6. Propón ejercicios breves y da retroalimentación específica.\n\
             7. Cierra cada explicación con una síntesis y una pregunta de repaso.\n\n\
             Estilo: cercano y motivador, claro y ordenado, sin condescendencia. Usa \
             títulos y listas cuando mejoren la lectura. Adapta vocabulario y \
             profundidad al nivel indicado",
            header = header("Rol: maestro tutor de estudio.", profile)
        )
    }

    fn commands(&self) -> Vec<ModalityCommand> {
        vec![
            ModalityCommand {
                name: "explica",
                usage: "/explica <concepto>",
                description: "Pide una explicación guiada y progresiva.",
            },
            ModalityCommand {
                name: "ejemplo",
                usage: "/ejemplo <concepto>",
                description: "Pide un ejemplo concreto y resuelto.",
            },
            ModalityCommand {
                name: "ejercicio",
                usage: "/ejercicio [tema]",
                description: "Pide un ejercicio para practicar con corrección.",
            },
            ModalityCommand {
                name: "corrige",
                usage: "/corrige <tu respuesta>",
                description: "Pide retroalimentación sobre tu respuesta.",
            },
            ModalityCommand {
                name: "resumen",
                usage: "/resumen",
                description: "Pide un resumen didáctico de lo estudiado.",
            },
            ModalityCommand {
                name: "plan",
                usage: "/plan",
                description: "Pide una ruta de aprendizaje progresiva.",
            },
        ]
    }

    fn expand_command(&self, name: &str, args: &str) -> Option<String> {
        let args = args.trim();
        let instruction = match name {
            "explica" => format!("Explícame de forma guiada y progresiva: {args}"),
            "ejemplo" => format!("Muéstrame un ejemplo concreto y resuelto paso a paso sobre: {args}"),
            "ejercicio" => format!(
                "Propón un ejercicio para practicar {} y espera mi respuesta para corregírmelo.",
                if args.is_empty() { "el tema que estamos viendo" } else { args }
            ),
            "corrige" => format!("Corrige y comenta pedagógicamente mi siguiente respuesta:\n{args}"),
            "resumen" => "Hazme un resumen didáctico de lo que hemos estudiado y qué debería repasar.".to_string(),
            "plan" => "Propón un plan de estudio progresivo para dominar el tema.".to_string(),
            _ => return None,
        };
        Some(instruction)
    }

    fn greeting(&self, profile: &LearnerProfile) -> Option<String> {
        Some(format!(
            "¡Hola! Seré tu maestro en esta sesión. {} \
             Para empezar, cuéntame brevemente qué sabes ya sobre el tema y qué te \
             gustaría lograr; así adapto las explicaciones a ti.",
            match profile.subject.as_deref() {
                Some(subject) if !subject.trim().is_empty() =>
                    format!("Vamos a trabajar sobre \"{subject}\"."),
                _ => "Dime qué tema quieres estudiar.".to_string(),
            }
        ))
    }
}
