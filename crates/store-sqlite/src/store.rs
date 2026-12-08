//! Implementación concreta del almacén sobre SQLCipher.

use std::path::Path;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use estudiar_core::{
    ChatStore, CustomModality, EncryptionKey, FactKind, LearnerLevel, MemoryFact, MemoryStore,
    Message, MessageId, NewMessage, NewSession, NewWorkspace, Role, Session, SessionId,
    SessionMemory, SessionSummary, StoreError, StudySettings, ToolUsageStore, Workspace,
    WorkspaceId, WorkspaceSummary,
};

/// Identificador estable de la sesión que se crea al migrar bases antiguas.
const DEFAULT_WORKSPACE_ID: &str = "00000000-0000-0000-0000-000000000001";

/// Esquema inicial de la base de datos.
const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS workspaces (
    id           TEXT PRIMARY KEY,
    title        TEXT NOT NULL,
    description  TEXT,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
    id                   TEXT PRIMARY KEY,
    workspace_id         TEXT REFERENCES workspaces(id) ON DELETE CASCADE,
    parent_session_id    TEXT REFERENCES sessions(id) ON DELETE CASCADE,
    fork_from_message_id TEXT,
    fork_quote           TEXT,
    title                TEXT NOT NULL,
    modality_id          TEXT NOT NULL,
    subject              TEXT,
    level                TEXT NOT NULL,
    created_at           TEXT NOT NULL,
    updated_at           TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS messages (
    id           TEXT PRIMARY KEY,
    session_id   TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    role         TEXT NOT NULL,
    content      TEXT NOT NULL,
    reasoning    TEXT,
    modality_id  TEXT,
    tokens       INTEGER,
    seq          INTEGER NOT NULL,
    created_at   TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    scope        TEXT PRIMARY KEY,
    data         TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS custom_modalities (
    id              TEXT PRIMARY KEY,
    title           TEXT NOT NULL,
    description     TEXT NOT NULL,
    system_prompt   TEXT NOT NULL,
    source_markdown TEXT NOT NULL,
    temperature     REAL,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS session_summaries (
    session_id   TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
    through_seq  INTEGER NOT NULL,
    summary      TEXT NOT NULL,
    tokens       INTEGER,
    updated_at   TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS memory_facts (
    id                TEXT PRIMARY KEY,
    scope             TEXT NOT NULL,
    kind              TEXT NOT NULL,
    text              TEXT NOT NULL,
    confidence        REAL NOT NULL,
    pinned            INTEGER NOT NULL,
    source_session_id TEXT,
    source_seq        INTEGER,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tool_usage (
    tool_id      TEXT PRIMARY KEY,
    uses         INTEGER NOT NULL,
    last_used_at TEXT NOT NULL
);
"#;

/// Índices que dependen de columnas añadidas por migraciones.
const INDEX_SCHEMA: &str = r#"
CREATE INDEX IF NOT EXISTS idx_messages_session_seq ON messages(session_id, seq);
CREATE INDEX IF NOT EXISTS idx_sessions_updated ON sessions(updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_sessions_workspace ON sessions(workspace_id);
CREATE INDEX IF NOT EXISTS idx_sessions_parent ON sessions(parent_session_id);
CREATE INDEX IF NOT EXISTS idx_memory_facts_scope ON memory_facts(scope, pinned DESC);
CREATE INDEX IF NOT EXISTS idx_memory_facts_session ON memory_facts(source_session_id);
"#;

/// Almacén de chat sobre una base SQLite cifrada.
///
/// La conexión se protege con un mutex: SQLite no es `Sync`, y la aplicación es
/// de un solo usuario.
pub struct SqliteChatStore {
    conn: Mutex<Connection>,
}

impl SqliteChatStore {
    /// Abre (o crea) la base cifrada y aplica el esquema.
    ///
    /// Si la base ya existe y la clave es incorrecta, devuelve un error.
    pub fn open(path: impl AsRef<Path>, key: &EncryptionKey) -> Result<Self, StoreError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(to_backend)?;
            }
        }

        let conn = Connection::open(path).map_err(to_backend)?;

        // Clave CRUDA (hex) ya derivada con Argon2id. SQLCipher no vuelve a
        // aplicar KDF cuando se le entrega una clave en formato `x'...'`.
        let key_hex = hex::encode(key.as_bytes());
        conn.execute_batch(&format!("PRAGMA key = \"x'{key_hex}'\";"))
            .map_err(to_backend)?;

        // Forzar una lectura: si la clave es incorrecta, SQLCipher falla aquí.
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| {
            row.get::<_, i64>(0)
        })
        .map_err(|_| {
            StoreError::Backend(
                "no se pudo abrir la base de datos: frase de paso incorrecta o archivo dañado"
                    .to_string(),
            )
        })?;

        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(to_backend)?;
        conn.execute_batch(SCHEMA).map_err(to_backend)?;
        ensure_columns(&conn)?;
        conn.execute_batch(INDEX_SCHEMA).map_err(to_backend)?;
        ensure_default_workspace(&conn)?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Abre una base cifrada en memoria (útil para pruebas).
    pub fn open_in_memory(key: &EncryptionKey) -> Result<Self, StoreError> {
        Self::open(":memory:", key)
    }

    fn with_conn<T>(
        &self,
        action: impl FnOnce(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| StoreError::Backend("el acceso a la base de datos quedó bloqueado".into()))?;
        action(&guard)
    }
}

impl ChatStore for SqliteChatStore {
    fn create_session(&self, new_session: NewSession) -> Result<Session, StoreError> {
        let now = Utc::now();
        let session = Session {
            id: SessionId::new(),
            workspace_id: new_session.workspace_id,
            parent_session_id: new_session.parent_session_id,
            fork_from_message_id: new_session.fork_from_message_id,
            fork_quote: new_session.fork_quote,
            title: new_session.title,
            modality_id: new_session.modality_id,
            subject: new_session.subject,
            level: new_session.level,
            created_at: now,
            updated_at: now,
        };

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO sessions
                 (id, workspace_id, parent_session_id, fork_from_message_id, fork_quote,
                  title, modality_id, subject, level, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    session.id.to_string(),
                    session.workspace_id.to_string(),
                    session.parent_session_id.map(|id| id.to_string()),
                    session.fork_from_message_id.map(|id| id.to_string()),
                    session.fork_quote.as_deref(),
                    &session.title,
                    &session.modality_id,
                    session.subject.as_deref(),
                    session.level.as_str(),
                    session.created_at.to_rfc3339(),
                    session.updated_at.to_rfc3339(),
                ],
            )
            .map_err(to_backend)?;
            touch_workspace(conn, session.workspace_id, now)?;
            Ok(())
        })?;

        Ok(session)
    }

    fn get_session(&self, id: SessionId) -> Result<Option<Session>, StoreError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, workspace_id, parent_session_id, fork_from_message_id, fork_quote,
                        title, modality_id, subject, level, created_at, updated_at
                 FROM sessions WHERE id = ?1",
                params![id.to_string()],
                map_session_row,
            )
            .optional()
            .map_err(to_backend)
        })
    }

    fn list_sessions(&self) -> Result<Vec<SessionSummary>, StoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT s.id, s.workspace_id, s.parent_session_id, s.fork_quote,
                            s.title, s.modality_id, s.level, s.updated_at, COUNT(m.id)
                     FROM sessions s
                     LEFT JOIN messages m ON m.session_id = s.id
                     GROUP BY s.id
                     ORDER BY s.updated_at DESC",
                )
                .map_err(to_backend)?;

            let rows = stmt
                .query_map([], map_summary_row)
                .map_err(to_backend)?;

            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(to_backend)?);
            }
            Ok(out)
        })
    }

    fn rename_session(&self, id: SessionId, title: &str) -> Result<(), StoreError> {
        self.with_conn(|conn| {
            let affected = conn
                .execute(
                    "UPDATE sessions SET title = ?1, updated_at = ?2 WHERE id = ?3",
                    params![title, Utc::now().to_rfc3339(), id.to_string()],
                )
                .map_err(to_backend)?;
            if affected == 0 {
                return Err(StoreError::SessionNotFound(id.to_string()));
            }
            Ok(())
        })
    }

    fn delete_session(&self, id: SessionId) -> Result<(), StoreError> {
        self.with_conn(|conn| {
            let ids = descendant_session_ids(conn, id)?;
            for session_id in ids {
                conn.execute(
                    "DELETE FROM messages WHERE session_id = ?1",
                    params![session_id.to_string()],
                )
                .map_err(to_backend)?;
                conn.execute(
                    "DELETE FROM session_summaries WHERE session_id = ?1",
                    params![session_id.to_string()],
                )
                .map_err(to_backend)?;
                conn.execute(
                    "DELETE FROM memory_facts WHERE source_session_id = ?1
                     OR scope = ?2",
                    params![
                        session_id.to_string(),
                        format!("session:{}", session_id)
                    ],
                )
                .map_err(to_backend)?;
                conn.execute(
                    "DELETE FROM sessions WHERE id = ?1",
                    params![session_id.to_string()],
                )
                .map_err(to_backend)?;
            }
            Ok(())
        })
    }

    fn append_message(
        &self,
        session_id: SessionId,
        message: NewMessage,
    ) -> Result<Message, StoreError> {
        let now = Utc::now();
        let stored = self.with_conn(|conn| {
            let seq: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(seq), 0) + 1 FROM messages WHERE session_id = ?1",
                    params![session_id.to_string()],
                    |row| row.get(0),
                )
                .map_err(to_backend)?;

            let stored = Message {
                id: MessageId::new(),
                session_id,
                seq,
                role: message.role,
                content: message.content,
                reasoning: message.reasoning,
                modality_id: message.modality_id,
                tokens: message.tokens,
                created_at: now,
            };

            conn.execute(
                "INSERT INTO messages
                 (id, session_id, role, content, reasoning, modality_id, tokens, seq, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    stored.id.to_string(),
                    session_id.to_string(),
                    stored.role.as_str(),
                    &stored.content,
                    stored.reasoning.as_deref(),
                    stored.modality_id.as_deref(),
                    stored.tokens,
                    stored.seq,
                    stored.created_at.to_rfc3339(),
                ],
            )
            .map_err(to_backend)?;

            conn.execute(
                "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
                params![now.to_rfc3339(), session_id.to_string()],
            )
            .map_err(to_backend)?;

            if let Some(workspace_id) = session_workspace(conn, session_id)? {
                touch_workspace(conn, workspace_id, now)?;
            }

            Ok(stored)
        })?;

        Ok(stored)
    }

    fn messages(
        &self,
        session_id: SessionId,
        limit: Option<usize>,
    ) -> Result<Vec<Message>, StoreError> {
        self.with_conn(|conn| {
            let mut out = Vec::new();
            match limit {
                Some(n) => {
                    let mut stmt = conn
                        .prepare(
                            "SELECT id, session_id, role, content, reasoning, modality_id, tokens, seq, created_at
                             FROM messages WHERE session_id = ?1
                             ORDER BY seq DESC LIMIT ?2",
                        )
                        .map_err(to_backend)?;
                    let rows = stmt
                        .query_map(params![session_id.to_string(), n as i64], map_message_row)
                        .map_err(to_backend)?;
                    for row in rows {
                        out.push(row.map_err(to_backend)?);
                    }
                    out.reverse();
                }
                None => {
                    let mut stmt = conn
                        .prepare(
                            "SELECT id, session_id, role, content, reasoning, modality_id, tokens, seq, created_at
                             FROM messages WHERE session_id = ?1
                             ORDER BY seq ASC",
                        )
                        .map_err(to_backend)?;
                    let rows = stmt
                        .query_map(params![session_id.to_string()], map_message_row)
                        .map_err(to_backend)?;
                    for row in rows {
                        out.push(row.map_err(to_backend)?);
                    }
                }
            }
            Ok(out)
        })
    }

    fn messages_after(
        &self,
        session_id: SessionId,
        after_seq: i64,
        limit: Option<usize>,
    ) -> Result<Vec<Message>, StoreError> {
        self.with_conn(|conn| {
            let mut out = Vec::new();
            match limit {
                Some(n) => {
                    let mut stmt = conn
                        .prepare(
                            "SELECT id, session_id, role, content, reasoning, modality_id, tokens, seq, created_at
                             FROM messages WHERE session_id = ?1 AND seq > ?2
                             ORDER BY seq DESC LIMIT ?3",
                        )
                        .map_err(to_backend)?;
                    let rows = stmt
                        .query_map(
                            params![session_id.to_string(), after_seq, n as i64],
                            map_message_row,
                        )
                        .map_err(to_backend)?;
                    for row in rows {
                        out.push(row.map_err(to_backend)?);
                    }
                    out.reverse();
                }
                None => {
                    let mut stmt = conn
                        .prepare(
                            "SELECT id, session_id, role, content, reasoning, modality_id, tokens, seq, created_at
                             FROM messages WHERE session_id = ?1 AND seq > ?2
                             ORDER BY seq ASC",
                        )
                        .map_err(to_backend)?;
                    let rows = stmt
                        .query_map(params![session_id.to_string(), after_seq], map_message_row)
                        .map_err(to_backend)?;
                    for row in rows {
                        out.push(row.map_err(to_backend)?);
                    }
                }
            }
            Ok(out)
        })
    }

    fn search_messages(
        &self,
        session_id: SessionId,
        query: &str,
        limit: usize,
    ) -> Result<Vec<Message>, StoreError> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let pattern = format!("%{query}%");
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, session_id, role, content, reasoning, modality_id, tokens, seq, created_at
                     FROM messages
                     WHERE session_id = ?1 AND content LIKE ?2
                     ORDER BY seq DESC LIMIT ?3",
                )
                .map_err(to_backend)?;
            let rows = stmt
                .query_map(
                    params![session_id.to_string(), pattern, limit.max(1) as i64],
                    map_message_row,
                )
                .map_err(to_backend)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(to_backend)?);
            }
            out.reverse();
            Ok(out)
        })
    }

    fn last_seq(&self, session_id: SessionId) -> Result<i64, StoreError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT COALESCE(MAX(seq), 0) FROM messages WHERE session_id = ?1",
                params![session_id.to_string()],
                |row| row.get(0),
            )
            .map_err(to_backend)
        })
    }

    fn message_count(&self, session_id: SessionId) -> Result<usize, StoreError> {
        self.with_conn(|conn| {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM messages WHERE session_id = ?1",
                    params![session_id.to_string()],
                    |row| row.get(0),
                )
                .map_err(to_backend)?;
            Ok(count.max(0) as usize)
        })
    }

    fn update_session_modality(
        &self,
        session_id: SessionId,
        modality_id: &str,
    ) -> Result<(), StoreError> {
        self.with_conn(|conn| {
            let affected = conn
                .execute(
                    "UPDATE sessions SET modality_id = ?1, updated_at = ?2 WHERE id = ?3",
                    params![modality_id, Utc::now().to_rfc3339(), session_id.to_string()],
                )
                .map_err(to_backend)?;
            if affected == 0 {
                return Err(StoreError::SessionNotFound(session_id.to_string()));
            }
            Ok(())
        })
    }

    fn list_forks(&self, parent_session_id: SessionId) -> Result<Vec<SessionSummary>, StoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT s.id, s.workspace_id, s.parent_session_id, s.fork_quote,
                            s.title, s.modality_id, s.level, s.updated_at, COUNT(m.id)
                     FROM sessions s
                     LEFT JOIN messages m ON m.session_id = s.id
                     WHERE s.parent_session_id = ?1
                     GROUP BY s.id
                     ORDER BY s.created_at ASC",
                )
                .map_err(to_backend)?;
            let rows = stmt
                .query_map(params![parent_session_id.to_string()], map_summary_row)
                .map_err(to_backend)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(to_backend)?);
            }
            Ok(out)
        })
    }

    fn create_workspace(&self, new_workspace: NewWorkspace) -> Result<Workspace, StoreError> {
        let now = Utc::now();
        let workspace = Workspace {
            id: WorkspaceId::new(),
            title: new_workspace.title,
            description: new_workspace.description,
            created_at: now,
            updated_at: now,
        };

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO workspaces (id, title, description, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    workspace.id.to_string(),
                    &workspace.title,
                    workspace.description.as_deref(),
                    workspace.created_at.to_rfc3339(),
                    workspace.updated_at.to_rfc3339(),
                ],
            )
            .map_err(to_backend)?;
            Ok(())
        })?;

        Ok(workspace)
    }

    fn get_workspace(&self, id: WorkspaceId) -> Result<Option<Workspace>, StoreError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, title, description, created_at, updated_at
                 FROM workspaces WHERE id = ?1",
                params![id.to_string()],
                |row| {
                    let id: String = row.get(0)?;
                    Ok(Workspace {
                        id: parse_workspace_id(&id),
                        title: row.get(1)?,
                        description: row.get(2)?,
                        created_at: parse_datetime(&row.get::<_, String>(3)?),
                        updated_at: parse_datetime(&row.get::<_, String>(4)?),
                    })
                },
            )
            .optional()
            .map_err(to_backend)
        })
    }

    fn list_workspaces(&self) -> Result<Vec<WorkspaceSummary>, StoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT w.id, w.title, w.description, w.updated_at,
                            (SELECT COUNT(*) FROM sessions s
                             WHERE s.workspace_id = w.id AND s.parent_session_id IS NULL)
                     FROM workspaces w
                     ORDER BY w.updated_at DESC, w.created_at DESC",
                )
                .map_err(to_backend)?;
            let rows = stmt
                .query_map([], |row| {
                    let id: String = row.get(0)?;
                    let count: i64 = row.get(4)?;
                    Ok(WorkspaceSummary {
                        id: parse_workspace_id(&id),
                        title: row.get(1)?,
                        description: row.get(2)?,
                        updated_at: parse_datetime(&row.get::<_, String>(3)?),
                        chat_count: count.max(0) as usize,
                    })
                })
                .map_err(to_backend)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(to_backend)?);
            }
            Ok(out)
        })
    }

    fn rename_workspace(&self, id: WorkspaceId, title: &str) -> Result<(), StoreError> {
        self.with_conn(|conn| {
            let affected = conn
                .execute(
                    "UPDATE workspaces SET title = ?1, updated_at = ?2 WHERE id = ?3",
                    params![title, Utc::now().to_rfc3339(), id.to_string()],
                )
                .map_err(to_backend)?;
            if affected == 0 {
                return Err(StoreError::Backend(format!(
                    "sesión no encontrada: {id}"
                )));
            }
            Ok(())
        })
    }

    fn delete_workspace(&self, id: WorkspaceId) -> Result<(), StoreError> {
        self.with_conn(|conn| {
            let session_ids: Vec<String> = {
                let mut stmt = conn
                    .prepare("SELECT id FROM sessions WHERE workspace_id = ?1")
                    .map_err(to_backend)?;
                let rows = stmt
                    .query_map(params![id.to_string()], |row| row.get::<_, String>(0))
                    .map_err(to_backend)?;
                let mut out = Vec::new();
                for row in rows {
                    out.push(row.map_err(to_backend)?);
                }
                out
            };
            for session_id in session_ids {
                conn.execute(
                    "DELETE FROM messages WHERE session_id = ?1",
                    params![session_id],
                )
                .map_err(to_backend)?;
                conn.execute(
                    "DELETE FROM session_summaries WHERE session_id = ?1",
                    params![session_id],
                )
                .map_err(to_backend)?;
                conn.execute(
                    "DELETE FROM memory_facts WHERE scope = ?1 OR source_session_id = ?2",
                    params![format!("session:{}", session_id), session_id],
                )
                .map_err(to_backend)?;
            }
            conn.execute(
                "DELETE FROM sessions WHERE workspace_id = ?1",
                params![id.to_string()],
            )
            .map_err(to_backend)?;
            conn.execute(
                "DELETE FROM settings WHERE scope = ?1",
                params![settings_scope_for_workspace(id)],
            )
            .map_err(to_backend)?;
            conn.execute("DELETE FROM workspaces WHERE id = ?1", params![id.to_string()])
                .map_err(to_backend)?;
            Ok(())
        })
    }

    fn get_settings(&self, scope: &str) -> Result<Option<StudySettings>, StoreError> {
        self.with_conn(|conn| {
            let raw: Option<String> = conn
                .query_row(
                    "SELECT data FROM settings WHERE scope = ?1",
                    params![scope],
                    |row| row.get(0),
                )
                .optional()
                .map_err(to_backend)?;
            match raw {
                Some(raw) => serde_json::from_str(&raw)
                    .map(Some)
                    .map_err(|error| StoreError::Backend(format!("configuración dañada: {error}"))),
                None => Ok(None),
            }
        })
    }

    fn set_settings(&self, scope: &str, settings: &StudySettings) -> Result<(), StoreError> {
        let data = serde_json::to_string(settings)
            .map_err(|error| StoreError::Backend(format!("configuración inválida: {error}")))?;
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO settings (scope, data, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(scope) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
                params![scope, data, Utc::now().to_rfc3339()],
            )
            .map_err(to_backend)?;
            Ok(())
        })
    }

    fn list_custom_modalities(&self) -> Result<Vec<CustomModality>, StoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, title, description, system_prompt, source_markdown,
                            temperature, created_at, updated_at
                     FROM custom_modalities ORDER BY title COLLATE NOCASE ASC",
                )
                .map_err(to_backend)?;
            let rows = stmt
                .query_map([], map_custom_modality_row)
                .map_err(to_backend)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(to_backend)?);
            }
            Ok(out)
        })
    }

    fn get_custom_modality(&self, id: &str) -> Result<Option<CustomModality>, StoreError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, title, description, system_prompt, source_markdown,
                        temperature, created_at, updated_at
                 FROM custom_modalities WHERE id = ?1",
                params![id],
                map_custom_modality_row,
            )
            .optional()
            .map_err(to_backend)
        })
    }

    fn save_custom_modality(&self, modality: &CustomModality) -> Result<(), StoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO custom_modalities
                 (id, title, description, system_prompt, source_markdown, temperature, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                    title = excluded.title,
                    description = excluded.description,
                    system_prompt = excluded.system_prompt,
                    source_markdown = excluded.source_markdown,
                    temperature = excluded.temperature,
                    updated_at = excluded.updated_at",
                params![
                    modality.id,
                    modality.title,
                    modality.description,
                    modality.system_prompt,
                    modality.source_markdown,
                    modality.temperature,
                    modality.created_at.to_rfc3339(),
                    modality.updated_at.to_rfc3339(),
                ],
            )
            .map_err(to_backend)?;
            Ok(())
        })
    }

    fn delete_custom_modality(&self, id: &str) -> Result<(), StoreError> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM custom_modalities WHERE id = ?1", params![id])
                .map_err(to_backend)?;
            Ok(())
        })
    }
}

