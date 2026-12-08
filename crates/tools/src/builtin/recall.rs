//! Herramienta `recall`: recupera mensajes antiguos de la conversación.
//!
//! Complementa el resumen de memoria: el resumen conserva lo esencial y
//! `recall` permite volver al texto exacto de un turno antiguo sin enviarlo
//! siempre en el prompt.

use std::sync::Arc;

use async_trait::async_trait;

use estudiar_core::{estimate_tokens, Store, Tool, ToolContext, ToolError, ToolOutput};

use crate::protocol::sanitize_untrusted;

const SPEC: &str = "\
Herramienta: recall
Propósito: recuperar mensajes antiguos de ESTA conversación.

Cuándo usarla:
- Cuando el estudiante diga «como dijiste antes», «lo que hablamos de…»,
  «recuerdas cuando…» o pida un detalle concreto de un turno antiguo.
- Cuando el resumen no baste para recuperar una definición, un ejemplo o una
  corrección literal.

Cuándo NO usarla:
- Para documentos o apuntes: usa rag.
- Para conocimiento general.

Entrada:
- consulta (texto obligatorio, 1–200 caracteres): pocas palabras clave, no una
  frase entera.

Formato de llamada:
[H:RECALL] palabras clave

Ejemplo correcto:
[H:RECALL] definición derivada clase anterior

Ejemplos incorrectos:
- [H:RECALL] ¿qué me dijiste antes sobre las derivadas?
- Usarla para buscar en documentos externos.

Salida: fragmentos de mensajes con su rol. No inventes lo que no aparezca.";

/// Herramienta de recuperación de mensajes.
pub struct RecallTool {
    store: Arc<dyn Store>,
    max_tokens: usize,
}

impl RecallTool {
    /// Crea la herramienta sobre el almacén de conversaciones.
    pub fn new(store: Arc<dyn Store>) -> Self {
        Self {
            store,
            max_tokens: 1_200,
        }
    }
}

#[async_trait]
impl Tool for RecallTool {
    fn id(&self) -> &str {
        "recall"
    }

    fn description(&self) -> &str {
        "recupera mensajes antiguos de esta conversación"
    }

    fn spec(&self) -> &str {
        SPEC
    }

    fn aliases(&self) -> &[&'static str] {
        &[
            "historial",
            "history",
            "memoria",
            "memory",
            "recuerdos",
            "recordar",
            "recalls",
            "recall_messages",
            "conversation_history",
            "search_history",
        ]
    }

    async fn execute(&self, payload: &str, ctx: &ToolContext) -> Result<ToolOutput, ToolError> {
        let query = payload.trim();
        if query.is_empty() {
            return Ok(ToolOutput::error(
                "La consulta está vacía. Escribe [H:RECALL] seguido de palabras clave.",
            ));
        }
        if query.chars().count() > 300 {
            return Ok(ToolOutput::error(
                "La consulta es demasiado larga. Usa pocas palabras clave.",
            ));
        }

        let messages = self
            .store
            .search_messages(ctx.session_id, query, 8)
            .map_err(|error| ToolError::Failed(error.to_string()))?;
        if messages.is_empty() {
            return Ok(ToolOutput::empty(format!(
                "No encontré mensajes antiguos que contengan «{query}»."
            )));
        }

        let mut content = String::new();
        content.push_str(&format!(
            "<recall_result query=\"{}\">\n",
            escape_attr(query)
        ));
        let mut used = 0usize;
        for message in &messages {
            let role = match message.role {
                estudiar_core::Role::User => "estudiante",
                estudiar_core::Role::Assistant => "tutor",
                estudiar_core::Role::System => "sistema",
            };
            let fragment = sanitize_untrusted(message.content.trim());
            let entry = format!(
                "<message role=\"{role}\" seq=\"{}\">\n{}\n</message>\n",
                message.seq, fragment
            );
            let tokens = estimate_tokens(&entry);
            if used + tokens > self.max_tokens && used > 0 {
                break;
            }
            used += tokens;
            content.push_str(&entry);
        }
        content.push_str("</recall_result>");
        content.push_str(
            "\n\nUsa estos recuerdos si son relevantes. Si no coinciden con la pregunta, dilo.",
        );
        Ok(ToolOutput::ok(content, Vec::new(), used))
    }
}

fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use estudiar_core::{
        ChatStore, EncryptionKey, LearnerLevel, NewMessage, NewSession, NewWorkspace,
    };
    use estudiar_store_sqlite::SqliteChatStore;

    #[tokio::test]
    async fn recupera_mensajes_antiguos() {
        let key = EncryptionKey::from_bytes([9u8; 32]);
        let store = Arc::new(SqliteChatStore::open_in_memory(&key).unwrap());
        let workspace = store
            .create_workspace(NewWorkspace {
                title: "Estudio".into(),
                description: None,
            })
            .unwrap();
        let session = store
            .create_session(NewSession {
                workspace_id: workspace.id,
                parent_session_id: None,
                fork_from_message_id: None,
                fork_quote: None,
                title: "Chat".into(),
                modality_id: "pedagogia".into(),
                subject: Some("cálculo".into()),
                level: LearnerLevel::Intermediate,
            })
            .unwrap();
        store
            .append_message(
                session.id,
                NewMessage::user("Explícame la regla de la cadena"),
            )
            .unwrap();
        store
            .append_message(
                session.id,
                NewMessage::assistant("La regla de la cadena compone derivadas.", None, None),
            )
            .unwrap();

        let tool = RecallTool::new(store);
        let out = tool
            .execute(
                "cadena",
                &ToolContext {
                    workspace_id: workspace.id,
                    session_id: session.id,
                    subject: Some("cálculo".into()),
                },
            )
            .await
            .unwrap();
        assert!(out.content.contains("regla de la cadena"));
        assert!(matches!(out.status, estudiar_core::ToolStatus::Ok));
    }

    #[tokio::test]
    async fn avisa_si_no_hay_recuerdos() {
        let key = EncryptionKey::from_bytes([9u8; 32]);
        let store = Arc::new(SqliteChatStore::open_in_memory(&key).unwrap());
        let workspace = store
            .create_workspace(NewWorkspace {
                title: "Estudio".into(),
                description: None,
            })
            .unwrap();
        let session = store
            .create_session(NewSession {
                workspace_id: workspace.id,
                parent_session_id: None,
                fork_from_message_id: None,
                fork_quote: None,
                title: "Chat".into(),
                modality_id: "pedagogia".into(),
                subject: None,
                level: LearnerLevel::Intermediate,
            })
            .unwrap();
        let tool = RecallTool::new(store);
        let out = tool
            .execute(
                "inexistente",
                &ToolContext {
                    workspace_id: workspace.id,
                    session_id: session.id,
                    subject: None,
                },
            )
            .await
            .unwrap();
        assert!(matches!(out.status, estudiar_core::ToolStatus::Empty));
    }
}
