//! Biblioteca local basada en referencias a archivos.
//!
//! El contenido de los documentos **no se copia** a SQLite ni a un blob: el
//! manifiesto guarda la ruta canónica del archivo original, sus metadatos y los
//! rangos de bytes de cada fragmento. Al buscar se lee el archivo y se corta el
//! rango correspondiente. Si el archivo desaparece, el documento se marca como
//! `missing` y deja de aparecer en el catálogo.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use estudiar_core::{
    ChunkHit, DocumentEntry, DocumentStatus, KnowledgeBase, MissingDocument, RetrievalError,
    SearchQuery, SearchResult, WorkspaceId,
};

use crate::chunk::{chunk_document, first_heading, first_paragraph};
use crate::normalize::{contains_terms, normalize_text, tokenize};

const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const VALIDATION_INTERVAL: Duration = Duration::from_secs(5);

/// Biblioteca local.
pub struct Library {
    root: PathBuf,
    manifest_path: PathBuf,
    state: Mutex<State>,
    last_validation: Mutex<Option<Instant>>,
}

struct State {
    documents: Vec<StoredDocument>,
    document_frequency: HashMap<String, u32>,
    total_chunks: usize,
    average_terms: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Manifest {
    version: u32,
    documents: Vec<StoredDocument>,
}

impl Default for Manifest {
    fn default() -> Self {
        Self {
            version: 1,
            documents: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StoredDocument {
    id: String,
    title: String,
    summary: String,
    #[serde(default)]
    subject: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    source_path: String,
    #[serde(default)]
    aliases: Vec<String>,
    sha: String,
    size: u64,
    #[serde(default)]
    modified: Option<i64>,
    status: DocumentStatus,
    chunks: Vec<StoredChunk>,
    created_at: String,
    updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StoredChunk {
    id: String,
    ordinal: usize,
    heading_path: String,
    start: usize,
    end: usize,
    tokens: usize,
    terms: BTreeMap<String, u32>,
}

impl State {
    fn rebuild(&mut self) {
        let mut document_frequency: HashMap<String, u32> = HashMap::new();
        let mut total_terms = 0usize;
        let mut total_chunks = 0usize;

        for document in &self.documents {
            for chunk in &document.chunks {
                total_chunks += 1;
                total_terms += chunk.terms.values().copied().sum::<u32>() as usize;
                for term in chunk.terms.keys() {
                    *document_frequency.entry(term.clone()).or_insert(0) += 1;
                }
            }
        }

        self.document_frequency = document_frequency;
        self.total_chunks = total_chunks;
        self.average_terms = if total_chunks == 0 {
            0.0
        } else {
            total_terms as f64 / total_chunks as f64
        };
    }
}

impl Library {
    /// Abre (o crea) la biblioteca en `root`.
    pub fn open(root: impl AsRef<Path>) -> Result<Self, RetrievalError> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(&root).map_err(io_error)?;
        fs::create_dir_all(root.join("refs")).map_err(io_error)?;
        let manifest_path = root.join("library.json");

        let manifest = if manifest_path.exists() {
            let raw = fs::read_to_string(&manifest_path).map_err(io_error)?;
            serde_json::from_str::<Manifest>(&raw)
                .map_err(|error| RetrievalError::Index(format!("manifiesto dañado: {error}")))?
        } else {
            Manifest::default()
        };

        let mut state = State {
            documents: manifest.documents,
            document_frequency: HashMap::new(),
            total_chunks: 0,
            average_terms: 0.0,
        };
        for document in &mut state.documents {
            if document.id.is_empty() {
                document.id = Uuid::new_v4().to_string();
            }
            if document.aliases.is_empty() {
                document.aliases = Vec::new();
            }
        }
        state.rebuild();

        let library = Self {
            root,
            manifest_path,
            state: Mutex::new(state),
            last_validation: Mutex::new(Some(Instant::now())),
        };
        library.refresh()?;
        Ok(library)
    }

    /// Arranca un hilo que vuelve a comprobar las rutas cada `interval`.
    ///
    /// Es un hilo detached: vive lo que vive la aplicación. La comprobación
    /// también se hace de forma perezosa antes de cada catálogo o búsqueda.
    pub fn spawn_watcher(self: &Arc<Self>, interval: Duration) {
        let library = Arc::clone(self);
        std::thread::Builder::new()
            .name("estudiar-library-watch".into())
            .spawn(move || loop {
                std::thread::sleep(interval);
                let _ = library.refresh();
            })
            .ok();
    }

    fn validate_if_due(&self) -> Result<(), RetrievalError> {
        let due = {
            let mut last = self
                .last_validation
                .lock()
                .map_err(|_| RetrievalError::Io("estado de validación bloqueado".into()))?;
            match *last {
                Some(instant) if instant.elapsed() < VALIDATION_INTERVAL => false,
                _ => {
                    *last = Some(Instant::now());
                    true
                }
            }
        };
        if due {
            self.refresh()?;
        }
        Ok(())
    }

    fn save(&self, state: &State) -> Result<(), RetrievalError> {
        let manifest = Manifest {
            version: 1,
            documents: state.documents.clone(),
        };
        let data = serde_json::to_string_pretty(&manifest)
            .map_err(|error| RetrievalError::Index(error.to_string()))?;
        let temporary = self.manifest_path.with_extension("json.tmp");
        fs::write(&temporary, data).map_err(io_error)?;
        if self.manifest_path.exists() {
            fs::remove_file(&self.manifest_path).map_err(io_error)?;
        }
        fs::rename(&temporary, &self.manifest_path).map_err(io_error)?;
        Ok(())
    }

    fn write_ref(&self, document: &StoredDocument) {
        let path = self.root.join("refs").join(format!("{}.json", document.id));
        let data = serde_json::json!({
            "id": document.id,
            "source_path": document.source_path,
            "aliases": document.aliases,
        });
        let _ = fs::write(path, data.to_string());
    }

    fn remove_ref(&self, id: &str) {
        let _ = fs::remove_file(self.root.join("refs").join(format!("{id}.json")));
    }

    fn entry(document: &StoredDocument) -> DocumentEntry {
        DocumentEntry {
            id: document.id.clone(),
            title: document.title.clone(),
            summary: document.summary.clone(),
            subject: document.subject.clone(),
            tags: document.tags.clone(),
            source_path: document.source_path.clone(),
            status: document.status,
            chunk_count: document.chunks.len(),
            updated_at: parse_datetime(&document.updated_at),
        }
    }

    fn refresh_locked(&self, state: &mut State) -> bool {
        let mut changed = false;
        for document in &mut state.documents {
            let before_status = document.status;
            let before_path = document.source_path.clone();

            if Path::new(&document.source_path).is_file() {
                document.status = DocumentStatus::Active;
            } else if let Some(alias) = document
                .aliases
                .iter()
                .find(|path| Path::new(path).is_file())
                .cloned()
            {
                document.source_path = alias.clone();
                document.aliases.retain(|path| path != &alias);
                document.status = DocumentStatus::Active;
            } else {
                document.status = DocumentStatus::Missing;
            }

            if document.status != before_status || document.source_path != before_path {
                changed = true;
                self.write_ref(document);
            }
        }
        changed
    }

    fn read_text(path: &str) -> Result<String, RetrievalError> {
        let metadata = fs::metadata(path).map_err(io_error)?;
        if !metadata.is_file() {
            return Err(RetrievalError::Invalid(format!(
                "la ruta no es un archivo: {path}"
            )));
        }
        if metadata.len() > MAX_FILE_BYTES {
            return Err(RetrievalError::Invalid(format!(
                "el archivo supera el límite de {} bytes",
                MAX_FILE_BYTES
            )));
        }
        let text = fs::read_to_string(path).map_err(|error| {
            RetrievalError::Invalid(format!("no se pudo leer como UTF-8: {error}"))
        })?;
        Ok(text
            .strip_prefix('\u{feff}')
            .unwrap_or(&text)
            .to_string())
    }

    fn reindex(document: &mut StoredDocument, text: &str) {
        document.sha = fnv1a(text.as_bytes());
        document.size = text.len() as u64;
        document.chunks = chunk_document(text)
            .into_iter()
            .map(|chunk| StoredChunk {
                id: format!("{}:{}", document.id, chunk.ordinal),
                ordinal: chunk.ordinal,
                heading_path: chunk.heading_path,
                start: chunk.start,
                end: chunk.end,
                tokens: chunk.tokens,
                terms: chunk.terms,
            })
            .collect();
        document.updated_at = now_string();
    }

    fn metadata_stamp(path: &str) -> Option<(u64, Option<i64>)> {
        let metadata = fs::metadata(path).ok()?;
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs() as i64);
        Some((metadata.len(), modified))
    }

    fn ensure_fresh(document: &mut StoredDocument) -> bool {
        if document.status != DocumentStatus::Active {
            return false;
        }
        let Some((size, modified)) = Self::metadata_stamp(&document.source_path) else {
            document.status = DocumentStatus::Missing;
            return true;
        };
        if size == document.size && modified == document.modified {
            return false;
        }
        match Self::read_text(&document.source_path) {
            Ok(text) => {
                Self::reindex(document, &text);
                document.title = title_for(&document.source_path, &text);
                document.summary = first_paragraph(&text).unwrap_or_default();
                document.modified = modified;
                true
            }
            Err(_) => {
                document.status = DocumentStatus::Missing;
                true
            }
        }
    }

    fn add_locked(
        &self,
        state: &mut State,
        canonical: String,
        text: &str,
        subject: Option<String>,
        tags: Vec<String>,
    ) -> Result<DocumentEntry, RetrievalError> {
        let sha = fnv1a(text.as_bytes());
        let metadata = fs::metadata(&canonical).map_err(io_error)?;
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs() as i64);

        let existing = state.documents.iter().position(|document| {
            document.source_path == canonical || document.aliases.iter().any(|path| path == &canonical)
        });

        let index = match existing {
            Some(index) => {
                let document = &mut state.documents[index];
                document.status = DocumentStatus::Active;
                document.size = metadata.len();
                document.modified = modified;
                if subject.is_some() {
                    document.subject = subject;
                }
                if !tags.is_empty() {
                    document.tags = tags;
                }
                Self::reindex(document, text);
                document.title = title_for(&canonical, text);
                document.summary = first_paragraph(text).unwrap_or_default();
                index
            }
            None => {
                if let Some(index) = state.documents.iter().position(|document| document.sha == sha) {
                    let document = &mut state.documents[index];
                    if document.source_path != canonical
                        && !document.aliases.iter().any(|path| path == &canonical)
                    {
                        document.aliases.push(canonical.clone());
                    }
                    if !Path::new(&document.source_path).is_file() {
                        document.source_path = canonical.clone();
                        document.aliases.retain(|path| path != &canonical);
                    }
                    document.status = DocumentStatus::Active;
                    document.size = metadata.len();
                    document.modified = modified;
                    if subject.is_some() {
                        document.subject = subject;
                    }
                    if !tags.is_empty() {
                        document.tags = tags;
                    }
                    index
                } else {
                    let id = Uuid::new_v4().to_string();
                    let mut document = StoredDocument {
                        id: id.clone(),
                        title: title_for(&canonical, text),
                        summary: first_paragraph(text).unwrap_or_default(),
                        subject,
                        tags,
                        source_path: canonical.clone(),
                        aliases: Vec::new(),
                        sha,
                        size: metadata.len(),
                        modified,
                        status: DocumentStatus::Active,
                        chunks: Vec::new(),
                        created_at: now_string(),
                        updated_at: now_string(),
                    };
                    Self::reindex(&mut document, text);
                    state.documents.push(document);
                    state.documents.len() - 1
                }
            }
        };

        state.rebuild();
        let entry = Self::entry(&state.documents[index]);
        self.write_ref(&state.documents[index]);
        self.save(state)?;
        Ok(entry)
    }
}

impl Library {
    /// Lista los documentos de esta biblioteca.
    pub fn documents(&self) -> Result<Vec<DocumentEntry>, RetrievalError> {
        self.validate_if_due()?;
        let state = self
            .state
            .lock()
            .map_err(|_| RetrievalError::Io("biblioteca bloqueada".into()))?;
        Ok(state.documents.iter().map(Self::entry).collect())
    }

