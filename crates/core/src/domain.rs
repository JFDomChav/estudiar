//! Modelo de dominio compartido: sesiones, mensajes, perfiles de estudiante y
//! las estructuras del protocolo de chat con el modelo.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::ids::{MessageId, SessionId, WorkspaceId};

/// Rol de un mensaje dentro de la conversación.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Instrucciones de sistema (no se persisten en el historial visible).
    System,
    /// Mensaje escrito por el estudiante.
    User,
    /// Respuesta del modelo.
    Assistant,
}

impl Role {
    /// Representación textual usada en la base de datos y en la API del modelo.
    pub fn as_str(&self) -> &'static str {
        match self {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
        }
    }

    /// Convierte texto en un rol, con `User` como valor por defecto.
    pub fn from_str_lossy(value: &str) -> Role {
        match value {
            "system" => Role::System,
            "assistant" => Role::Assistant,
            _ => Role::User,
        }
    }
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Nivel declarado del estudiante; adapta el tono y la profundidad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LearnerLevel {
    /// Sin conocimientos previos del tema.
    Beginner,
    /// Conoce lo básico y quiere profundizar.
    #[default]
    Intermediate,
    /// Busca detalle, matices y rigor.
    Advanced,
}

impl LearnerLevel {
    /// Representación textual almacenable.
    pub fn as_str(&self) -> &'static str {
        match self {
            LearnerLevel::Beginner => "beginner",
            LearnerLevel::Intermediate => "intermediate",
            LearnerLevel::Advanced => "advanced",
        }
    }

    /// Etiqueta legible para la interfaz.
    pub fn label(&self) -> &'static str {
        match self {
            LearnerLevel::Beginner => "principiante",
            LearnerLevel::Intermediate => "intermedio",
            LearnerLevel::Advanced => "avanzado",
        }
    }

    /// Convierte texto en un nivel, con `Intermediate` por defecto.
    pub fn from_str_lossy(value: &str) -> Self {
        match value {
            "beginner" => LearnerLevel::Beginner,
            "advanced" => LearnerLevel::Advanced,
            _ => LearnerLevel::Intermediate,
        }
    }

    /// Todos los niveles, en orden ascendente.
    pub fn all() -> [LearnerLevel; 3] {
        [
            LearnerLevel::Beginner,
            LearnerLevel::Intermediate,
            LearnerLevel::Advanced,
        ]
    }
}

impl std::fmt::Display for LearnerLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Perfil del estudiante que usan las modalidades para adaptar su pedagogía.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LearnerProfile {
    /// Tema que se está estudiando (opcional).
    pub subject: Option<String>,
    /// Nivel declarado.
    pub level: LearnerLevel,
}

impl Default for LearnerProfile {
    fn default() -> Self {
        Self {
            subject: None,
            level: LearnerLevel::Intermediate,
        }
    }
}

impl LearnerProfile {
    /// Una sesión guardada como [`Session`] produce su perfil.
    pub fn from_session(session: &Session) -> Self {
        Self {
            subject: session.subject.clone(),
            level: session.level,
        }
    }

    /// El tema, o una frase genérica si no se fijó ninguno.
    pub fn subject_or_general(&self) -> &str {
        match self.subject.as_deref() {
            Some(subject) if !subject.trim().is_empty() => subject,
            _ => "un tema de interés del estudiante",
        }
    }
}

/// Una sesión de estudio: agrupa un conjunto de conversaciones.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Workspace {
    /// Identificador.
    pub id: WorkspaceId,
    /// Título mostrado en la lista.
    pub title: String,
    /// Descripción breve (opcional).
    pub description: Option<String>,
    /// Fecha de creación.
    pub created_at: DateTime<Utc>,
    /// Fecha de la última actividad.
    pub updated_at: DateTime<Utc>,
}

/// Datos necesarios para crear una sesión.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NewWorkspace {
    /// Título.
    pub title: String,
    /// Descripción (opcional).
    pub description: Option<String>,
}

/// Resumen de una sesión para listados.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkspaceSummary {
    /// Identificador.
    pub id: WorkspaceId,
    /// Título.
    pub title: String,
    /// Descripción.
    pub description: Option<String>,
    /// Número de conversaciones (sin contar los forks).
    pub chat_count: usize,
    /// Última actividad.
    pub updated_at: DateTime<Utc>,
}

