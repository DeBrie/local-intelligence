//! Shared model lifecycle. Network access requires explicit setup or Hub requests.
//! Catalog identifiers and file names are compiled into the SDK, never supplied by a server.
mod compatibility;
mod huggingface;
use super::{error, SdkError};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{LazyLock, RwLock, RwLockReadGuard},
    time::Duration,
};

type Result<T> = std::result::Result<T, SdkError>;
const CDN: &str = "https://cdn.localintelligence.dev/models";
static CATALOG: LazyLock<Vec<Model>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("catalog.json")).expect("invalid model inventory")
});
static DEFAULTS: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("defaults.json")).unwrap());
static FILES: RwLock<()> = RwLock::new(());
// Shared with the portable decoder so preflight follows the actual batch bound.
pub(super) const PREFILL_BATCH: usize = 64;
pub(super) const VOCAB: usize = 49152;
const MEDIUM_CHAT: &str = "smollm2-360m-instruct-int8";
const LARGE_CHAT: &str = "smollm2-1.7b-instruct-int8";

#[cfg(target_vendor = "apple")]
fn memory_mib() -> Option<u64> {
    unsafe extern "C" {
        fn sysctlbyname(
            name: *const std::ffi::c_char,
            out: *mut u64,
            size: *mut usize,
            new: *mut std::ffi::c_void,
            len: usize,
        ) -> i32;
    }
    let mut bytes = 0u64;
    let mut size = std::mem::size_of_val(&bytes);
    // SAFETY: hw.memsize returns a uint64_t. Both output buffers live through
    // this read-only call and the supplied length matches their capacity.
    let status = unsafe {
        sysctlbyname(
            c"hw.memsize".as_ptr(),
            &mut bytes,
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (status == 0 && size == 8).then_some(bytes >> 20)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn memory_mib() -> Option<u64> {
    let info = fs::read_to_string("/proc/meminfo").ok()?;
    let total = info
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))?
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?
        / 1024;
    // Respect a lower container limit when exposed by cgroup v2.
    let limit = fs::read_to_string("/sys/fs/cgroup/memory.max")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|n| n >> 20);
    Some(total.min(limit.unwrap_or(total)))
}

#[cfg(not(any(target_vendor = "apple", target_os = "linux", target_os = "android")))]
fn memory_mib() -> Option<u64> {
    None
}

fn preferred_chat(threads: usize, memory: Option<u64>) -> &'static str {
    // Keep 1.7B opt-in. The host benchmark showed a large latency
    // cost without better answer accuracy on the checked prompts.
    if cfg!(target_pointer_width = "64") && threads >= 4 && memory.is_some_and(|mb| mb >= 6144) {
        MEDIUM_CHAT
    } else {
        default_directory("chat").unwrap()
    }
}

fn device_chat() -> &'static str {
    static PREFERRED: LazyLock<&str> =
        LazyLock::new(|| preferred_chat(crate::device().cpu_threads, memory_mib()));
    *PREFERRED
}

pub(super) fn installed_chat(root: &Path) -> Result<&'static str> {
    if device_chat() == MEDIUM_CHAT {
        let package = lookup(MEDIUM_CHAT)?;
        if package.inspect(&package.path(root)?, false, false)? == "ready" {
            return Ok(MEDIUM_CHAT);
        }
    }
    Ok(default_directory("chat").unwrap())
}

#[derive(Deserialize)]
struct Model {
    id: String,
    operation: String,
    name: String,
    base: Option<String>,
    files: BTreeMap<String, (u64, String)>,
}

pub(super) fn default_directory(op: &str) -> Option<&'static str> {
    match op {
        "embed" => Some("minilm-onnx"),
        "vision.embed" => Some("clip-vit-base-patch32-int8"),
        _ => DEFAULTS[op].as_str(),
    }
}

pub(super) fn inference_guard(op: &str) -> Result<Option<RwLockReadGuard<'static, ()>>> {
    if matches!(op, "rag.answer" | "unload") || CATALOG.iter().any(|m| m.operation == op) {
        return FILES
            .try_read()
            .map(Some)
            .map_err(|_| error("MODEL_BUSY: deleting a package"));
    }
    Ok(None)
}

