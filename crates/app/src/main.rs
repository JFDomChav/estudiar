//! **Estudiar** — chat de estudio con persistencia cifrada.
//!
//! Esta crate es el *composition root*: elige las implementaciones concretas de
//! cada contrato, las conecta y lanza la interfaz elegida.
//!
//! ```text
//!   ┌────────────┐   genera clave   ┌──────────────────────┐
//!   │  crypto    │ ───────────────▶ │ store-sqlite (cifrada)│
//!   └────────────┘                  └───────────┬──────────┘
//!                                                │ ChatStore
//!   ┌────────────┐      LlmProvider   ┌─────────▼──────────┐
//!   │    llm     │ ─────────────────▶ │      engine        │ ◀── modalities (Modality)
//!   └────────────┘                    └─────────┬──────────┘
//!                                                │
//!                                   ┌────────────┴────────────┐
//!                                   │ ui (web)   │   cli      │
//!                                   └────────────┴────────────┘
//! ```
//!
//! La interfaz web es la opción por defecto; `--cli` conserva la de terminal.

mod bootstrap;
mod cli;
mod config;
mod engine;
mod ui;

use anyhow::Result;

use crate::config::Interface;

#[tokio::main]
async fn main() -> Result<()> {
    let config = config::AppConfig::from_env()?;

    match config.interface {
        Interface::Browser => ui::run(config).await,
        Interface::Terminal => {
            let passphrase = config.resolve_passphrase()?;
            let engine = bootstrap::build_engine(&config, &passphrase)?;
            cli::run(engine, config).await
        }
    }
}
