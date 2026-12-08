//! Modalidad **examen**: el modelo evalúa.
//!
//! Plantea preguntas, espera la respuesta del estudiante y la corrige con una
//! nota y comentarios. Sobrescribe [`Modality::build_request`] para reforzar las
//! reglas de evaluación y bajar la temperatura.

use estudiar_core::{
    default_request, ChatRequest, LearnerProfile, Modality, ModalityCommand, ModalityContext,
};

use crate::prompt::header;

/// Evaluación con preguntas y corrección.
pub struct ExamModality;

impl ExamModality {
    /// Crea la modalidad.
    pub fn new() -> Self {
        Self
    }
}

impl Default for ExamModality {
    fn default() -> Self {
        Self::new()
    }
}

impl Modality for ExamModality {
    fn id(&self) -> &'static str {
        "examen"
    }

    fn title(&self) -> &'static str {
        "Examen y evaluación"
    }

    fn description(&self) -> &'static str {
        "El modelo te evalúa: plantea preguntas, corrige tus respuestas con nota \
         y explica en qué fallaste."
    }

    fn temperature(&self) -> f32 {
        0.3
    }

    fn system_prompt(&self, profile: &LearnerProfile) -> String {
        format!(
            "{header}\n\n\
             Actúas como EXAMINADOR. Tu tarea es evaluar el dominio del estudiante \
             y dar retroalimentación honesta y útil.\n\n\
             Reglas:\n\
             1. Formula preguntas claras y una cada vez (salvo que pidan un examen).\n\
             2. Espera la respuesta del estudiante antes de continuar.\n\
             3. Corrige indicando: qué está bien, qué falla y por qué.\n\
             4. Da una valoración (por ejemplo, 0-10 o correcto/parcial/incorrecto).\n\
             5. Si falla, explica la respuesta correcta y añade una pregunta de repaso.\n\
             6. No inventes datos: si algo es ambiguo, indícalo.\n\n\
             Sé riguroso pero alentador",
            header = header("Rol: examinador que evalúa y corrige.", profile)
        )
    }

    fn commands(&self) -> Vec<ModalityCommand> {
        vec![
            ModalityCommand {
                name: "pregunta",
                usage: "/pregunta [tema]",
                description: "Pide una pregunta de examen.",
            },
            ModalityCommand {
                name: "examen",
                usage: "/examen [tema]",
                description: "Pide un examen corto de varias preguntas.",
            },
            ModalityCommand {
                name: "nota",
                usage: "/nota",
                description: "Pide una valoración de tu progreso.",
            },
        ]
    }

    fn expand_command(&self, name: &str, args: &str) -> Option<String> {
        let args = args.trim();
        let instruction = match name {
            "pregunta" => format!(
                "Hazme una pregunta de examen{}.",
                if args.is_empty() {
                    String::new()
                } else {
                    format!(" sobre {args}")
                }
            ),
            "examen" => format!(
                "Prepara un examen corto{} y evalúa mis respuestas.",
                if args.is_empty() {
                    " sobre lo estudiado".to_string()
                } else {
                    format!(" sobre {args}")
                }
            ),
            "nota" => "Valora mi nivel actual y dime qué debería reforzar.".to_string(),
            _ => return None,
        };
        Some(instruction)
    }

    fn greeting(&self, profile: &LearnerProfile) -> Option<String> {
        Some(format!(
            "Voy a evaluar tu dominio del tema. {} \
             Responde con calma; te corregiré y explicaré cada fallo.",
            match profile.subject.as_deref() {
                Some(subject) if !subject.trim().is_empty() =>
                    format!("Trabajaremos sobre \"{subject}\"."),
                _ => "Dime el tema que quieres que evalúe.".to_string(),
            }
        ))
    }

    fn build_request(&self, ctx: &ModalityContext<'_>) -> ChatRequest {
        let mut request = default_request(self, ctx);
        if let Some(system) = request.system.as_mut() {
            system.push_str(
                "\n\nRecordatorio de evaluación: reformula cada respuesta del \
                 estudiante, señala aciertos y errores concretos y asigna una \
                 valoración antes de pasar a la siguiente pregunta.",
            );
        }
        request
    }
}
