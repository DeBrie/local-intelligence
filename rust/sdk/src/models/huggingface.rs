//! Explicit, user-selected public Hub files. Never add them to the trusted catalog.
use super::{directory, download_agent, error, field, filename, io_error, Model, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs::File, io::Read, path::Path};

pub(super) const RECEIPT: &str = ".li-hf.json";
const MAX_METADATA: u64 = 8 * 1024 * 1024;
const HUB: &str = "https://huggingface.co";

#[derive(Deserialize, Serialize, PartialEq)]
struct Snapshot {
    sha: String,
    siblings: Vec<Asset>,
}

#[derive(Deserialize, Serialize, PartialEq)]
struct Asset {
    rfilename: String,
    size: u64,
    #[serde(rename = "blobId")]
    blob_id: Option<String>,
    lfs: Option<Lfs>,
}

#[derive(Deserialize, Serialize, PartialEq)]
struct Lfs {
    sha256: String,
}

fn hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Asset {
    fn digest(&self) -> Result<String> {
        match (&self.lfs, &self.blob_id) {
            (Some(lfs), _) if hex(&lfs.sha256, 64) => Ok(lfs.sha256.to_ascii_lowercase()),
            (None, Some(oid)) if hex(oid, 40) => Ok(format!("git:{}", oid.to_ascii_lowercase())),
            _ => Err(error(format!(
                "MODEL_INTEGRITY: missing or invalid digest for {}",
                self.rfilename
            ))),
        }
    }
}

// These components are interpolated into HTTPS URLs and the final component
// becomes a local filename. Reject URL escapes, path aliases and hidden files.
fn component(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 255
        && !s.starts_with('.')
        && !s.ends_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn safe_path(s: &str) -> bool {
    s.len() <= 1024 && s.split('/').all(component)
}

fn selection(v: &Value) -> Result<BTreeSet<&str>> {
    if v["mode"] == "plan" && v.get("files").is_none() {
        return Ok(BTreeSet::new());
    }
    let files = v["files"]
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or_else(|| error("MODEL_INVALID: select one or more files"))?;
    let mut local = BTreeSet::new();
    files
        .iter()
        .map(|value| {
            let name = value
                .as_str()
                .filter(|s| safe_path(s))
                .ok_or_else(|| error("MODEL_INVALID: unsafe Hugging Face file path"))?;
            if !local.insert(filename(name).to_ascii_lowercase()) {
                return Err(error("MODEL_INVALID: duplicate local filename"));
            }
            Ok(name)
        })
        .collect()
}

fn resolve(repo: &str, revision: &str) -> Result<Snapshot> {
    let url = format!("{HUB}/api/models/{repo}/revision/{revision}?blobs=true");
    let bytes = download_agent()
        .get(&url)
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(MAX_METADATA).read_to_vec())
        .map_err(|e| error(format!("MODEL_DOWNLOAD: {repo}@{revision}: {e}")))?;
    serde_json::from_slice(&bytes)
        .map_err(|e| error(format!("MODEL_DOWNLOAD: invalid Hub metadata: {e}")))
}

fn cached(path: &Path) -> Result<Snapshot> {
    let receipt = path.join(RECEIPT);
    if !directory(path)?
        || !receipt
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= MAX_METADATA)
    {
        return Err(error(
            "MODEL_INTEGRITY: missing or invalid Hugging Face receipt",
        ));
    }
    let input = File::open(receipt).map_err(io_error)?.take(MAX_METADATA);
    serde_json::from_reader(input)
        .map_err(|_| error("MODEL_INTEGRITY: invalid Hugging Face receipt"))
}

fn package(
    repo: &str,
    snapshot: &mut Snapshot,
    files: &BTreeSet<&str>,
    id: String,
    budget: Option<u64>,
) -> Result<(Model, u64)> {
    snapshot.siblings.retain(|a| {
        if files.is_empty() {
            // A metadata-only listing may include variants with the same basename.
            safe_path(&a.rfilename)
        } else {
            files.contains(a.rfilename.as_str())
        }
    });
    snapshot
        .siblings
        .sort_by(|a, b| a.rfilename.cmp(&b.rfilename));
    let mut model = Model {
        id,
        operation: "huggingface".into(),
        name: repo.into(),
        base: Some(format!("{HUB}/{repo}/resolve/{}", snapshot.sha)),
        files: Default::default(),
    };
    let mut total = 0u64;
    for asset in &snapshot.siblings {
        total = total
            .checked_add(asset.size)
            .filter(|n| *n < u64::MAX)
            .ok_or_else(|| error("MODEL_INTEGRITY: invalid package size"))?;
        if model
            .files
            .insert(asset.rfilename.clone(), (asset.size, asset.digest()?))
            .is_some()
        {
            return Err(error("MODEL_INTEGRITY: duplicate file in Hub metadata"));
        }
    }
    for &name in files {
        if !model.files.contains_key(name) {
            return Err(error(format!(
                "MODEL_INTEGRITY: {name} missing from {repo}@{}",
                snapshot.sha
            )));
        }
    }
    if budget.is_some_and(|limit| total > limit) {
        return Err(error(format!(
            "MODEL_INVALID: {total} bytes exceeds maxDownloadBytes"
        )));
    }
    Ok((model, total))
}

