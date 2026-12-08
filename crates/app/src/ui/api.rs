//! API JSON que consume la interfaz web.
//!
//! Los mensajes de error que llegan al navegador están escritos para personas:
//! los detalles técnicos solo se escriben en la salida de diagnóstico.

use std::str::FromStr;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;

use estudiar_core::{
    DocumentEntry, LearnerLevel, MemoryFact, Message, MessageId, Role, Session, SessionId,
    SessionSummary, StudySettings, WorkspaceId, WorkspaceSummary,
};

use super::state::UiState;
use crate::engine::{ChatEngine, ModalityInfo};

/// Estado compartido de los manejadores.
pub type SharedState = Arc<UiState>;

/// Error con un mensaje apto para mostrar en la interfaz.
pub struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    fn not_found() -> Self {
        Self::new(
            StatusCode::NOT_FOUND,
            "Esa conversación ya no está disponible.",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}

fn internal(context: &str, error: impl std::fmt::Display) -> ApiError {
    eprintln!("[estudiar] {context}: {error:#}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Algo salió mal. Inténtalo de nuevo.",
    )
}

fn engine_or_locked(state: &SharedState) -> Result<Arc<ChatEngine>, ApiError> {
    state.engine().ok_or_else(|| {
        ApiError::new(
            StatusCode::UNAUTHORIZED,
            "Vuelve a introducir tu contraseña para continuar.",
        )
    })
}

fn parse_session(raw: &str) -> Result<SessionId, ApiError> {
    SessionId::from_str(raw).map_err(|_| ApiError::not_found())
}

fn parse_workspace(raw: &str) -> Result<WorkspaceId, ApiError> {
    WorkspaceId::from_str(raw).map_err(|_| {
        ApiError::new(StatusCode::NOT_FOUND, "Esa sesión ya no está disponible.")
    })
}

// ---------------------------------------------------------------------------
// Respuestas
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    locked: bool,
    first_run: bool,
    app_name: &'static str,
    tagline: &'static str,
    default_modality: String,
    modalities: Vec<ModalityOption>,
    custom_modalities: Vec<ModalityOption>,
    levels: Vec<LevelOption>,
    workspaces: Vec<WorkspaceCard>,
    sessions: Vec<SessionCard>,
    settings: StudySettings,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModalityOption {
    id: String,
    title: String,
    description: String,
    custom: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelOption {
    id: String,
    label: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCard {
    id: String,
    title: String,
    description: Option<String>,
    chat_count: usize,
    updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCard {
    id: String,
    workspace_id: String,
    parent_session_id: Option<String>,
    fork_quote: Option<String>,
    title: String,
    modality_id: String,
    modality_title: String,
    level: String,
    level_label: String,
    message_count: usize,
    updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageCard {
    id: String,
    role: String,
    content: String,
    reasoning: Option<String>,
    created_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDetail {
    session: SessionCard,
    messages: Vec<MessageCard>,
    tabs: Vec<SessionCard>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendResponse {
    messages: Vec<MessageCard>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsBundle {
    global: StudySettings,
    local: StudySettings,
    effective: StudySettings,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryDocumentCard {
    id: String,
    title: String,
    summary: String,
    subject: Option<String>,
    tags: Vec<String>,
    source_path: String,
    status: String,
    chunk_count: usize,
    updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryBundle {
    summary: Option<MemorySummaryCard>,
    facts: Vec<MemoryFactCard>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySummaryCard {
    through_seq: i64,
    summary: String,
    tokens: u32,
    updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryFactCard {
    id: String,
    kind: String,
    text: String,
    pinned: bool,
    confidence: f32,
    updated_at: String,
}

// ---------------------------------------------------------------------------
// Peticiones
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockBody {
    passphrase: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSessionBody {
    workspace_id: Option<String>,
    modality_id: String,
    subject: Option<String>,
    level: String,
    title: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameBody {
    title: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendBody {
    content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewWorkspaceBody {
    title: String,
    description: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceQuery {
    workspace_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsQuery {
    workspace_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModalityBody {
    modality_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForkBody {
    message_id: Option<String>,
    quote: Option<String>,
    title: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsBody {
    settings: StudySettings,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomModalityBody {
    markdown: String,
    filename: Option<String>,
    title: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDocumentBody {
    path: String,
    subject: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PickDocumentsBody {
    subject: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPickResponse {
    canceled: bool,
    documents: Vec<LibraryDocumentCard>,
    failures: Vec<LibraryPickFailure>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPickFailure {
    path: String,
    message: String,
}

// ---------------------------------------------------------------------------
// Manejadores
// ---------------------------------------------------------------------------

/// Datos iniciales: estado de bloqueo, modalidades, niveles, sesiones y chats.
pub async fn bootstrap(State(state): State<SharedState>) -> Result<Json<Bootstrap>, ApiError> {
    let engine = state.engine();
    let locked = state.is_locked();
    let first_run = state.first_run();

    let builtins: Vec<ModalityInfo> = match engine.as_ref() {
        Some(engine) => engine
            .modality_infos()
            .map_err(|error| internal("no se pudieron listar las modalidades", error))?,
        None => {
            let registry = estudiar_modalities::default_registry();
            registry
                .all()
                .map(|modality| ModalityInfo {
                    id: modality.id().to_string(),
                    title: modality.title().to_string(),
                    description: modality.description().to_string(),
                    custom: false,
                })
                .collect()
        }
    };

    let default_modality = if builtins
        .iter()
        .any(|modality| modality.id == state.config.default_modality)
    {
        state.config.default_modality.clone()
    } else {
        builtins
            .first()
            .map(|modality| modality.id.clone())
            .unwrap_or_else(|| "pedagogia".to_string())
    };

    let modalities = builtins
        .iter()
        .filter(|modality| !modality.custom)
        .map(modality_option)
        .collect();
    let custom_modalities = builtins
        .iter()
        .filter(|modality| modality.custom)
        .map(modality_option)
        .collect();

    let (workspaces, sessions, settings) = match engine.as_ref() {
        Some(engine) => {
            let workspaces = engine
                .list_workspaces()
                .map_err(|error| internal("no se pudieron listar las sesiones", error))?
                .iter()
                .map(workspace_card)
                .collect();
            let sessions = engine
                .list_sessions()
                .map_err(|error| internal("no se pudieron listar las conversaciones", error))?
                .iter()
                .map(|summary| summary_card(summary, engine))
                .collect();
            let settings = engine
                .global_settings()
                .map_err(|error| internal("no se pudo leer la configuración", error))?;
            (workspaces, sessions, settings)
        }
        None => (Vec::new(), Vec::new(), StudySettings::default()),
    };

    Ok(Json(Bootstrap {
        locked,
        first_run,
        app_name: "Estudiar",
        tagline: "Aprende a tu ritmo, con calma.",
        default_modality,
        modalities,
        custom_modalities,
        levels: LearnerLevel::all()
            .into_iter()
            .map(|level| LevelOption {
                id: level.as_str().to_string(),
                label: level.label().to_string(),
            })
            .collect(),
        workspaces,
        sessions,
        settings,
    }))
}

/// Abre la base cifrada con la frase de paso indicada.
pub async fn unlock(
    State(state): State<SharedState>,
    Json(body): Json<UnlockBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    if body.passphrase.trim().is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Escribe tu contraseña para continuar.",
        ));
    }
    if state.first_run() && body.passphrase.chars().count() < 8 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Usa al menos 8 caracteres.",
        ));
    }

    state
        .unlock(&body.passphrase)
        .await
        .map_err(|message| ApiError::new(StatusCode::BAD_REQUEST, message))?;

    Ok(Json(json!({ "ok": true })))
}

// -- Sesiones ---------------------------------------------------------------

/// Lista las sesiones.
pub async fn list_workspaces(
    State(state): State<SharedState>,
) -> Result<Json<Vec<WorkspaceCard>>, ApiError> {
    let engine = engine_or_locked(&state)?;
    let workspaces = engine
        .list_workspaces()
        .map_err(|error| internal("no se pudieron listar las sesiones", error))?;
    Ok(Json(workspaces.iter().map(workspace_card).collect()))
}

/// Crea una sesión nueva.
pub async fn create_workspace(
    State(state): State<SharedState>,
    Json(body): Json<NewWorkspaceBody>,
) -> Result<(StatusCode, Json<WorkspaceCard>), ApiError> {
    let engine = engine_or_locked(&state)?;
    let title = body.title.trim();
    if title.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Escribe un nombre para la sesión.",
        ));
    }
    if title.chars().count() > 80 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "El nombre es demasiado largo.",
        ));
    }
    let description = clean_optional(body.description, 300, "La descripción es demasiado larga.")?;
    let workspace = engine
        .create_workspace(title.to_string(), description)
        .map_err(|error| internal("no se pudo crear la sesión", error))?;
    Ok((
        StatusCode::CREATED,
        Json(workspace_card(&WorkspaceSummary {
            id: workspace.id,
            title: workspace.title,
            description: workspace.description,
            chat_count: 0,
            updated_at: workspace.updated_at,
        })),
    ))
}

/// Renombra una sesión.
pub async fn rename_workspace(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(body): Json<RenameBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let engine = engine_or_locked(&state)?;
    let workspace_id = parse_workspace(&id)?;
    let title = body.title.trim();
    if title.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "El nombre no puede estar vacío.",
        ));
    }
    if title.chars().count() > 80 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "El nombre es demasiado largo.",
        ));
    }
    engine
        .rename_workspace(workspace_id, title)
        .map_err(|error| internal("no se pudo renombrar la sesión", error))?;
    Ok(Json(json!({ "ok": true, "title": title })))
}

/// Elimina una sesión y todos sus chats.
pub async fn delete_workspace(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let engine = engine_or_locked(&state)?;
    let workspace_id = parse_workspace(&id)?;
    engine
        .delete_workspace(workspace_id)
        .map_err(|error| internal("no se pudo eliminar la sesión", error))?;
    Ok(StatusCode::NO_CONTENT)
}

// -- Chats ------------------------------------------------------------------

/// Lista las conversaciones, opcionalmente filtradas por sesión.
pub async fn list_sessions(
    State(state): State<SharedState>,
    Query(query): Query<WorkspaceQuery>,
) -> Result<Json<Vec<SessionCard>>, ApiError> {
    let engine = engine_or_locked(&state)?;
    let filter = match query.workspace_id {
        Some(raw) => Some(parse_workspace(&raw)?),
        None => None,
    };
    let sessions = engine
        .list_sessions()
        .map_err(|error| internal("no se pudieron listar las conversaciones", error))?;
    Ok(Json(
        sessions
            .iter()
            .filter(|summary| filter.map(|id| summary.workspace_id == id).unwrap_or(true))
            .map(|summary| summary_card(summary, &engine))
            .collect(),
    ))
}

/// Crea una conversación nueva.
pub async fn create_session(
    State(state): State<SharedState>,
    Json(body): Json<NewSessionBody>,
) -> Result<(StatusCode, Json<SessionCard>), ApiError> {
    let engine = engine_or_locked(&state)?;
    let modality_id = body.modality_id.trim().to_string();
    if engine.modality_info(&modality_id).is_none() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Elige una forma de aprender válida.",
        ));
    }

    let workspace_id = match body.workspace_id {
        Some(raw) => parse_workspace(&raw)?,
        None => engine
            .default_workspace()
            .map_err(|error| internal("no se pudo encontrar la sesión", error))?
            .id,
    };
    if engine
        .get_workspace(workspace_id)
        .map_err(|error| internal("no se pudo leer la sesión", error))?
        .is_none()
    {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "Esa sesión ya no está disponible.",
        ));
    }

    let subject = clean_optional(body.subject, 160, "El tema es demasiado largo.")?;
    let title = clean_optional(body.title, 80, "El título es demasiado largo.")?;
    let level = LearnerLevel::from_str_lossy(&body.level);

    let session = engine
        .start_session_in(workspace_id, &modality_id, subject, level, title)
        .map_err(|error| internal("no se pudo crear la conversación", error))?;
    let message_count = engine
        .history(session.id)
        .map(|messages| messages.len())
        .unwrap_or(0);

    Ok((
        StatusCode::CREATED,
        Json(session_card(&session, message_count, &engine)),
    ))
}

/// Devuelve una conversación con todo su historial y sus pestañas.
pub async fn get_session(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<Json<SessionDetail>, ApiError> {
    let engine = engine_or_locked(&state)?;
    let session_id = parse_session(&id)?;
    let session = engine
        .get_session(session_id)
        .map_err(|error| internal("no se pudo leer la conversación", error))?
        .ok_or_else(ApiError::not_found)?;
    let messages = engine
        .history(session_id)
        .map_err(|error| internal("no se pudo leer el historial", error))?;
    let tabs = engine
        .session_family(session_id)
        .map_err(|error| internal("no se pudieron leer las pestañas", error))?
        .iter()
        .map(|summary| summary_card(summary, &engine))
        .collect();

    Ok(Json(SessionDetail {
        session: session_card(&session, messages.len(), &engine),
        messages: messages.into_iter().filter_map(message_card).collect(),
        tabs,
    }))
}

/// Cambia el título de una conversación.
pub async fn rename_session(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(body): Json<RenameBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let engine = engine_or_locked(&state)?;
    let session_id = parse_session(&id)?;
    let title = body.title.trim();
    if title.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "El título no puede estar vacío.",
        ));
    }
    if title.chars().count() > 80 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "El título es demasiado largo.",
        ));
    }

    engine
        .rename_session(session_id, title)
        .map_err(|error| internal("no se pudo renombrar la conversación", error))?;

    Ok(Json(json!({ "ok": true, "title": title })))
}