fn lookup(id: &str) -> Result<&'static Model> {
    CATALOG
        .iter()
        .find(|m| m.id == id || (m.operation == id && m.is_default()))
        .ok_or_else(|| error(format!("MODEL_UNKNOWN: {id}")))
}

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| error(format!("MODEL_INVALID: expected non-empty {key}")))
}

fn io_error(e: io::Error) -> SdkError {
    error(format!("MODEL_IO: {e}"))
}

#[cfg(any(feature = "onnx", feature = "chat"))]
fn engine_error(e: local_intelligence::Error) -> SdkError {
    match e {
        local_intelligence::Error::Busy => error(format!("MODEL_BUSY: {e}")),
        _ => error(format!("MODEL_ENGINE: {e}")),
    }
}

fn directory(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(info) if info.is_dir() => Ok(true),
        Ok(_) => Err(error(format!(
            "MODEL_PATH: expected directory {}",
            path.display()
        ))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(io_error(e)),
    }
}

fn matches_digest(path: &Path, size: u64, expected: &str) -> Result<bool> {
    let mut file = File::open(path).map_err(io_error)?;
    // Git hashes the object header along with the content. Only ordinary Hub
    // files use this format. All catalog and LFS files require raw SHA-256.
    if let Some(oid) = expected.strip_prefix("git:") {
        let mut digest = sha1::Sha1::new();
        digest.update(format!("blob {size}\0"));
        io::copy(&mut file, &mut digest).map_err(io_error)?;
        return Ok(format!("{:x}", digest.finalize()) == oid);
    }
    let mut digest = Sha256::new();
    io::copy(&mut file, &mut digest).map_err(io_error)?;
    Ok(format!("{:x}", digest.finalize()) == expected)
}

fn filename(remote: &str) -> &str {
    remote.rsplit('/').next().unwrap()
}

fn download_agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(rustls::crypto::ring::default_provider().into())
        .build();
    ureq::Agent::config_builder()
        .https_only(true)
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(600)))
        .build()
        .new_agent()
}

impl Model {
    fn is_default(&self) -> bool {
        self.operation != "vision.chat"
            && default_directory(&self.operation).is_none_or(|id| id == self.id)
    }

    fn legacy(&self) -> bool {
        matches!(
            self.operation.as_str(),
            "sentiment" | "pii" | "semantic-search"
        )
    }

    fn gguf_file(&self) -> Option<&str> {
        let name = self
            .files
            .keys()
            .map(|name| filename(name))
            .find(|name| name.ends_with(".gguf") && !name.starts_with("mmproj-"))?;
        match (self.operation.as_str(), self.files.len()) {
            ("chat", 1) => Some(name),
            ("vision.chat", 2) if self.projector_file()?.strip_prefix("mmproj-") == Some(name) => {
                Some(name)
            }
            _ => None,
        }
    }

    fn projector_file(&self) -> Option<&str> {
        self.files
            .keys()
            .map(|name| filename(name))
            .find(|name| name.starts_with("mmproj-") && name.ends_with(".gguf"))
    }

    fn source_url(&self) -> String {
        self.base
            .clone()
            .unwrap_or_else(|| format!("{CDN}/{}/latest", self.id))
    }

