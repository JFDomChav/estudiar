//! Construcción del prompt con presupuestos de tokens y orden favorable al
//! cache de prefijo.

mod budget;
mod builder;

pub use budget::{truncate_to_tokens, ContextBudget};
pub use builder::{BuildInput, BuiltPrompt, PromptBuilder, SegmentReport};
