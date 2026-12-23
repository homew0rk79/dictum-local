//! Managed, in-process local inference. No terminal, service, or audio files are needed.
use super::{prosody, TranscribeError, TranscribeOpts, Transcript};
use crate::audio::AudioChunk;
use anyhow::{bail, Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::{Cursor, Read, Write},
    path::{Component, Path, PathBuf},
    sync::{mpsc, Mutex, OnceLock},
};
use tokio_util::sync::CancellationToken;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModel {
    pub id: String,
    pub name: String,
    pub engine: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub ram_gb: u32,
    pub license: String,
    pub languages: Vec<String>,
    pub live: bool,
    pub files: HashMap<String, String>,
    pub archive: bool,
}
pub fn catalogue() -> Vec<LocalModel> {
    serde_json::from_str(include_str!("../../catalog/local-models.json"))
        .expect("local model catalogue")
}
pub fn model(id: &str) -> Result<LocalModel> {
    catalogue()
        .into_iter()
        .find(|m| m.id == id)
        .context("Choose a model from the local catalogue.")
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub model: LocalModel,
    pub installed: bool,
    pub downloaded: u64,
    pub downloading: bool,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub id: String,
    pub downloaded: u64,
    pub total: u64,
    pub phase: String,
}

pub struct ModelManager {
    pub root: PathBuf,
    downloads: Mutex<HashMap<String, CancellationToken>>,
}
impl ModelManager {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            downloads: Mutex::new(HashMap::new()),
        }
    }
    pub fn list(&self) -> Vec<ModelStatus> {
        let downloads = self.downloads.lock().expect("downloads");
        catalogue()
            .into_iter()
            .map(|m| ModelStatus {
                installed: self.root.join(&m.id).join("ready.json").is_file(),
                downloaded: std::fs::metadata(self.root.join(format!("{}.part", m.id)))
                    .map_or(0, |m| m.len()),
                downloading: downloads.contains_key(&m.id),
                model: m,
            })
            .collect()
    }
    pub fn pause(&self, id: &str) {
        if let Some(token) = self.downloads.lock().expect("downloads").get(id) {
            token.cancel();
        }
    }
    pub async fn download(
        &self,
        id: &str,
        progress: impl Fn(DownloadProgress) + Send + Sync,
    ) -> Result<()> {
        let m = model(id)?;
        std::fs::create_dir_all(&self.root)?;
        let token = CancellationToken::new();
        {
            let mut downloads = self.downloads.lock().expect("downloads");
            if downloads.contains_key(id) {
                bail!("This download is already running.");
            }
            downloads.insert(id.into(), token.clone());
        }
        let result = self.download_inner(&m, &token, &progress).await;
        self.downloads.lock().expect("downloads").remove(id);
        result
    }
    pub async fn import(
        &self,
        id: &str,
        source: PathBuf,
        progress: impl Fn(DownloadProgress) + Send + Sync,
    ) -> Result<()> {
        let m = model(id)?;
        let source = checked_import_path(&source, false)?;
        let root = checked_import_path(&self.root, true)?;
        anyhow::ensure!(
            !source.starts_with(&root) && !root.starts_with(&source),
            "invalidModelSource"
        );
        std::fs::create_dir_all(&root)?;
        let token = CancellationToken::new();
        {
            let mut downloads = self.downloads.lock().expect("downloads");
            anyhow::ensure!(
                !downloads.contains_key(id),
                "This model is already being installed."
            );
            downloads.insert(id.into(), token.clone());
        }
        let report = model_progress(&m, &progress);
        let staging = self.root.join(format!("{}.import", uuid::Uuid::new_v4()));
        let result = async {
            std::fs::create_dir(&staging)?;
            let result = self
                .import_inner(&m, source, &staging, &token, &report)
                .await;
            result.and(remove_owned_dir(&self.root, &staging))
        }
        .await;
        self.downloads.lock().expect("downloads").remove(id);
        result
    }
    async fn import_inner(
        &self,
        m: &LocalModel,
        mut source: PathBuf,
        staging: &Path,
        token: &CancellationToken,
        report: &(impl Fn(u64, &str) + Send + Sync),
    ) -> Result<()> {
        let destination = self.root.join(&m.id);
        anyhow::ensure!(
            !destination.join("ready.json").is_file(),
            "This model is already installed."
        );
        if m.archive && source.is_dir() {
            let model = m.clone();
            let target = staging.to_owned();
            let cancel = token.clone();
            report(0, "installing");
            let copied = tokio::task::spawn_blocking(move || {
                copy_model_folder(&model, &source, &target, cancel)
            })
            .await?;
            if token.is_cancelled() {
                report(0, "paused");
                return Ok(());
            }
            copied?;
            anyhow::ensure!(
                !destination.exists(),
                "The model destination already exists."
            );
            activate_directory(staging, &destination)?;
            report(m.size, "installed");
            return Ok(());
        }
        if source.is_dir() {
            source.push(&m.files["model"]);
        }
        let info = local_import_metadata(&source).context("invalidModelSource")?;
        anyhow::ensure!(
            info.is_file() && info.len() == m.size,
            "This file does not match the selected model package. Use the original catalogue file."
        );
        anyhow::ensure!(
            fs2::available_space(&self.root)?
                > m.size * (if m.archive { 4 } else { 3 }) + 64 * 1024 * 1024,
            "Not enough free disk space to import this model."
        );
        let package = staging.join("package.part");
        tokio::fs::copy(source, &package).await?;
        anyhow::ensure!(
            tokio::fs::metadata(&package).await?.len() == m.size,
            "invalidModelSource"
        );
        self.install_package(m, package, token, report).await
    }
    async fn download_inner(
        &self,
        m: &LocalModel,
        token: &CancellationToken,
        progress: &(impl Fn(DownloadProgress) + Send + Sync),
    ) -> Result<()> {
        let partial = self.root.join(format!("{}.part", m.id));
        let mut downloaded = std::fs::metadata(&partial).map_or(0, |m| m.len());
        if downloaded > m.size {
            std::fs::remove_file(&partial)?;
            downloaded = 0;
        }
        let required = m.size.saturating_sub(downloaded)
            + m.size * (if m.archive { 3 } else { 2 })
            + 64 * 1024 * 1024;
        anyhow::ensure!(
            fs2::available_space(&self.root)? > required,
            "Not enough free disk space. Choose a smaller model or free some space."
        );
        let report = model_progress(m, progress);
        if downloaded < m.size {
            let client = reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(15))
                .build()?;
            let mut request = client.get(&m.url);
            if downloaded > 0 {
                request = request.header("Range", format!("bytes={downloaded}-"));
            }
            let response = tokio::select! {_=token.cancelled()=>{report(downloaded,"paused");return Ok(());},r=request.send()=>r?};
            anyhow::ensure!(
                response.status().is_success(),
                "The model download service is unavailable. Retry later."
            );
            if response.status() == reqwest::StatusCode::PARTIAL_CONTENT {
                let range = response
                    .headers()
                    .get("content-range")
                    .and_then(|h| h.to_str().ok())
                    .unwrap_or("");
                anyhow::ensure!(
                    range.starts_with(&format!("bytes {downloaded}-")),
                    "The server could not resume this download."
                );
            } else {
                downloaded = 0;
            }
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(downloaded == 0)
                .append(downloaded > 0)
                .open(&partial)?;
            let mut stream = response.bytes_stream();
            let mut last = std::time::Instant::now();
            loop {
                let chunk = tokio::select! {_=token.cancelled()=>{file.flush()?;report(downloaded,"paused");return Ok(());},chunk=stream.next()=>chunk};
                let Some(chunk) = chunk else {
                    break;
                };
                let chunk = chunk?;
                anyhow::ensure!(
                    downloaded + chunk.len() as u64 <= m.size,
                    "Unexpected model size. Download stopped."
                );
                file.write_all(&chunk)?;
                downloaded += chunk.len() as u64;
                if last.elapsed().as_millis() > 100 {
                    report(downloaded, "downloading");
                    last = std::time::Instant::now();
                }
            }
            file.flush()?;
        }
        anyhow::ensure!(
            downloaded == m.size,
            "The download was interrupted. Resume it to continue."
        );
        self.install_package(m, partial, token, &report).await
    }
    async fn install_package(
        &self,
        m: &LocalModel,
        partial: PathBuf,
        token: &CancellationToken,
        report: &(impl Fn(u64, &str) + Send + Sync),
    ) -> Result<()> {
        let downloaded = m.size;
        report(downloaded, "verifying");
        let p = partial.clone();
        let expected = m.sha256.clone();
        let verify_token = token.clone();
        let valid = tokio::task::spawn_blocking(move || verify_hash(&p, &expected, &verify_token))
            .await??;
        if token.is_cancelled() {
            report(downloaded, "paused");
            return Ok(());
        }
        if !valid {
            std::fs::remove_file(&partial)?;
            bail!("The downloaded model failed verification. Please download it again.");
        }
        let staging = partial.with_extension("extract");
        remove_owned_dir(&self.root, &staging)?;
        std::fs::create_dir_all(&staging)?;
        if m.archive {
            report(downloaded, "installing");
            let path = partial.clone();
            let target = staging.clone();
            let install_token = token.clone();
            let result =
                tokio::task::spawn_blocking(move || extract_archive(&path, &target, install_token))
                    .await?;
            if token.is_cancelled() {
                report(downloaded, "paused");
                return Ok(());
            }
            result?;
        } else {
            std::fs::copy(&partial, staging.join(&m.files["model"]))?;
        }
        if token.is_cancelled() {
            report(downloaded, "paused");
            return Ok(());
        }
        for file in m.files.values() {
            anyhow::ensure!(
                staging.join(file).exists(),
                "The model package is incomplete. Please download it again."
            );
        }
        std::fs::write(staging.join("ready.json"), serde_json::to_vec(m)?)?;
        let destination = self.root.join(&m.id);
        remove_owned_dir(&self.root, &destination)?;
        // Antivirus/indexing can briefly keep freshly extracted model files open
        // on Windows. Retry activation without re-downloading a verified package.
        let mut attempt = 0;
        loop {
            match activate_directory(&staging, &destination) {
                Ok(()) => break,
                Err(error)
                    if error.kind() == std::io::ErrorKind::PermissionDenied && attempt < 20 =>
                {
                    attempt += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                }
                Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                    // Some Windows folders keep a directory handle open longer
                    // than individual files. Activate by copying only verified
                    // data, writing the ready marker last. A failed copy never
                    // advertises an incomplete model as installed.
                    let from = staging.clone();
                    let to = destination.clone();
                    tokio::task::spawn_blocking(move || copy_verified_installation(&from, &to))
                        .await??;
                    let _ = remove_owned_dir(&self.root, &staging);
                    break;
                }
                Err(error) => return Err(error).context("Could not activate the local model"),
            }
        }
        std::fs::remove_file(partial)?;
        report(downloaded, "installed");
        Ok(())
    }
    pub fn delete(&self, id: &str) -> Result<()> {
        model(id)?;
        let downloads = self.downloads.lock().expect("downloads");
        anyhow::ensure!(
            !downloads.contains_key(id),
            "Pause this download before removing the model."
        );
        remove_owned_dir(&self.root, &self.root.join(id))?;
        remove_owned_dir(&self.root, &self.root.join(format!("{id}.extract")))?;
        let p = self.root.join(format!("{id}.part"));
        if p.is_file() {
            std::fs::remove_file(p)?;
        }
        Ok(())
    }
}
fn model_progress<'a>(
    m: &'a LocalModel,
    progress: &'a (impl Fn(DownloadProgress) + Send + Sync),
) -> impl Fn(u64, &str) + Send + Sync + 'a {
    |downloaded, phase| {
        progress(DownloadProgress {
            id: m.id.clone(),
            downloaded,
            total: m.size,
            phase: phase.into(),
        })
    }
}