/// Elimina una conversación y su historial.
pub async fn delete_session(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let engine = engine_or_locked(&state)?;
    let session_id = parse_session(&id)?;
    engine
        .delete_session(session_id)
        .map_err(|error| internal("no se pudo eliminar la conversación", error))?;
    Ok(StatusCode::NO_CONTENT)
}

/// Cambia la modalidad de una conversación en caliente.
pub async fn set_session_modality(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(body): Json<ModalityBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let engine = engine_or_locked(&state)?;
    let session_id = parse_session(&id)?;
    let modality_id = body.modality_id.trim();
    if engine.modality_info(modality_id).is_none() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Ese método de estudio no existe.",
        ));
    }
    engine
        .set_session_modality(session_id, modality_id)
        .map_err(|error| internal("no se pudo cambiar el método", error))?;
    Ok(Json(json!({ "ok": true, "modalityId": modality_id })))
}

/// Crea un fork con el historial hasta el mensaje citado.
pub async fn fork_session(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(body): Json<ForkBody>,
) -> Result<(StatusCode, Json<SessionCard>), ApiError> {
    let engine = engine_or_locked(&state)?;
    let session_id = parse_session(&id)?;
    let message_id = match body.message_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() => {
            Some(MessageId::from_str(raw).map_err(|_| {
                ApiError::new(StatusCode::BAD_REQUEST, "El bloque citado no es válido.")
            })?)
        }
        _ => None,
    };
    let quote = body.quote.unwrap_or_default();
    let title = clean_optional(body.title, 80, "El título es demasiado largo.")?;
    let fork = engine
        .fork_session(session_id, message_id, &quote, title)
        .map_err(|error| internal("no se pudo crear el chat de dudas", error))?;
    let message_count = engine
        .history(fork.id)
        .map(|messages| messages.len())
        .unwrap_or(0);
    Ok((
        StatusCode::CREATED,
        Json(session_card(&fork, message_count, &engine)),
    ))
}