    /// Añade o reindexa un documento.
    pub fn add_path(
        &self,
        path: &str,
        subject: Option<String>,
        tags: Vec<String>,
    ) -> Result<DocumentEntry, RetrievalError> {
        let path = path.trim();
        if path.is_empty() {
            return Err(RetrievalError::Invalid("la ruta está vacía".into()));
        }
        let canonical = fs::canonicalize(path).map_err(|error| {
            RetrievalError::Invalid(format!("no se encontró el archivo: {error}"))
        })?;
        let extension = canonical
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| value.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(extension.as_str(), "md" | "markdown" | "txt") {
            return Err(RetrievalError::Invalid(
                "por ahora solo se admiten archivos .md, .markdown y .txt".into(),
            ));
        }
        let canonical = canonical.to_string_lossy().to_string();
        let text = Self::read_text(&canonical)?;

        self.validate_if_due()?;
        let mut state = self
            .state
            .lock()
            .map_err(|_| RetrievalError::Io("biblioteca bloqueada".into()))?;
        self.add_locked(&mut state, canonical, &text, subject, tags)
    }

    /// Quita un documento del índice.
    pub fn remove(&self, id: &str) -> Result<(), RetrievalError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| RetrievalError::Io("biblioteca bloqueada".into()))?;
        let Some(index) = state.documents.iter().position(|document| document.id == id) else {
            return Err(RetrievalError::NotFound(id.to_string()));
        };
        state.documents.remove(index);
        state.rebuild();
        self.remove_ref(id);
        self.save(&state)?;
        Ok(())
    }

