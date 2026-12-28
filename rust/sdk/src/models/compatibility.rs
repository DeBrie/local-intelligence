//! Offline preflight. Registering an EP does not prove a particular graph runs on it.
use super::{device_chat, error, field, lookup, memory_mib, Model, Result, CATALOG};
use serde_json::{json, Value};

fn supported(op: &str) -> bool {
    match op {
        "chat" => cfg!(feature = "portable-chat"),
        "sentiment" | "pii" => cfg!(feature = "onnx"),
        "speech" | "transcribe" => cfg!(feature = "audio"),
        "vision.classify" | "vision.detect" | "vision.embed" | "ocr" => cfg!(feature = "vision"),
        "embed" | "translate" => cfg!(feature = "language"),
        _ => false,
    }
}

fn assess(model: &Model, runtime: bool, budget: Option<u64>) -> Value {
    let mut info = model.info();
    let reason = if model.operation == "semantic-search" {
        Some("android-tflite-only")
    } else if !supported(&model.operation) {
        Some("engine-not-built")
    } else if !runtime {
        Some("runtime-unavailable")
    } else if budget.is_some_and(|limit| info["sizeBytes"].as_u64().unwrap() > limit) {
        Some("download-budget")
    } else {
        None
    };
    info["compatible"] = json!(reason.is_none());
    info["reason"] = json!(reason);
    info
}

pub(super) fn report(request: &Value) -> Result<Value> {
    let budget = request
        .get("maxDownloadBytes")
        .map(|v| {
            v.as_u64()
                .ok_or_else(|| error("Expected a nonnegative integer maxDownloadBytes"))
        })
        .transpose()?;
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
        .map(|m| assess(m, providers.is_some(), budget))
        .collect();
    let recommended = [device_chat(), super::default_directory("chat").unwrap()]
        .into_iter()
        .find(|id| {
            entries
                .iter()
                .any(|e| e["id"] == *id && e["compatible"] == true)
        });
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
    fn respects_features_and_budget_without_loading_models() {
        let chat = lookup("chat").unwrap();
        let limited = assess(chat, true, Some(0));
        if cfg!(feature = "portable-chat") {
            assert_eq!(limited["reason"], "download-budget");
            assert_eq!(assess(chat, false, None)["reason"], "runtime-unavailable");
            assert_eq!(assess(chat, true, None)["compatible"], true);
        } else {
            assert_eq!(limited["reason"], "engine-not-built");
        }
        let mobile = CATALOG
            .iter()
            .find(|m| m.operation == "semantic-search")
            .unwrap();
        assert_eq!(assess(mobile, true, None)["reason"], "android-tflite-only");
        assert!(report(&json!({"maxDownloadBytes":-1})).is_err());
        assert!(report(&json!({"modelId":"unknown"})).is_err());
    }
}
