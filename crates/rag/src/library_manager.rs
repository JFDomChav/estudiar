//! Bibliotecas separadas por **sesión de estudio**.
//!
//! Cada `Workspace` tiene su propio directorio:
//!
//! ```text
//! library/
//! ├── <workspace-id>/
//! │   ├── library.json
//! │   └── refs/
//! └── <otro-workspace-id>/
//! ```
//!
//! Los chats de una misma sesión comparten la biblioteca. Borrar un chat no
//! toca los documentos; borrar la sesión sí puede eliminar su biblioteca.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use estudiar_core::{
    DocumentEntry, KnowledgeBase, RetrievalError, SearchQuery, SearchResult, WorkspaceId,
};

use crate::library::Library;

/// Gestor de bibliotecas por sesión.
pub struct LibraryManager {
    root: PathBuf,
    libraries: Mutex<HashMap<WorkspaceId, Arc<Library>>>,
}

impl LibraryManager {
    /// Abre el gestor y todas las bibliotecas de sesión existentes.
    ///
    /// Si encuentra el formato antiguo (una única biblioteca global en
    /// `root/library.json`), la migra a `default_workspace` para no perder los
    /// documentos ya indexados.
    pub fn open(
        root: impl AsRef<Path>,
        default_workspace: Option<WorkspaceId>,
    ) -> Result<Self, RetrievalError> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(&root).map_err(io_error)?;

        if let Some(workspace) = default_workspace {
            migrate_legacy(&root, workspace)?;
        }

        let mut libraries = HashMap::new();
        for entry in fs::read_dir(&root).map_err(io_error)? {
            let entry = entry.map_err(io_error)?;
            let path = entry.path();
            if !path.is_dir() || !path.join("library.json").is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
                continue;
            };
            let Ok(workspace) = name.parse::<WorkspaceId>() else {
                continue;
            };
            libraries.insert(workspace, Arc::new(Library::open(&path)?));
        }

        Ok(Self {
            root,
            libraries: Mutex::new(libraries),
        })
    }

    /// Devuelve (y abre si hace falta) la biblioteca de una sesión.
    fn library(&self, workspace: WorkspaceId) -> Result<Arc<Library>, RetrievalError> {
        if let Some(library) = self
            .libraries
            .lock()
            .map_err(|_| RetrievalError::Io("bibliotecas bloqueadas".into()))?
            .get(&workspace)
            .cloned()
        {
            return Ok(library);
        }

        let path = self.root.join(workspace.to_string());
        let library = Arc::new(Library::open(&path)?);
        let mut libraries = self
            .libraries
            .lock()
            .map_err(|_| RetrievalError::Io("bibliotecas bloqueadas".into()))?;
        Ok(libraries
            .entry(workspace)
            .or_insert_with(|| Arc::clone(&library))
            .clone())
    }

    /// Arranca un hilo que comprueba las rutas de todas las bibliotecas abiertas.
    pub fn spawn_watcher(self: &Arc<Self>, interval: Duration) {
        let manager = Arc::clone(self);
        std::thread::Builder::new()
            .name("estudiar-library-watch".into())
            .spawn(move || loop {
                std::thread::sleep(interval);
                let libraries: Vec<Arc<Library>> = match manager.libraries.lock() {
                    Ok(libraries) => libraries.values().cloned().collect(),
                    Err(_) => continue,
                };
                for library in libraries {
                    let _ = library.refresh();
                }
            })
            .ok();
    }

    /// Ruta raíz de todas las bibliotecas.
    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl KnowledgeBase for LibraryManager {
    fn documents(&self, workspace: WorkspaceId) -> Result<Vec<DocumentEntry>, RetrievalError> {
        self.library(workspace)?.documents()
    }

    fn add_path(
        &self,
        workspace: WorkspaceId,
        path: &str,
        subject: Option<String>,
        tags: Vec<String>,
    ) -> Result<DocumentEntry, RetrievalError> {
        self.library(workspace)?.add_path(path, subject, tags)
    }

    fn remove(&self, workspace: WorkspaceId, id: &str) -> Result<(), RetrievalError> {
        self.library(workspace)?.remove(id)
    }

    fn refresh(&self, workspace: WorkspaceId) -> Result<Vec<DocumentEntry>, RetrievalError> {
        self.library(workspace)?.refresh()
    }

    fn search(
        &self,
        workspace: WorkspaceId,
        query: &SearchQuery,
    ) -> Result<SearchResult, RetrievalError> {
        self.library(workspace)?.search(query)
    }

    fn remove_workspace(&self, workspace: WorkspaceId) -> Result<(), RetrievalError> {
        if let Ok(mut libraries) = self.libraries.lock() {
            libraries.remove(&workspace);
        }
        let path = self.root.join(workspace.to_string());
        if path.exists() {
            fs::remove_dir_all(&path).map_err(io_error)?;
        }
        Ok(())
    }
}