    /// Comprueba rutas y reindexa archivos cambiados.
    pub fn refresh(&self) -> Result<Vec<DocumentEntry>, RetrievalError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| RetrievalError::Io("biblioteca bloqueada".into()))?;
        let mut changed = self.refresh_locked(&mut state);
        for document in &mut state.documents {
            if Self::ensure_fresh(document) {
                changed = true;
            }
        }
        if changed {
            state.rebuild();
            self.save(&state)?;
        }
        Ok(state.documents.iter().map(Self::entry).collect())
    }

    /// Busca fragmentos en esta biblioteca.
    pub fn search(&self, query: &SearchQuery) -> Result<SearchResult, RetrievalError> {
        self.validate_if_due()?;
        let terms = tokenize(&query.text);
        let mut state = self
            .state
            .lock()
            .map_err(|_| RetrievalError::Io("biblioteca bloqueada".into()))?;

        let mut changed = self.refresh_locked(&mut state);
        for document in &mut state.documents {
            if Self::ensure_fresh(document) {
                changed = true;
            }
        }
        if changed {
            state.rebuild();
            self.save(&state)?;
        }

        let missing: Vec<MissingDocument> = state
            .documents
            .iter()
            .filter(|document| document.status == DocumentStatus::Missing)
            .filter(|document| {
                contains_terms(&document.title, &query.text)
                    || normalize_text(&query.text).contains(&normalize_text(&document.title))
            })
            .map(|document| MissingDocument {
                id: document.id.clone(),
                title: document.title.clone(),
            })
            .collect();

        if terms.is_empty() {
            return Ok(SearchResult {
                hits: Vec::new(),
                missing,
            });
        }

        let unique_terms: Vec<&String> = {
            let mut set = HashSet::new();
            terms.iter().filter(|term| set.insert(term.as_str())).collect()
        };

        let total_chunks = state.total_chunks.max(1) as f64;
        let average = state.average_terms.max(1.0);
        let k1 = 1.2f64;
        let b = 0.75f64;
        let mut candidates: Vec<(usize, usize, f64)> = Vec::new();

        for (document_index, document) in state.documents.iter().enumerate() {
            if document.status != DocumentStatus::Active {
                continue;
            }
            let title = normalize_text(&document.title);
            let summary = normalize_text(&document.summary);
            let subject = document
                .subject
                .as_deref()
                .map(normalize_text)
                .unwrap_or_default();

            for (chunk_index, chunk) in document.chunks.iter().enumerate() {
                let document_length = chunk.terms.values().copied().sum::<u32>() as f64;
                let heading = normalize_text(&chunk.heading_path);
                let mut score = 0.0f64;

                for term in &unique_terms {
                    let frequency = chunk.terms.get(*term).copied().unwrap_or(0) as f64;
                    if frequency == 0.0 {
                        continue;
                    }
                    let df = state
                        .document_frequency
                        .get(*term)
                        .copied()
                        .unwrap_or(0) as f64;
                    let idf = (1.0 + (total_chunks - df + 0.5) / (df + 0.5)).ln();
                    score += idf
                        * (frequency * (k1 + 1.0))
                        / (frequency + k1 * (1.0 - b + b * document_length / average));
                    if title.contains(term.as_str()) {
                        score += 0.8;
                    }
                    if summary.contains(term.as_str()) {
                        score += 0.3;
                    }
                    if heading.contains(term.as_str()) {
                        score += 0.4;
                    }
                    if subject.contains(term.as_str()) {
                        score += 0.2;
                    }
                }

                if score > 0.0 {
                    candidates.push((document_index, chunk_index, score));
                }
            }
        }

        candidates.sort_by(|left, right| {
            right
                .2
                .partial_cmp(&left.2)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| left.0.cmp(&right.0))
                .then_with(|| left.1.cmp(&right.1))
        });

        let mut seen_sections: HashSet<(String, String)> = HashSet::new();
        let mut hits = Vec::new();
        let mut used_tokens = 0usize;

        for (document_index, chunk_index, score) in candidates {
            if hits.len() >= query.k {
                break;
            }
            let document = &state.documents[document_index];
            let chunk = &document.chunks[chunk_index];
            let key = (document.id.clone(), chunk.heading_path.clone());
            if !seen_sections.insert(key) {
                continue;
            }

            let Ok(text) = fs::read_to_string(&document.source_path) else {
                continue;
            };
            let start = chunk.start.min(text.len());
            let end = chunk.end.min(text.len());
            if start >= end
                || !text.is_char_boundary(start)
                || !text.is_char_boundary(end)
            {
                continue;
            }
            let fragment = text[start..end].trim();
            if fragment.is_empty() {
                continue;
            }
            let tokens = estudiar_core::estimate_tokens(fragment);
            if used_tokens + tokens > query.max_tokens && used_tokens > 0 {
                break;
            }
            used_tokens += tokens;
            hits.push(ChunkHit {
                doc_id: document.id.clone(),
                doc_title: document.title.clone(),
                section: if chunk.heading_path.is_empty() {
                    document.title.clone()
                } else {
                    chunk.heading_path.clone()
                },
                text: fragment.to_string(),
                score: score as f32,
                ordinal: chunk.ordinal,
            });
        }

        Ok(SearchResult { hits, missing })
    }
}