/// Envía un mensaje y devuelve los mensajes nuevos (tu mensaje y la respuesta).
pub async fn send_message(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(body): Json<SendBody>,
) -> Result<Json<SendResponse>, ApiError> {
    let engine = engine_or_locked(&state)?;
    let session_id = parse_session(&id)?;

    let content = body.content.trim();
    if content.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Escribe un mensaje antes de enviar.",
        ));
    }
    if content.chars().count() > 20_000 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "El mensaje es demasiado largo.",
        ));
    }

    if engine
        .get_session(session_id)
        .map_err(|error| internal("no se pudo leer la sesión", error))?
        .is_none()
    {
        return Err(ApiError::not_found());
    }

    let before = engine
        .history(session_id)
        .map_err(|error| internal("no se pudo leer el historial", error))?
        .len();

    engine.send(session_id, content).await.map_err(|error| {
        internal("no se pudo obtener respuesta del proveedor", error);
        ApiError::new(
            StatusCode::BAD_GATEWAY,
            "No se pudo obtener una respuesta. Comprueba tu conexión e inténtalo de nuevo.",
        )
    })?;

    let history = engine
        .history(session_id)
        .map_err(|error| internal("no se pudo leer el historial", error))?;
    let messages = history
        .into_iter()
        .skip(before)
        .filter_map(message_card)
        .collect();

    Ok(Json(SendResponse { messages }))
}