fn checked_import_path(source: &Path, allow_missing_leaf: bool) -> Result<PathBuf> {
    let path = std::path::absolute(source).context("invalidModelSource")?;
    #[cfg(windows)]
    {
        use std::{os::windows::ffi::OsStrExt, path::Prefix};
        use windows::{core::PCWSTR, Win32::Storage::FileSystem::GetDriveTypeW};
        anyhow::ensure!(
            matches!(path.components().next(), Some(Component::Prefix(prefix))
                if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))),
            "invalidModelSource"
        );
        let drive: PathBuf = path.components().take(2).collect();
        let drive: Vec<u16> = drive.as_os_str().encode_wide().chain(Some(0)).collect();
        // Win32 local drive types: removable, fixed, CD-ROM, and RAM disk.
        anyhow::ensure!(
            matches!(
                unsafe { GetDriveTypeW(PCWSTR(drive.as_ptr())) },
                2 | 3 | 5 | 6
            ),
            "invalidModelSource"
        );
    }
    let mut entry = PathBuf::new();
    let mut components = path.components().peekable();
    while let Some(component) = components.next() {
        anyhow::ensure!(component != Component::ParentDir, "invalidModelSource");
        entry.push(component);
        if matches!(component, Component::Normal(_)) {
            if let Err(error) = local_import_metadata(&entry) {
                if allow_missing_leaf
                    && components.peek().is_none()
                    && error
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                {
                    let parent = path.parent().context("invalidModelSource")?;
                    return Ok(parent.canonicalize()?.join(component.as_os_str()));
                }
                return Err(error).context("invalidModelSource");
            }
        }
    }
    path.canonicalize().context("invalidModelSource")
}

