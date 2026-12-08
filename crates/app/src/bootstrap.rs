//! Construcción del motor a partir de la configuración y una frase de paso.
//!
//! Lo usan tanto la interfaz web como la de terminal. Así el desbloqueo, la
//! derivación de la clave y la composición de módulos viven en un solo sitio.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};

use estudiar_context::ContextBudget;
use estudiar_core::{KeyDerivation, KnowledgeBase, LlmProvider, SaltStore, Store};
use estudiar_crypto::{Argon2KeyDerivation, FileSaltStore};
use estudiar_rag::LibraryManager;
use estudiar_store_sqlite::SqliteChatStore;
use estudiar_tools::{RagTool, RecallTool, ToolRegistry, WebSearchTool};

use crate::config::AppConfig;
use crate::engine::ChatEngine;

/// Deriva la clave, abre la base cifrada y conecta persistencia, proveedor,
/// modalidades, memoria y biblioteca documental.
pub fn build_engine(config: &AppConfig, passphrase: &str) -> Result<ChatEngine> {
    let salt_store = FileSaltStore::new(config.salt_path.clone());
    let salt = salt_store
        .load_or_create()
        .context("no se pudo obtener la sal de cifrado")?;
    let key = Argon2KeyDerivation::new()
        .derive_key(passphrase, &salt)
        .context("no se pudo derivar la clave de cifrado")?;

    let store: Arc<dyn Store> = Arc::new(SqliteChatStore::open(&config.db_path, &key).with_context(
        || format!("no se pudo abrir la base cifrada en {}", config.db_path.display()),
    )?);

    let llm: Arc<dyn LlmProvider> = Arc::from(config.build_provider()?);
    let modalities = Arc::new(estudiar_modalities::default_registry());

    let default_workspace = store
        .list_workspaces()
        .ok()
        .and_then(|workspaces| workspaces.first().map(|workspace| workspace.id));
    let library = Arc::new(LibraryManager::open(
        &config.library_dir,
        default_workspace,
    )
    .with_context(|| {
        format!(
            "no se pudo abrir la biblioteca en {}",
            config.library_dir.display()
        )
    })?);
    library.spawn_watcher(Duration::from_secs(15));
    let knowledge: Arc<dyn KnowledgeBase> = library;

    let preferred = store.top_tools(3).unwrap_or_default();
    let tools = Arc::new(ToolRegistry::new_with_hot(
        vec![
            Arc::new(RagTool::new(knowledge.clone())),
            Arc::new(WebSearchTool::new()),
            Arc::new(RecallTool::new(store.clone())),
        ],
        3,
        &preferred,
    ));

    let total = config.context_tokens.max(4_000);
    let budget = ContextBudget {
        total_tokens: total,
        output_tokens: config.output_tokens,
        system_tokens: (total / 4).clamp(2_500, 8_000),
        history_tokens: (total / 3).clamp(2_000, 24_000),
        memory_tokens: (total / 20).clamp(600, 3_000),
        catalog_tokens: (total / 25).clamp(500, 3_000),
        ..ContextBudget::default()
    };

    Ok(ChatEngine::with_services(
        store,
        llm,
        modalities,
        knowledge,
        tools,
        budget,
        config.tool_rounds,
    ))
}
