//! Bucle de interacción (REPL).

use std::io::Write;

use anyhow::{Context, Result};
use tokio::io::{AsyncBufReadExt, BufReader, Stdin};

use estudiar_core::{LearnerLevel, Session};

use crate::config::AppConfig;
use crate::engine::ChatEngine;

use super::commands::{parse, SlashCommand};
use super::render;

type Reader = BufReader<Stdin>;

/// Punto de entrada de la interfaz.
pub async fn run(engine: ChatEngine, config: AppConfig) -> Result<()> {
    render::print_banner(
        &config.db_path.display().to_string(),
        engine.llm().id(),
        engine.llm().model(),
    );

    let mut reader = BufReader::new(tokio::io::stdin());

    loop {
        // Los forks se guardan, pero no se listan como conversaciones
        // principales en la interfaz de terminal.
        let sessions: Vec<_> = engine
            .list_sessions()?
            .into_iter()
            .filter(|session| session.parent_session_id.is_none())
            .collect();
        render::print_sessions(&sessions);
        render::print_main_menu();

        let Some(line) = prompt(&mut reader, "opción").await? else {
            break;
        };

        match line.trim() {
            "" => continue,
            "s" | "salir" | "q" | "quit" | "exit" => break,
            "n" | "nueva" | "nuevo" => {
                if let Some(session) = create_session(&engine, &config, &mut reader).await? {
                    session_loop(&engine, &session, &mut reader).await?;
                }
            }
            "m" | "modalidades" | "mods" => render::print_modalities(engine.modalities()),
            "a" | "ayuda" | "help" => render::print_help_main(),
            other => match other.parse::<usize>() {
                Ok(index) if index >= 1 && index <= sessions.len() => {
                    let summary = &sessions[index - 1];
                    if let Some(session) = engine.get_session(summary.id)? {
                        session_loop(&engine, &session, &mut reader).await?;
                    }
                }
                _ => render::print_warn(
                    "Escribe el número de una sesión, 'n' para crear una, 'm' para ver modalidades o 's' para salir.",
                ),
            },
        }
    }

    println!("{}", render::dim_text("Hasta luego."));
    Ok(())
}

/// Asistente para crear una sesión nueva.
async fn create_session(
    engine: &ChatEngine,
    config: &AppConfig,
    reader: &mut Reader,
) -> Result<Option<Session>> {
    render::print_modalities(engine.modalities());

    let modality_id = loop {
        let Some(answer) = prompt(reader, "modalidad [1]").await? else {
            return Ok(None);
        };
        let answer = answer.trim();

        if answer.is_empty() {
            break default_modality(engine, config);
        }
        if let Ok(index) = answer.parse::<usize>() {
            if let Some(modality) = engine.modalities().all().nth(index.saturating_sub(1)) {
                break modality.id().to_string();
            }
        }
        if engine.modalities().get(answer).is_some() {
            break answer.to_string();
        }
        render::print_warn("Modalidad no válida: elige un número o un identificador.");
    };

    let subject = match prompt(reader, "tema (opcional)").await? {
        Some(value) if !value.trim().is_empty() => Some(value.trim().to_string()),
        Some(_) => None,
        None => return Ok(None),
    };

    let level = loop {
        render::print_levels();
        let Some(answer) = prompt(reader, "nivel [2]").await? else {
            return Ok(None);
        };
        match answer.trim() {
            "" | "2" => break LearnerLevel::Intermediate,
            "1" => break LearnerLevel::Beginner,
            "3" => break LearnerLevel::Advanced,
            _ => render::print_warn("Nivel no válido: 1, 2 o 3."),
        }
    };

    let session = engine.start_session(&modality_id, subject, level, None)?;
    render::print_ok("Sesión creada.");
    Ok(Some(session))
}

fn default_modality(engine: &ChatEngine, config: &AppConfig) -> String {
    if engine.modalities().get(&config.default_modality).is_some() {
        config.default_modality.clone()
    } else {
        engine
            .modalities()
            .all()
            .next()
            .map(|modality| modality.id().to_string())
            .unwrap_or_else(|| "pedagogia".to_string())
    }
}

/// Bucle dentro de una sesión.
async fn session_loop(engine: &ChatEngine, session: &Session, reader: &mut Reader) -> Result<()> {
    render::print_session_header(session);

    for message in engine.history(session.id)? {
        render::print_message(&message);
    }

    loop {
        let Some(input) = prompt(reader, "tú").await? else {
            return Ok(());
        };
        let input = input.trim();
        if input.is_empty() {
            continue;
        }

        if let Some(command) = parse(input) {
            match command {
                SlashCommand::Exit => return Ok(()),
                SlashCommand::Help => {
                    render::print_session_help(engine.modalities(), &session.modality_id)
                }
                SlashCommand::Info => render::print_session_info(session),
                SlashCommand::Modalities => render::print_modalities(engine.modalities()),
                SlashCommand::Sessions => render::print_warn(
                    "Ya estás dentro de una sesión. Usa /salir para volver al menú principal.",
                ),
                SlashCommand::Rename(title) => {
                    if title.trim().is_empty() {
                        render::print_warn("Uso: /renombrar <nuevo título>");
                    } else {
                        engine.rename_session(session.id, title.trim())?;
                        render::print_ok("Sesión renombrada.");
                    }
                }
                SlashCommand::Modality(name, args) => {
                    let expansion = engine
                        .modalities()
                        .get(&session.modality_id)
                        .and_then(|modality| modality.expand_command(name, args));
                    match expansion {
                        Some(instruction) => send(engine, session, &instruction).await?,
                        None => render::print_warn(&format!(
                            "La orden /{name} no existe en esta modalidad. Usa /ayuda."
                        )),
                    }
                }
            }
            continue;
        }

        send(engine, session, input).await?;
    }
}

/// Envía un texto al modelo y muestra la respuesta.
async fn send(engine: &ChatEngine, session: &Session, text: &str) -> Result<()> {
    render::print_user(text);
    render::print_thinking();
    match engine.send(session.id, text).await {
        Ok(response) => render::print_assistant(&response.content, response.usage.as_ref()),
        Err(error) => render::print_error(&format!("no se pudo obtener respuesta: {error:#}")),
    }
    Ok(())
}

/// Muestra una etiqueta y lee una línea. Devuelve `None` al final de la entrada.
async fn prompt(reader: &mut Reader, label: &str) -> Result<Option<String>> {
    print!("{} ", render::prompt_label(label));
    std::io::stdout().flush().ok();

    let mut line = String::new();
    let read = reader
        .read_line(&mut line)
        .await
        .context("no se pudo leer la entrada")?;
    if read == 0 {
        return Ok(None);
    }
    Ok(Some(line.trim_end_matches(['\r', '\n']).to_string()))
}