    // Planning allowances for a single request, not observed peaks or admission
    // limits. Include a second copy for ONNX weight packing and reserve scratch
    // space for the runtime. Longer prompts and GPU placement can cost more.
    fn working_set(&self, size_bytes: u64) -> (u64, String) {
        let package = size_bytes.div_ceil(1 << 20);
        let (copies, scratch, extra, detail) = if self.operation == "vision.chat" {
            // describe() allocates the full context and a per-image projector.
            // Include both files in the package and allow extra image workspace.
            (
                1,
                128,
                512,
                " + 512 MiB image and KV allowance for 8192 tokens".to_owned(),
            )
        } else if self.gguf_file().is_some() {
            (
                1,
                128,
                256,
                " + 256 MiB KV allowance for 1024 tokens".to_owned(),
            )
        } else if self.operation == "semantic-search" {
            (1, 64, 0, String::new())
        } else if self.operation == "chat" {
            // portable_chat::State holds input and output KV tensors during a
            // decode step. At 1024 tokens each layer/head pair costs 1 MiB:
            // 2 sets * 2 K/V * 64 values * 4 bytes * 1024. Also budget prefill
            // logits for one prefill batch, never the entire context.
            let logits =
                (PREFILL_BATCH * VOCAB * std::mem::size_of::<f32>()).div_ceil(1 << 20) as u64;
            let kv = match self.id.as_str() {
                MEDIUM_CHAT => 32 * 5,
                LARGE_CHAT => 24 * 32,
                _ => 30 * 3,
            };
            (
                2,
                128,
                logits + kv,
                format!(" + {logits} MiB logits for {PREFILL_BATCH} tokens + {kv} MiB KV for 1024 tokens"),
            )
        } else {
            (2, 128, 0, String::new())
        };
        (
            copies * package + scratch + extra,
            format!("Estimated {copies} x {package} MiB package + {scratch} MiB runtime/scratch{detail}"),
        )
    }

    fn info(&self) -> Value {
        let format = match self.operation.as_str() {
            "semantic-search" => "tflite",
            _ if self.gguf_file().is_some() => "gguf",
            _ => "onnx",
        };
        let size_bytes = self.files.values().map(|(size, _)| size).sum();
        let (working_set, basis) = self.working_set(size_bytes);
        // Dynamically resolved Hub packages can include regular Git blobs
        // alongside LFS objects. Don't promise SHA-256 for those files.
        let verification = if self
            .files
            .values()
            .any(|(_, digest)| digest.starts_with("git:"))
        {
            "size-and-sha256-or-git-blob-sha1"
        } else {
            "size-and-sha256"
        };
        json!({"id":self.id,"name":self.name,"operation":self.operation,
            "sizeBytes":size_bytes,"estimatedWorkingSetMiB":working_set,
            "memoryEstimateBasis":basis,"sourceUrl":self.source_url(),
            "verification":verification,
            "isDefault":self.is_default(),"format":format,
            "platform":if self.operation=="semantic-search" {"android"} else {"portable"},
            "source":if self.base.is_some() {"huggingface"} else {"cdn"}})
    }

    fn path(&self, root: &Path) -> Result<PathBuf> {
        let path = root.join(&self.id);
        directory(&path)?;
        Ok(if self.legacy() {
            path.join("latest")
        } else {
            path
        })
    }

    // Existing React Native packages use renamed graphs and tokenizer assets.
    fn local_name(&self, name: &str, native: bool) -> Option<String> {
        if native {
            match name {
                "metadata.json" => return Some(format!("{}.metadata.json", self.id)),
                "model.onnx" => return Some(format!("{}.onnx", self.id)),
                "android.tflite" => return Some(format!("{}.tflite", self.id)),
                "vocab.txt" if self.legacy() => return Some(format!("{}.vocab.txt", self.id)),
                "labels.json" | "LICENSE.txt" | "NOTICE.txt" if self.legacy() => return None,
                _ => {}
            }
        }
        Some(filename(name).into())
    }