/// Una conversación persistida.
///
/// El nombre histórico del tipo es [`Session`], pero en la interfaz se muestra
/// como «chat» para no confundirla con la [`Workspace`] (la «sesión» que agrupa
/// chats).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    /// Identificador.
    pub id: SessionId,
    /// Sesión a la que pertenece.
    pub workspace_id: WorkspaceId,
    /// Conversación principal de la que nace este chat, si es un fork.
    pub parent_session_id: Option<SessionId>,
    /// Mensaje de la conversación original desde el que se creó el fork.
    pub fork_from_message_id: Option<MessageId>,
    /// Fragmento citado al crear el fork.
    pub fork_quote: Option<String>,
    /// Título mostrado en la lista.
    pub title: String,
    /// Modalidad activa (puede cambiarse durante la conversación).
    pub modality_id: String,
    /// Tema de estudio (opcional).
    pub subject: Option<String>,
    /// Nivel declarado.
    pub level: LearnerLevel,
    /// Fecha de creación.
    pub created_at: DateTime<Utc>,
    /// Fecha de la última actividad.
    pub updated_at: DateTime<Utc>,
}

/// Datos necesarios para crear una conversación.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NewSession {
    /// Sesión a la que pertenece.
    pub workspace_id: WorkspaceId,
    /// Conversación principal, si es un fork.
    pub parent_session_id: Option<SessionId>,
    /// Mensaje citado, si es un fork.
    pub fork_from_message_id: Option<MessageId>,
    /// Fragmento citado, si es un fork.
    pub fork_quote: Option<String>,
    /// Título.
    pub title: String,
    /// Modalidad elegida.
    pub modality_id: String,
    /// Tema (opcional).
    pub subject: Option<String>,
    /// Nivel declarado.
    pub level: LearnerLevel,
}

/// Resumen de una conversación para listados.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionSummary {
    /// Identificador.
    pub id: SessionId,
    /// Sesión a la que pertenece.
    pub workspace_id: WorkspaceId,
    /// Conversación principal, si es un fork.
    pub parent_session_id: Option<SessionId>,
    /// Fragmento citado al crear el fork.
    pub fork_quote: Option<String>,
    /// Título.
    pub title: String,
    /// Modalidad.
    pub modality_id: String,
    /// Nivel.
    pub level: LearnerLevel,
    /// Número de mensajes almacenados.
    pub message_count: usize,
    /// Última actividad.
    pub updated_at: DateTime<Utc>,
}

/// Modalidad de estudio definida por el usuario a partir de un Markdown.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomModality {
    /// Identificador estable (slug).
    pub id: String,
    /// Nombre legible.
    pub title: String,
    /// Descripción para el menú.
    pub description: String,
    /// Instrucciones de sistema (el Markdown completo).
    pub system_prompt: String,
    /// Markdown original, para poder exportarlo o editarlo.
    pub source_markdown: String,
    /// Temperatura recomendada, si el documento la define.
    pub temperature: Option<f32>,
    /// Fecha de creación.
    pub created_at: DateTime<Utc>,
    /// Fecha de la última modificación.
    pub updated_at: DateTime<Utc>,
}

/// Marca, por campo, si una configuración local debe imponerse aunque esté
/// vacía. Sin la marca, un campo local vacío deja pasar el valor global.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ForceFlags {
    /// Forzar el prompt de comportamiento.
    pub behavior_prompt: bool,
    /// Forzar el estilo de respuesta.
    pub response_style: bool,
    /// Forzar el idioma de respuesta.
    pub response_language: bool,
    /// Forzar el perfil del estudiante.
    pub learner_profile_markdown: bool,
    /// Forzar la temperatura.
    pub temperature: bool,
    /// Forzar el límite de tokens.
    pub max_tokens: bool,
}

