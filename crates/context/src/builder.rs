//! Construcción determinista del prompt.
//!
//! El orden de los bloques está pensado para el cache de prefijo de los
//! proveedores: primero lo que casi nunca cambia (protocolo y herramientas),
//! después la modalidad, el perfil, el catálogo y la memoria. Lo volátil (el
//! historial y el mensaje actual) va al final. Si un bloque cambia, el cache se
//! invalida desde ese bloque hasta el final, nunca antes.

use estudiar_core::{estimate_tokens, ChatRequest, ChatTurn, Role};

use crate::budget::{truncate_to_tokens, ContextBudget};

/// Datos de entrada para construir una petición.
pub struct BuildInput<'a> {
    /// Protocolo, catálogo y especificaciones calientes de herramientas.
    pub tool_block: &'a str,
    /// Prompt de la modalidad con el perfil y los ajustes ya aplicados.
    pub base_system: &'a str,
    /// Catálogo compacto de la biblioteca.
    pub library_block: &'a str,
    /// Resumen y hechos de memoria.
    pub memory_block: &'a str,
    /// Historial persistido (sin el mensaje actual).
    pub history: &'a [ChatTurn],
    /// Mensaje actual del estudiante.
    pub user_input: &'a str,
    /// Temperatura de muestreo.
    pub temperature: f32,
    /// Límite de tokens de la respuesta, si la configuración lo fija.
    pub max_tokens: Option<u32>,
    /// Presupuesto.
    pub budget: &'a ContextBudget,
}

/// Informe de un bloque incluido en el prompt.
#[derive(Clone, Debug)]
pub struct SegmentReport {
    /// Nombre del bloque.
    pub name: &'static str,
    /// Tokens estimados.
    pub tokens: usize,
    /// Si se incluyó.
    pub included: bool,
    /// Si se recortó.
    pub truncated: bool,
}

/// Resultado de construir la petición.
#[derive(Clone, Debug)]
pub struct BuiltPrompt {
    /// Petición lista para el proveedor.
    pub request: ChatRequest,
    /// Informe de bloques, útil para depurar el cache.
    pub segments: Vec<SegmentReport>,
    /// Tokens estimados del prompt completo.
    pub total_tokens: usize,
}

/// Constructor puro y determinista.
#[derive(Clone, Debug, Default)]
pub struct PromptBuilder;

impl PromptBuilder {
    /// Construye la petición aplicando los presupuestos.
    pub fn build(&self, input: BuildInput<'_>) -> BuiltPrompt {
        let budget = input.budget;

        // 1) Bloques semi-estables, en orden de menor a mayor frecuencia de cambio.
        let tool_block = input.tool_block.trim();
        let base_system = input.base_system.trim();
        let library = truncate_to_tokens(input.library_block.trim(), budget.catalog_tokens);
        let memory = truncate_to_tokens(input.memory_block.trim(), budget.memory_tokens);

        let mut system_parts: Vec<&str> = Vec::new();
        if !tool_block.is_empty() {
            system_parts.push(tool_block);
        }
        if !base_system.is_empty() {
            system_parts.push(base_system);
        }
        if !library.is_empty() {
            system_parts.push(&library);
        }
        if !memory.is_empty() {
            system_parts.push(&memory);
        }
        let mut system = system_parts.join("\n\n");

        let system_tokens = estimate_tokens(&system);
        let history_available = budget
            .history_available(system_tokens)
            .max(300)
            .min(budget.history_tokens);

        // 2) Historial: conservamos lo más reciente y recortamos por el principio.
        let mut kept: Vec<ChatTurn> = Vec::new();
        let mut history_tokens = 0usize;
        for turn in input.history.iter().rev() {
            if turn.role == Role::System {
                continue;
            }
            let tokens = estimate_tokens(&turn.content);
            if !kept.is_empty() && history_tokens + tokens > history_available {
                break;
            }
            history_tokens += tokens;
            kept.push(turn.clone());
        }
        kept.reverse();

        // 3) Mensaje actual. No lo duplicamos si ya viene en el historial.
        let already_present = kept
            .last()
            .map(|turn| turn.role == Role::User && turn.content == input.user_input)
            .unwrap_or(false);
        if !already_present && !input.user_input.trim().is_empty() {
            kept.push(ChatTurn {
                role: Role::User,
                content: input.user_input.to_string(),
            });
        }

        let mut request = ChatRequest {
            system: (!system.is_empty()).then_some(system.clone()),
            messages: kept.clone(),
            temperature: input.temperature,
            max_tokens: input.max_tokens.or(Some(budget.output_tokens as u32)),
        };

        // 4) Garantía dura: si aun así nos pasamos, recortamos el historial más
        // antiguo y, en último extremo, los bloques opcionales.
        let mut total = prompt_tokens(&request);
        while total > budget.total_tokens && request.messages.len() > 1 {
            let first_user = request
                .messages
                .iter()
                .position(|turn| turn.role == Role::User)
                .unwrap_or(0);
            if first_user >= request.messages.len().saturating_sub(1) {
                break;
            }
            request.messages.remove(first_user);
            total = prompt_tokens(&request);
        }

        if total > budget.total_tokens {
            let excess = total - budget.total_tokens;
            let target = system_tokens.saturating_sub(excess);
            system = truncate_to_tokens(&system, target.max(200));
            request.system = (!system.is_empty()).then_some(system.clone());
            total = prompt_tokens(&request);
        }

        let segments = vec![
            SegmentReport {
                name: "tools",
                tokens: estimate_tokens(tool_block),
                included: !tool_block.is_empty(),
                truncated: false,
            },
            SegmentReport {
                name: "modality",
                tokens: estimate_tokens(base_system),
                included: !base_system.is_empty(),
                truncated: false,
            },
            SegmentReport {
                name: "library",
                tokens: estimate_tokens(&library),
                included: !library.is_empty(),
                truncated: library.len() < input.library_block.trim().len(),
            },
            SegmentReport {
                name: "memory",
                tokens: estimate_tokens(&memory),
                included: !memory.is_empty(),
                truncated: memory.len() < input.memory_block.trim().len(),
            },
            SegmentReport {
                name: "history",
                tokens: request
                    .messages
                    .iter()
                    .take(request.messages.len().saturating_sub(1))
                    .map(|turn| estimate_tokens(&turn.content))
                    .sum(),
                included: !request.messages.is_empty(),
                truncated: kept.len() < input.history.len() + 1,
            },
            SegmentReport {
                name: "user",
                tokens: estimate_tokens(input.user_input),
                included: !input.user_input.trim().is_empty(),
                truncated: false,
            },
        ];

        BuiltPrompt {
            request,
            segments,
            total_tokens: total,
        }
    }
}

