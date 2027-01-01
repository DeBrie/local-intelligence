//! Offline preflight. Registering an EP does not prove a particular graph runs on it.
use super::{device_chat, error, field, lookup, memory_mib, Model, Result, CATALOG};
use serde_json::{json, Value};

fn supported(model: &Model) -> bool {
    match model.operation.as_str() {
        "vision.chat" => cfg!(feature = "vlm") && model.gguf_file().is_some(),
        "chat" if model.gguf_file().is_some() => cfg!(feature = "chat"),
        "chat" => cfg!(feature = "portable-chat"),
        "sentiment" | "pii" => cfg!(feature = "onnx"),
        "speech" | "transcribe" => cfg!(feature = "audio"),
        "vision.classify" | "vision.detect" | "vision.embed" | "ocr" => cfg!(feature = "vision"),
        "embed" | "translate" => cfg!(feature = "language"),
        _ => false,
    }
}

fn assess(
    model: &Model,
    runtime: bool,
    download_bytes: Option<u64>,
    working_set_mib: Option<u64>,
) -> Value {
    let mut info = model.info();
    let reason = if model.operation == "semantic-search" {
        Some("android-tflite-only")
    } else if !supported(model) {
        Some("engine-not-built")
    } else if !runtime {
        Some("runtime-unavailable")
    } else if download_bytes.is_some_and(|limit| info["sizeBytes"].as_u64().unwrap() > limit) {
        Some("download-budget")
    } else if working_set_mib
        .is_some_and(|limit| info["estimatedWorkingSetMiB"].as_u64().unwrap() > limit)
    {
        Some("working-set-budget")
    } else {
        None
    };
    info["compatible"] = json!(reason.is_none());
    info["reason"] = json!(reason);
    info
}

fn limit(request: &Value, key: &str) -> Result<Option<u64>> {
    request
        .get(key)
        .map(|v| {
            v.as_u64()
                .ok_or_else(|| error(format!("Expected a nonnegative integer {key}")))
        })
        .transpose()
}