// -- Biblioteca y memoria ---------------------------------------------------

/// Lista los documentos de la biblioteca de una sesión.
pub async fn list_library(
    State(state): State<SharedState>,
    Path(workspace): Path<String>,
) -> Result<Json<Vec<LibraryDocumentCard>>, ApiError> {
    let engine = engine_or_locked(&state)?;
    let workspace_id = parse_workspace(&workspace)?;
    let documents = engine
        .library_documents(workspace_id)
        .map_err(|error| internal("no se pudo leer la biblioteca", error))?;
    Ok(Json(documents.iter().map(library_card).collect()))
}

/// Añade un documento por ruta local a la biblioteca de una sesión.
pub async fn add_library_document(
    State(state): State<SharedState>,
    Path(workspace): Path<String>,
    Json(body): Json<AddDocumentBody>,
) -> Result<(StatusCode, Json<LibraryDocumentCard>), ApiError> {
    let engine = engine_or_locked(&state)?;
    let workspace_id = parse_workspace(&workspace)?;
    let path = body.path.trim();
    if path.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Escribe la ruta de un archivo .md, .markdown o .txt.",
        ));
    }
    let subject = clean_optional(body.subject, 120, "La materia es demasiado larga.")?;
    let tags = clean_tags(body.tags);
    let document = engine
        .add_document(workspace_id, path, subject, tags)
        .map_err(document_error)?;
    Ok((StatusCode::CREATED, Json(library_card(&document))))
}