fn local_import_metadata(path: &Path) -> Result<std::fs::Metadata> {
    let metadata = std::fs::symlink_metadata(path)?;
    anyhow::ensure!(!metadata.file_type().is_symlink(), "invalidModelSource");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
            FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT,
        };
        let rejected = FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_REPARSE_POINT;
        anyhow::ensure!(
            metadata.file_attributes() & rejected.0 == 0,
            "invalidModelSource"
        );
    }
    Ok(metadata)
}

fn copy_model_folder(
    m: &LocalModel,
    source: &Path,
    target: &Path,
    token: CancellationToken,
) -> Result<()> {
    let mut files: Vec<PathBuf> = m
        .files
        .iter()
        .filter(|(key, _)| key.as_str() != "tokenizer")
        .map(|(_, value)| PathBuf::from(value))
        .collect();
    if let Some(tokenizer) = m.files.get("tokenizer") {
        let metadata =
            local_import_metadata(&source.join(tokenizer)).context("incompleteModelFolder")?;
        anyhow::ensure!(metadata.is_dir(), "incompleteModelFolder");
        std::fs::create_dir(target.join(tokenizer))?;
        files.extend(
            ["vocab.json", "merges.txt", "tokenizer_config.json"]
                .map(|name| Path::new(tokenizer).join(name)),
        );
    }
    for file in &files {
        let metadata =
            local_import_metadata(&source.join(file)).context("incompleteModelFolder")?;
        anyhow::ensure!(
            metadata.is_file() && metadata.len() > 0,
            "incompleteModelFolder"
        );
    }
    for file in files {
        let mut input = CancellableRead {
            reader: std::fs::File::open(source.join(&file))?,
            token: token.clone(),
        };
        let mut output = std::fs::File::create_new(target.join(file))?;
        anyhow::ensure!(
            std::io::copy(&mut input, &mut output)? > 0,
            "incompleteModelFolder"
        );
    }
    std::fs::write(target.join("ready.json"), serde_json::to_vec(m)?)?;
    Ok(())
}