    fn inspect(&self, path: &Path, verify: bool, native: bool) -> Result<&'static str> {
        if !directory(path)? {
            return Ok("missing");
        }
        for (remote, (size, digest)) in &self.files {
            let Some(name) = self.local_name(remote, native) else {
                continue;
            };
            let file = path.join(name);
            let meta = match file.symlink_metadata() {
                Ok(meta) if meta.is_file() => meta,
                Ok(_) => return Err(error("MODEL_PATH: refusing symlink or non-file")),
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok("incomplete"),
                Err(e) => return Err(io_error(e)),
            };
            if meta.len() != *size || (verify && !matches_digest(&file, *size, digest)?) {
                return Ok("corrupt");
            }
        }
        Ok("ready")
    }

    fn verify(&self, path: &Path, native: bool) -> Result<()> {
        let state = self.inspect(path, true, native)?;
        if state != "ready" {
            return Err(error(format!("MODEL_INTEGRITY: {} is {state}", self.id)));
        }
        Ok(())
    }

    fn install(
        &self,
        path: &Path,
        receipt: Option<&[u8]>,
        fetch: impl Fn(&str, u64, &mut File) -> Result<()>,
    ) -> Result<()> {
        if directory(path)? {
            return self.verify(path, false);
        }
        let parent = path.parent().unwrap();
        fs::create_dir_all(parent).map_err(io_error)?;
        let stage = tempfile::Builder::new()
            .prefix(".li-install-")
            .tempdir_in(parent)
            .map_err(io_error)?;
        let base = self.source_url();
        for (remote, (size, digest)) in &self.files {
            let dest = stage.path().join(filename(remote));
            let mut output = File::create_new(&dest).map_err(io_error)?;
            fetch(&format!("{base}/{remote}"), *size, &mut output)?;
            output.flush().map_err(io_error)?;
            drop(output);
            if dest.metadata().map_err(io_error)?.len() != *size
                || !matches_digest(&dest, *size, digest)?
            {
                return Err(error(format!("MODEL_INTEGRITY: invalid {remote}")));
            }
        }
        if let Some(bytes) = receipt {
            File::create_new(stage.path().join(huggingface::RECEIPT))
                .and_then(|mut f| f.write_all(bytes))
                .map_err(io_error)?;
        }
        // A concurrent installer may have finished first. Never replace its files.
        match fs::rename(stage.path(), path) {
            Ok(()) => Ok(()),
            Err(_) if path.exists() => self.verify(path, false),
            Err(e) => Err(io_error(e)),
        }
    }

    fn download(&self, path: &Path, receipt: Option<&[u8]>) -> Result<()> {
        let agent = download_agent();
        self.install(path, receipt, |url, size, output| {
            let mut response = agent
                .get(url)
                .call()
                .map_err(|e| error(format!("MODEL_DOWNLOAD: {e}")))?;
            io::copy(&mut response.body_mut().as_reader().take(size + 1), output)
                .map_err(|e| error(format!("MODEL_DOWNLOAD: {e}")))?;
            Ok(())
        })
    }

    fn delete(&self, path: &Path) -> Result<()> {
        if !directory(path)? {
            return Ok(());
        }
        // No recursive deletion, even under a known model ID. Refuse mixed directories.
        let mut files = vec![];
        for entry in path.read_dir().map_err(io_error)? {
            let entry = entry.map_err(io_error)?;
            if !entry.file_type().map_err(io_error)?.is_file()
                || !self
                    .files
                    .keys()
                    .any(|key| entry.file_name() == filename(key))
            {
                return Err(error("MODEL_PATH: unexpected files in model directory"));
            }
            files.push(entry.path());
        }
        self.session(path, "unload")?;
        for file in files {
            fs::remove_file(file).map_err(io_error)?;
        }
        fs::remove_dir(path).map_err(io_error)
    }

    fn session(&self, path: &Path, action: &str) -> Result<bool> {
        if !directory(path)? {
            return Ok(false);
        }
        let _dir = path.canonicalize().map_err(io_error)?;
        if let Some(_file) = self.gguf_file() {
            // vision.chat shares the text cache. The projector is opened per
            // image, so load verifies both files but only primes the decoder.
            // Keep unload available even in a chat-only build.
            if action == "load" && self.operation == "vision.chat" && !cfg!(feature = "vlm") {
                return Err(error(
                    "MODEL_UNSUPPORTED: vision.chat requires the vlm feature",
                ));
            }
            #[cfg(feature = "chat")]
            {
                let file = _dir.join(_file);
                if action == "load" {
                    return super::with_gguf(&json!({}), &file, |_| Ok(true));
                }
                return super::CHAT
                    .session_at(&file, action == "unload")
                    .map(|used| used && action != "unload")
                    .map_err(engine_error);
            }
            #[cfg(not(feature = "chat"))]
            return if action == "load" {
                Err(error("MODEL_UNSUPPORTED: GGUF requires the chat feature"))
            } else {
                Ok(false)
            };
        }
        #[allow(unused_macros)]
        macro_rules! cached {
            ($cache:expr, $load:expr) => {{
                if action == "load" {
                    $cache
                        .run_with_options(&_dir, Default::default(), $load, |_| Ok(true))
                        .map_err(engine_error)
                } else {
                    $cache
                        .session_at(&_dir, action == "unload")
                        .map(|used| used && action != "unload")
                        .map_err(engine_error)
                }
            }};
        }
        match self.operation.as_str() {
            #[cfg(feature = "onnx")]
            "sentiment" | "pii" => cached!(
                super::SESSIONS,
                local_intelligence::onnx::Bert::load_with_options
            ),
            #[cfg(feature = "portable-chat")]
            "chat" => cached!(
                super::portable_chat::CHAT,
                super::portable_chat::Model::load
            ),
            #[cfg(feature = "language")]
            "translate" => cached!(super::language::TRANSLATIONS, super::language::Marian::load),
            #[cfg(feature = "language")]
            "embed" => cached!(super::language::EMBEDDINGS, super::language::MiniLm::load),
            #[cfg(feature = "vision")]
            "vision.classify" => cached!(super::vision::CLASSIFIER, super::vision::load_classifier),
            #[cfg(feature = "vision")]
            "vision.embed" => {
                use super::vision::clip;
                // Each encoder can be resident independently. Always visit both on unload.
                let images = cached!(clip::IMAGES, clip::load_images)?;
                let text = cached!(clip::TEXT, clip::load_text)?;
                Ok(images || text)
            }
            _ if action != "load" => Ok(false),
            // These engines deliberately release their sessions after every call.
            #[cfg(any(feature = "vision", feature = "audio"))]
            op if (cfg!(feature = "vision") && matches!(op, "ocr" | "vision.detect"))
                || (cfg!(feature = "audio") && matches!(op, "speech" | "transcribe")) =>
            {
                for file in self.files.keys().filter(|name| name.ends_with(".onnx")) {
                    local_intelligence::onnx::session_with_threads(&_dir.join(file), None)
                        .map_err(engine_error)?;
                }
                Ok(false)
            }
            _ => Err(error("MODEL_UNSUPPORTED: engine unavailable in this build")),
        }
    }
}