impl MemoryStore for SqliteChatStore {
    fn get_session_summary(
        &self,
        session_id: SessionId,
    ) -> Result<Option<SessionMemory>, StoreError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT session_id, through_seq, summary, tokens, updated_at
                 FROM session_summaries WHERE session_id = ?1",
                params![session_id.to_string()],
                |row| {
                    let raw_session: String = row.get(0)?;
                    let tokens: Option<i64> = row.get(3)?;
                    Ok(SessionMemory {
                        session_id: parse_session_id(&raw_session),
                        through_seq: row.get(1)?,
                        summary: row.get(2)?,
                        tokens: tokens.unwrap_or(0).max(0) as u32,
                        updated_at: parse_datetime(&row.get::<_, String>(4)?),
                    })
                },
            )
            .optional()
            .map_err(to_backend)
        })
    }

    fn put_session_summary(&self, summary: &SessionMemory) -> Result<(), StoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO session_summaries
                 (session_id, through_seq, summary, tokens, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(session_id) DO UPDATE SET
                    through_seq = excluded.through_seq,
                    summary = excluded.summary,
                    tokens = excluded.tokens,
                    updated_at = excluded.updated_at",
                params![
                    summary.session_id.to_string(),
                    summary.through_seq,
                    &summary.summary,
                    summary.tokens as i64,
                    summary.updated_at.to_rfc3339(),
                ],
            )
            .map_err(to_backend)?;
            Ok(())
        })
    }

    fn list_facts(&self, scope: &str) -> Result<Vec<MemoryFact>, StoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, scope, kind, text, confidence, pinned,
                            source_session_id, source_seq, created_at, updated_at
                     FROM memory_facts
                     WHERE scope = ?1
                     ORDER BY pinned DESC, updated_at DESC",
                )
                .map_err(to_backend)?;
            let rows = stmt
                .query_map(params![scope], map_fact_row)
                .map_err(to_backend)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(to_backend)?);
            }
            Ok(out)
        })
    }

    fn upsert_fact(&self, fact: &MemoryFact) -> Result<(), StoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO memory_facts
                 (id, scope, kind, text, confidence, pinned, source_session_id,
                  source_seq, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(id) DO UPDATE SET
                    scope = excluded.scope,
                    kind = excluded.kind,
                    text = excluded.text,
                    confidence = excluded.confidence,
                    pinned = excluded.pinned,
                    source_session_id = excluded.source_session_id,
                    source_seq = excluded.source_seq,
                    updated_at = excluded.updated_at",
                params![
                    &fact.id,
                    &fact.scope,
                    fact.kind.as_str(),
                    &fact.text,
                    fact.confidence,
                    fact.pinned as i64,
                    fact.source_session_id.map(|id| id.to_string()),
                    fact.source_seq,
                    fact.created_at.to_rfc3339(),
                    fact.updated_at.to_rfc3339(),
                ],
            )
            .map_err(to_backend)?;
            Ok(())
        })
    }

    fn delete_fact(&self, id: &str) -> Result<(), StoreError> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM memory_facts WHERE id = ?1", params![id])
                .map_err(to_backend)?;
            Ok(())
        })
    }

    fn clear_session_memory(&self, session_id: SessionId) -> Result<(), StoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM session_summaries WHERE session_id = ?1",
                params![session_id.to_string()],
            )
            .map_err(to_backend)?;
            conn.execute(
                "DELETE FROM memory_facts WHERE scope = ?1 OR source_session_id = ?2",
                params![
                    format!("session:{}", session_id),
                    session_id.to_string()
                ],
            )
            .map_err(to_backend)?;
            Ok(())
        })
    }
}