fn migrate_legacy(root: &Path, workspace: WorkspaceId) -> Result<(), RetrievalError> {
    let legacy_manifest = root.join("library.json");
    if !legacy_manifest.is_file() {
        return Ok(());
    }

    let target = root.join(workspace.to_string());
    fs::create_dir_all(&target).map_err(io_error)?;
    if !target.join("library.json").exists() {
        fs::rename(&legacy_manifest, target.join("library.json")).map_err(io_error)?;
    }

    let legacy_refs = root.join("refs");
    if legacy_refs.is_dir() {
        let target_refs = target.join("refs");
        fs::create_dir_all(&target_refs).map_err(io_error)?;
        for entry in fs::read_dir(&legacy_refs).map_err(io_error)? {
            let entry = entry.map_err(io_error)?;
            let destination = target_refs.join(entry.file_name());
            if destination.exists() {
                let _ = fs::remove_file(entry.path());
            } else if let Err(error) = fs::rename(entry.path(), &destination) {
                let _ = fs::remove_file(entry.path());
                eprintln!("[estudiar] no se pudo migrar referencia de biblioteca: {error}");
            }
        }
        let _ = fs::remove_dir(&legacy_refs);
    }
    Ok(())
}

fn io_error(error: std::io::Error) -> RetrievalError {
    RetrievalError::Io(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Library;

    fn directory() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "estudiar-library-manager-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn document(dir: &Path, name: &str, content: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn cada_sesion_tiene_su_propia_biblioteca() {
        let dir = directory();
        let manager = LibraryManager::open(dir.join("library"), None).unwrap();
        let workspace_a = WorkspaceId::new();
        let workspace_b = WorkspaceId::new();
        let file = document(&dir, "a.md", "# Álgebra\n\nMatrices y determinantes.");

        manager
            .add_path(workspace_a, file.to_str().unwrap(), None, Vec::new())
            .unwrap();
        assert_eq!(manager.documents(workspace_a).unwrap().len(), 1);
        assert!(manager.documents(workspace_b).unwrap().is_empty());

        let result = manager
            .search(
                workspace_b,
                &SearchQuery {
                    text: "matrices".into(),
                    k: 5,
                    max_tokens: 500,
                    subject: None,
                },
            )
            .unwrap();
        assert!(result.hits.is_empty());
    }

    #[test]
    fn borrar_una_sesion_no_toca_las_demas() {
        let dir = directory();
        let manager = LibraryManager::open(dir.join("library"), None).unwrap();
        let workspace_a = WorkspaceId::new();
        let workspace_b = WorkspaceId::new();
        let a = document(&dir, "a.md", "# A\n\nContenido A.");
        let b = document(&dir, "b.md", "# B\n\nContenido B.");
        manager
            .add_path(workspace_a, a.to_str().unwrap(), None, Vec::new())
            .unwrap();
        manager
            .add_path(workspace_b, b.to_str().unwrap(), None, Vec::new())
            .unwrap();

        manager.remove_workspace(workspace_a).unwrap();
        assert!(manager.documents(workspace_a).unwrap().is_empty());
        assert_eq!(manager.documents(workspace_b).unwrap().len(), 1);
    }

    #[test]
    fn migra_la_biblioteca_global_antigua() {
        let dir = directory();
        let file = document(&dir, "antiguo.md", "# Antiguo\n\nContenido previo.");
        {
            let legacy = Library::open(dir.join("library")).unwrap();
            legacy
                .add_path(file.to_str().unwrap(), None, Vec::new())
                .unwrap();
        }
        let workspace = WorkspaceId::new();
        let manager = LibraryManager::open(dir.join("library"), Some(workspace)).unwrap();
        assert_eq!(manager.documents(workspace).unwrap().len(), 1);
    }
}