/// Abre el selector nativo de archivos y enlaza los elegidos a la biblioteca.
///
/// Se pueden elegir varios archivos a la vez. Igual que al añadir una ruta a
/// mano, no se copia el contenido: solo se registra una referencia al archivo.
pub async fn pick_library_documents(
    State(state): State<SharedState>,
    Path(workspace): Path<String>,
    Json(body): Json<PickDocumentsBody>,
) -> Result<Json<LibraryPickResponse>, ApiError> {
    let engine = engine_or_locked(&state)?;
    let workspace_id = parse_workspace(&workspace)?;
    if engine
        .get_workspace(workspace_id)
        .map_err(|error| internal("no se pudo leer la sesión", error))?
        .is_none()
    {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "Esa sesión ya no está disponible.",
        ));
    }

    let subject = clean_optional(body.subject, 120, "La materia es demasiado larga.")?;
    let tags = clean_tags(body.tags);

    if !dialog_available() {
        return Err(ApiError::new(
            StatusCode::NOT_IMPLEMENTED,
            "Este equipo no puede abrir el selector de archivos. Añade la ruta manualmente.",
        ));
    }

    let selected = tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Elegir documentos para la biblioteca")
            .add_filter("Documentos de texto", &["md", "markdown", "txt"])
            .add_filter("Todos los archivos", &["*"])
            .pick_files()
    })
    .await
    .map_err(|error| internal("no se pudo abrir el selector de archivos", error))?;

    let Some(paths) = selected else {
        return Ok(Json(LibraryPickResponse {
            canceled: true,
            documents: Vec::new(),
            failures: Vec::new(),
        }));
    };

    let mut documents = Vec::new();
    let mut failures = Vec::new();
    for path in paths {
        let raw = path.to_string_lossy().to_string();
        match engine.add_document(workspace_id, &raw, subject.clone(), tags.clone()) {
            Ok(document) => documents.push(library_card(&document)),
            Err(error) => failures.push(LibraryPickFailure {
                path: raw,
                message: document_error(error).message,
            }),
        }
    }

    Ok(Json(LibraryPickResponse {
        canceled: false,
        documents,
        failures,
    }))
}