/// Implementación vacía, útil cuando el motor arranca sin biblioteca.
pub struct EmptyKnowledge;

impl KnowledgeBase for EmptyKnowledge {
    fn documents(&self, _workspace: WorkspaceId) -> Result<Vec<DocumentEntry>, RetrievalError> {
        Ok(Vec::new())
    }

    fn add_path(
        &self,
        _workspace: WorkspaceId,
        _path: &str,
        _subject: Option<String>,
        _tags: Vec<String>,
    ) -> Result<DocumentEntry, RetrievalError> {
        Err(RetrievalError::Invalid("la biblioteca no está disponible".into()))
    }

    fn remove(&self, _workspace: WorkspaceId, _id: &str) -> Result<(), RetrievalError> {
        Ok(())
    }

    fn refresh(&self, _workspace: WorkspaceId) -> Result<Vec<DocumentEntry>, RetrievalError> {
        Ok(Vec::new())
    }

    fn search(
        &self,
        _workspace: WorkspaceId,
        _query: &SearchQuery,
    ) -> Result<SearchResult, RetrievalError> {
        Ok(SearchResult::default())
    }
}

fn title_for(path: &str, text: &str) -> String {
    first_heading(text)
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| {
            Path::new(path)
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or("Documento")
                .to_string()
        })
}

