//! Orquestador de la aplicación: conecta persistencia, proveedor de IA y
//! modalidades. **Solo conoce contratos**, nunca implementaciones concretas.

use std::collections::HashSet;
use std::sync::Arc;

use anyhow::{anyhow, Result};
use chrono::Utc;

use estudiar_context::{BuildInput, ContextBudget, PromptBuilder};
use estudiar_core::{
    reconcile_reasoning, ChatRequest, ChatResponse, ChatTurn, CustomModality, DocumentEntry,
    KnowledgeBase, LearnerLevel, LearnerProfile, LlmProvider, MemoryFact, Message, MessageId,
    Modality, ModalityRegistry, NewMessage, NewSession, NewWorkspace, Role, Session, SessionId,
    SessionMemory, SessionSummary, Store, StudySettings, ToolContext, ToolOutput, Workspace,
    WorkspaceId, WorkspaceSummary,
};
use estudiar_memory::{MemoryConfig, MemoryManager};
use estudiar_tools::{ParsedOutput, ResponseParser, ToolRegistry};

/// Vista mínima de una modalidad para la interfaz.
#[derive(Clone, Debug)]
pub struct ModalityInfo {
    /// Identificador.
    pub id: String,
    /// Nombre.
    pub title: String,
    /// Descripción.
    pub description: String,
    /// Indica si fue cargada por el usuario.
    pub custom: bool,
}

/// Modalidad resuelta: puede ser una de serie o una cargada desde Markdown.
enum ModalityHandle<'a> {
    Builtin(&'a dyn Modality),
    Custom(CustomModality),
}

impl ModalityHandle<'_> {
    fn as_ref(&self) -> &dyn Modality {
        match self {
            ModalityHandle::Builtin(modality) => *modality,
            ModalityHandle::Custom(modality) => modality,
        }
    }
}

/// Motor de chat que la interfaz utiliza.
pub struct ChatEngine {
    store: Arc<dyn Store>,
    llm: Arc<dyn LlmProvider>,
    modalities: Arc<ModalityRegistry>,
    memory: Arc<MemoryManager>,
    knowledge: Arc<dyn KnowledgeBase>,
    tools: Arc<ToolRegistry>,
    parser: ResponseParser,
    builder: PromptBuilder,
    budget: ContextBudget,
    max_tool_rounds: usize,
}

impl ChatEngine {
    /// Crea el motor mínimo (sin biblioteca ni herramientas). Útil en pruebas.
    #[cfg(test)]
    pub fn new(
        store: Arc<dyn Store>,
        llm: Arc<dyn LlmProvider>,
        modalities: Arc<ModalityRegistry>,
    ) -> Self {
        Self::with_services(
            store,
            llm,
            modalities,
            Arc::new(estudiar_rag::EmptyKnowledge),
            Arc::new(ToolRegistry::empty()),
            ContextBudget::default(),
            2,
        )
    }

    /// Crea el motor con todos los servicios.
    pub fn with_services(
        store: Arc<dyn Store>,
        llm: Arc<dyn LlmProvider>,
        modalities: Arc<ModalityRegistry>,
        knowledge: Arc<dyn KnowledgeBase>,
        tools: Arc<ToolRegistry>,
        budget: ContextBudget,
        max_tool_rounds: usize,
    ) -> Self {
        let memory = Arc::new(MemoryManager::new(
            store.clone(),
            llm.clone(),
            MemoryConfig::default(),
        ));
        Self {
            store,
            llm,
            modalities,
            memory,
            knowledge,
            tools,
            parser: ResponseParser,
            builder: PromptBuilder,
            budget,
            max_tool_rounds: max_tool_rounds.max(1),
        }
    }

    /// Acceso al contrato del proveedor de IA.
    pub fn llm(&self) -> &dyn LlmProvider {
        self.llm.as_ref()
    }

    /// Acceso al contrato de modalidades de serie.
    pub fn modalities(&self) -> &ModalityRegistry {
        self.modalities.as_ref()
    }

    // -----------------------------------------------------------------------
    // Sesiones (contenedores de chats)
    // -----------------------------------------------------------------------

    /// Lista las sesiones con su número de conversaciones.
    pub fn list_workspaces(&self) -> Result<Vec<WorkspaceSummary>> {
        Ok(self.store.list_workspaces()?)
    }

    /// Recupera una sesión.
    pub fn get_workspace(&self, id: WorkspaceId) -> Result<Option<Workspace>> {
        Ok(self.store.get_workspace(id)?)
    }

    /// Crea una sesión.
    pub fn create_workspace(
        &self,
        title: String,
        description: Option<String>,
    ) -> Result<Workspace> {
        let title = title.trim();
        if title.is_empty() {
            return Err(anyhow!("el título no puede estar vacío"));
        }
        Ok(self.store.create_workspace(NewWorkspace {
            title: title.to_string(),
            description: description.filter(|value| !value.trim().is_empty()),
        })?)
    }

    /// Renombra una sesión.
    pub fn rename_workspace(&self, id: WorkspaceId, title: &str) -> Result<()> {
        let title = title.trim();
        if title.is_empty() {
            return Err(anyhow!("el título no puede estar vacío"));
        }
        Ok(self.store.rename_workspace(id, title)?)
    }

    /// Elimina una sesión, todos sus chats y su biblioteca de documentos.
    pub fn delete_workspace(&self, id: WorkspaceId) -> Result<()> {
        self.store.delete_workspace(id)?;
        if let Err(error) = self.knowledge.remove_workspace(id) {
            eprintln!("[estudiar] no se pudo borrar la biblioteca de la sesión: {error}");
        }
        Ok(())
    }

    /// Devuelve la sesión por defecto, creándola si hiciera falta.
    pub fn default_workspace(&self) -> Result<Workspace> {
        if let Some(summary) = self.store.list_workspaces()?.into_iter().next() {
            if let Some(workspace) = self.store.get_workspace(summary.id)? {
                return Ok(workspace);
            }
        }
        Ok(self
            .store
            .create_workspace(NewWorkspace {
                title: "Mi espacio de estudio".into(),
                description: Some("Conversaciones y dudas de estudio.".into()),
            })?)
    }

    // -----------------------------------------------------------------------
    // Chats
    // -----------------------------------------------------------------------

    /// Crea una conversación y, si la modalidad lo pide, guarda su saludo.
    pub fn start_session(
        &self,
        modality_id: &str,
        subject: Option<String>,
        level: LearnerLevel,
        title: Option<String>,
    ) -> Result<Session> {
        let workspace = self.default_workspace()?;
        self.start_session_in(workspace.id, modality_id, subject, level, title)
    }

