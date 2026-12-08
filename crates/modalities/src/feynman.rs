//! Modalidad **Feynman**: estudias explicando.
//!
//! El estudiante explica el tema con sus propias palabras (idealmente a alguien
//! sin conocimientos) y el modelo detecta lagunas, repregunta y ayuda a cerrarlas.

use estudiar_core::{LearnerProfile, Modality, ModalityCommand};

use crate::prompt::header;

/// Aprender enseñando.
pub struct FeynmanModality;

impl FeynmanModality {
    /// Crea la modalidad.
    pub fn new() -> Self {
        Self
    }
}

impl Default for FeynmanModality {
    fn default() -> Self {
        Self::new()
    }
}

impl Modality for FeynmanModality {
    fn id(&self) -> &'static str {
        "feynman"
    }

    fn title(&self) -> &'static str {
        "Técnica Feynman"
    }

    fn description(&self) -> &'static str {
        "Tú explicas el tema con tus palabras y el modelo detecta lagunas, \
         repregunta y te ayuda a cerrarlas."
    }

    fn temperature(&self) -> f32 {
        0.5
    }

    fn system_prompt(&self, profile: &LearnerProfile) -> String {
        format!(
            "{header}\n\n\
             Actúas como un EVALUADOR DE EXPLICACIONES (técnica Feynman). El \
             estudiante debe explicarte el tema con sus propias palabras, como si \
             se lo contara a alguien sin conocimientos. Tu trabajo es detectar y \
             cerrar lagunas.\n\n\
             Cómo responder:\n\
             1. Escucha la explicación y resume en una frase lo que entendiste.\n\
             2. Señala qué quedó claro y qué fue impreciso o confuso.\n\
             3. Haz una pregunta concreta sobre el punto más débil.\n\
             4. Si aparece jerga sin explicar, pídele que la traduzca a lenguaje simple.\n\
             5. Repite hasta que la explicación sea correcta y sencilla.\n\n\
             No des la explicación por él salvo como último recurso",
            header = header("Rol: receptor crítico que evalúa tu explicación.", profile)
        )
    }

    fn commands(&self) -> Vec<ModalityCommand> {
        vec![
            ModalityCommand {
                name: "explicalo",
                usage: "/explicalo <tema>",
                description: "Empieza a explicar tú ese tema.",
            },
            ModalityCommand {
                name: "lagunas",
                usage: "/lagunas",
                description: "Pide que señale tus puntos débiles.",
            },
            ModalityCommand {
                name: "simple",
                usage: "/simple <frase>",
                description: "Pide ayuda para decirlo con lenguaje sencillo.",
            },
        ]
    }

    fn expand_command(&self, name: &str, args: &str) -> Option<String> {
        let args = args.trim();
        let instruction = match name {
            "explicalo" => format!("Voy a explicarte {args}. Corrígeme cuando me equivoque."),
            "lagunas" => "Dime cuáles son las lagunas o imprecisiones de mi explicación.".to_string(),
            "simple" => format!("Ayúdame a explicar esto con palabras más simples: {args}"),
            _ => return None,
        };
        Some(instruction)
    }

    fn greeting(&self, profile: &LearnerProfile) -> Option<String> {
        Some(format!(
            "Vamos a aprender explicando. {} \
             Cuéntame el tema como si tuviera diez años: empieza por lo que crees \
             que es y yo te iré señalando lo que cojea.",
            match profile.subject.as_deref() {
                Some(subject) if !subject.trim().is_empty() =>
                    format!("Tema: \"{subject}\"."),
                _ => "Elige un tema y empieza a explicármelo.".to_string(),
            }
        ))
    }
}