impl ToolUsageStore for SqliteChatStore {
    fn record_tool_use(&self, tool_id: &str) -> Result<(), StoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO tool_usage (tool_id, uses, last_used_at)
                 VALUES (?1, 1, ?2)
                 ON CONFLICT(tool_id) DO UPDATE SET
                    uses = tool_usage.uses + 1,
                    last_used_at = excluded.last_used_at",
                params![tool_id, Utc::now().to_rfc3339()],
            )
            .map_err(to_backend)?;
            Ok(())
        })
    }

    fn top_tools(&self, limit: usize) -> Result<Vec<String>, StoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT tool_id FROM tool_usage
                     ORDER BY uses DESC, last_used_at DESC
                     LIMIT ?1",
                )
                .map_err(to_backend)?;
            let rows = stmt
                .query_map(params![limit.max(1) as i64], |row| row.get::<_, String>(0))
                .map_err(to_backend)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(to_backend)?);
            }
            Ok(out)
        })
    }
}

fn map_fact_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryFact> {
    let kind: String = row.get(2)?;
    let pinned: i64 = row.get(5)?;
    let source_session: Option<String> = row.get(6)?;
    Ok(MemoryFact {
        id: row.get(0)?,
        scope: row.get(1)?,
        kind: FactKind::from_str_lossy(&kind),
        text: row.get(3)?,
        confidence: row.get::<_, f64>(4)? as f32,
        pinned: pinned != 0,
        source_session_id: source_session.map(|value| parse_session_id(&value)),
        source_seq: row.get(7)?,
        created_at: parse_datetime(&row.get::<_, String>(8)?),
        updated_at: parse_datetime(&row.get::<_, String>(9)?),
    })
}