/// Elimina un documento del índice (sin tocar el archivo original).
pub async fn delete_library_document(
    State(state): State<SharedState>,
    Path((workspace, id)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let engine = engine_or_locked(&state)?;
    let workspace_id = parse_workspace(&workspace)?;
    engine
        .remove_document(workspace_id, &id)
        .map_err(document_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Fuerza una comprobación de las rutas de la biblioteca de una sesión.
pub async fn refresh_library(
    State(state): State<SharedState>,
    Path(workspace): Path<String>,
) -> Result<Json<Vec<LibraryDocumentCard>>, ApiError> {
    let engine = engine_or_locked(&state)?;
    let workspace_id = parse_workspace(&workspace)?;
    let documents = engine
        .refresh_library(workspace_id)
        .map_err(|error| internal("no se pudo actualizar la biblioteca", error))?;
    Ok(Json(documents.iter().map(library_card).collect()))
}

/// Devuelve el resumen y los hechos de memoria de una conversación.
pub async fn get_memory(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<Json<MemoryBundle>, ApiError> {
    let engine = engine_or_locked(&state)?;
    let session_id = parse_session(&id)?;
    let (summary, facts) = engine
        .session_memory(session_id)
        .map_err(|error| internal("no se pudo leer la memoria", error))?;
    Ok(Json(MemoryBundle {
        summary: summary.map(|summary| MemorySummaryCard {
            through_seq: summary.through_seq,
            summary: summary.summary,
            tokens: summary.tokens,
            updated_at: summary.updated_at.to_rfc3339(),
        }),
        facts: facts.into_iter().map(memory_fact_card).collect(),
    }))
}

/// Borra el resumen y los hechos de una conversación.
pub async fn clear_memory(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let engine = engine_or_locked(&state)?;
    let session_id = parse_session(&id)?;
    engine
        .clear_session_memory(session_id)
        .map_err(|error| internal("no se pudo borrar la memoria", error))?;
    Ok(StatusCode::NO_CONTENT)
}

fn library_card(document: &DocumentEntry) -> LibraryDocumentCard {
    LibraryDocumentCard {
        id: document.id.clone(),
        title: document.title.clone(),
        summary: document.summary.clone(),
        subject: document.subject.clone(),
        tags: document.tags.clone(),
        source_path: document
            .source_path
            .strip_prefix(r"\\?\")
            .unwrap_or(&document.source_path)
            .to_string(),
        status: document.status.as_str().to_string(),
        chunk_count: document.chunk_count,
        updated_at: document.updated_at.to_rfc3339(),
    }
}

fn memory_fact_card(fact: MemoryFact) -> MemoryFactCard {
    MemoryFactCard {
        id: fact.id,
        kind: fact.kind.as_str().to_string(),
        text: fact.text,
        pinned: fact.pinned,
        confidence: fact.confidence,
        updated_at: fact.updated_at.to_rfc3339(),
    }
}

fn document_error(error: anyhow::Error) -> ApiError {
    if let Some(retrieval) = error.downcast_ref::<estudiar_core::RetrievalError>() {
        match retrieval {
            estudiar_core::RetrievalError::Invalid(message) => {
                return ApiError::new(StatusCode::BAD_REQUEST, message.clone())
            }
            estudiar_core::RetrievalError::NotFound(message) => {
                return ApiError::new(
                    StatusCode::NOT_FOUND,
                    format!("No encontré el documento: {message}"),
                )
            }
            _ => {}
        }
    }
    internal("error de la biblioteca", error)
}

// -- Configuración ----------------------------------------------------------

/// Devuelve configuración global, local y efectiva.
pub async fn get_settings(
    State(state): State<SharedState>,
    Query(query): Query<SettingsQuery>,
) -> Result<Json<SettingsBundle>, ApiError> {
    let engine = engine_or_locked(&state)?;
    let global = engine
        .global_settings()
        .map_err(|error| internal("no se pudo leer la configuración", error))?;
    let (local, effective) = match query.workspace_id {
        Some(raw) => {
            let workspace_id = parse_workspace(&raw)?;
            let local = engine
                .local_settings(workspace_id)
                .map_err(|error| internal("no se pudo leer la configuración local", error))?;
            let effective = StudySettings::resolve(&global, &local);
            (local, effective)
        }
        None => (StudySettings::default(), global.clone()),
    };
    Ok(Json(SettingsBundle {
        global,
        local,
        effective,
    }))
}

/// Guarda la configuración global.
pub async fn save_global_settings(
    State(state): State<SharedState>,
    Json(body): Json<SettingsBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let engine = engine_or_locked(&state)?;
    engine
        .save_global_settings(&sanitize_settings(body.settings))
        .map_err(|error| internal("no se pudo guardar la configuración", error))?;
    Ok(Json(json!({ "ok": true })))
}

/// Guarda la configuración local de una sesión.
pub async fn save_local_settings(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(body): Json<SettingsBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let engine = engine_or_locked(&state)?;
    let workspace_id = parse_workspace(&id)?;
    if engine
        .get_workspace(workspace_id)
        .map_err(|error| internal("no se pudo leer la sesión", error))?
        .is_none()
    {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "Esa sesión ya no está disponible.",
        ));
    }
    engine
        .save_local_settings(workspace_id, &sanitize_settings(body.settings))
        .map_err(|error| internal("no se pudo guardar la configuración local", error))?;
    Ok(Json(json!({ "ok": true })))
}

// -- Métodos de estudio personalizados --------------------------------------

/// Carga un método de estudio desde Markdown.
pub async fn create_custom_modality(
    State(state): State<SharedState>,
    Json(body): Json<CustomModalityBody>,
) -> Result<(StatusCode, Json<ModalityOption>), ApiError> {
    let engine = engine_or_locked(&state)?;
    if body.markdown.trim().is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "El fichero Markdown está vacío.",
        ));
    }
    let modality = engine
        .create_custom_modality(
            &body.markdown,
            body.filename.as_deref(),
            body.title.as_deref(),
        )
        .map_err(|error| internal("no se pudo cargar el método de estudio", error))?;
    Ok((
        StatusCode::CREATED,
        Json(ModalityOption {
            id: modality.id,
            title: modality.title,
            description: modality.description,
            custom: true,
        }),
    ))
}