/// Preferencias que modifican cómo responde el modelo.
///
/// Se guardan en dos ámbitos: `global` y por sesión (`local`). La resolución
/// campo a campo está en [`StudySettings::resolve`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StudySettings {
    /// Instrucciones libres sobre cómo quiero que responda.
    pub behavior_prompt: String,
    /// Estilo general (breve, detallado, con ejemplos…).
    pub response_style: String,
    /// Idioma preferido de las respuestas.
    pub response_language: String,
    /// Markdown con el perfil del estudiante.
    pub learner_profile_markdown: String,
    /// Temperatura de muestreo; `None` usa la de la modalidad.
    pub temperature: Option<f32>,
    /// Límite de tokens de la respuesta.
    pub max_tokens: Option<u32>,
    /// Marcas de superposición forzada (solo tienen sentido en el ámbito local).
    pub force: ForceFlags,
}

impl StudySettings {
    /// Combina la configuración global con la local.
    ///
    /// Para cada campo, un valor local no vacío (o definido, en los numéricos)
    /// gana. Si el campo local está vacío, se usa el global salvo que la marca
    /// `force` correspondiente esté activa: entonces el vacío local también
    /// sobrescribe.
    pub fn resolve(global: &StudySettings, local: &StudySettings) -> StudySettings {
        fn text(global: &str, local: &str, force: bool) -> String {
            if force || !local.trim().is_empty() {
                local.to_string()
            } else {
                global.to_string()
            }
        }

        fn number<T: Copy>(global: Option<T>, local: Option<T>, force: bool) -> Option<T> {
            if force {
                local
            } else {
                local.or(global)
            }
        }

        StudySettings {
            behavior_prompt: text(
                &global.behavior_prompt,
                &local.behavior_prompt,
                local.force.behavior_prompt,
            ),
            response_style: text(
                &global.response_style,
                &local.response_style,
                local.force.response_style,
            ),
            response_language: text(
                &global.response_language,
                &local.response_language,
                local.force.response_language,
            ),
            learner_profile_markdown: text(
                &global.learner_profile_markdown,
                &local.learner_profile_markdown,
                local.force.learner_profile_markdown,
            ),
            temperature: number(
                global.temperature,
                local.temperature,
                local.force.temperature,
            ),
            max_tokens: number(global.max_tokens, local.max_tokens, local.force.max_tokens),
            // Las marcas no se aplican al resultado efectivo.
            force: ForceFlags::default(),
        }
    }
}

/// Un mensaje persistido.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Message {
    /// Identificador.
    pub id: MessageId,
    /// Sesión a la que pertenece.
    pub session_id: SessionId,
    /// Número de orden dentro de la sesión (1, 2, 3...).
    pub seq: i64,
    /// Rol.
    pub role: Role,
    /// Contenido textual.
    pub content: String,
    /// Razonamiento interno del modelo, si lo expone. No forma parte de la
    /// respuesta y no se reenvía al modelo en turnos posteriores.
    pub reasoning: Option<String>,
    /// Modalidad activa cuando se generó (para mensajes del asistente).
    pub modality_id: Option<String>,
    /// Tokens consumidos, si el proveedor los informa.
    pub tokens: Option<u32>,
    /// Fecha de creación.
    pub created_at: DateTime<Utc>,
}

/// Tipo de hecho guardado en la memoria a largo plazo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FactKind {
    /// Preferencia estable del estudiante.
    Preference,
    /// Objetivo o meta de estudio.
    Goal,
    /// Error conceptual o malentendido detectado.
    Misconception,
    /// Decisión tomada durante la conversación.
    Decision,
    /// Hecho puntual que conviene recordar.
    Fact,
}

impl FactKind {
    /// Representación almacenable.
    pub fn as_str(&self) -> &'static str {
        match self {
            FactKind::Preference => "preference",
            FactKind::Goal => "goal",
            FactKind::Misconception => "misconception",
            FactKind::Decision => "decision",
            FactKind::Fact => "fact",
        }
    }

    /// Convierte texto en un tipo, con `Fact` por defecto.
    pub fn from_str_lossy(value: &str) -> Self {
        match value {
            "preference" => FactKind::Preference,
            "goal" => FactKind::Goal,
            "misconception" => FactKind::Misconception,
            "decision" => FactKind::Decision,
            _ => FactKind::Fact,
        }
    }
}