// ---------------------------------------------------------------------------
// Migraciones y utilidades
// ---------------------------------------------------------------------------

fn ensure_columns(conn: &Connection) -> Result<(), StoreError> {
    ensure_column(conn, "messages", "reasoning", "TEXT")?;
    ensure_column(conn, "messages", "seq", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "sessions", "workspace_id", "TEXT")?;
    ensure_column(conn, "sessions", "parent_session_id", "TEXT")?;
    ensure_column(conn, "sessions", "fork_from_message_id", "TEXT")?;
    ensure_column(conn, "sessions", "fork_quote", "TEXT")?;
    Ok(())
}

fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<(), StoreError> {
    let exists = {
        let mut stmt = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .map_err(to_backend)?;
        let mut rows = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(to_backend)?;
        let mut found = false;
        for name in rows.by_ref() {
            if name.map_err(to_backend)? == column {
                found = true;
                break;
            }
        }
        found
    };

    if !exists {
        conn.execute(
            &format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"),
            [],
        )
        .map_err(to_backend)?;
    }

    Ok(())
}

fn ensure_default_workspace(conn: &Connection) -> Result<(), StoreError> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM workspaces ORDER BY created_at ASC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(to_backend)?;

    let fallback = match existing {
        Some(id) => id,
        None => {
            let now = Utc::now().to_rfc3339();
            conn.execute(
                "INSERT INTO workspaces (id, title, description, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    DEFAULT_WORKSPACE_ID,
                    "Mi espacio de estudio",
                    "Conversaciones y dudas de estudio.",
                    now,
                    now,
                ],
            )
            .map_err(to_backend)?;
            DEFAULT_WORKSPACE_ID.to_string()
        }
    };

    // Las bases creadas antes de existir las sesiones no tienen dueño.
    conn.execute(
        "UPDATE sessions SET workspace_id = ?1
         WHERE workspace_id IS NULL OR workspace_id = ''",
        params![fallback],
    )
    .map_err(to_backend)?;

    Ok(())
}