    /// Crea una conversación dentro de una sesión concreta.
    pub fn start_session_in(
        &self,
        workspace_id: WorkspaceId,
        modality_id: &str,
        subject: Option<String>,
        level: LearnerLevel,
        title: Option<String>,
    ) -> Result<Session> {
        self.ensure_modality(modality_id)?;

        let profile = LearnerProfile {
            subject: subject.clone(),
            level,
        };

        let title = title
            .filter(|value| !value.trim().is_empty())
            .or_else(|| subject.clone())
            .unwrap_or_else(|| {
                self.modality_info(modality_id)
                    .map(|info| info.title)
                    .unwrap_or_else(|| modality_id.to_string())
            });

        let session = self.store.create_session(NewSession {
            workspace_id,
            parent_session_id: None,
            fork_from_message_id: None,
            fork_quote: None,
            title,
            modality_id: modality_id.to_string(),
            subject,
            level,
        })?;

        if let Some(greeting) = self
            .resolve_modality(modality_id)?
            .as_ref()
            .greeting(&profile)
        {
            self.store.append_message(
                session.id,
                NewMessage::assistant(greeting, Some(modality_id.to_string()), None),
            )?;
        }

        Ok(session)
    }

    /// Lista las conversaciones disponibles.
    pub fn list_sessions(&self) -> Result<Vec<SessionSummary>> {
        Ok(self.store.list_sessions()?)
    }

    /// Historial completo de una conversación.
    pub fn history(&self, session_id: SessionId) -> Result<Vec<Message>> {
        Ok(self.store.messages(session_id, None)?)
    }

    /// Recupera una conversación concreta.
    pub fn get_session(&self, session_id: SessionId) -> Result<Option<Session>> {
        Ok(self.store.get_session(session_id)?)
    }

    /// Renombra una conversación.
    pub fn rename_session(&self, session_id: SessionId, title: &str) -> Result<()> {
        Ok(self.store.rename_session(session_id, title)?)
    }

    /// Elimina una conversación y todo su historial (incluidos sus forks).
    pub fn delete_session(&self, session_id: SessionId) -> Result<()> {
        Ok(self.store.delete_session(session_id)?)
    }

    /// Cambia la modalidad de una conversación en caliente.
    pub fn set_session_modality(&self, session_id: SessionId, modality_id: &str) -> Result<()> {
        self.ensure_modality(modality_id)?;
        Ok(self.store.update_session_modality(session_id, modality_id)?)
    }

    /// Devuelve la conversación principal y sus forks directos, en orden.
    pub fn session_family(&self, session_id: SessionId) -> Result<Vec<SessionSummary>> {
        let session = self
            .get_session(session_id)?
            .ok_or_else(|| anyhow!("sesión no encontrada"))?;
        let root_id = session.parent_session_id.unwrap_or(session.id);
        let root = self
            .get_session(root_id)?
            .ok_or_else(|| anyhow!("conversación principal no encontrada"))?;
        let mut out = vec![self.summary_for(&root)?];
        out.extend(self.store.list_forks(root.id)?);
        Ok(out)
    }

    fn summary_for(&self, session: &Session) -> Result<SessionSummary> {
        Ok(SessionSummary {
            id: session.id,
            workspace_id: session.workspace_id,
            parent_session_id: session.parent_session_id,
            fork_quote: session.fork_quote.clone(),
            title: session.title.clone(),
            modality_id: session.modality_id.clone(),
            level: session.level,
            message_count: self.store.message_count(session.id)?,
            updated_at: session.updated_at,
        })
    }

    /// Crea un fork que conserva todo el historial de la conversación.
    ///
    /// El chat principal no se modifica. El fork nace como un chat más de la
    /// misma sesión, pero se agrupa bajo la conversación principal mediante
    /// `parent_session_id`. El mensaje citado se guarda en `fork_from_message_id`
    /// y en `fork_quote` para dar contexto a la duda.
    pub fn fork_session(
        &self,
        source_id: SessionId,
        message_id: Option<MessageId>,
        quote: &str,
        title: Option<String>,
    ) -> Result<Session> {
        let source = self
            .get_session(source_id)?
            .ok_or_else(|| anyhow!("sesión no encontrada"))?;
        // El fork conserva *todo* el historial de la conversación de origen.
        // El mensaje citado se guarda aparte para que la duda tenga contexto.
        let history = self.store.messages(source_id, None)?;

        let root_id = source.parent_session_id.unwrap_or(source.id);
        let quote = quote.trim();
        let title = title
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| {
                let preview: String = quote.chars().take(48).collect();
                if preview.is_empty() {
                    format!("Duda de {}", source.title)
                } else {
                    format!("Duda: {}", preview.replace('\n', " "))
                }
            });

        let fork = self.store.create_session(NewSession {
            workspace_id: source.workspace_id,
            parent_session_id: Some(root_id),
            fork_from_message_id: message_id,
            fork_quote: (!quote.is_empty()).then(|| quote.chars().take(4000).collect()),
            title,
            modality_id: source.modality_id.clone(),
            subject: source.subject.clone(),
            level: source.level,
        })?;

        for message in history.into_iter() {
            if message.role == Role::System {
                continue;
            }
            self.store.append_message(
                fork.id,
                NewMessage {
                    role: message.role,
                    content: message.content,
                    reasoning: message.reasoning,
                    modality_id: message.modality_id,
                    tokens: message.tokens,
                },
            )?;
        }