fn recommend(preferred: &'static str, entries: &[Value]) -> Option<&'static str> {
    [preferred, super::default_directory("chat").unwrap()]
        .into_iter()
        .find(|id| {
            entries
                .iter()
                .any(|e| e["id"] == *id && e["compatible"] == true)
        })
}

pub(super) fn report(request: &Value) -> Result<Value> {
    let download_bytes = limit(request, "maxDownloadBytes")?;
    let working_set_mib = limit(request, "maxWorkingSetMiB")?;
    let models = if request.get("modelId").is_some() {
        std::slice::from_ref(lookup(field(request, "modelId")?)?)
    } else {
        CATALOG.as_slice()
    };
    #[cfg(feature = "onnx")]
    let providers = crate::runtime::onnx::providers().ok().map(|eps| json!(eps));
    #[cfg(not(feature = "onnx"))]
    let providers: Option<Value> = None;
    #[cfg(feature = "chat")]
    let gguf = crate::runtime::chat::available_backends();
    #[cfg(not(feature = "chat"))]
    let gguf: Vec<&str> = vec![];
    let entries: Vec<_> = models
        .iter()
        .map(|m| {
            let runtime = if m.gguf_file().is_some() {
                !gguf.is_empty()
            } else {
                providers.is_some()
            };
            assess(m, runtime, download_bytes, working_set_mib)
        })
        .collect();
    let recommended = recommend(device_chat(), &entries);
    Ok(json!({
        "device":crate::device(),"memoryMiB":memory_mib(),
        "backends":{"onnx":providers.unwrap_or_else(||json!([])),"gguf":gguf,
                    "visionChat":cfg!(feature="vlm") && !gguf.is_empty(),"lora":!gguf.is_empty()},
        "models":entries,"recommendedChat":recommended
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gguf_uses_its_own_engine_and_byte_limit() {
        let root = tempfile::tempdir().unwrap();
        for id in [
            "smollm2-135m-instruct-q4_k_m",
            "qwen2.5-0.5b-instruct-q4_k_m",
            "qwen3-0.6b-q8_0",
        ] {
            let model = lookup(id).unwrap();
            let info = model.info();
            assert_eq!(info["format"], "gguf");
            assert_eq!(info["isDefault"], false);
            let size = info["sizeBytes"].as_u64().unwrap();
            let entry = assess(model, true, Some(size), None);
            assert_eq!(entry["compatible"], cfg!(feature = "chat"));
            if cfg!(feature = "chat") {
                assert_eq!(
                    assess(model, true, Some(size - 1), None)["reason"],
                    "download-budget"
                );
                assert_eq!(
                    assess(model, false, None, None)["reason"],
                    "runtime-unavailable"
                );
            } else {
                assert_eq!(entry["reason"], "engine-not-built");
            }
            let status = super::super::manage("status", id, root.path()).unwrap();
            assert_eq!(status["state"], "missing");
            assert_eq!(
                status["modelPath"],
                json!(root.path().join(id).join(model.gguf_file().unwrap()))
            );
        }
        assert!(super::super::manage("status", "chat", root.path())
            .unwrap()
            .get("modelPath")
            .is_none());
    }

    #[test]
    fn vision_chat_requires_an_explicit_pair_and_its_own_engine() {
        let root = tempfile::tempdir().unwrap();
        let id = "smolvlm-256m-instruct-q8_0";
        let model = lookup(id).unwrap();
        assert!(lookup("vision.chat").is_err());
        let info = assess(model, true, None, None);
        assert_eq!(info["format"], "gguf");
        assert_eq!(info["isDefault"], false);
        assert_eq!(info["compatible"], cfg!(feature = "vlm"));
        assert_eq!(info["sizeBytes"], 175054528 + 103769856);
        assert_eq!(
            assess(model, false, None, None)["reason"],
            if cfg!(feature = "vlm") {
                "runtime-unavailable"
            } else {
                "engine-not-built"
            }
        );

        let dir = root.path().join(id);
        let text = dir.join("SmolVLM-256M-Instruct-Q8_0.gguf");
        let projector = dir.join("mmproj-SmolVLM-256M-Instruct-Q8_0.gguf");
        let manage = |action| super::super::manage(action, id, root.path());
        let status = manage("status").unwrap();
        assert_eq!(status["modelPath"], json!(text));
        assert_eq!(status["projectorPath"], json!(projector));
        std::fs::create_dir(&dir).unwrap();
        assert!(manage("verify").is_err());
        std::fs::File::create(text)
            .unwrap()
            .set_len(175054528)
            .unwrap();
        assert_eq!(manage("status").unwrap()["state"], "incomplete");
        std::fs::File::create(projector)
            .unwrap()
            .set_len(103769856)
            .unwrap();
        let status = manage("status").unwrap();
        assert_eq!(status["state"], "ready");
        assert_eq!(status["verified"], false);
        if !cfg!(feature = "vlm") {
            assert!(model
                .session(&dir, "load")
                .unwrap_err()
                .to_string()
                .contains("MODEL_UNSUPPORTED"));
        }
        assert_eq!(manage("unload").unwrap()["loaded"], false);
    }

    #[test]
    fn working_set_is_an_independent_inclusive_budget() {
        for invalid in [
            json!(-1),
            json!(1.5),
            json!(null),
            json!("512"),
            json!(true),
        ] {
            let err = report(&json!({"maxWorkingSetMiB":invalid})).unwrap_err();
            assert!(err.to_string().contains("maxWorkingSetMiB"));
        }
        let compact = lookup("chat").unwrap();
        let size = compact.info()["sizeBytes"].as_u64().unwrap();
        let limit = compact.info()["estimatedWorkingSetMiB"].as_u64().unwrap();
        let entry = assess(compact, true, Some(size), Some(limit));
        assert_eq!(entry["compatible"], cfg!(feature = "portable-chat"));
        if cfg!(feature = "portable-chat") {
            assert_eq!(
                assess(compact, true, Some(size), Some(limit - 1))["reason"],
                "working-set-budget"
            );
            assert_eq!(
                assess(compact, true, Some(size - 1), Some(limit))["reason"],
                "download-budget"
            );
            let preferred = super::super::MEDIUM_CHAT;
            let medium = assess(lookup(preferred).unwrap(), true, None, Some(limit));
            assert_eq!(medium["reason"], "working-set-budget");
            assert_eq!(
                recommend(preferred, &[medium, entry]),
                Some(compact.id.as_str())
            );
        }
        let report = report(&json!({"maxWorkingSetMiB":0})).unwrap();
        assert_eq!(report["recommendedChat"], Value::Null);
        assert!(report["models"]
            .as_array()
            .unwrap()
            .iter()
            .all(|model| model["compatible"] == false));
    }

    #[test]
    fn respects_features_and_budget_without_loading_models() {
        let chat = lookup("chat").unwrap();
        let limited = assess(chat, true, Some(0), None);
        if cfg!(feature = "portable-chat") {
            assert_eq!(limited["reason"], "download-budget");
            assert_eq!(
                assess(chat, false, None, None)["reason"],
                "runtime-unavailable"
            );
            assert_eq!(assess(chat, true, None, None)["compatible"], true);
        } else {
            assert_eq!(limited["reason"], "engine-not-built");
        }
        let mobile = CATALOG
            .iter()
            .find(|m| m.operation == "semantic-search")
            .unwrap();
        assert_eq!(
            assess(mobile, true, None, None)["reason"],
            "android-tflite-only"
        );
        assert!(report(&json!({"maxDownloadBytes":-1})).is_err());
        assert!(report(&json!({"modelId":"unknown"})).is_err());
    }
}
