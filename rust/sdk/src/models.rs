//! Shared model lifecycle. Only explicit downloads perform network I/O.
//! Catalog identifiers and file names are compiled into the SDK, never supplied by a server.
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

#[derive(Deserialize)]
struct Model {
    id: String,
    operation: String,
    name: String,
    base: Option<String>,
    files: BTreeMap<String, (u64, String)>,
}

pub(super) fn default_directory(op: &str) -> Option<&'static str> {
    if op == "embed" {
        Some("minilm-onnx")
    } else {
        DEFAULTS[op].as_str()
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

#[cfg(feature = "onnx")]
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

fn hash(mut file: File) -> Result<String> {
    let mut digest = Sha256::new();
    io::copy(&mut file, &mut digest).map_err(io_error)?;
    Ok(format!("{:x}", digest.finalize()))
}

fn filename(remote: &str) -> &str {
    remote.rsplit('/').next().unwrap()
}

impl Model {
    fn is_default(&self) -> bool {
        default_directory(&self.operation).is_none_or(|id| id == self.id)
    }

    fn legacy(&self) -> bool {
        matches!(
            self.operation.as_str(),
            "sentiment" | "pii" | "semantic-search"
        )
    }

    fn info(&self) -> Value {
        json!({"id":self.id,"name":self.name,"operation":self.operation,
            "sizeBytes":self.files.values().map(|(size,_)|size).sum::<u64>(),
            "isDefault":self.is_default(),"format":if self.operation=="semantic-search" {"tflite"} else {"onnx"},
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
            if meta.len() != *size
                || (verify && hash(File::open(&file).map_err(io_error)?)? != *digest)
            {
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
        let base = self
            .base
            .clone()
            .unwrap_or_else(|| format!("{CDN}/{}/latest", self.id));
        for (remote, (size, digest)) in &self.files {
            let dest = stage.path().join(filename(remote));
            let mut output = File::create_new(&dest).map_err(io_error)?;
            fetch(&format!("{base}/{remote}"), *size, &mut output)?;
            output.flush().map_err(io_error)?;
            drop(output);
            if dest.metadata().map_err(io_error)?.len() != *size
                || hash(File::open(dest).map_err(io_error)?)? != *digest
            {
                return Err(error(format!("MODEL_INTEGRITY: invalid {remote}")));
            }
        }
        // A concurrent installer may have finished first. Never replace its files.
        match fs::rename(stage.path(), path) {
            Ok(()) => Ok(()),
            Err(_) if path.exists() => self.verify(path, false),
            Err(e) => Err(io_error(e)),
        }
    }

    fn download(&self, path: &Path) -> Result<()> {
        let tls = ureq::tls::TlsConfig::builder()
            .unversioned_rustls_crypto_provider(rustls::crypto::ring::default_provider().into())
            .build();
        let agent = ureq::Agent::config_builder()
            .https_only(true)
            .tls_config(tls)
            .timeout_global(Some(Duration::from_secs(600)))
            .build()
            .new_agent();
        self.install(path, |url, size, output| {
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
    if op == "model.prepare" {
        return prepare(v);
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
        "model.download" => model.download(&path)?,
        "model.delete" => model.delete(&path)?,
        "model.unload" => (),
        _ => return Err(error("MODEL_INVALID: unknown model operation")),
    }
    let state = model.inspect(&path, false, false)?;
    let loaded = model.session(&path, op.trim_start_matches("model."))?;
    Ok(
        json!({"id":model.id,"path":path,"state":state,"loaded":loaded,
        "verified":matches!(op,"model.download"|"model.verify"|"model.load")}),
    )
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
        assert_eq!(models.as_array().unwrap().len(), 12);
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
            .install(&dest, |_, _, _| Err(error("interrupted")))
            .is_err());
        assert!(m
            .install(&dest, |_, _, f| f.write_all(b"bad").map_err(error))
            .is_err());
        assert_eq!(root.path().read_dir().unwrap().count(), 0);
        m.install(&dest, |_, _, f| f.write_all(b"abc").map_err(error))
            .unwrap();
        m.install(&dest, |_, _, _| panic!("duplicate transfer"))
            .unwrap();
        fs::write(dest.join("model.onnx"), "bad").unwrap();
        assert_eq!(m.inspect(&dest, true, false).unwrap(), "corrupt");
        assert!(m.install(&dest, |_, _, _| panic!("overwriting")).is_err());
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