// The same pinned packages and paths apply to every binding. Network access
// requires an explicit mode, even when the target directory is empty.
fn prepare(v: &Value) -> Result<Value> {
    let mode = field(v, "mode")?;
    if !matches!(mode, "plan" | "verify" | "download") {
        return Err(error("MODEL_INVALID: expected plan, verify or download"));
    }
    let profile = field(v, "profile")?;
    let ids = match profile {
        "documents" => vec!["ocr", "pii", "embed"],
        "voice" => vec!["transcribe", "chat", "speech"],
        "chat-auto" => vec![device_chat()],
        "defaults" => DEFAULTS
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect(),
        id => vec![id],
    };
    let packages = ids.into_iter().map(lookup).collect::<Result<Vec<_>>>()?;
    if mode == "plan" {
        return Ok(Value::Array(packages.iter().map(|m| m.info()).collect()));
    }
    let root = Path::new(field(v, "modelRoot")?);
    // Keep earlier verified packages if a later transfer fails. Rerunning
    // verifies existing files offline and resumes at the missing package.
    let mut results = Vec::new();
    for package in packages {
        results.push(manage(mode, &package.id, root)?);
    }
    Ok(Value::Array(results))
}

/// Process the same model request as the other SDK bindings.
pub fn request(v: &Value) -> Result<Value> {
    let op = field(v, "op")?;
    if op == "model.huggingface" {
        return huggingface::request(v);
    }
    if op == "model.prepare" {
        return prepare(v);
    }
    if op == "model.compatibility" {
        return compatibility::report(v);
    }
    if op == "model.list" {
        return Ok(Value::Array(CATALOG.iter().map(Model::info).collect()));
    }
    let model = lookup(field(v, "modelId")?)?;
    let root = Path::new(field(v, "modelRoot")?);
    if op == "model.verifyCache" {
        model.verify(root, true)?;
        return Ok(json!(true));
    }
    let path = model.path(root)?;
    let _delete = if op == "model.delete" {
        Some(
            FILES
                .try_write()
                .map_err(|_| error("MODEL_BUSY: inference in progress"))?,
        )
    } else {
        None
    };
    let _read = if _delete.is_none() {
        Some(
            FILES
                .try_read()
                .map_err(|_| error("MODEL_BUSY: deletion in progress"))?,
        )
    } else {
        None
    };
    match op {
        "model.status" => (),
        "model.verify" | "model.load" => model.verify(&path, false)?,
        "model.download" => model.download(&path, None)?,
        "model.delete" => model.delete(&path)?,
        "model.unload" => (),
        _ => return Err(error("MODEL_INVALID: unknown model operation")),
    }
    let state = model.inspect(&path, false, false)?;
    let loaded = model.session(&path, op.trim_start_matches("model."))?;
    let mut result = json!({"id":model.id,"path":path,"state":state,"loaded":loaded,
        "verified":matches!(op,"model.download"|"model.verify"|"model.load")});
    if let Some(file) = model.gguf_file() {
        result["modelPath"] = json!(path.join(file));
        if let Some(projector) = model.projector_file() {
            result["projectorPath"] = json!(path.join(projector));
        }
    }
    Ok(result)
}

