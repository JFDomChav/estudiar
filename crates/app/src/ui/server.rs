//! Servidor HTTP local de la interfaz web.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::routing::{get, post};
use axum::Router;
use tokio::net::TcpListener;

use crate::config::AppConfig;

use super::{api, assets, state::UiState};

/// Arranca la interfaz web y abre el navegador si corresponde.
pub async fn run(config: AppConfig) -> Result<()> {
    let open_browser = config.open_browser;
    let host = config.host.clone();
    let port = config.port;
    let state = Arc::new(UiState::new(config));

    // Si la frase de paso vino por el entorno, se intenta abrir sin preguntar.
    if let Some(passphrase) = state.config.passphrase.clone() {
        if !passphrase.is_empty() {
            if let Err(message) = state.unlock(&passphrase).await {
                eprintln!("[estudiar] {message}");
            }
        }
    }

    let app = Router::new()
        .route("/api/bootstrap", get(api::bootstrap))
        .route("/api/unlock", post(api::unlock))
        .route(
            "/api/workspaces",
            get(api::list_workspaces).post(api::create_workspace),
        )
        .route(
            "/api/workspaces/{id}",
            axum::routing::patch(api::rename_workspace).delete(api::delete_workspace),
        )
        .route(
            "/api/sessions",
            get(api::list_sessions).post(api::create_session),
        )
        .route(
            "/api/sessions/{id}",
            get(api::get_session)
                .patch(api::rename_session)
                .delete(api::delete_session),
        )
        .route(
            "/api/sessions/{id}/modality",
            axum::routing::patch(api::set_session_modality),
        )
        .route("/api/sessions/{id}/fork", post(api::fork_session))
        .route("/api/sessions/{id}/messages", post(api::send_message))
        .route(
            "/api/sessions/{id}/memory",
            get(api::get_memory).delete(api::clear_memory),
        )
        .route(
            "/api/workspaces/{id}/library",
            get(api::list_library).post(api::add_library_document),
        )
        .route(
            "/api/workspaces/{id}/library/refresh",
            post(api::refresh_library),
        )
        .route(
            "/api/workspaces/{id}/library/pick",
            post(api::pick_library_documents),
        )
        .route(
            "/api/workspaces/{id}/library/{doc_id}",
            axum::routing::delete(api::delete_library_document),
        )
        .route("/api/settings", get(api::get_settings))
        .route(
            "/api/settings/global",
            axum::routing::put(api::save_global_settings),
        )
        .route(
            "/api/settings/workspaces/{id}",
            axum::routing::put(api::save_local_settings),
        )
        .route("/api/modalities", post(api::create_custom_modality))
        .route(
            "/api/modalities/{id}",
            axum::routing::delete(api::delete_custom_modality),
        )
        .fallback(get(assets::serve))
        .with_state(state);

    let ip: IpAddr = host
        .parse()
        .with_context(|| format!("dirección local no válida: {host}"))?;
    let address = SocketAddr::new(ip, port);
    let listener = match TcpListener::bind(address).await {
        Ok(listener) => listener,
        Err(error) if port != 0 => {
            eprintln!(
                "[estudiar] el puerto {port} no está disponible ({error}); se usará uno libre."
            );
            TcpListener::bind(SocketAddr::new(ip, 0))
                .await
                .context("no se pudo abrir el servidor local")?
        }
        Err(error) => return Err(error).context("no se pudo abrir el servidor local"),
    };

    let local = listener.local_addr()?;
    let display = if local.ip().is_unspecified() {
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), local.port())
    } else {
        local
    };
    let url = format!("http://{display}");

    println!("Estudiar está listo en {url}");
    println!("Deja esta ventana abierta mientras estudias. Pulsa Ctrl+C para salir.");

    if open_browser {
        open_in_browser(&url);
    }

    axum::serve(listener, app)
        .await
        .context("el servidor local se detuvo")?;
    Ok(())
}

fn open_in_browser(url: &str) {
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();

    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(url).spawn();

    #[cfg(target_os = "linux")]
    let result = std::process::Command::new("xdg-open").arg(url).spawn();

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    let result: std::io::Result<std::process::Child> = Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "sistema operativo sin apertura automática",
    ));

    if let Err(error) = result {
        eprintln!("[estudiar] abre {url} en tu navegador ({error})");
    }
}