fn prompt_tokens(request: &ChatRequest) -> usize {
    request
        .system
        .as_deref()
        .map(estimate_tokens)
        .unwrap_or(0)
        + request
            .messages
            .iter()
            .map(|turn| estimate_tokens(&turn.content) + 4)
            .sum::<usize>()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input<'a>(
        tool: &'a str,
        base: &'a str,
        history: &'a [ChatTurn],
        user: &'a str,
        budget: &'a ContextBudget,
    ) -> BuildInput<'a> {
        BuildInput {
            tool_block: tool,
            base_system: base,
            library_block: "",
            memory_block: "",
            history,
            user_input: user,
            temperature: 0.6,
            max_tokens: None,
            budget,
        }
    }

    #[test]
    fn el_protocolo_va_primero_y_el_mensaje_al_final() {
        let budget = ContextBudget::default();
        let history = vec![ChatTurn {
            role: Role::Assistant,
            content: "hola".into(),
        }];
        let built = PromptBuilder.build(input(
            "PROTOCOLO",
            "MODALIDAD",
            &history,
            "pregunta",
            &budget,
        ));
        let system = built.request.system.unwrap();
        assert!(system.starts_with("PROTOCOLO"));
        assert!(system.contains("MODALIDAD"));
        assert_eq!(
            built.request.messages.last().unwrap().content,
            "pregunta"
        );
    }

    #[test]
    fn es_determinista() {
        let budget = ContextBudget::default();
        let history = vec![ChatTurn {
            role: Role::User,
            content: "antes".into(),
        }];
        let a = PromptBuilder.build(input("T", "B", &history, "ahora", &budget));
        let b = PromptBuilder.build(input("T", "B", &history, "ahora", &budget));
        assert_eq!(a.request.system, b.request.system);
        assert_eq!(a.total_tokens, b.total_tokens);
        assert_eq!(a.request.messages.len(), b.request.messages.len());
    }

    #[test]
    fn no_duplica_el_mensaje_actual() {
        let budget = ContextBudget::default();
        let history = vec![ChatTurn {
            role: Role::User,
            content: "ahora".into(),
        }];
        let built = PromptBuilder.build(input("T", "B", &history, "ahora", &budget));
        assert_eq!(built.request.messages.len(), 1);
    }

    #[test]
    fn recorta_historial_antiguo() {
        let budget = ContextBudget {
            history_tokens: 20,
            ..ContextBudget::default()
        };
        let history: Vec<ChatTurn> = (0..20)
            .map(|index| ChatTurn {
                role: Role::User,
                content: format!("mensaje antiguo numero {index} con texto"),
            })
            .collect();
        let built = PromptBuilder.build(input("T", "B", &history, "actual", &budget));
        assert!(built.request.messages.len() < history.len() + 1);
        assert_eq!(
            built.request.messages.last().unwrap().content,
            "actual"
        );
        assert!(built.total_tokens <= budget.total_tokens);
    }

    #[test]
    fn respeta_el_presupuesto_total() {
        let budget = ContextBudget {
            total_tokens: 300,
            output_tokens: 100,
            ..ContextBudget::default()
        };
        let history: Vec<ChatTurn> = (0..100)
            .map(|index| ChatTurn {
                role: Role::User,
                content: format!("mensaje {index} con bastante texto para ocupar tokens"),
            })
            .collect();
        let built = PromptBuilder.build(input("PROTOCOLO", "MODALIDAD", &history, "final", &budget));
        assert!(built.total_tokens <= budget.total_tokens);
    }
}