/// Un hecho durable extraído de una conversación.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryFact {
    /// Identificador estable.
    pub id: String,
    /// Ámbito: `global`, `workspace:<id>` o `session:<id>`.
    pub scope: String,
    /// Tipo de hecho.
    pub kind: FactKind,
    /// Texto breve y autocontenido.
    pub text: String,
    /// Si está fijado, entra siempre en el prompt.
    pub pinned: bool,
    /// Confianza estimada (0–1).
    pub confidence: f32,
    /// Sesión de origen, si se conoce.
    pub source_session_id: Option<SessionId>,
    /// Mensaje de origen, si se conoce.
    pub source_seq: Option<i64>,
    /// Fecha de creación.
    pub created_at: DateTime<Utc>,
    /// Fecha de la última actualización.
    pub updated_at: DateTime<Utc>,
}

/// Resumen incremental de una conversación (memoria a largo plazo).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionMemory {
    /// Sesión resumida.
    pub session_id: SessionId,
    /// Último mensaje incluido en el resumen.
    pub through_seq: i64,
    /// Texto del resumen.
    pub summary: String,
    /// Tokens aproximados del resumen.
    pub tokens: u32,
    /// Fecha de la última actualización.
    pub updated_at: DateTime<Utc>,
}

/// Datos para añadir un mensaje.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NewMessage {
    /// Rol.
    pub role: Role,
    /// Contenido.
    pub content: String,
    /// Razonamiento interno del modelo, si lo expone.
    pub reasoning: Option<String>,
    /// Modalidad asociada.
    pub modality_id: Option<String>,
    /// Tokens consumidos.
    pub tokens: Option<u32>,
}

impl NewMessage {
    /// Crea un mensaje del estudiante.
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: content.into(),
            reasoning: None,
            modality_id: None,
            tokens: None,
        }
    }

    /// Crea un mensaje del asistente.
    pub fn assistant(
        content: impl Into<String>,
        modality_id: Option<String>,
        tokens: Option<u32>,
    ) -> Self {
        Self {
            role: Role::Assistant,
            content: content.into(),
            reasoning: None,
            modality_id,
            tokens,
        }
    }

    /// Crea un mensaje del asistente conservando su razonamiento interno.
    pub fn assistant_with_reasoning(
        content: impl Into<String>,
        reasoning: Option<String>,
        modality_id: Option<String>,
        tokens: Option<u32>,
    ) -> Self {
        Self {
            role: Role::Assistant,
            content: content.into(),
            reasoning: reasoning.filter(|text| !text.trim().is_empty()),
            modality_id,
            tokens,
        }
    }
}

/// Un turno del protocolo de chat (sin metadatos de persistencia).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatTurn {
    /// Rol del turno.
    pub role: Role,
    /// Contenido.
    pub content: String,
}

/// Petición normalizada que las modalidades producen y los proveedores consumen.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatRequest {
    /// Instrucciones de sistema (el "cómo enseñar").
    pub system: Option<String>,
    /// Historial de la conversación, en orden cronológico.
    pub messages: Vec<ChatTurn>,
    /// Temperatura de muestreo.
    pub temperature: f32,
    /// Límite de tokens de la respuesta, si aplica.
    pub max_tokens: Option<u32>,
}

/// Consumo de tokens informado por el proveedor.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Usage {
    /// Tokens de la petición.
    pub prompt_tokens: Option<u32>,
    /// Tokens de la respuesta.
    pub completion_tokens: Option<u32>,
    /// Total.
    pub total_tokens: Option<u32>,
    /// Tokens del prompt servidos desde el cache del proveedor.
    #[serde(default)]
    pub cached_tokens: Option<u32>,
    /// Tokens del prompt que no estaban en cache (si el proveedor lo informa).
    #[serde(default)]
    pub cache_miss_tokens: Option<u32>,
}

/// Respuesta normalizada de un proveedor de IA.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatResponse {
    /// Texto generado.
    pub content: String,
    /// Razonamiento interno del modelo, si lo expone (por ejemplo,
    /// `reasoning_content` en DeepSeek). No se envía de vuelta al modelo.
    #[serde(default)]
    pub reasoning: Option<String>,
    /// Modelo que respondió.
    pub model: String,
    /// Consumo, si se conoce.
    pub usage: Option<Usage>,
}