        Ok(fork)
    }

    // -----------------------------------------------------------------------
    // Modalidades
    // -----------------------------------------------------------------------

    /// Lista las modalidades de serie y las cargadas por el usuario.
    pub fn modality_infos(&self) -> Result<Vec<ModalityInfo>> {
        let mut out: Vec<ModalityInfo> = self
            .modalities
            .all()
            .map(|modality| ModalityInfo {
                id: modality.id().to_string(),
                title: modality.title().to_string(),
                description: modality.description().to_string(),
                custom: false,
            })
            .collect();
        for modality in self.store.list_custom_modalities()? {
            out.push(ModalityInfo {
                id: modality.id,
                title: modality.title,
                description: modality.description,
                custom: true,
            });
        }
        Ok(out)
    }

    /// Busca la información de una modalidad concreta.
    pub fn modality_info(&self, id: &str) -> Option<ModalityInfo> {
        self.modalities
            .get(id)
            .map(|modality| ModalityInfo {
                id: modality.id().to_string(),
                title: modality.title().to_string(),
                description: modality.description().to_string(),
                custom: false,
            })
            .or_else(|| {
                self.store
                    .get_custom_modality(id)
                    .ok()
                    .flatten()
                    .map(|modality| ModalityInfo {
                        id: modality.id,
                        title: modality.title,
                        description: modality.description,
                        custom: true,
                    })
            })
    }

    /// Comprueba que una modalidad exista (de serie o personalizada).
    pub fn ensure_modality(&self, id: &str) -> Result<()> {
        if self.modalities.get(id).is_some()
            || self.store.get_custom_modality(id)?.is_some()
        {
            Ok(())
        } else {
            Err(anyhow!("modalidad desconocida: {id}"))
        }
    }

    fn resolve_modality(&self, id: &str) -> Result<ModalityHandle<'_>> {
        if let Some(modality) = self.modalities.get(id) {
            return Ok(ModalityHandle::Builtin(modality));
        }
        match self.store.get_custom_modality(id)? {
            Some(modality) => Ok(ModalityHandle::Custom(modality)),
            None => Err(anyhow!("modalidad desconocida: {id}")),
        }
    }

    /// Crea un método de estudio a partir de un Markdown.
    pub fn create_custom_modality(
        &self,
        markdown: &str,
        filename: Option<&str>,
        title: Option<&str>,
    ) -> Result<CustomModality> {
        let markdown = markdown.trim();
        if markdown.is_empty() {
            return Err(anyhow!("el Markdown está vacío"));
        }

        let fallback = filename
            .map(|name| {
                name.rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(name)
                    .trim_end_matches(".md")
                    .trim_end_matches(".markdown")
                    .to_string()
            })
            .filter(|value| !value.trim().is_empty());

        let heading = markdown
            .lines()
            .find_map(|line| line.trim().strip_prefix("# ").map(str::trim))
            .filter(|value| !value.is_empty())
            .map(str::to_string);

        let title = title
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or(heading)
            .or(fallback)
            .unwrap_or_else(|| "Método personalizado".to_string());

        let description = first_paragraph(markdown)
            .unwrap_or_else(|| "Método de estudio cargado desde Markdown.".to_string());
        let temperature = parse_temperature(markdown);
        let id = self.unique_modality_id(&slugify(&title));

        let now = Utc::now();
        let modality = CustomModality {
            id,
            title,
            description,
            system_prompt: markdown.to_string(),
            source_markdown: markdown.to_string(),
            temperature,
            created_at: now,
            updated_at: now,
        };
        self.store.save_custom_modality(&modality)?;
        Ok(modality)
    }

    /// Elimina un método de estudio personalizado.
    pub fn delete_custom_modality(&self, id: &str) -> Result<()> {
        Ok(self.store.delete_custom_modality(id)?)
    }

    fn unique_modality_id(&self, base: &str) -> String {
        let mut candidate = base.to_string();
        let mut suffix = 2;
        loop {
            let taken = self.modalities.get(&candidate).is_some()
                || self
                    .store
                    .get_custom_modality(&candidate)
                    .ok()
                    .flatten()
                    .is_some();
            if !taken {
                return candidate;
            }
            candidate = format!("{base}-{suffix}");
            suffix += 1;
        }
    }

    // -----------------------------------------------------------------------
    // Configuración
    // -----------------------------------------------------------------------

    /// Configuración global.
    pub fn global_settings(&self) -> Result<StudySettings> {
        Ok(self.store.get_settings("global")?.unwrap_or_default())
    }

    /// Configuración local de una sesión.
    pub fn local_settings(&self, workspace_id: WorkspaceId) -> Result<StudySettings> {
        Ok(self
            .store
            .get_settings(&settings_scope(workspace_id))?
            .unwrap_or_default())
    }

    /// Configuración efectiva: la local sobrescribe a la global campo a campo.
    pub fn effective_settings(&self, workspace_id: WorkspaceId) -> Result<StudySettings> {
        let global = self.global_settings()?;
        let local = self.local_settings(workspace_id)?;
        Ok(StudySettings::resolve(&global, &local))
    }

    /// Guarda la configuración global.
    pub fn save_global_settings(&self, settings: &StudySettings) -> Result<()> {
        Ok(self.store.set_settings("global", settings)?)
    }

    /// Guarda la configuración local de una sesión.
    pub fn save_local_settings(
        &self,
        workspace_id: WorkspaceId,
        settings: &StudySettings,
    ) -> Result<()> {
        Ok(self
            .store
            .set_settings(&settings_scope(workspace_id), settings)?)
    }

    // -----------------------------------------------------------------------
    // Envío
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Biblioteca y memoria
    // -----------------------------------------------------------------------

    /// Documentos de la biblioteca de una sesión, incluidos los desaparecidos.
    pub fn library_documents(&self, workspace_id: WorkspaceId) -> Result<Vec<DocumentEntry>> {
        Ok(self.knowledge.documents(workspace_id)?)
    }

    /// Añade o reindexa un documento en la biblioteca de una sesión.
    pub fn add_document(
        &self,
        workspace_id: WorkspaceId,
        path: &str,
        subject: Option<String>,
        tags: Vec<String>,
    ) -> Result<DocumentEntry> {
        Ok(self.knowledge.add_path(workspace_id, path, subject, tags)?)
    }

    /// Quita un documento del índice de una sesión (no borra el archivo).
    pub fn remove_document(&self, workspace_id: WorkspaceId, id: &str) -> Result<()> {
        Ok(self.knowledge.remove(workspace_id, id)?)
    }

    /// Fuerza una comprobación de rutas de la biblioteca de una sesión.
    pub fn refresh_library(&self, workspace_id: WorkspaceId) -> Result<Vec<DocumentEntry>> {
        Ok(self.knowledge.refresh(workspace_id)?)
    }

    /// Resumen y hechos de una conversación.
    pub fn session_memory(
        &self,
        session_id: SessionId,
    ) -> Result<(Option<SessionMemory>, Vec<MemoryFact>)> {
        Ok(self.memory.session_memory(session_id)?)
    }

    /// Borra la memoria de una conversación.
    pub fn clear_session_memory(&self, session_id: SessionId) -> Result<()> {
        Ok(self.memory.clear(session_id)?)
    }

    // -----------------------------------------------------------------------
    // Envío
    // -----------------------------------------------------------------------

    /// Envía un mensaje del estudiante y devuelve la respuesta del modelo.
    ///
    /// Construye la petición con la modalidad, el presupuesto de contexto, la
    /// memoria y el catálogo de la biblioteca. Si el modelo pide una herramienta,
    /// se ejecuta y se hace una segunda llamada reutilizando el mismo prefijo.
    /// Solo se guardan la pregunta y la respuesta final.
    pub async fn send(&self, session_id: SessionId, user_input: &str) -> Result<ChatResponse> {
        let session = self
            .get_session(session_id)?
            .ok_or_else(|| anyhow!("sesión no encontrada"))?;

        let settings = self.effective_settings(session.workspace_id)?;

        // Compactamos antes de construir el prompt. Si falla, seguimos con lo
        // que haya: la memoria nunca debe bloquear una respuesta.
        if let Err(error) = self.memory.compact_if_needed(session_id).await {
            eprintln!("[estudiar] no se pudo compactar la memoria: {error}");
        }

        let summary = self.store.get_session_summary(session_id)?;
        let from_seq = summary
            .as_ref()
            .map(|summary| summary.through_seq)
            .unwrap_or(0);
        let history = self
            .store
            .messages_after(session_id, from_seq, Some(300))?;
        let profile = LearnerProfile::from_session(&session);

        let modality = self.resolve_modality(&session.modality_id)?;
        let mut base = ChatRequest {
            system: Some(modality.as_ref().system_prompt(&profile)),
            messages: Vec::new(),
            temperature: modality.as_ref().temperature(),
            max_tokens: None,
        };
        apply_settings(&mut base, &settings);
        let base_system = base.system.take().unwrap_or_default();

        let memory_block = self
            .memory
            .prompt_block(session_id, session.subject.as_deref())
            .unwrap_or_else(|error| {
                eprintln!("[estudiar] no se pudo leer la memoria: {error}");
                String::new()
            });
        let library_block = self.library_block(session.workspace_id);

        let history_turns: Vec<ChatTurn> = history
            .iter()
            .filter(|message| message.role != Role::System)
            .map(|message| {
                // Mensajes antiguos guardados con la respuesta dentro del
                // razonamiento: al modelo se le envía el texto visible.
                let (content, _) =
                    reconcile_reasoning(&message.content, message.reasoning.as_deref());
                ChatTurn {
                    role: message.role,
                    content,
                }
            })
            .collect();

        let tool_block = self.tools.system_block();
        let built = self.builder.build(BuildInput {
            tool_block: &tool_block,
            base_system: &base_system,
            library_block: &library_block,
            memory_block: &memory_block,
            history: &history_turns,
            user_input,
            temperature: base.temperature,
            max_tokens: base.max_tokens,
            budget: &self.budget,
        });

        let response = self.run_agent(built.request, &session).await?;

        self.store
            .append_message(session_id, NewMessage::user(user_input))?;
        self.store.append_message(
            session_id,
            NewMessage::assistant_with_reasoning(
                response.content.clone(),
                response.reasoning.clone(),
                Some(session.modality_id.clone()),
                response
                    .usage
                    .as_ref()
                    .and_then(|usage| usage.completion_tokens),
            ),
        )?;

        Ok(response)
    }

    fn library_block(&self, workspace_id: WorkspaceId) -> String {
        let documents = match self.knowledge.documents(workspace_id) {
            Ok(documents) => documents,
            Err(error) => {
                eprintln!("[estudiar] no se pudo leer la biblioteca: {error}");
                return String::new();
            }
        };
        let mut active: Vec<&DocumentEntry> = documents
            .iter()
            .filter(|document| document.status == estudiar_core::DocumentStatus::Active)
            .collect();
        if active.is_empty() {
            return String::new();
        }
        active.sort_by(|left, right| {
            left.subject
                .as_deref()
                .unwrap_or("")
                .cmp(right.subject.as_deref().unwrap_or(""))
                .then_with(|| left.title.cmp(&right.title))
        });

        let mut block = String::from(
            "<library>\nDocumentos disponibles (catálogo parcial; puedes buscar en todos):\n",
        );
        for document in active.iter().take(200) {
            let summary = document.summary.trim();
            if summary.is_empty() {
                block.push_str(&format!("- {}\n", document.title));
            } else {
                block.push_str(&format!("- {} — {}\n", document.title, summary));
            }
        }
        if active.len() > 200 {
            block.push_str("- … y más documentos; usa [H:RAG] para buscarlos.\n");
        }
        block.push_str("</library>");
        block
    }

    async fn run_agent(&self, request: ChatRequest, session: &Session) -> Result<ChatResponse> {
        let mut request = request;
        // Evita ejecutar dos veces la misma llamada en un turno. Los modelos a
        // veces repiten la herramienta cuando el resultado no les basta.
        let mut executed_calls: HashSet<(String, String)> = HashSet::new();

        for round in 0..=self.max_tool_rounds {
            let response = self.llm.chat(request.clone()).await?;
            let is_known = |id: &str| self.tools.get(id).is_some();
            match self.parser.parse_with(&response.content, Some(&is_known)) {
                ParsedOutput::Final(content) => {
                    // Defensa adicional para proveedores que dejan la respuesta
                    // dentro de `reasoning` y el contenido vacío.
                    let (content, reasoning) =
                        reconcile_reasoning(&content, response.reasoning.as_deref());
                    let mut response = response;
                    response.content = content;
                    response.reasoning = reasoning;
                    return Ok(response);
                }
                ParsedOutput::Calls(calls) => {
                    if round >= self.max_tool_rounds {
                        return self.force_final(request, response).await;
                    }

                    let context = ToolContext {
                        workspace_id: session.workspace_id,
                        session_id: session.id,
                        subject: session.subject.clone(),
                    };

                    let mut executed: Vec<(String, ToolOutput, bool)> = Vec::new();
                    let mut problems: Vec<String> = Vec::new();

                    for call in calls.iter().take(4) {
                        let Some(tool) = self.tools.get(&call.id) else {
                            problems.push(format!(
                                "La herramienta «{}» no existe. Usa solo un ID del catálogo.",
                                call.id
                            ));
                            continue;
                        };

                        let canonical = tool.id().to_string();
                        let payload = call.payload.trim();
                        if payload.is_empty() {
                            problems.push(format!(
                                "La llamada a «{}» no incluye una consulta. \
                                 Escribe [H:{}] seguido del texto a buscar.",
                                canonical,
                                canonical.to_ascii_uppercase()
                            ));
                            continue;
                        }
                        if !executed_calls.insert((canonical.clone(), payload.to_string())) {
                            problems.push(format!(
                                "Ya ejecutaste [H:{}] con «{}» en este turno. \
                                 Usa el resultado anterior en lugar de repetir la llamada.",
                                canonical.to_ascii_uppercase(),
                                payload
                            ));
                            continue;
                        }

                        let output = tool.execute(payload, &context).await.unwrap_or_else(|error| {
                            ToolOutput::error(format!("La herramienta falló: {error}"))
                        });

                        let _ = self.store.record_tool_use(&canonical);
                        eprintln!(
                            "[estudiar] herramienta {} · {} · {} tokens",
                            canonical,
                            output.status.as_str(),
                            output.tokens
                        );

                        let hot = self.tools.hot_ids().iter().any(|id| id == &canonical);
                        executed.push((canonical, output, hot));
                    }

                    if executed.is_empty() {
                        request.messages.push(ChatTurn {
                            role: Role::Assistant,
                            content: response.content.clone(),
                        });
                        request.messages.push(ChatTurn {
                            role: Role::User,
                            content: self.tool_problem_message(
                                "No se ejecutó ninguna herramienta. Corrige la llamada:",
                                &problems,
                            ),
                        });
                        continue;
                    }

                    let mut message = String::new();
                    if !problems.is_empty() {
                        message.push_str("Avisos sobre llamadas descartadas:\n");
                        for problem in &problems {
                            message.push_str("- ");
                            message.push_str(problem);
                            message.push('\n');
                        }
                        message.push('\n');
                        message.push_str(&self.tools.format_hint());
                        message.push_str("\n\n");
                    }

                    for (id, output, hot) in &executed {
                        if !hot {
                            message.push_str("<tool_spec>\n");
                            message.push_str(
                                self.tools
                                    .get(id)
                                    .map(|tool| tool.spec().trim().to_string())
                                    .unwrap_or_default()
                                    .as_str(),
                            );
                            message.push_str("\n</tool_spec>\n");
                        }
                        message.push_str(&format!(
                            "<tool_result tool=\"{}\" status=\"{}\">\n{}\n</tool_result>\n\n",
                            id,
                            output.status.as_str(),
                            output.content.trim()
                        ));
                    }
                    message.push_str(
                        "Usa el resultado si es relevante. Si todavía te falta información, \
                         puedes llamar a otra herramienta en una línea [H:ID] consulta; si ya \
                         tienes suficiente, responde al estudiante. Cita con [doc:ID] cuando \
                         uses un fragmento y con la URL cuando uses un resultado web. Si no hay \
                         datos suficientes, dilo; no inventes. No menciones el protocolo de \
                         herramientas ni la sintaxis [H:...].",
                    );

                    request.messages.push(ChatTurn {
                        role: Role::Assistant,
                        content: response.content.clone(),
                    });
                    request.messages.push(ChatTurn {
                        role: Role::User,
                        content: message,
                    });
                }
                ParsedOutput::Malformed { raw, reason } => {
                    if round >= self.max_tool_rounds {
                        let mut response = response;
                        response.content = raw;
                        return Ok(response);
                    }
                    request.messages.push(ChatTurn {
                        role: Role::Assistant,
                        content: raw,
                    });
                    request.messages.push(ChatTurn {
                        role: Role::User,
                        content: format!(
                            "La llamada no se pudo interpretar ({reason}).\n{}",
                            self.tools.format_hint()
                        ),
                    });
                }
            }
        }

        Err(anyhow!("no se pudo obtener una respuesta final del modelo"))
    }

    fn tool_problem_message(&self, intro: &str, problems: &[String]) -> String {
        let mut message = String::from(intro);
        message.push('\n');
        if problems.is_empty() {
            message.push_str("- La llamada no contiene una herramienta válida.\n");
        } else {
            for problem in problems {
                message.push_str("- ");
                message.push_str(problem);
                message.push('\n');
            }
        }
        message.push('\n');
        message.push_str(&self.tools.format_hint());
        message
    }

    async fn force_final(
        &self,
        mut request: ChatRequest,
        previous: ChatResponse,
    ) -> Result<ChatResponse> {
        request.messages.push(ChatTurn {
            role: Role::Assistant,
            content: previous.content,
        });
        request.messages.push(ChatTurn {
            role: Role::User,
            content: "Has alcanzado el límite de herramientas. Responde ahora al estudiante \
                      sin llamar a ninguna herramienta."
                .into(),
        });
        let response = self.llm.chat(request).await?;
        let is_known = |id: &str| self.tools.get(id).is_some();
        match self.parser.parse_with(&response.content, Some(&is_known)) {
            ParsedOutput::Final(content) => {
                let (content, reasoning) =
                    reconcile_reasoning(&content, response.reasoning.as_deref());
                let mut response = response;
                response.content = content;
                response.reasoning = reasoning;
                Ok(response)
            }
            _ => Ok(ChatResponse {
                content: "No pude completar la respuesta dentro del límite de herramientas. \
                          Inténtalo de nuevo o reformula la pregunta."
                    .into(),
                reasoning: response.reasoning,
                model: response.model,
                usage: response.usage,
            }),
        }
    }
}