fn copy_verified_installation(source: &Path, destination: &Path) -> Result<()> {
    fn copy_data(source: &Path, destination: &Path) -> Result<()> {
        std::fs::create_dir_all(destination)?;
        for entry in std::fs::read_dir(source)? {
            let entry = entry?;
            if entry.file_name() == "ready.json" {
                continue;
            }
            let kind = entry.file_type()?;
            anyhow::ensure!(
                !kind.is_symlink(),
                "Links are not allowed in model packages."
            );
            let target = destination.join(entry.file_name());
            if kind.is_dir() {
                copy_data(&entry.path(), &target)?;
            } else {
                std::fs::copy(entry.path(), target)?;
            }
        }
        Ok(())
    }
    copy_data(source, destination)?;
    std::fs::copy(source.join("ready.json"), destination.join("ready.json"))?;
    Ok(())
}
// MoveFileW works on supported Windows 10 file systems where Rust's newer
// handle-based directory rename can return ERROR_ACCESS_DENIED.
fn activate_directory(source: &Path, destination: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::{core::PCWSTR, Win32::Storage::FileSystem::MoveFileW};
        let from: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
        let to: Vec<u16> = destination
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        unsafe { MoveFileW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr())) }
            .map_err(|_| std::io::Error::last_os_error())
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(source, destination)
    }
}
fn remove_owned_dir(root: &Path, path: &Path) -> Result<()> {
    if path.exists() {
        let root = root.canonicalize()?;
        let resolved = path.canonicalize()?;
        anyhow::ensure!(
            resolved.starts_with(&root)
                && resolved != root
                && !std::fs::symlink_metadata(path)?.file_type().is_symlink(),
            "Model path is outside the model directory."
        );
        std::fs::remove_dir_all(path)?;
    }
    Ok(())
}
fn verify_hash(path: &Path, expected: &str, token: &CancellationToken) -> Result<bool> {
    let mut reader = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        if token.is_cancelled() {
            return Ok(false);
        }
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(format!("{:x}", hash.finalize()) == expected)
}
struct CancellableRead<R> {
    reader: R,
    token: CancellationToken,
}
impl<R: Read> Read for CancellableRead<R> {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        if self.token.is_cancelled() {
            return Err(std::io::Error::other("Model installation paused"));
        }
        self.reader.read(bytes)
    }
}
fn extract_archive(path: &Path, target: &Path, token: CancellationToken) -> Result<()> {
    let decoder = bzip2::read::BzDecoder::new(CancellableRead {
        reader: std::fs::File::open(path)?,
        token,
    });
    let mut archive = tar::Archive::new(decoder);
    let mut total = 0u64;
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let mut components = path.components();
        components.next();
        let relative: PathBuf = components.collect();
        anyhow::ensure!(
            relative
                .components()
                .all(|c| matches!(c, Component::Normal(_))),
            "Unsafe model archive path."
        );
        if relative.as_os_str().is_empty() {
            continue;
        }
        let kind = entry.header().entry_type();
        anyhow::ensure!(
            kind.is_file() || kind.is_dir(),
            "Links are not allowed in model packages."
        );
        let destination = target.join(relative);
        if kind.is_dir() {
            std::fs::create_dir_all(destination)?;
            continue;
        }
        let extension = destination
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        anyhow::ensure!(
            !matches!(
                extension.to_ascii_lowercase().as_str(),
                "exe" | "dll" | "bat" | "cmd" | "ps1" | "py" | "sh"
            ),
            "Executable files are not allowed in model packages."
        );
        total += entry.size();
        anyhow::ensure!(
            total < 16 * 1024 * 1024 * 1024,
            "Model archive exceeds its installation size limit."
        );
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        entry.unpack(destination)?;
    }
    Ok(())
}

enum Engine {
    Whisper(WhisperContext),
    Offline(sherpa_onnx::OfflineRecognizer),
}
struct Work {
    model: LocalModel,
    root: PathBuf,
    audio: Vec<u8>,
    opts: TranscribeOpts,
    reply: tokio::sync::oneshot::Sender<Result<Transcript, String>>,
}
fn worker() -> &'static mpsc::Sender<Work> {
    static WORKER: OnceLock<mpsc::Sender<Work>> = OnceLock::new();
    WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Work>();
        std::thread::spawn(move || {
            let mut cached: Option<(PathBuf, String, Engine)> = None;
            while let Ok(work) = rx.recv() {
                if work.opts.cancellation.is_cancelled() {
                    continue;
                }
                let result = (|| {
                    if cached
                        .as_ref()
                        .is_none_or(|(root, id, _)| root != &work.root || id != &work.model.id)
                    {
                        cached = None;
                        let engine = load_engine(&work.root, &work.model)?;
                        cached = Some((work.root.clone(), work.model.id.clone(), engine));
                    }
                    let engine = &mut cached.as_mut().expect("loaded model").2;
                    if work.audio.is_empty() {
                        Ok(Transcript::default())
                    } else {
                        infer(engine, &work.audio, &work.opts)
                    }
                })();
                let _ = work
                    .reply
                    .send(result.map_err(|e: anyhow::Error| e.to_string()));
            }
        });
        tx
    })
}