/// Convenience entry point for callers that don't construct JSON requests.
pub fn manage(action: &str, model_id: &str, root: &Path) -> Result<Value> {
    let path = root
        .to_str()
        .ok_or_else(|| error("MODEL_PATH: expected UTF-8 path"))?;
    request(&json!({"op":format!("model.{action}"), "modelId":model_id, "modelRoot":path}))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Model {
        Model {
            id: "fixture".into(),
            name: "Fixture".into(),
            operation: "test".into(),
            base: None,
            files: BTreeMap::from([(
                "model.onnx".into(),
                (3, format!("{:x}", Sha256::digest(b"abc"))),
            )]),
        }
    }

    #[test]
    fn catalog_and_identifiers_are_bounded() {
        let temp = tempfile::tempdir().unwrap();
        let models = manage("list", "", temp.path()).unwrap();
        assert_eq!(models.as_array().unwrap().len(), 19);
        for id in ["", "unknown", "../chat", "/tmp"] {
            assert!(manage("download", id, temp.path()).is_err());
        }
        let status = manage("status", "speech", temp.path()).unwrap();
        assert_eq!(status["id"], "kokoro-82m-v1-int8");
        assert_eq!(status["state"], "missing");
        assert!(manage("verify", "speech", temp.path()).is_err());
        assert_eq!(temp.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn catalog_reports_sources_and_estimates_without_verifying_local_files() {
        for model in CATALOG.iter() {
            let info = model.info();
            let package = info["sizeBytes"].as_u64().unwrap().div_ceil(1 << 20);
            let estimate = info["estimatedWorkingSetMiB"].as_u64().unwrap();
            assert!(estimate > package);
            assert!(info["memoryEstimateBasis"]
                .as_str()
                .unwrap()
                .starts_with("Estimated "));
            assert_eq!(info["verification"], "size-and-sha256");
            assert!(info.get("verified").is_none());
            assert!(model.files.values().all(|(size, digest)| *size > 0
                && digest.len() == 64
                && digest.bytes().all(|b| b.is_ascii_hexdigit())));
            if let Some(base) = &model.base {
                assert_eq!(info["sourceUrl"], base.as_str());
            } else {
                assert_eq!(info["sourceUrl"], format!("{CDN}/{}/latest", model.id));
            }
        }
        let mut hub = fixture();
        hub.files.insert(
            "tokenizer.json".into(),
            (1, format!("git:{}", "a".repeat(40))),
        );
        assert_eq!(
            hub.info()["verification"],
            "size-and-sha256-or-git-blob-sha1"
        );
    }

    #[test]
    fn estimates_round_up_and_include_runtime_and_chat_buffers() {
        let over_one_mib = (1 << 20) + 1;
        for (id, expected) in [
            ("embed", 4 + 128),
            ("minilm-l6-v2", 2 + 64),
            ("smollm2-135m-instruct-q4_k_m", 2 + 128 + 256),
            ("smolvlm-256m-instruct-q8_0", 2 + 128 + 512),
            ("chat", 4 + 128 + 12 + 90),
            (MEDIUM_CHAT, 4 + 128 + 12 + 160),
            (LARGE_CHAT, 4 + 128 + 12 + 768),
        ] {
            assert_eq!(
                lookup(id).unwrap().working_set(over_one_mib).0,
                expected,
                "{id}"
            );
        }
    }

    #[test]
    #[ignore = "set LI_SMOLLM_GGUF to the pinned SmolLM2 135M Q4_K_M file"]
    fn verify_local_smollm_gguf() {
        let root = tempfile::tempdir().unwrap();
        let model = lookup("smollm2-135m-instruct-q4_k_m").unwrap();
        let path = model.path(root.path()).unwrap();
        fs::create_dir(&path).unwrap();
        let copy = path.join(model.gguf_file().unwrap());
        let source = std::env::var_os("LI_SMOLLM_GGUF").expect("set LI_SMOLLM_GGUF");
        io::copy(
            &mut File::open(source).unwrap(),
            &mut File::create_new(&copy).unwrap(),
        )
        .unwrap();
        let verify = || manage("verify", &model.id, root.path());
        let installed = verify().unwrap();
        assert_eq!(installed["verified"], true);
        assert_eq!(installed["modelPath"], json!(copy));
        // Change just the magic byte so the length check still succeeds.
        File::options()
            .write(true)
            .open(copy)
            .unwrap()
            .write_all(&[0])
            .unwrap();
        assert!(verify()
            .unwrap_err()
            .to_string()
            .contains("MODEL_INTEGRITY"));
    }

    #[test]
    fn chat_profile_uses_device_limits_and_an_installed_fallback() {
        let compact = default_directory("chat").unwrap();
        assert_eq!(preferred_chat(8, None), compact);
        assert_eq!(preferred_chat(2, Some(8192)), compact);
        assert_eq!(preferred_chat(4, Some(4096)), compact);
        if cfg!(target_pointer_width = "64") {
            assert_eq!(preferred_chat(4, Some(6144)), MEDIUM_CHAT);
            assert_eq!(preferred_chat(6, Some(16384)), MEDIUM_CHAT);
            assert_eq!(preferred_chat(4, Some(16384)), MEDIUM_CHAT);
        }
        let plan =
            request(&json!({"op":"model.prepare","mode":"plan","profile":"chat-auto"})).unwrap();
        assert_eq!(plan[0]["id"], device_chat());
        let root = tempfile::tempdir().unwrap();
        assert_eq!(installed_chat(root.path()).unwrap(), compact);
        for id in [MEDIUM_CHAT, LARGE_CHAT] {
            let path = root.path().join(id);
            fs::create_dir(&path).unwrap();
            for (remote, (size, _)) in &lookup(id).unwrap().files {
                File::create(path.join(filename(remote)))
                    .unwrap()
                    .set_len(*size)
                    .unwrap();
            }
            if id == MEDIUM_CHAT && device_chat() != compact {
                assert_eq!(installed_chat(root.path()).unwrap(), MEDIUM_CHAT);
            }
        }
        assert_eq!(installed_chat(root.path()).unwrap(), device_chat());
    }

    #[test]
    fn setup_plans_are_portable_and_verify_never_downloads() {
        let root = tempfile::tempdir().unwrap();
        let mut req = json!({"op":"model.prepare","mode":"plan","profile":"documents"});
        let plan = request(&req).unwrap();
        let ops: Vec<_> = plan
            .as_array()
            .unwrap()
            .iter()
            .map(|p| &p["operation"])
            .collect();
        assert_eq!(json!(ops), json!(["ocr", "pii", "embed"]));
        req["profile"] = json!("defaults");
        assert_eq!(request(&req).unwrap().as_array().unwrap().len(), 7);
        req["profile"] = json!("chat");
        assert_eq!(request(&req).unwrap()[0]["id"], DEFAULTS["chat"]);
        req["profile"] = json!("bad-profile");
        assert!(request(&req).is_err());
        req["profile"] = json!("documents");
        req["modelRoot"] = json!(root.path());
        for mode in [json!("verify"), json!(""), json!(null), json!("delete")] {
            req["mode"] = mode;
            assert!(request(&req).is_err());
        }
        assert_eq!(root.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn model_errors_keep_their_codes_across_json_dispatch() {
        let temp = tempfile::tempdir().unwrap();
        for (op, id, code) in [
            ("model.download", "../unknown", "MODEL_UNKNOWN"),
            ("model.status", "", "MODEL_INVALID"),
            ("model.verify", "ocr", "MODEL_INTEGRITY"),
            ("model.replace", "chat", "MODEL_INVALID"),
        ] {
            let request = json!({"op": op, "modelId": id, "modelRoot": temp.path()});
            let err = crate::execute(request.to_string()).unwrap_err();
            assert!(err.to_string().starts_with(code), "{err}");
        }
        assert_eq!(temp.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn install_is_atomic_and_refuses_conflicts() {
        let root = tempfile::tempdir().unwrap();
        let m = fixture();
        let dest = m.path(root.path()).unwrap();
        assert!(m
            .install(&dest, None, |_, _, _| Err(error("interrupted")))
            .is_err());
        assert!(m
            .install(&dest, None, |_, _, f| f.write_all(b"bad").map_err(error))
            .is_err());
        assert_eq!(root.path().read_dir().unwrap().count(), 0);
        m.install(&dest, None, |_, _, f| f.write_all(b"abc").map_err(error))
            .unwrap();
        m.install(&dest, None, |_, _, _| panic!("duplicate transfer"))
            .unwrap();
        fs::write(dest.join("model.onnx"), "bad").unwrap();
        assert_eq!(m.inspect(&dest, true, false).unwrap(), "corrupt");
        assert!(m
            .install(&dest, None, |_, _, _| panic!("overwriting"))
            .is_err());
        fs::write(dest.join("other"), "user").unwrap();
        assert!(m.delete(&dest).is_err());
        assert!(dest.join("model.onnx").exists());
        fs::remove_file(dest.join("other")).unwrap();
        m.delete(&dest).unwrap();
        assert!(!dest.exists());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_never_followed() {
        let temp = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(temp.path(), temp.path().join("fixture")).unwrap();
        assert!(fixture().path(temp.path()).is_err());
    }

    #[test]
    fn cache_names_are_verified() {
        let temp = tempfile::tempdir().unwrap();
        let m = fixture();
        fs::write(temp.path().join("fixture.onnx"), "abc").unwrap();
        m.verify(temp.path(), true).unwrap();
        fs::write(temp.path().join("fixture.onnx"), "bad").unwrap();
        assert!(m.verify(temp.path(), true).is_err());
    }

    #[cfg(feature = "chat")]
    #[test]
    #[ignore = "set LI_GGUF_ROOT to the directory containing both verified Qwen packages"]
    fn gguf_lifecycle() {
        let root = PathBuf::from(std::env::var_os("LI_GGUF_ROOT").unwrap());
        for id in ["qwen2.5-0.5b-instruct-q4_k_m", "qwen3-0.6b-q8_0"] {
            let model = manage("load", id, &root).unwrap();
            assert_eq!(model["verified"], true);
            assert_eq!(model["loaded"], true);
            let request = json!({"op":"chat","modelPath":model["modelPath"],
                "prompt":"What is the capital of France? /no_think","maxTokens":32});
            let response = crate::execute(request.to_string()).unwrap();
            assert!(!serde_json::from_str::<String>(&response)
                .unwrap()
                .trim()
                .is_empty());
            assert_eq!(manage("status", id, &root).unwrap()["loaded"], true);
            assert_eq!(manage("unload", id, &root).unwrap()["loaded"], false);
            assert_eq!(manage("status", id, &root).unwrap()["loaded"], false);
        }
    }

    #[cfg(feature = "full")]
    #[test]
    #[ignore = "requires local model files and ONNX Runtime"]
    fn lifecycle() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/parity/defaults");
        for model in DEFAULTS.as_object().unwrap().keys() {
            let loaded = manage("load", model, &dir).unwrap();
            assert_eq!(loaded["verified"], true);
            assert_eq!(
                loaded["loaded"],
                matches!(model.as_str(), "chat" | "translate" | "vision.classify")
            );
            assert_eq!(manage("unload", model, &dir).unwrap()["loaded"], false);
        }
    }
}