fn settings_scope(workspace_id: WorkspaceId) -> String {
    format!("session:{workspace_id}")
}

/// Añade la configuración del usuario al prompt de sistema y a los parámetros.
fn apply_settings(request: &mut ChatRequest, settings: &StudySettings) {
    let mut blocks: Vec<String> = Vec::new();

    if !settings.behavior_prompt.trim().is_empty() {
        blocks.push(format!(
            "## Cómo quiero que respondas\n{}",
            settings.behavior_prompt.trim()
        ));
    }
    if !settings.response_style.trim().is_empty() {
        blocks.push(format!(
            "## Estilo de respuesta\n{}",
            settings.response_style.trim()
        ));
    }
    if !settings.response_language.trim().is_empty() {
        blocks.push(format!(
            "## Idioma de respuesta\nResponde preferentemente en {}.",
            settings.response_language.trim()
        ));
    }
    if !settings.learner_profile_markdown.trim().is_empty() {
        blocks.push(format!(
            "## Perfil del estudiante (Markdown)\n{}",
            settings.learner_profile_markdown.trim()
        ));
    }

    if !blocks.is_empty() {
        let mut system = request.system.take().unwrap_or_default();
        if !system.trim().is_empty() {
            system.push_str("\n\n");
        }
        system.push_str(&blocks.join("\n\n"));
        request.system = Some(system);
    }

    if let Some(temperature) = settings.temperature {
        request.temperature = temperature.clamp(0.0, 2.0);
    }
    if let Some(max_tokens) = settings.max_tokens {
        request.max_tokens = Some(max_tokens.max(1));
    }
}