fn touch_workspace(
    conn: &Connection,
    workspace_id: WorkspaceId,
    now: DateTime<Utc>,
) -> Result<(), StoreError> {
    conn.execute(
        "UPDATE workspaces SET updated_at = ?1 WHERE id = ?2",
        params![now.to_rfc3339(), workspace_id.to_string()],
    )
    .map_err(to_backend)?;
    Ok(())
}

fn session_workspace(
    conn: &Connection,
    session_id: SessionId,
) -> Result<Option<WorkspaceId>, StoreError> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT workspace_id FROM sessions WHERE id = ?1",
            params![session_id.to_string()],
            |row| row.get(0),
        )
        .optional()
        .map_err(to_backend)?
        .flatten();
    Ok(raw.and_then(|value| value.parse().ok()))
}

fn descendant_session_ids(
    conn: &Connection,
    root: SessionId,
) -> Result<Vec<SessionId>, StoreError> {
    let mut stmt = conn
        .prepare(
            "WITH RECURSIVE tree(id) AS (
                SELECT id FROM sessions WHERE id = ?1
                UNION ALL
                SELECT s.id FROM sessions s JOIN tree t ON s.parent_session_id = t.id
             )
             SELECT id FROM tree",
        )
        .map_err(to_backend)?;
    let rows = stmt
        .query_map(params![root.to_string()], |row| row.get::<_, String>(0))
        .map_err(to_backend)?;
    let mut out = Vec::new();
    for row in rows {
        let raw = row.map_err(to_backend)?;
        out.push(raw.parse().unwrap_or_else(|_| SessionId::nil()));
    }
    Ok(out)
}