fn file(root: &Path, m: &LocalModel, key: &str) -> Result<String> {
    let name = m.files.get(key).context("Missing model file definition")?;
    let path = root.join(&m.id).join(name);
    anyhow::ensure!(path.exists(), "Download this model before using it.");
    Ok(path.to_string_lossy().into_owned())
}
fn load_engine(root: &Path, m: &LocalModel) -> Result<Engine> {
    whisper_rs::install_logging_hooks();
    anyhow::ensure!(
        root.join(&m.id).join("ready.json").is_file(),
        "Download this model in Transcription → On this computer first."
    );
    if m.engine == "whisper" {
        let mut params = WhisperContextParameters::default();
        params.use_gpu(cfg!(any(feature = "cuda", feature = "vulkan")));
        params.flash_attn(env_flag("DICTUM_WHISPER_FLASH_ATTN"));
        return Ok(Engine::Whisper(
            WhisperContext::new_with_params(&file(root, m, "model")?, params)
                .context("Could not load the model. Try a lighter model.")?,
        ));
    }
    let mut cfg = sherpa_onnx::OfflineRecognizerConfig::default();
    cfg.model_config.num_threads = threads();
    cfg.model_config.provider = Some("cpu".into());
    cfg.decoding_method = Some("greedy_search".into());
    match m.engine.as_str() {
        "parakeet" => {
            cfg.model_config.transducer.encoder = Some(file(root, m, "encoder")?);
            cfg.model_config.transducer.decoder = Some(file(root, m, "decoder")?);
            cfg.model_config.transducer.joiner = Some(file(root, m, "joiner")?);
            cfg.model_config.tokens = Some(file(root, m, "tokens")?);
            cfg.model_config.model_type = Some("nemo_transducer".into());
        }
        "qwen" => {
            cfg.model_config.qwen3_asr.encoder = Some(file(root, m, "encoder")?);
            cfg.model_config.qwen3_asr.decoder = Some(file(root, m, "decoder")?);
            cfg.model_config.qwen3_asr.conv_frontend = Some(file(root, m, "frontend")?);
            cfg.model_config.qwen3_asr.tokenizer = Some(file(root, m, "tokenizer")?);
            cfg.model_config.qwen3_asr.max_new_tokens = 512;
        }
        "moonshine" => {
            cfg.model_config.moonshine.preprocessor = Some(file(root, m, "preprocessor")?);
            cfg.model_config.moonshine.encoder = Some(file(root, m, "encoder")?);
            cfg.model_config.moonshine.uncached_decoder = Some(file(root, m, "uncached_decoder")?);
            cfg.model_config.moonshine.cached_decoder = Some(file(root, m, "cached_decoder")?);
            cfg.model_config.tokens = Some(file(root, m, "tokens")?);
        }
        _ => bail!("This model uses a streaming engine. Select it in Live mode."),
    }
    Ok(Engine::Offline(
        sherpa_onnx::OfflineRecognizer::create(&cfg).context(
            "Could not load this model. Check available memory or choose a lighter model.",
        )?,
    ))
}
fn env_flag(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| matches!(v.trim(), "1" | "true" | "on"))
}
/// DICTUM_WHISPER_AUDIO_CTX: "auto" sizes the encoder window to the audio (50 frames per second
/// plus a margin), a number fixes it; unset keeps Whisper's full 30 s window.
fn whisper_audio_ctx(samples: usize) -> Option<i32> {
    let value = std::env::var("DICTUM_WHISPER_AUDIO_CTX").ok()?;
    let value = value.trim();
    let ctx = if value == "auto" {
        let margin = std::env::var("DICTUM_WHISPER_AUDIO_CTX_MARGIN")
            .ok()
            .and_then(|m| m.trim().parse::<usize>().ok())
            .unwrap_or(64);
        samples.div_ceil(320) + margin
    } else {
        value.parse::<usize>().ok()?
    };
    Some(ctx.clamp(64, 1500) as i32)
}
fn threads() -> i32 {
    if let Ok(value) = std::env::var("DICTUM_CPU_THREADS") {
        if let Ok(n) = value.parse::<i32>() {
            return n.clamp(1, 8);
        }
    }
    std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 8) as i32)
}
pub fn decode_wav(bytes: &[u8]) -> Result<Vec<f32>> {
    let mut reader = hound::WavReader::new(Cursor::new(bytes))?;
    let spec = reader.spec();
    anyhow::ensure!(
        spec.sample_rate == 16000 && spec.channels == 1 && spec.bits_per_sample == 16,
        "Local dictation needs 16 kHz mono PCM WAV audio."
    );
    reader
        .samples::<i16>()
        .map(|s| s.map(|v| v as f32 / 32768.0).map_err(Into::into))
        .collect()
}
fn infer(engine: &mut Engine, audio: &[u8], opts: &TranscribeOpts) -> Result<Transcript> {
    let samples = decode_wav(audio)?;
    let text = match engine {
        Engine::Whisper(context) => {
            let mut state = context.create_state()?;
            let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
            params.set_n_threads(threads());
            // Whisper always encodes a 30 s window (1500 frames); a shorter one tracks the audio.
            if let Some(ctx) = whisper_audio_ctx(samples.len()) {
                params.set_audio_ctx(ctx);
            }
            // Temperature fallback re-decodes uncertain segments, multiplying the latency.
            if env_flag("DICTUM_WHISPER_NO_FALLBACK") {
                params.set_temperature_inc(0.0);
            }
            params.set_language(opts.language.as_deref());
            params.set_translate(false);
            params.set_print_progress(false);
            params.set_print_realtime(false);
            params.set_print_special(false);
            params.set_print_timestamps(false);
            if !opts.biasing.is_empty() {
                params.set_initial_prompt(&opts.biasing.join(", "));
            }
            let token = opts.cancellation.clone();
            // whisper-rs 0.16's closure helper stores a boxed trait object but casts
            // it back to F in the C trampoline. Use a correctly typed pointer.
            // `token` outlives the synchronous full() call, including its workers.
            unsafe extern "C" fn cancelled(data: *mut std::ffi::c_void) -> bool {
                unsafe { (&*(data as *const CancellationToken)).is_cancelled() }
            }
            unsafe {
                params.set_abort_callback(Some(cancelled));
                params.set_abort_callback_user_data(
                    (&token as *const CancellationToken).cast_mut().cast(),
                );
            }
            let started = std::time::Instant::now();
            state.full(params, &samples)?;
            if std::env::var_os("DICTUM_LOCAL_TIMINGS").is_some() {
                eprintln!(
                    "[whisper] audio_ms={} infer_ms={}",
                    samples.len() / 16,
                    started.elapsed().as_millis()
                );
            }
            state
                .as_iter()
                .map(|s| s.to_str().map(str::to_owned))
                .collect::<std::result::Result<Vec<_>, _>>()?
                .join("")
                .trim()
                .to_owned()
        }
        Engine::Offline(recognizer) => {
            let stream = recognizer.create_stream();
            if let Some(language) = &opts.language {
                stream.set_option("language", language);
            }
            stream.accept_waveform(16000, &samples);
            let started = std::time::Instant::now();
            recognizer.decode(&stream);
            if std::env::var_os("DICTUM_LOCAL_TIMINGS").is_some() {
                eprintln!(
                    "[offline] audio_ms={} infer_ms={}",
                    samples.len() / 16,
                    started.elapsed().as_millis()
                );
            }
            stream
                .get_result()
                .context("No result from local model")?
                .text
                .trim()
                .to_owned()
        }
    };
    // Intonation question marks for every batch engine. No token timestamps here: only the last
    // sentence is judged, on the whole audio.
    let text = if opts.intonation_questions && !text.is_empty() {
        let tones = prosody::segment_tones(&samples, &text, &[], None, 0.0, true);
        prosody::apply_tones(&text, &tones)
    } else {
        text
    };
    anyhow::ensure!(!opts.cancellation.is_cancelled(), "Dictation cancelled.");
    anyhow::ensure!(
        !text.is_empty(),
        "No speech was recognized. Try speaking closer to the microphone."
    );
    Ok(Transcript {
        text,
        language: opts.language.clone(),
    })
}
pub struct NativeProvider {
    root: PathBuf,
}
impl NativeProvider {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub async fn transcribe(
        &self,
        audio: &AudioChunk,
        opts: &TranscribeOpts,
    ) -> Result<Transcript, TranscribeError> {
        if opts.cancellation.is_cancelled() {
            return Err(TranscribeError::Cancelled);
        }
        let m = model(&opts.model).map_err(|e| TranscribeError::InvalidResponse(e.to_string()))?;
        let (tx, rx) = tokio::sync::oneshot::channel();
        worker()
            .send(Work {
                model: m,
                root: self.root.clone(),
                audio: audio.wav.clone(),
                opts: opts.clone(),
                reply: tx,
            })
            .map_err(|_| {
                TranscribeError::Unavailable("Local inference worker is unavailable.".into())
            })?;
        tokio::select! {
            _ = opts.cancellation.cancelled() => Err(TranscribeError::Cancelled),
            r = rx => {
                if opts.cancellation.is_cancelled() { return Err(TranscribeError::Cancelled); }
                r.map_err(|_| TranscribeError::Unavailable("Local inference stopped.".into()))?.map_err(TranscribeError::InvalidResponse)
            }
        }
    }
}
pub async fn prepare(root: PathBuf, id: String) -> Result<()> {
    let m = model(&id)?;
    if m.live {
        return tokio::task::spawn_blocking(move || with_online(&root, &m, |_| Ok(()))).await?;
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    worker().send(Work {
        model: m,
        root,
        audio: Vec::new(),
        opts: TranscribeOpts {
            model: id,
            language: None,
            biasing: Vec::new(),
            cancellation: CancellationToken::new(),
            intonation_questions: false,
        },
        reply: tx,
    })?;
    rx.await?.map(|_| ()).map_err(anyhow::Error::msg)
}

struct OnlineCache {
    root: PathBuf,
    id: String,
    recognizer: sherpa_onnx::OnlineRecognizer,
}
pub fn with_online<R>(
    root: &Path,
    m: &LocalModel,
    run: impl FnOnce(&sherpa_onnx::OnlineRecognizer) -> Result<R>,
) -> Result<R> {
    static CACHE: OnceLock<Mutex<Option<OnlineCache>>> = OnceLock::new();
    let mut cache = CACHE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map_err(|_| anyhow::anyhow!("Local streaming worker is unavailable"))?;
    if cache
        .as_ref()
        .is_none_or(|c| c.root != root || c.id != m.id)
    {
        *cache = None;
        *cache = Some(OnlineCache {
            root: root.to_owned(),
            id: m.id.clone(),
            recognizer: online_engine(root, m)?,
        });
    }
    run(&cache.as_ref().expect("loaded streaming model").recognizer)
}
fn online_engine(root: &Path, m: &LocalModel) -> Result<sherpa_onnx::OnlineRecognizer> {
    anyhow::ensure!(
        root.join(&m.id).join("ready.json").is_file(),
        "Download the live model first."
    );
    let mut config = sherpa_onnx::OnlineRecognizerConfig::default();
    config.model_config.transducer.encoder = Some(file(root, m, "encoder")?);
    config.model_config.transducer.decoder = Some(file(root, m, "decoder")?);
    config.model_config.transducer.joiner = Some(file(root, m, "joiner")?);
    config.model_config.tokens = Some(file(root, m, "tokens")?);
    config.model_config.model_type = Some("nemo_transducer".into());
    config.enable_endpoint = true;
    config.rule1_min_trailing_silence = 2.4;
    config.rule2_min_trailing_silence = 0.8;
    config.rule3_min_utterance_length = 20.0;
    config.model_config.num_threads = threads();
    config.decoding_method = Some("greedy_search".into());
    sherpa_onnx::OnlineRecognizer::create(&config)
        .context("Could not load the live model. Check available memory.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalogue_has_pinned_hashes_and_safe_paths() {
        for m in catalogue() {
            assert_eq!(m.sha256.len(), 64);
            assert!(m.sha256.chars().all(|c| c.is_ascii_hexdigit()));
            assert!(m
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.'));
            assert!(m.url.starts_with("https://"));
        }
    }
    #[test]
    fn verification_rejects_corruption() {
        let root = std::env::temp_dir().join(format!("dictum-hash-{}", uuid::Uuid::new_v4()));
        std::fs::write(&root, b"bad").unwrap();
        assert!(!verify_hash(&root, &"0".repeat(64), &CancellationToken::new()).unwrap());
        std::fs::remove_file(root).unwrap();
    }
    #[test]
    fn pausing_stops_archive_reads() {
        let token = CancellationToken::new();
        let mut reader = CancellableRead {
            reader: Cursor::new(b"model weights"),
            token: token.clone(),
        };
        assert_eq!(reader.read(&mut [0; 4]).unwrap(), 4);
        token.cancel();
        assert!(reader.read(&mut [0; 4]).is_err());
    }
    #[test]
    fn extracted_directory_activates_and_stays_inside_model_root() {
        let root = std::env::temp_dir().join(format!("dictum-model-{}", uuid::Uuid::new_v4()));
        let staging = root.join("model.extract");
        std::fs::create_dir_all(staging.join("tokenizer")).unwrap();
        std::fs::write(staging.join("tokenizer/tokens.json"), b"{}").unwrap();
        activate_directory(&staging, &root.join("model")).unwrap();
        assert!(root.join("model/tokenizer/tokens.json").is_file());
        assert!(remove_owned_dir(&root, &root).is_err());
        remove_owned_dir(&root, &root.join("model")).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
    #[tokio::test]
    async fn imports_extracted_models_only_when_required_files_are_present() {
        let root = std::env::temp_dir().join(format!("dictum-import-{}", uuid::Uuid::new_v4()));
        let source = root.join("source");
        let models = ModelManager::new(root.join("models"));
        let m = model("parakeet-v3").unwrap();
        let installed = || {
            models
                .list()
                .into_iter()
                .find(|row| row.model.id == m.id)
                .unwrap()
                .installed
        };

        std::fs::create_dir(&root).unwrap();
        let overlapping = models
            .import(&m.id, root.clone(), |_| {})
            .await
            .unwrap_err();
        assert_eq!(overlapping.to_string(), "invalidModelSource");
        assert!(!models.root.exists());
        let missing = models
            .import(&m.id, source.clone(), |_| {})
            .await
            .unwrap_err();
        assert_eq!(missing.to_string(), "invalidModelSource");
        std::fs::create_dir_all(&source).unwrap();
        for file in m.files.values().filter(|file| *file != "tokens.txt") {
            std::fs::write(source.join(file), b"weights").unwrap();
        }
        let incomplete = models
            .import(&m.id, source.clone(), |_| {})
            .await
            .unwrap_err();
        assert_eq!(incomplete.to_string(), "incompleteModelFolder");
        assert!(!installed());
        std::fs::write(source.join("tokens.txt"), b"").unwrap();
        assert_eq!(
            models
                .import(&m.id, source.clone(), |_| {})
                .await
                .unwrap_err()
                .to_string(),
            "incompleteModelFolder"
        );
        std::fs::write(source.join("tokens.txt"), b"tokens").unwrap();
        std::fs::write(source.join("ready.json"), b"user file").unwrap();
        let partial = models.root.join(format!("{}.part", m.id));
        std::fs::write(&partial, b"partial download").unwrap();
        models.import(&m.id, source.clone(), |_| {}).await.unwrap();
        assert!(installed());
        assert_eq!(
            std::fs::read(models.root.join(&m.id).join("tokens.txt")).unwrap(),
            b"tokens"
        );
        assert_eq!(std::fs::read(partial).unwrap(), b"partial download");
        models.delete(&m.id).unwrap();
        assert_eq!(
            std::fs::read(source.join("ready.json")).unwrap(),
            b"user file"
        );
        assert_eq!(std::fs::read(source.join("tokens.txt")).unwrap(), b"tokens");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn imports_a_whisper_file_only_if_its_package_hash_matches() {
        let root = std::env::temp_dir().join(format!("dictum-import-{}", uuid::Uuid::new_v4()));
        let models = ModelManager::new(root.join("models"));
        let staging = models.root.join("staging");
        std::fs::create_dir_all(&staging).unwrap();
        let source = root.join("original.bin");
        let mut m = model("whisper-base").unwrap();
        m.size = 4;
        m.sha256 = format!("{:x}", Sha256::digest(b"good"));
        m.url.clear();
        let token = CancellationToken::new();

        std::fs::write(&source, b"bad!").unwrap();
        let error = models
            .import_inner(&m, source.clone(), &staging, &token, &|_, _| {})
            .await
            .unwrap_err();
        assert!(error.to_string().contains("failed verification"));
        assert!(!models.root.join(&m.id).exists());
        assert_eq!(std::fs::read(&source).unwrap(), b"bad!");

        std::fs::write(&source, b"good").unwrap();
        models
            .import_inner(&m, source.clone(), &staging, &token, &|_, _| {})
            .await
            .unwrap();
        assert_eq!(
            std::fs::read(models.root.join(&m.id).join(&m.files["model"])).unwrap(),
            b"good"
        );
        assert_eq!(std::fs::read(&source).unwrap(), b"good");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn corrupt_download_discards_partial_and_leaves_model_uninstalled() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::TcpListener;

        let root = std::env::temp_dir().join(format!("dictum-corrupt-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let manager = ModelManager::new(root.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut model = model("whisper-base").unwrap();
        model.url = format!("http://{}/weights", listener.local_addr().unwrap());
        model.size = 4;
        model.sha256 = format!("{:x}", Sha256::digest(b"good"));
        let serve = async {
            let (socket, _) = listener.accept().await.unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(line, "GET /weights HTTP/1.1\r\n");
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
            }
            socket
                .get_mut()
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nbad!")
                .await
                .unwrap();
        };
        let token = CancellationToken::new();
        let download = manager.download_inner(&model, &token, &|_| {});
        let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::join!(download, serve)
        })
        .await
        .unwrap();

        assert!(result
            .unwrap_err()
            .to_string()
            .contains("failed verification"));
        assert!(!root.join("whisper-base.part").exists());
        assert!(!root.join(&model.id).exists());
        let status = manager
            .list()
            .into_iter()
            .find(|row| row.model.id == model.id)
            .unwrap();
        assert!(!status.installed);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn interrupted_download_resumes_and_verifies_before_activation() {
        use std::io::{Read, Write};
        let root = std::env::temp_dir().join(format!("dictum-resume-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("fixture.part"), b"hel").unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .unwrap();
            let mut bytes = [0; 4096];
            let n = socket.read(&mut bytes).unwrap();
            let request = String::from_utf8_lossy(&bytes[..n]).to_ascii_lowercase();
            assert!(request.contains("range: bytes=3-"));
            socket.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 2\r\nContent-Range: bytes 3-4/5\r\nConnection: close\r\n\r\nlo").unwrap();
        });
        let model = LocalModel {
            id: "fixture".into(),
            name: "Fixture".into(),
            engine: "whisper".into(),
            url: format!("http://{address}/weights"),
            sha256: format!("{:x}", Sha256::digest(b"hello")),
            size: 5,
            ram_gb: 1,
            license: "MIT".into(),
            languages: vec!["en".into()],
            live: false,
            files: HashMap::from([("model".into(), "model.bin".into())]),
            archive: false,
        };
        let manager = ModelManager::new(root.clone());
        manager
            .download_inner(&model, &CancellationToken::new(), &|_| {})
            .await
            .unwrap();
        server.join().unwrap();
        assert_eq!(
            std::fs::read(root.join("fixture/model.bin")).unwrap(),
            b"hello"
        );
        assert!(root.join("fixture/ready.json").is_file());
        assert!(!root.join("fixture.part").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