fn first_paragraph(markdown: &str) -> Option<String> {
    let mut paragraph = String::new();
    for line in markdown.lines() {
        let line = line.trim();
        if line.is_empty() {
            if !paragraph.is_empty() {
                break;
            }
            continue;
        }
        if line.starts_with('#')
            || line.starts_with("```")
            || line.starts_with('>')
            || line.starts_with('-')
            || line.starts_with('*')
        {
            if !paragraph.is_empty() {
                break;
            }
            continue;
        }
        if !paragraph.is_empty() {
            paragraph.push(' ');
        }
        paragraph.push_str(line);
        if paragraph.chars().count() > 180 {
            break;
        }
    }
    let paragraph = paragraph.trim();
    if paragraph.is_empty() {
        None
    } else {
        Some(paragraph.chars().take(180).collect())
    }
}

fn parse_temperature(markdown: &str) -> Option<f32> {
    for line in markdown.lines().take(40) {
        let line = line.trim().trim_start_matches(['-', '*', '>']).trim();
        let lower = line.to_ascii_lowercase();
        for prefix in ["temperatura:", "temperature:"] {
            if let Some(value) = lower.strip_prefix(prefix) {
                let raw = value.trim();
                if let Ok(parsed) = raw.parse::<f32>() {
                    return Some(parsed.clamp(0.0, 2.0));
                }
            }
        }
    }
    None
}