fn settings_scope_for_workspace(id: WorkspaceId) -> String {
    format!("session:{id}")
}

fn map_session_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Session> {
    let id: String = row.get(0)?;
    let workspace_id: Option<String> = row.get(1)?;
    let parent_session_id: Option<String> = row.get(2)?;
    let fork_from_message_id: Option<String> = row.get(3)?;
    Ok(Session {
        id: parse_session_id(&id),
        workspace_id: workspace_id
            .as_deref()
            .and_then(|value| value.parse().ok())
            .unwrap_or_else(|| parse_workspace_id(DEFAULT_WORKSPACE_ID)),
        parent_session_id: parent_session_id.and_then(|value| value.parse().ok()),
        fork_from_message_id: fork_from_message_id.and_then(|value| value.parse().ok()),
        fork_quote: row.get(4)?,
        title: row.get(5)?,
        modality_id: row.get(6)?,
        subject: row.get(7)?,
        level: LearnerLevel::from_str_lossy(&row.get::<_, String>(8)?),
        created_at: parse_datetime(&row.get::<_, String>(9)?),
        updated_at: parse_datetime(&row.get::<_, String>(10)?),
    })
}

fn map_summary_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SessionSummary> {
    let id: String = row.get(0)?;
    let workspace_id: Option<String> = row.get(1)?;
    let parent_session_id: Option<String> = row.get(2)?;
    let count: i64 = row.get(8)?;
    Ok(SessionSummary {
        id: parse_session_id(&id),
        workspace_id: workspace_id
            .as_deref()
            .and_then(|value| value.parse().ok())
            .unwrap_or_else(|| parse_workspace_id(DEFAULT_WORKSPACE_ID)),
        parent_session_id: parent_session_id.and_then(|value| value.parse().ok()),
        fork_quote: row.get(3)?,
        title: row.get(4)?,
        modality_id: row.get(5)?,
        level: LearnerLevel::from_str_lossy(&row.get::<_, String>(6)?),
        updated_at: parse_datetime(&row.get::<_, String>(7)?),
        message_count: count.max(0) as usize,
    })
}