fn now_string() -> String {
    Utc::now().to_rfc3339()
}

fn parse_datetime(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .map(|date| date.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

fn io_error(error: std::io::Error) -> RetrievalError {
    RetrievalError::Io(error.to_string())
}

/// Hash FNV-1a de 64 bits. Sirve para deduplicar contenido sin dependencias.
fn fnv1a(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directory() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "estudiar-rag-test-{}-{}",
            std::process::id(),
            Uuid::new_v4()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn write(dir: &Path, name: &str, content: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn ingiere_y_recupera_por_contenido() {
        let dir = directory();
        let file = write(
            &dir,
            "calculo.md",
            "# Cálculo\n\n## Derivadas\n\nLa regla de la cadena permite derivar composiciones.\n\n## Integrales\n\nLa integral acumula áreas.",
        );
        let library = Library::open(dir.join("library")).unwrap();
        let entry = library
            .add_path(file.to_str().unwrap(), Some("matemáticas".into()), vec!["apuntes".into()])
            .unwrap();
        assert_eq!(entry.status, DocumentStatus::Active);
        assert!(entry.title.contains("Cálculo"));

        let result = library
            .search(&SearchQuery {
                text: "regla de la cadena".into(),
                k: 5,
                max_tokens: 800,
                subject: Some("matemáticas".into()),
            })
            .unwrap();
        assert!(!result.hits.is_empty());
        assert!(result.hits[0].text.contains("cadena"));
    }

    #[test]
    fn no_duplica_el_mismo_archivo() {
        let dir = directory();
        let file = write(&dir, "a.md", "# A\n\nContenido único.");
        let library = Library::open(dir.join("library")).unwrap();
        library.add_path(file.to_str().unwrap(), None, Vec::new()).unwrap();
        library.add_path(file.to_str().unwrap(), None, Vec::new()).unwrap();
        assert_eq!(library.documents().unwrap().len(), 1);
    }

    #[test]
    fn deduplica_contenido_en_rutas_distintas() {
        let dir = directory();
        let a = write(&dir, "a.md", "# A\n\nMismo contenido.");
        let b = write(&dir, "b.md", "# A\n\nMismo contenido.");
        let library = Library::open(dir.join("library")).unwrap();
        library.add_path(a.to_str().unwrap(), None, Vec::new()).unwrap();
        library.add_path(b.to_str().unwrap(), None, Vec::new()).unwrap();
        assert_eq!(library.documents().unwrap().len(), 1);
    }

    #[test]
    fn marca_desaparecido_y_lo_omite_salvo_que_se_pregunte() {
        let dir = directory();
        let file = write(&dir, "historia.md", "# Historia\n\nLa Revolución Industrial.");
        let library = Library::open(dir.join("library")).unwrap();
        let entry = library
            .add_path(file.to_str().unwrap(), None, Vec::new())
            .unwrap();
        fs::remove_file(&file).unwrap();

        let documents = library.refresh().unwrap();
        assert_eq!(documents[0].status, DocumentStatus::Missing);

        let unrelated = library
            .search(&SearchQuery {
                text: "derivadas".into(),
                k: 5,
                max_tokens: 500,
                subject: None,
            })
            .unwrap();
        assert!(unrelated.missing.is_empty());

        let explicit = library
            .search(&SearchQuery {
                text: "historia".into(),
                k: 5,
                max_tokens: 500,
                subject: None,
            })
            .unwrap();
        assert_eq!(explicit.missing.len(), 1);
        assert_eq!(explicit.missing[0].id, entry.id);
    }

    #[test]
    fn reindexa_si_el_archivo_cambia() {
        let dir = directory();
        let file = write(&dir, "tema.md", "# Tema\n\nContenido antiguo sobre matrices.");
        let library = Library::open(dir.join("library")).unwrap();
        library.add_path(file.to_str().unwrap(), None, Vec::new()).unwrap();

        std::thread::sleep(Duration::from_millis(1100));
        fs::write(&file, "# Tema\n\nContenido nuevo sobre determinantes.").unwrap();
        let result = library
            .search(&SearchQuery {
                text: "determinantes".into(),
                k: 5,
                max_tokens: 500,
                subject: None,
            })
            .unwrap();
        assert!(!result.hits.is_empty());
        assert!(result.hits[0].text.contains("determinantes"));
    }

    #[test]
    fn elimina_documento() {
        let dir = directory();
        let file = write(&dir, "x.md", "# X\n\nContenido.");
        let library = Library::open(dir.join("library")).unwrap();
        let entry = library.add_path(file.to_str().unwrap(), None, Vec::new()).unwrap();
        library.remove(&entry.id).unwrap();
        assert!(library.documents().unwrap().is_empty());
    }

    #[test]
    fn el_manifiesto_no_copia_el_texto_completo() {
        let dir = directory();
        let hidden = "Este detalle aparece solo en el cuerpo y no debe copiarse al manifiesto";
        let file = write(
            &dir,
            "calculo.md",
            &format!("# Cálculo\n\nResumen inicial.\n\n{hidden}."),
        );
        let library = Library::open(dir.join("library")).unwrap();
        library
            .add_path(file.to_str().unwrap(), None, Vec::new())
            .unwrap();
        let manifest = fs::read_to_string(dir.join("library").join("library.json")).unwrap();
        assert!(!manifest.contains(hidden));
        assert!(manifest.contains("\"start\""));
        assert!(manifest.contains("\"source_path\""));
    }

    #[test]
    fn rechaza_extensiones_no_admitidas() {
        let dir = directory();
        let file = write(&dir, "x.pdf", "no es texto");
        let library = Library::open(dir.join("library")).unwrap();
        assert!(library.add_path(file.to_str().unwrap(), None, Vec::new()).is_err());
    }

    #[test]
    fn la_busqueda_ignora_acentos() {
        let dir = directory();
        let file = write(&dir, "algebra.md", "# Álgebra\n\nLos determinantes y las matrices.");
        let library = Library::open(dir.join("library")).unwrap();
        library.add_path(file.to_str().unwrap(), None, Vec::new()).unwrap();
        let result = library
            .search(&SearchQuery {
                text: "algebra determinantes".into(),
                k: 5,
                max_tokens: 500,
                subject: None,
            })
            .unwrap();
        assert!(!result.hits.is_empty());
    }
}