/// Elimina un método de estudio personalizado.
pub async fn delete_custom_modality(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let engine = engine_or_locked(&state)?;
    engine
        .delete_custom_modality(&id)
        .map_err(|error| internal("no se pudo eliminar el método", error))?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------
// Conversión de dominio a DTO
// ---------------------------------------------------------------------------

fn sanitize_settings(mut settings: StudySettings) -> StudySettings {
    settings.behavior_prompt = settings.behavior_prompt.trim().to_string();
    settings.response_style = settings.response_style.trim().to_string();
    settings.response_language = settings.response_language.trim().to_string();
    settings.learner_profile_markdown = settings.learner_profile_markdown.trim().to_string();
    if let Some(temperature) = settings.temperature {
        settings.temperature = Some(temperature.clamp(0.0, 2.0));
    }
    settings
}

fn modality_option(info: &ModalityInfo) -> ModalityOption {
    ModalityOption {
        id: info.id.clone(),
        title: info.title.clone(),
        description: info.description.clone(),
        custom: info.custom,
    }
}

fn workspace_card(summary: &WorkspaceSummary) -> WorkspaceCard {
    WorkspaceCard {
        id: summary.id.to_string(),
        title: summary.title.clone(),
        description: summary.description.clone(),
        chat_count: summary.chat_count,
        updated_at: summary.updated_at.to_rfc3339(),
    }
}

fn summary_card(summary: &SessionSummary, engine: &ChatEngine) -> SessionCard {
    SessionCard {
        id: summary.id.to_string(),
        workspace_id: summary.workspace_id.to_string(),
        parent_session_id: summary.parent_session_id.map(|id| id.to_string()),
        fork_quote: summary.fork_quote.clone(),
        title: summary.title.clone(),
        modality_id: summary.modality_id.clone(),
        modality_title: modality_title(engine, &summary.modality_id),
        level: summary.level.as_str().to_string(),
        level_label: summary.level.label().to_string(),
        message_count: summary.message_count,
        updated_at: summary.updated_at.to_rfc3339(),
    }
}

fn session_card(session: &Session, message_count: usize, engine: &ChatEngine) -> SessionCard {
    SessionCard {
        id: session.id.to_string(),
        workspace_id: session.workspace_id.to_string(),
        parent_session_id: session.parent_session_id.map(|id| id.to_string()),
        fork_quote: session.fork_quote.clone(),
        title: session.title.clone(),
        modality_id: session.modality_id.clone(),
        modality_title: modality_title(engine, &session.modality_id),
        level: session.level.as_str().to_string(),
        level_label: session.level.label().to_string(),
        message_count,
        updated_at: session.updated_at.to_rfc3339(),
    }
}

fn message_card(message: Message) -> Option<MessageCard> {
    if message.role == Role::System {
        return None;
    }
    // Hay conversaciones antiguas guardadas antes de que el motor separase
    // razonamiento y respuesta. Si el contenido visible está vacío, se
    // reconstruye aquí para que no aparezcan como un mensaje solo de «thinking».
    let (content, reasoning) = estudiar_core::reconcile_reasoning(
        &message.content,
        message.reasoning.as_deref(),
    );
    Some(MessageCard {
        id: message.id.to_string(),
        role: message.role.as_str().to_string(),
        content,
        reasoning,
        created_at: message.created_at.to_rfc3339(),
    })
}

fn modality_title(engine: &ChatEngine, id: &str) -> String {
    engine
        .modality_info(id)
        .map(|modality| modality.title)
        .unwrap_or_else(|| id.to_string())
}

/// Indica si el servidor puede abrir un diálogo nativo de archivos.
///
/// En Linux hace falta una sesión gráfica (X11, Wayland o un bus de sesión con
/// xdg-desktop-portal o zenity). En Windows y macOS se ejecuta en el escritorio
/// del usuario, así que el diálogo siempre está disponible.
fn dialog_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        ["DISPLAY", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS"]
            .iter()
            .any(|name| std::env::var_os(name).is_some())
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

fn clean_tags(tags: Vec<String>) -> Vec<String> {
    tags.into_iter()
        .map(|tag| tag.trim().to_string())
        .filter(|tag| !tag.is_empty())
        .take(12)
        .collect()
}

fn clean_optional(
    value: Option<String>,
    max_chars: usize,
    too_long: &str,
) -> Result<Option<String>, ApiError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if value.chars().count() > max_chars {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, too_long));
    }
    Ok(Some(value.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use estudiar_core::MessageId;

    fn assistant_message(content: &str, reasoning: Option<&str>) -> Message {
        Message {
            id: MessageId::new(),
            session_id: SessionId::new(),
            seq: 1,
            role: Role::Assistant,
            content: content.into(),
            reasoning: reasoning.map(str::to_string),
            modality_id: None,
            tokens: None,
            created_at: Utc::now(),
        }
    }

    #[test]
    fn recupera_conversaciones_antiguas_guardadas_solo_como_razonamiento() {
        let card = message_card(assistant_message("", Some("La derivada es 2x."))).unwrap();
        assert_eq!(card.content, "La derivada es 2x.");
        assert_eq!(card.reasoning, None);
    }

    #[test]
    fn separa_razonamiento_y_respuesta_en_mensajes_antiguos() {
        let card = message_card(assistant_message(
            "",
            Some("Calculo paso a paso.\n\nRespuesta final: 2x."),
        ))
        .unwrap();
        assert_eq!(card.content, "2x.");
        assert_eq!(card.reasoning.as_deref(), Some("Calculo paso a paso."));
    }

    #[test]
    fn no_toca_un_mensaje_normal() {
        let card = message_card(assistant_message("La respuesta.", Some("El razonamiento.")))
            .unwrap();
        assert_eq!(card.content, "La respuesta.");
        assert_eq!(card.reasoning.as_deref(), Some("El razonamiento."));
    }
}
