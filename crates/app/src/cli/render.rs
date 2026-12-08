//! Presentación por pantalla.

use std::io::IsTerminal;

use estudiar_core::{Message, ModalityRegistry, Role, Session, SessionSummary, Usage};

/// Indica si conviene usar color en la salida.
pub fn color_enabled() -> bool {
    std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

fn paint(code: &str, text: &str) -> String {
    if color_enabled() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

/// Texto en negrita (o sin formato si no hay color).
pub fn bold_text(text: &str) -> String {
    paint("1", text)
}

/// Texto atenuado.
pub fn dim_text(text: &str) -> String {
    paint("2", text)
}

fn cyan_text(text: &str) -> String {
    paint("36", text)
}

fn green_text(text: &str) -> String {
    paint("32", text)
}

fn yellow_text(text: &str) -> String {
    paint("33", text)
}

fn red_text(text: &str) -> String {
    paint("31", text)
}

fn magenta_text(text: &str) -> String {
    paint("35", text)
}

/// Etiqueta del indicador de entrada.
pub fn prompt_label(label: &str) -> String {
    format!("{}", bold_text(&format!("{label}>")))
}

/// Cabecera de bienvenida.
pub fn print_banner(db_path: &str, provider_id: &str, model: &str) {
    println!();
    println!("{}", bold_text("Estudiar · chat de estudio con persistencia cifrada"));
    println!("{} {}", dim_text("Base de datos:"), db_path);
    println!("{} {} ({})", dim_text("Modelo:"), model, provider_id);
    println!("{} {}", dim_text("Cifrado:"), "SQLite + SQLCipher (AES-256)");
    println!(
        "Escribe {} en una sesión para ver las órdenes disponibles.",
        cyan_text("/ayuda")
    );
    println!();
}

/// Menú principal.
pub fn print_main_menu() {
    println!(
        "{} {} · {} {} · {} {} · {} {}",
        cyan_text("n"),
        "nueva sesión",
        cyan_text("m"),
        "modalidades",
        cyan_text("a"),
        "ayuda",
        cyan_text("s"),
        "salir"
    );
}

/// Lista de sesiones.
pub fn print_sessions(sessions: &[SessionSummary]) {
    if sessions.is_empty() {
        println!("{}", dim_text("(no hay sesiones todavía)"));
        return;
    }
    println!("{}", bold_text("Sesiones:"));
    for (index, session) in sessions.iter().enumerate() {
        println!(
            "  {:>2}. {}  {}  {}",
            index + 1,
            session.title,
            magenta_text(&format!("[{}]", session.modality_id)),
            dim_text(&format!(
                "{} mensajes · nivel {} · {}",
                session.message_count,
                session.level.label(),
                session.updated_at.format("%Y-%m-%d %H:%M")
            )),
        );
    }
}

/// Lista de modalidades disponibles.
pub fn print_modalities(registry: &ModalityRegistry) {
    println!("{}", bold_text("Modalidades disponibles:"));
    for (index, modality) in registry.all().enumerate() {
        println!(
            "  {:>2}. {} {}",
            index + 1,
            bold_text(modality.title()),
            dim_text(&format!("({})", modality.id())),
        );
        println!("      {}", modality.description());
    }
}

/// Niveles de estudiante.
pub fn print_levels() {
    println!(
        "{}  {}",
        bold_text("Nivel:"),
        dim_text("1) principiante · 2) intermedio · 3) avanzado")
    );
}

/// Cabecera de una sesión abierta.
pub fn print_session_header(session: &Session) {
    println!();
    println!(
        "{} {}  {}",
        bold_text("==="),
        bold_text(&session.title),
        dim_text(&format!("(modalidad: {})", session.modality_id)),
    );
    println!();
}

/// Información detallada de una sesión.
pub fn print_session_info(session: &Session) {
    println!("{}", bold_text("Información de la sesión:"));
    println!("  {} {}", dim_text("Título:"), session.title);
    println!("  {} {}", dim_text("Modalidad:"), session.modality_id);
    println!(
        "  {} {}",
        dim_text("Tema:"),
        session.subject.as_deref().unwrap_or("(sin definir)")
    );
    println!("  {} {}", dim_text("Nivel:"), session.level.label());
    println!(
        "  {} {}",
        dim_text("Creada:"),
        session.created_at.format("%Y-%m-%d %H:%M")
    );
}

/// Ayuda general del menú principal.
pub fn print_help_main() {
    println!("{}", bold_text("Ayuda · menú principal"));
    println!("  <número>        abrir una sesión de la lista");
    println!("  n               crear una sesión nueva");
    println!("  m               ver las modalidades disponibles");
    println!("  s               salir de la aplicación");
    println!("   (dentro de una sesión, escribe /ayuda)");
}

/// Ayuda dentro de una sesión, incluyendo las órdenes de su modalidad.
pub fn print_session_help(registry: &ModalityRegistry, modality_id: &str) {
    println!("{}", bold_text("Ayuda · dentro de la sesión"));
    println!("  Escribe un mensaje y pulsa Enter para enviarlo al modelo.");
    println!("  /ayuda            esta ayuda");
    println!("  /info             información de la sesión");
    println!("  /renombrar <tit>  cambia el título");
    println!("  /salir            vuelve al menú principal");

    if let Some(modality) = registry.get(modality_id) {
        let commands = modality.commands();
        if !commands.is_empty() {
            println!();
            println!(
                "{} ({})",
                bold_text("Órdenes de la modalidad"),
                modality.title()
            );
            for command in commands {
                println!("  {:<24} {}", command.usage, command.description);
            }
        }
    }
}

/// Un mensaje del historial.
pub fn print_message(message: &Message) {
    match message.role {
        Role::User => print_user(&message.content),
        Role::Assistant => print_assistant(&message.content, None),
        Role::System => {
            println!("{} {}", dim_text("sistema:"), dim_text(&message.content));
        }
    }
}

/// Mensaje del estudiante.
pub fn print_user(text: &str) {
    println!();
    println!("{} {}", cyan_text("tú:"), text);
}

/// Respuesta del modelo.
pub fn print_assistant(text: &str, usage: Option<&Usage>) {
    println!();
    println!("{}", green_text("maestro:"));
    println!("{text}");
    if let Some(usage) = usage {
        if let Some(tokens) = usage.completion_tokens {
            println!("{}", dim_text(&format!("  ({tokens} tokens)")));
        }
    }
    println!();
}

/// Indicador de espera.
pub fn print_thinking() {
    println!("{}", dim_text("  … pensando"));
}

/// Aviso.
pub fn print_warn(text: &str) {
    println!("{} {}", yellow_text("aviso:"), text);
}

/// Confirmación.
pub fn print_ok(text: &str) {
    println!("{} {}", green_text("ok:"), text);
}

/// Error.
pub fn print_error(text: &str) {
    println!("{} {}", red_text("error:"), text);
}