fn map_custom_modality_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CustomModality> {
    Ok(CustomModality {
        id: row.get(0)?,
        title: row.get(1)?,
        description: row.get(2)?,
        system_prompt: row.get(3)?,
        source_markdown: row.get(4)?,
        temperature: row.get(5)?,
        created_at: parse_datetime(&row.get::<_, String>(6)?),
        updated_at: parse_datetime(&row.get::<_, String>(7)?),
    })
}

fn map_message_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Message> {
    let id: String = row.get(0)?;
    let session_id: String = row.get(1)?;
    let role: String = row.get(2)?;
    let content: String = row.get(3)?;
    let reasoning: Option<String> = row.get(4)?;
    let modality_id: Option<String> = row.get(5)?;
    let tokens: Option<i64> = row.get(6)?;
    let seq: i64 = row.get(7)?;
    let created_at: String = row.get(8)?;
    Ok(Message {
        id: parse_message_id(&id),
        session_id: parse_session_id(&session_id),
        seq,
        role: Role::from_str_lossy(&role),
        content,
        reasoning,
        modality_id,
        tokens: tokens.map(|value| value.max(0) as u32),
        created_at: parse_datetime(&created_at),
    })
}

fn parse_workspace_id(value: &str) -> WorkspaceId {
    value.parse().unwrap_or_else(|_| WorkspaceId::nil())
}

fn parse_session_id(value: &str) -> SessionId {
    value.parse().unwrap_or_else(|_| SessionId::nil())
}

fn parse_message_id(value: &str) -> MessageId {
    value.parse().unwrap_or_else(|_| MessageId::nil())
}

