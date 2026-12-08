//! Contrato de **modalidad pedagógica**.
//!
//! Una modalidad decide *cómo enseña* el modelo: qué instrucciones de sistema
//! recibe, con qué temperatura, qué comandos de atajo ofrece y cómo construye la
//! petición final. Añadir una modalidad nueva no requiere tocar nada más.

use crate::domain::{ChatRequest, ChatTurn, CustomModality, LearnerProfile, Message, Role};

/// Un comando de atajo que ofrece una modalidad (p. ej. `/ejercicio`).
#[derive(Debug, Clone)]
pub struct ModalityCommand {
    /// Nombre sin la barra (p. ej. `ejercicio`).
    pub name: &'static str,
    /// Cómo se usa (p. ej. `/ejercicio [tema]`).
    pub usage: &'static str,
    /// Descripción para la ayuda.
    pub description: &'static str,
}

/// Todo lo que una modalidad necesita para construir una petición.
pub struct ModalityContext<'a> {
    /// Perfil del estudiante.
    pub profile: &'a LearnerProfile,
    /// Historial ya persistido (incluye el mensaje actual del estudiante).
    pub history: &'a [Message],
    /// Texto del estudiante para este turno.
    pub user_input: &'a str,
}

/// Comportamiento pedagógico concreto.
pub trait Modality: Send + Sync {
    /// Identificador estable (se guarda en la base).
    fn id(&self) -> &str;

    /// Nombre legible.
    fn title(&self) -> &str;

    /// Descripción para el menú.
    fn description(&self) -> &str;

    /// Instrucciones de sistema: el "cómo enseñar" de esta modalidad.
    fn system_prompt(&self, profile: &LearnerProfile) -> String;

    /// Temperatura de muestreo recomendada.
    fn temperature(&self) -> f32 {
        0.7
    }

    /// Comandos de atajo disponibles.
    fn commands(&self) -> Vec<ModalityCommand> {
        Vec::new()
    }

    /// Traduce un comando (p. ej. `/ejercicio fracciones`) en la instrucción que
    /// se enviará al modelo. Devuelve `None` si el comando no es suyo.
    fn expand_command(&self, _name: &str, _args: &str) -> Option<String> {
        None
    }

    /// Mensaje de bienvenida que la aplicación guarda al abrir una sesión nueva.
    fn greeting(&self, _profile: &LearnerProfile) -> Option<String> {
        None
    }

    /// Construye la petición final. Por defecto usa [`default_request`]; las
    /// modalidades pueden sobrescribirlo para afinar el comportamiento.
    fn build_request(&self, ctx: &ModalityContext<'_>) -> ChatRequest {
        default_request(self, ctx)
    }
}

/// Construcción genérica de una [`ChatRequest`] a partir del contexto.
///
/// Es la implementación por defecto de [`Modality::build_request`] y también un
/// *helper* para las modalidades que la sobrescriben.
pub fn default_request<M: Modality + ?Sized>(modality: &M, ctx: &ModalityContext<'_>) -> ChatRequest {
    let mut messages: Vec<ChatTurn> = ctx
        .history
        .iter()
        .filter(|message| message.role != Role::System)
        .map(|message| ChatTurn {
            role: message.role,
            content: message.content.clone(),
        })
        .collect();

    let already_has_input = messages
        .last()
        .map(|turn| turn.role == Role::User && turn.content == ctx.user_input)
        .unwrap_or(false);
    if !already_has_input {
        messages.push(ChatTurn {
            role: Role::User,
            content: ctx.user_input.to_string(),
        });
    }

    ChatRequest {
        system: Some(modality.system_prompt(ctx.profile)),
        messages,
        temperature: modality.temperature(),
        max_tokens: None,
    }
}

/// Una modalidad definida por el usuario a partir de un Markdown.
///
/// El Markdown completo actúa como instrucciones de sistema. Si el documento
/// empieza por una cabecera `# Título`, esa cabecera se usa como nombre.
impl Modality for CustomModality {
    fn id(&self) -> &str {
        &self.id
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn system_prompt(&self, profile: &LearnerProfile) -> String {
        let mut prompt = self.system_prompt.clone();
        if !prompt.trim().is_empty() {
            prompt.push_str("\n\n");
        }
        prompt.push_str(&format!(
            "- Nivel del estudiante: {}.\n- {}",
            profile.level.label(),
            match profile.subject.as_deref() {
                Some(subject) if !subject.trim().is_empty() =>
                    format!("El tema que se está estudiando es: \"{subject}\"."),
                _ => "Todavía no hay un tema fijado; ayúdale a elegir uno si hace falta.".to_string(),
            }
        ));
        prompt
    }

    fn temperature(&self) -> f32 {
        self.temperature.unwrap_or(0.7)
    }
}

/// Registro de modalidades disponibles.
///
/// La aplicación solo interactúa con este registro, nunca con las modalidades
/// concretas.
pub struct ModalityRegistry {
    modalities: Vec<Box<dyn Modality>>,
}

impl ModalityRegistry {
    /// Crea un registro a partir de las modalidades disponibles.
    pub fn new(modalities: Vec<Box<dyn Modality>>) -> Self {
        Self { modalities }
    }

    /// Busca una modalidad por identificador.
    pub fn get(&self, id: &str) -> Option<&dyn Modality> {
        self.modalities
            .iter()
            .find(|modality| modality.id() == id)
            .map(|modality| modality.as_ref())
    }

    /// Itera sobre todas las modalidades registradas.
    pub fn all(&self) -> impl Iterator<Item = &dyn Modality> {
        self.modalities.iter().map(|modality| modality.as_ref())
    }

    /// Número de modalidades registradas.
    pub fn len(&self) -> usize {
        self.modalities.len()
    }

    /// Indica si no hay modalidades registradas.
    pub fn is_empty(&self) -> bool {
        self.modalities.is_empty()
    }
}

impl std::fmt::Debug for ModalityRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ids: Vec<&str> = self.modalities.iter().map(|m| m.id()).collect();
        f.debug_tuple("ModalityRegistry").field(&ids).finish()
    }
}