pub(super) fn request(v: &Value) -> Result<Value> {
    run(v, resolve, |model, path, receipt| {
        model.download(path, Some(receipt), |_| true)
    })
}

fn run(
    v: &Value,
    resolve_snapshot: impl FnOnce(&str, &str) -> Result<Snapshot>,
    download: impl FnOnce(&Model, &Path, &[u8]) -> Result<()>,
) -> Result<Value> {
    let mode = field(v, "mode")?;
    let root = match mode {
        "plan" => None,
        "download" | "verify" => Some(Path::new(field(v, "modelRoot")?)),
        _ => return Err(error("MODEL_INVALID: expected plan, download or verify")),
    };
    let repo = field(v, "repoId")?;
    if !repo
        .split_once('/')
        .is_some_and(|(owner, name)| component(owner) && component(name))
    {
        return Err(error(
            "MODEL_INVALID: expected Hugging Face owner/repository",
        ));
    }
    let revision = v
        .get("revision")
        .map_or(Ok("main"), |_| field(v, "revision"))?;
    if !component(revision) || (mode == "verify" && !hex(revision, 40)) {
        return Err(error(
            "MODEL_INVALID: expected revision (full commit required for offline verification)",
        ));
    }
    let budget = v
        .get("maxDownloadBytes")
        .map(|n| {
            n.as_u64().ok_or_else(|| {
                error("MODEL_INVALID: expected nonnegative integer maxDownloadBytes")
            })
        })
        .transpose()?;
    let files = selection(v)?;
    // A subset of a repository is an independent package. The cache key uses
    // only validated request fields and the resolved commit, never a branch.
    let id = |sha: &str| {
        let key = format!(
            "{repo}@{sha}:{}",
            files.iter().copied().collect::<Vec<_>>().join(",")
        );
        format!("hf-{:x}", Sha256::digest(key.as_bytes()))
    };
    let mut snapshot = if let ("verify", Some(root)) = (mode, root) {
        cached(&root.join(id(&revision.to_ascii_lowercase())))?
    } else {
        resolve_snapshot(repo, revision)?
    };
    snapshot.sha.make_ascii_lowercase();
    if !hex(&snapshot.sha, 40)
        || (hex(revision, 40) && !revision.eq_ignore_ascii_case(&snapshot.sha))
    {
        return Err(error(
            "MODEL_INTEGRITY: invalid or mismatched Hugging Face commit",
        ));
    }
    let package_id = id(&snapshot.sha);
    let (model, total) = package(repo, &mut snapshot, &files, package_id, budget)?;
    let mut result = json!({
        "repoId":repo, "revision":snapshot.sha, "sizeBytes":total, "verified":false,
        "files":model.files.iter().map(|(name,(size,digest))| json!({
            "file":name,"localName":filename(name),"sizeBytes":size,"digest":digest
        })).collect::<Vec<_>>()
    });
    if let Some(root) = root {
        let path = model.path(root)?;
        if mode == "verify" {
            model.verify(&path, false)?;
        } else {
            let receipt = serde_json::to_vec(&snapshot).map_err(error)?;
            if receipt.len() as u64 > MAX_METADATA {
                return Err(error("MODEL_INVALID: selected file metadata exceeds 8 MiB"));
            }
            download(&model, &path, &receipt)?;
            // A concurrent or previous install can win the rename. Its offline
            // verification data must agree with the same Hub metadata.
            if cached(&path)? != snapshot {
                return Err(error("MODEL_INTEGRITY: conflicting Hugging Face receipt"));
            }
        }
        result["path"] = json!(path);
        let model_path = match snapshot.siblings.as_slice() {
            [asset] if asset.rfilename.to_ascii_lowercase().ends_with(".gguf") => {
                path.join(filename(&asset.rfilename))
            }
            _ => path,
        };
        result["modelPath"] = json!(model_path);
        result["verified"] = json!(true);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write};

    const COMMIT: &str = "0123456789012345678901234567890123456789";

    fn fixture(_: &str, _: &str) -> Result<Snapshot> {
        Ok(serde_json::from_value(json!({"sha": COMMIT, "siblings": [
            {"rfilename": "vocab.txt", "size": 3, "blobId": "f2ba8f84ab5c1bce84a7b441cb1959cfc7093b7f"},
            {"rfilename": "q4/model.gguf", "size": 3, "lfs":{"sha256":format!("{:x}", Sha256::digest(b"xyz"))}},
            {"rfilename": "../unsafe", "size": 0}
        ]})).unwrap())
    }

    fn install(model: &Model, path: &Path, receipt: &[u8]) -> Result<()> {
        model.install(path, Some(receipt), |url, size, file| {
            assert_eq!(size, 3);
            let base = format!("{HUB}/org/test/resolve/{COMMIT}/");
            let data = match url.strip_prefix(&base).unwrap() {
                "q4/model.gguf" => b"xyz",
                "vocab.txt" => b"abc",
                _ => panic!("unexpected download"),
            };
            file.write_all(data).map_err(io_error)
        })
    }

    #[test]
    fn lists_and_plans_without_downloading() {
        let mut v = json!({"repoId":"org/test", "mode":"plan"});
        let list = run(&v, fixture, |_, _, _| panic!()).unwrap();
        assert_eq!(list["files"].as_array().unwrap().len(), 2);
        assert_eq!(list["sizeBytes"], 6);
        assert_eq!(list["revision"], COMMIT);
        assert!(list.get("path").is_none());
        v["files"] = json!(["q4/model.gguf"]);
        let plan = run(&v, fixture, |_, _, _| panic!()).unwrap();
        assert_eq!(plan["sizeBytes"], 3);
        assert_eq!(plan["files"][0]["localName"], "model.gguf");
    }

    #[test]
    fn pins_downloads_and_verifies_a_selection_offline() {
        let root = tempfile::tempdir().unwrap();
        let mut v = json!({"op":"model.huggingface", "repoId":"org/test", "mode":"download",
            "modelRoot":root.path(), "files":["q4/model.gguf"], "maxDownloadBytes":6});
        let single = run(&v, fixture, install).unwrap();
        assert!(Path::new(single["modelPath"].as_str().unwrap()).ends_with("model.gguf"));
        let receipt = Path::new(single["path"].as_str().unwrap()).join(RECEIPT);
        fs::write(receipt, "{}").unwrap();
        assert!(run(&v, fixture, install).is_err());
        v["files"] = json!(["vocab.txt", "q4/model.gguf"]);
        let result = run(&v, fixture, install).unwrap();
        assert_ne!(single["path"], result["path"]);
        assert_eq!(result["modelPath"], result["path"]);
        v["files"] = json!(["q4/model.gguf", "vocab.txt"]);
        let again = run(&v, fixture, |m, p, r| {
            m.install(p, Some(r), |_, _, _| panic!("duplicate download"))
        })
        .unwrap();
        assert_eq!(result, again);
        v["mode"] = json!("verify");
        v["revision"] = json!(COMMIT);
        assert_eq!(
            result,
            run(&v, |_, _| panic!("network"), |_, _, _| panic!()).unwrap()
        );
        let dir = Path::new(result["path"].as_str().unwrap());
        fs::write(dir.join("vocab.txt"), "bad").unwrap();
        assert!(super::super::request(&v).is_err());
        fs::write(dir.join("vocab.txt"), "abc").unwrap();
        fs::write(dir.join("model.gguf"), "bad").unwrap();
        assert!(super::super::request(&v).is_err());
    }

    #[test]
    fn rejects_unsafe_inputs_before_network() {
        for (field, value) in [
            ("repoId", json!("https://other/path")),
            ("repoId", json!("org/..")),
            ("revision", json!("main?x")),
            ("files", json!([])),
            ("files", json!(["a/../b"])),
            ("files", json!(["%2e%2e/vocab.txt"])),
            ("files", json!(["dir\\file"])),
            ("files", json!(["a/x", "b/X"])),
            ("files", json!([".li-hf.json"])),
            ("maxDownloadBytes", json!(-1)),
        ] {
            let mut v = json!({"repoId":"org/test","mode":"plan","files":["vocab.txt"]});
            v[field] = value;
            assert!(run(&v, |_, _| panic!("network"), |_, _, _| panic!()).is_err());
        }
    }

    #[test]
    fn bad_metadata_or_interruption_never_publishes_files() {
        let root = tempfile::tempdir().unwrap();
        let mut v = json!({"mode":"download","repoId":"org/test","files":["vocab.txt","q4/model.gguf"],
            "modelRoot":root.path(),"maxDownloadBytes":5});
        let reject = |v: &Value| run(v, fixture, |_, _, _| panic!("download")).unwrap_err();
        assert!(reject(&v).to_string().contains("maxDownloadBytes"));
        v["maxDownloadBytes"] = json!(6);
        v["revision"] = json!("a".repeat(40));
        assert!(reject(&v).to_string().contains("commit"));
        v["revision"] = json!(COMMIT);
        assert!(
            run(&v, fixture, |m, p, r| m.install(p, Some(r), |url, _, f| {
                if url.ends_with("vocab.txt") {
                    return Err(error("interrupted"));
                }
                f.write_all(b"xyz").map_err(io_error)
            }))
            .is_err()
        );
        v["files"] = json!(["missing"]);
        assert!(reject(&v).to_string().contains("missing"));
        assert_eq!(root.path().read_dir().unwrap().count(), 0);
    }
}