fn parse_datetime(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

fn to_backend(error: impl std::fmt::Display) -> StoreError {
    StoreError::Backend(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> SqliteChatStore {
        let key = EncryptionKey::from_bytes([7u8; 32]);
        SqliteChatStore::open_in_memory(&key).expect("abrir base en memoria")
    }

    fn workspace(store: &SqliteChatStore) -> Workspace {
        store
            .create_workspace(NewWorkspace {
                title: "Cálculo".into(),
                description: None,
            })
            .unwrap()
    }

    #[test]
    fn ciclo_completo_de_sesion_y_mensajes() {
        let store = store();
        let workspace = workspace(&store);
        let session = store
            .create_session(NewSession {
                workspace_id: workspace.id,
                parent_session_id: None,
                fork_from_message_id: None,
                fork_quote: None,
                title: "Rust".into(),
                modality_id: "pedagogia".into(),
                subject: Some("ownership".into()),
                level: LearnerLevel::Beginner,
            })
            .unwrap();

        store
            .append_message(session.id, NewMessage::user("¿qué es ownership?"))
            .unwrap();
        store
            .append_message(
                session.id,
                NewMessage::assistant_with_reasoning(
                    "Es...",
                    Some("Pensé en el ejemplo.".into()),
                    Some("pedagogia".into()),
                    Some(3),
                ),
            )
            .unwrap();

        let messages = store.messages(session.id, None).unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, Role::User);
        assert_eq!(messages[1].role, Role::Assistant);
        assert_eq!(
            messages[1].reasoning.as_deref(),
            Some("Pensé en el ejemplo.")
        );
        assert_eq!(store.message_count(session.id).unwrap(), 2);

        let sessions = store.list_sessions().unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].title, "Rust");
        assert_eq!(sessions[0].message_count, 2);
        assert_eq!(sessions[0].workspace_id, workspace.id);

        store.rename_session(session.id, "Rust y ownership").unwrap();
        let reloaded = store.get_session(session.id).unwrap().unwrap();
        assert_eq!(reloaded.title, "Rust y ownership");

        store.update_session_modality(session.id, "socratica").unwrap();
        let reloaded = store.get_session(session.id).unwrap().unwrap();
        assert_eq!(reloaded.modality_id, "socratica");

        store.delete_session(session.id).unwrap();
        assert!(store.get_session(session.id).unwrap().is_none());
        assert_eq!(store.message_count(session.id).unwrap(), 0);
    }

    #[test]
    fn registra_y_ordena_el_uso_de_herramientas() {
        let store = store();
        store.record_tool_use("rag").unwrap();
        store.record_tool_use("rag").unwrap();
        store.record_tool_use("recall").unwrap();
        assert_eq!(store.top_tools(3).unwrap(), vec!["rag", "recall"]);
    }

    #[test]
    fn migra_bases_antiguas_sin_columnas_nuevas() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE sessions (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                modality_id TEXT NOT NULL,
                subject TEXT,
                level TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE messages (
                id           TEXT PRIMARY KEY,
                session_id   TEXT NOT NULL,
                role         TEXT NOT NULL,
                content      TEXT NOT NULL,
                modality_id  TEXT,
                tokens       INTEGER,
                seq          INTEGER NOT NULL,
                created_at   TEXT NOT NULL
            );",
        )
        .unwrap();

        // En una apertura real el esquema se aplica antes de migrar columnas.
        conn.execute_batch(SCHEMA).unwrap();
        ensure_columns(&conn).unwrap();
        ensure_columns(&conn).unwrap();
        conn.execute_batch(INDEX_SCHEMA).unwrap();
        ensure_default_workspace(&conn).unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('messages') WHERE name = 'reasoning'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);

        let sessions: i64 = conn
            .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(sessions, 0);

        let workspaces: i64 = conn
            .query_row("SELECT COUNT(*) FROM workspaces", [], |row| row.get(0))
            .unwrap();
        assert_eq!(workspaces, 1);
    }

    #[test]
    fn limit_devuelve_los_mas_recientes_en_orden() {
        let store = store();
        let workspace = workspace(&store);
        let session = store
            .create_session(NewSession {
                workspace_id: workspace.id,
                parent_session_id: None,
                fork_from_message_id: None,
                fork_quote: None,
                title: "t".into(),
                modality_id: "pedagogia".into(),
                subject: None,
                level: LearnerLevel::Intermediate,
            })
            .unwrap();
        for i in 0..5 {
            store
                .append_message(session.id, NewMessage::user(format!("mensaje {i}")))
                .unwrap();
        }
        let last_two = store.messages(session.id, Some(2)).unwrap();
        assert_eq!(last_two.len(), 2);
        assert_eq!(last_two[0].content, "mensaje 3");
        assert_eq!(last_two[1].content, "mensaje 4");
    }

    #[test]
    fn forks_configuracion_y_metodos() {
        let store = store();
        let workspace = workspace(&store);
        let root = store
            .create_session(NewSession {
                workspace_id: workspace.id,
                parent_session_id: None,
                fork_from_message_id: None,
                fork_quote: None,
                title: "Principal".into(),
                modality_id: "pedagogia".into(),
                subject: None,
                level: LearnerLevel::Intermediate,
            })
            .unwrap();
        let message = store
            .append_message(root.id, NewMessage::user("hola"))
            .unwrap();
        let fork = store
            .create_session(NewSession {
                workspace_id: workspace.id,
                parent_session_id: Some(root.id),
                fork_from_message_id: Some(message.id),
                fork_quote: Some("hola".into()),
                title: "Duda".into(),
                modality_id: "socratica".into(),
                subject: None,
                level: LearnerLevel::Intermediate,
            })
            .unwrap();

        let forks = store.list_forks(root.id).unwrap();
        assert_eq!(forks.len(), 1);
        assert_eq!(forks[0].id, fork.id);
        assert_eq!(forks[0].fork_quote.as_deref(), Some("hola"));

        let settings = StudySettings {
            behavior_prompt: "sé breve".into(),
            ..StudySettings::default()
        };
        store.set_settings("global", &settings).unwrap();
        assert_eq!(
            store.get_settings("global").unwrap().unwrap().behavior_prompt,
            "sé breve"
        );

        let custom = CustomModality {
            id: "debate".into(),
            title: "Debate".into(),
            description: "Debate socrático".into(),
            system_prompt: "# Debate\n\nArgumenta.".into(),
            source_markdown: "# Debate\n\nArgumenta.".into(),
            temperature: Some(0.4),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        store.save_custom_modality(&custom).unwrap();
        assert_eq!(store.list_custom_modalities().unwrap().len(), 1);
        assert!(store.get_custom_modality("debate").unwrap().is_some());
        store.delete_custom_modality("debate").unwrap();
        assert!(store.list_custom_modalities().unwrap().is_empty());

        store.delete_workspace(workspace.id).unwrap();
        assert!(store.get_session(root.id).unwrap().is_none());
        assert!(store.get_session(fork.id).unwrap().is_none());
        assert!(store.list_workspaces().unwrap().len() == 1); // la sesión por defecto
    }
}