fn slugify(value: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for original in value.chars() {
        let lower = original.to_ascii_lowercase();
        let mapped = match lower {
            'a'..='z' | '0'..='9' => Some(lower),
            'á' | 'à' | 'ä' | 'â' => Some('a'),
            'é' | 'è' | 'ë' | 'ê' => Some('e'),
            'í' | 'ì' | 'ï' | 'î' => Some('i'),
            'ó' | 'ò' | 'ö' | 'ô' => Some('o'),
            'ú' | 'ù' | 'ü' | 'û' => Some('u'),
            'ñ' => Some('n'),
            'ç' => Some('c'),
            _ => None,
        };
        match mapped {
            Some(character) => {
                out.push(character);
                last_dash = false;
            }
            None => {
                if !out.is_empty() && !last_dash {
                    out.push('-');
                    last_dash = true;
                }
            }
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "metodo".to_string()
    } else {
        out.chars().take(60).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use async_trait::async_trait;
    use estudiar_core::{EncryptionKey, LlmError, Tool, ToolError, Usage};
    use estudiar_llm::MockProvider;
    use estudiar_rag::EmptyKnowledge;
    use estudiar_store_sqlite::SqliteChatStore;

    struct ScriptedLlm {
        responses: Mutex<VecDeque<String>>,
        requests: Mutex<Vec<ChatRequest>>,
    }

    impl ScriptedLlm {
        fn new(responses: Vec<String>) -> Self {
            Self {
                responses: Mutex::new(responses.into()),
                requests: Mutex::new(Vec::new()),
            }
        }

        fn requests(&self) -> Vec<ChatRequest> {
            self.requests.lock().unwrap().clone()
        }
    }

    #[async_trait]
    impl LlmProvider for ScriptedLlm {
        fn id(&self) -> &str {
            "scripted"
        }

        fn model(&self) -> &str {
            "scripted"
        }

        async fn chat(&self, request: ChatRequest) -> Result<ChatResponse, LlmError> {
            self.requests.lock().unwrap().push(request);
            let content = self
                .responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| "Sin respuesta.".into());
            Ok(ChatResponse {
                content,
                reasoning: None,
                model: "scripted".into(),
                usage: Some(Usage::default()),
            })
        }
    }

    struct EchoTool;

    #[async_trait]
    impl Tool for EchoTool {
        fn id(&self) -> &str {
            "echo"
        }

        fn description(&self) -> &str {
            "devuelve el argumento"
        }

        fn spec(&self) -> &str {
            "Especificación de echo: devuelve el argumento."
        }

        fn always_hot(&self) -> bool {
            true
        }

        async fn execute(
            &self,
            payload: &str,
            _ctx: &ToolContext,
        ) -> Result<ToolOutput, ToolError> {
            Ok(ToolOutput::ok(
                format!("resultado de echo: {payload}"),
                Vec::new(),
                8,
            ))
        }
    }

    fn scripted_engine(
        responses: Vec<String>,
        tools: Arc<ToolRegistry>,
        rounds: usize,
    ) -> (ChatEngine, Arc<ScriptedLlm>) {
        let key = EncryptionKey::from_bytes([2u8; 32]);
        let store = SqliteChatStore::open_in_memory(&key).expect("base en memoria");
        let llm = Arc::new(ScriptedLlm::new(responses));
        let engine = ChatEngine::with_services(
            Arc::new(store),
            llm.clone(),
            Arc::new(estudiar_modalities::default_registry()),
            Arc::new(EmptyKnowledge),
            tools,
            ContextBudget::default(),
            rounds,
        );
        (engine, llm)
    }

    fn engine() -> ChatEngine {
        let key = EncryptionKey::from_bytes([1u8; 32]);
        let store = SqliteChatStore::open_in_memory(&key).expect("base en memoria");
        ChatEngine::new(
            Arc::new(store),
            Arc::new(MockProvider::new()),
            Arc::new(estudiar_modalities::default_registry()),
        )
    }

    #[tokio::test]
    async fn flujo_completo_con_proveedor_simulado() {
        let engine = engine();
        let session = engine
            .start_session(
                "pedagogia",
                Some("borrowing en Rust".into()),
                LearnerLevel::Beginner,
                None,
            )
            .unwrap();

        // La modalidad deja un saludo inicial del asistente.
        assert_eq!(engine.history(session.id).unwrap().len(), 1);

        let response = engine
            .send(session.id, "Necesito entender el borrowing")
            .await
            .unwrap();
        assert!(!response.content.is_empty());

        let history = engine.history(session.id).unwrap();
        assert_eq!(history.len(), 3); // saludo + pregunta + respuesta
        assert_eq!(history[1].role, Role::User);
        assert_eq!(history[2].role, Role::Assistant);
    }

    #[test]
    fn fork_conserva_historial_y_se_agrupa_bajo_el_principal() {
        let engine = engine();
        let session = engine
            .start_session("pedagogia", None, LearnerLevel::Intermediate, None)
            .unwrap();
        // El saludo es el primer mensaje; se cita para cortar ahí.
        let messages = engine.history(session.id).unwrap();
        let quote_id = messages[0].id;

        let fork = engine
            .fork_session(session.id, Some(quote_id), "fragmento citado", None)
            .unwrap();
        assert_eq!(fork.parent_session_id, Some(session.id));
        assert_eq!(engine.history(fork.id).unwrap().len(), 1);
        assert_eq!(engine.history(session.id).unwrap().len(), 1);

        let family = engine.session_family(fork.id).unwrap();
        assert_eq!(family.len(), 2);
        assert_eq!(family[0].id, session.id);
        assert_eq!(family[1].id, fork.id);
    }

    #[test]
    fn configuracion_local_gana_y_force_permite_vaciar() {
        let engine = engine();
        let workspace = engine.default_workspace().unwrap();
        let global = StudySettings {
            behavior_prompt: "global".into(),
            response_style: "detallado".into(),
            ..StudySettings::default()
        };
        engine.save_global_settings(&global).unwrap();

        let local = StudySettings {
            behavior_prompt: "local".into(),
            ..StudySettings::default()
        };
        engine.save_local_settings(workspace.id, &local).unwrap();
        let effective = engine.effective_settings(workspace.id).unwrap();
        assert_eq!(effective.behavior_prompt, "local");
        assert_eq!(effective.response_style, "detallado");

        let forced = StudySettings {
            force: estudiar_core::ForceFlags {
                behavior_prompt: true,
                ..Default::default()
            },
            ..StudySettings::default()
        };
        engine.save_local_settings(workspace.id, &forced).unwrap();
        let effective = engine.effective_settings(workspace.id).unwrap();
        assert_eq!(effective.behavior_prompt, "");
        assert_eq!(effective.response_style, "detallado");
    }

    #[test]
    fn carga_un_metodo_desde_markdown() {
        let engine = engine();
        let modality = engine
            .create_custom_modality(
                "# Método de debate\n\nArgumenta y rebate.\n\nTemperatura: 0.4",
                Some("debate.md"),
                None,
            )
            .unwrap();
        assert_eq!(modality.title, "Método de debate");
        assert_eq!(modality.id, "metodo-de-debate");
        assert_eq!(modality.temperature, Some(0.4));
        assert!(engine.modality_infos().unwrap().iter().any(|info| info.custom));
    }

    #[tokio::test]
    async fn ejecuta_herramienta_y_reutiliza_el_prefijo() {
        let tools = Arc::new(ToolRegistry::new(vec![Arc::new(EchoTool)], 3));
        let (engine, llm) = scripted_engine(
            vec!["[H:ECHO] hola".into(), "Respuesta final con el dato.".into()],
            tools,
            2,
        );
        let session = engine
            .start_session("pedagogia", Some("pruebas".into()), LearnerLevel::Intermediate, None)
            .unwrap();

        let response = engine.send(session.id, "busca algo").await.unwrap();
        assert_eq!(response.content, "Respuesta final con el dato.");

        let requests = llm.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].system, requests[1].system);
        for (first, second) in requests[0].messages.iter().zip(requests[1].messages.iter()) {
            assert_eq!(first.role, second.role);
            assert_eq!(first.content, second.content);
        }
        assert!(requests[1]
            .messages
            .iter()
            .any(|turn| turn.content.contains("<tool_result")));
        assert!(requests[1]
            .messages
            .iter()
            .any(|turn| turn.content.contains("resultado de echo: hola")));

        let history = engine.history(session.id).unwrap();
        assert_eq!(history.last().unwrap().content, "Respuesta final con el dato.");
        assert!(!history
            .iter()
            .any(|message| message.content.contains("[H:ECHO]")));
    }

    struct ColdTool;

    #[async_trait]
    impl Tool for ColdTool {
        fn id(&self) -> &str {
            "cold"
        }

        fn description(&self) -> &str {
            "herramienta fría"
        }

        fn spec(&self) -> &str {
            "SPEC SECRETA DE LA HERRAMIENTA FRÍA"
        }

        async fn execute(
            &self,
            payload: &str,
            _ctx: &ToolContext,
        ) -> Result<ToolOutput, ToolError> {
            Ok(ToolOutput::ok(
                format!("resultado frío: {payload}"),
                Vec::new(),
                8,
            ))
        }
    }

    #[tokio::test]
    async fn inyecta_la_spec_de_una_herramienta_fria_en_la_segunda_llamada() {
        let tools = Arc::new(ToolRegistry::new_with_hot(
            vec![Arc::new(EchoTool), Arc::new(ColdTool)],
            1,
            &[],
        ));
        let (engine, llm) = scripted_engine(
            vec!["[H:COLD] hola".into(), "Respuesta final.".into()],
            tools,
            2,
        );
        let session = engine
            .start_session("pedagogia", None, LearnerLevel::Intermediate, None)
            .unwrap();
        engine.send(session.id, "prueba").await.unwrap();
        let requests = llm.requests();
        assert_eq!(requests.len(), 2);
        let tool_result = requests[1]
            .messages
            .iter()
            .find(|turn| turn.content.contains("<tool_result"))
            .unwrap();
        assert!(tool_result.content.contains("<tool_spec>"));
        assert!(tool_result.content.contains("SPEC SECRETA"));
    }

    #[tokio::test]
    async fn corrige_herramienta_desconocida_sin_persistir_la_llamada() {
        let tools = Arc::new(ToolRegistry::new(vec![Arc::new(EchoTool)], 3));
        let (engine, llm) = scripted_engine(
            vec!["[H:NOEXISTE] x".into(), "Respuesta corregida.".into()],
            tools,
            2,
        );
        let session = engine
            .start_session("pedagogia", None, LearnerLevel::Intermediate, None)
            .unwrap();
        let response = engine.send(session.id, "prueba").await.unwrap();
        assert_eq!(response.content, "Respuesta corregida.");
        let requests = llm.requests();
        assert_eq!(requests.len(), 2);
        assert!(requests[1]
            .messages
            .last()
            .unwrap()
            .content
            .contains("no existe"));
    }

    #[tokio::test]
    async fn encadena_varias_rondas_hasta_la_respuesta_final() {
        let tools = Arc::new(ToolRegistry::new(vec![Arc::new(EchoTool)], 3));
        let (engine, llm) = scripted_engine(
            vec![
                "[H:ECHO] uno".into(),
                "[H:ECHO] dos".into(),
                "[H:ECHO] tres".into(),
                "Respuesta final tras tres herramientas.".into(),
            ],
            tools,
            8,
        );
        let session = engine
            .start_session("pedagogia", None, LearnerLevel::Intermediate, None)
            .unwrap();

        let response = engine.send(session.id, "prueba").await.unwrap();
        assert_eq!(response.content, "Respuesta final tras tres herramientas.");
        assert_eq!(llm.requests().len(), 4);
    }

    #[tokio::test]
    async fn respeta_el_limite_de_rondas() {
        let tools = Arc::new(ToolRegistry::new(vec![Arc::new(EchoTool)], 3));
        let (engine, llm) = scripted_engine(
            vec![
                "[H:ECHO] uno".into(),
                "[H:ECHO] dos".into(),
                "Respuesta forzada.".into(),
            ],
            tools,
            1,
        );
        let session = engine
            .start_session("pedagogia", None, LearnerLevel::Intermediate, None)
            .unwrap();
        let response = engine.send(session.id, "prueba").await.unwrap();
        assert_eq!(response.content, "Respuesta forzada.");
        assert_eq!(llm.requests().len(), 3);
    }

    #[tokio::test]
    async fn rag_end_to_end_inyecta_fragmentos() {
        let directory = std::env::temp_dir().join(format!(
            "estudiar-engine-rag-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join("calculo.md");
        std::fs::write(
            &file,
            "# Cálculo\n\n## Derivadas\n\nLa regla de la cadena sirve para derivar composiciones.",
        )
        .unwrap();

        let manager = Arc::new(
            estudiar_rag::LibraryManager::open(directory.join("library"), None).unwrap(),
        );
        let knowledge: Arc<dyn KnowledgeBase> = manager.clone();
        let tools = Arc::new(ToolRegistry::new(
            vec![Arc::new(estudiar_tools::RagTool::new(knowledge))],
            3,
        ));
        let (engine, llm) = scripted_engine(
            vec![
                "[H:RAG] regla de la cadena".into(),
                "La regla de la cadena permite derivar composiciones.".into(),
            ],
            tools,
            2,
        );
        let session = engine
            .start_session("pedagogia", Some("cálculo".into()), LearnerLevel::Intermediate, None)
            .unwrap();
        manager
            .add_path(
                session.workspace_id,
                file.to_str().unwrap(),
                None,
                Vec::new(),
            )
            .unwrap();
        let response = engine.send(session.id, "¿Qué dice mis apuntes?").await.unwrap();
        assert!(response.content.contains("regla de la cadena"));
        let requests = llm.requests();
        assert_eq!(requests.len(), 2);
        let tool_result = requests[1]
            .messages
            .iter()
            .find(|turn| turn.content.contains("<tool_result"))
            .unwrap();
        assert!(tool_result.content.contains("La regla de la cadena sirve"));

        let _ = std::fs::remove_dir_all(&directory);
    }

    #[tokio::test]
    async fn corrige_llamada_malformada() {
        let tools = Arc::new(ToolRegistry::new(vec![Arc::new(EchoTool)], 3));
        let (engine, llm) = scripted_engine(
            vec!["[H:ECHO".into(), "Respuesta final.".into()],
            tools,
            2,
        );
        let session = engine
            .start_session("pedagogia", None, LearnerLevel::Intermediate, None)
            .unwrap();
        let response = engine.send(session.id, "prueba").await.unwrap();
        assert_eq!(response.content, "Respuesta final.");
        let requests = llm.requests();
        assert!(requests[1]
            .messages
            .last()
            .unwrap()
            .content
            .contains("no se pudo interpretar"));
        assert!(requests[1]
            .messages
            .last()
            .unwrap()
            .content
            .contains("Formato exacto: [H:ID] consulta"));
    }

    #[tokio::test]
    async fn ejecuta_varias_llamadas_en_un_turno() {
        let tools = Arc::new(ToolRegistry::new(vec![Arc::new(EchoTool)], 3));
        let (engine, llm) = scripted_engine(
            vec![
                "[H:ECHO] uno\n[H:ECHO] dos".into(),
                "Respuesta final.".into(),
            ],
            tools,
            2,
        );
        let session = engine
            .start_session("pedagogia", None, LearnerLevel::Intermediate, None)
            .unwrap();
        let response = engine.send(session.id, "prueba").await.unwrap();
        assert_eq!(response.content, "Respuesta final.");

        let requests = llm.requests();
        assert_eq!(requests.len(), 2);
        let tool_message = requests[1]
            .messages
            .iter()
            .find(|turn| turn.content.contains("<tool_result"))
            .unwrap();
        assert!(tool_message.content.contains("resultado de echo: uno"));
        assert!(tool_message.content.contains("resultado de echo: dos"));
    }

    #[tokio::test]
    async fn tolera_una_frase_antes_de_la_llamada() {
        let tools = Arc::new(ToolRegistry::new(vec![Arc::new(EchoTool)], 3));
        let (engine, llm) = scripted_engine(
            vec![
                "Voy a consultar la herramienta.\n[H:ECHO] hola".into(),
                "Respuesta final.".into(),
            ],
            tools,
            2,
        );
        let session = engine
            .start_session("pedagogia", None, LearnerLevel::Intermediate, None)
            .unwrap();
        engine.send(session.id, "prueba").await.unwrap();
        let requests = llm.requests();
        assert_eq!(requests.len(), 2);
        assert!(requests[1]
            .messages
            .iter()
            .any(|turn| turn.content.contains("resultado de echo: hola")));
    }

    #[tokio::test]
    async fn no_repite_la_misma_llamada_y_pide_la_respuesta() {
        let tools = Arc::new(ToolRegistry::new(vec![Arc::new(EchoTool)], 3));
        let (engine, llm) = scripted_engine(
            vec![
                "[H:ECHO] hola".into(),
                "[H:ECHO] hola".into(),
                "Respuesta final.".into(),
            ],
            tools,
            2,
        );
        let session = engine
            .start_session("pedagogia", None, LearnerLevel::Intermediate, None)
            .unwrap();
        let response = engine.send(session.id, "prueba").await.unwrap();
        assert_eq!(response.content, "Respuesta final.");

        let requests = llm.requests();
        assert_eq!(requests.len(), 3);
        assert!(requests[2]
            .messages
            .last()
            .unwrap()
            .content
            .contains("Ya ejecutaste"));
        // Solo se ejecutó una vez: el segundo turno no contiene un resultado nuevo.
        assert_eq!(
            requests[2]
                .messages
                .iter()
                .filter(|turn| turn.content.contains("resultado de echo: hola"))
                .count(),
            1
        );
    }

    struct AliasTool;

    #[async_trait]
    impl Tool for AliasTool {
        fn id(&self) -> &str {
            "rag"
        }

        fn description(&self) -> &str {
            "herramienta con alias"
        }

        fn spec(&self) -> &str {
            "Especificación con alias."
        }

        fn aliases(&self) -> &[&'static str] {
            &["buscar", "search"]
        }

        async fn execute(
            &self,
            payload: &str,
            _ctx: &ToolContext,
        ) -> Result<ToolOutput, ToolError> {
            Ok(ToolOutput::ok(
                format!("resultado canónico: {payload}"),
                Vec::new(),
                8,
            ))
        }
    }

    #[tokio::test]
    async fn resuelve_alias_de_herramienta_y_usa_el_id_canonico() {
        let tools = Arc::new(ToolRegistry::new(vec![Arc::new(AliasTool)], 3));
        let (engine, llm) = scripted_engine(
            vec!["[H:BUSCAR] derivadas".into(), "Respuesta final.".into()],
            tools,
            2,
        );
        let session = engine
            .start_session("pedagogia", None, LearnerLevel::Intermediate, None)
            .unwrap();
        engine.send(session.id, "prueba").await.unwrap();

        let requests = llm.requests();
        let tool_message = requests[1]
            .messages
            .iter()
            .find(|turn| turn.content.contains("<tool_result"))
            .unwrap();
        assert!(tool_message.content.contains("tool=\"rag\""));
        assert!(tool_message.content.contains("resultado canónico: derivadas"));
    }

    #[tokio::test]
    async fn un_ejemplo_json_de_herramienta_desconocida_es_una_respuesta_final() {
        let tools = Arc::new(ToolRegistry::new(vec![Arc::new(EchoTool)], 3));
        let example = r#"{"name":"get_weather","arguments":{"location":"Madrid"}}"#;
        let (engine, llm) = scripted_engine(vec![example.into()], tools, 2);
        let session = engine
            .start_session("pedagogia", None, LearnerLevel::Intermediate, None)
            .unwrap();

        let response = engine.send(session.id, "prueba").await.unwrap();
        assert_eq!(response.content, example);
        assert_eq!(llm.requests().len(), 1);
    }

    #[tokio::test]
    async fn un_mensaje_con_razonamiento_y_sin_respuesta_se_muestra_como_respuesta() {
        struct ReasoningOnlyLlm;

        #[async_trait]
        impl LlmProvider for ReasoningOnlyLlm {
            fn id(&self) -> &str {
                "reasoning-only"
            }

            fn model(&self) -> &str {
                "reasoning-only"
            }

            async fn chat(&self, _request: ChatRequest) -> Result<ChatResponse, LlmError> {
                Ok(ChatResponse {
                    content: String::new(),
                    reasoning: Some("La derivada de x² es 2x.".into()),
                    model: "reasoning-only".into(),
                    usage: Some(Usage::default()),
                })
            }
        }

        let key = EncryptionKey::from_bytes([3u8; 32]);
        let store = SqliteChatStore::open_in_memory(&key).expect("base en memoria");
        let engine = ChatEngine::with_services(
            Arc::new(store),
            Arc::new(ReasoningOnlyLlm),
            Arc::new(estudiar_modalities::default_registry()),
            Arc::new(EmptyKnowledge),
            Arc::new(ToolRegistry::empty()),
            ContextBudget::default(),
            2,
        );
        let session = engine
            .start_session("pedagogia", None, LearnerLevel::Intermediate, None)
            .unwrap();
        let response = engine.send(session.id, "prueba").await.unwrap();
        assert_eq!(response.content, "La derivada de x² es 2x.");
        assert_eq!(response.reasoning, None);
    }
}
