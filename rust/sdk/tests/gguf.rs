#![cfg(feature = "chat")]

use local_intelligence_sdk::{dispatch, execute};
use serde_json::{json, Value};

#[test]
#[cfg(feature = "portable-chat")]
fn onnx_directories_reject_gguf_templates() {
    let request = json!({
        "op": "chat", "modelPath": env!("CARGO_MANIFEST_DIR"),
        "prompt": "Hello", "chatTemplate": "chatml"
    });
    let err = execute(request.to_string()).unwrap_err();
    let mut onnx = request;
    onnx.as_object_mut().unwrap().remove("chatTemplate");
    onnx["ggufAcceleration"] = json!("metal");
    assert!(execute(onnx.to_string())
        .unwrap_err()
        .to_string()
        .contains("ggufAcceleration requires a GGUF file"));
    assert!(err
        .to_string()
        .contains("chatTemplate requires a GGUF file"));
}

#[test]
#[ignore = "requires an instruct GGUF via LI_CHAT_MODEL"]
fn sdk_gguf_chat() {
    let device: Value =
        serde_json::from_str(&execute(r#"{"op":"device"}"#.into()).unwrap()).unwrap();
    assert_eq!(device["gguf"], true);
    let mut request = json!({
        "op": "chat", "modelPath": std::env::var("LI_CHAT_MODEL").unwrap(),
        "prompt": "What is the capital of France?", "maxTokens": 16
    });
    if let Ok(name) = std::env::var("LI_CHAT_TEMPLATE") {
        request["chatTemplate"] = json!(name);
    }
    let mut deltas = String::new();
    let result = dispatch(request.to_string(), |delta| {
        deltas.push_str(delta);
        true
    })
    .unwrap();
    assert!(!deltas.is_empty());
    assert_eq!(serde_json::from_str::<String>(&result).unwrap(), deltas);
    assert!(dispatch(request.to_string(), |_| false)
        .unwrap_err()
        .to_string()
        .contains("cancelled"));
    check_placement(&request, &device);
    for invalid in [json!("unknown"), json!(42)] {
        request["chatTemplate"] = invalid;
        assert!(execute(request.to_string())
            .unwrap_err()
            .to_string()
            .contains("chatTemplate"));
    }
    assert_eq!(execute(r#"{"op":"unload"}"#.into()).unwrap(), "true");
}

#[test]
fn rejects_unknown_gguf_policies_before_loading() {
    for invalid in [json!("cuda"), json!("coreml"), json!(null), json!(false)] {
        let request = json!({
            "op": "gguf.probe", "modelPath": env!("CARGO_MANIFEST_DIR"),
            "ggufAcceleration": invalid
        });
        let err = execute(request.to_string()).unwrap_err();
        assert!(err.to_string().contains("ggufAcceleration"));
    }
}

fn call(request: &Value) -> Value {
    serde_json::from_str(&execute(request.to_string()).unwrap()).unwrap()
}

fn check_placement(chat: &Value, device: &Value) {
    let path = &chat["modelPath"];
    let mut probe = json!({"op":"gguf.probe", "modelPath":path});
    let cpu = json!({"provider":"cpu", "offloadedLayers":0});
    assert_eq!(call(&probe), cpu);
    probe["ggufAcceleration"] = json!("auto");
    let auto = call(&probe);
    let (active, unsupported, capability) = if cfg!(target_os = "android") {
        ("vulkan", "Metal", "ggufVulkan")
    } else {
        ("metal", "Vulkan", "ggufMetal")
    };
    probe["ggufAcceleration"] = json!(active);
    if auto["provider"] == active {
        assert_eq!(device[capability], true);
        assert!(auto["offloadedLayers"].as_u64().unwrap() > 0);
        assert_eq!(call(&probe), auto);
        let mut gpu = chat.clone();
        gpu["ggufAcceleration"] = json!(active);
        assert!(!call(&gpu).as_str().unwrap().is_empty());
        assert!(dispatch(gpu.to_string(), |_| false)
            .unwrap_err()
            .to_string()
            .contains("cancelled"));
        gpu["op"] = json!("chat.structured");
        gpu["maxTokens"] = json!(64);
        gpu["schema"] = json!({
            "type":"object", "properties":{"city":{"type":"string","enum":["Paris"]}},
            "required":["city"], "additionalProperties":false
        });
        assert_eq!(call(&gpu), json!({"city":"Paris"}));
    } else {
        assert_eq!(auto["provider"], "cpu");
        assert_eq!(auto["offloadedLayers"], 0);
        assert!(
            auto["fallbackReason"] == format!("{active}-unavailable")
                || auto["fallbackReason"] == format!("{active}-load-failed")
        );
        assert!(execute(probe.to_string())
            .unwrap_err()
            .to_string()
            .to_ascii_lowercase()
            .contains(active));
    }
    probe["ggufAcceleration"] = json!(unsupported.to_ascii_lowercase());
    assert!(execute(probe.to_string())
        .unwrap_err()
        .to_string()
        .contains(unsupported));
    probe["ggufAcceleration"] = json!("cpu");
    assert_eq!(call(&probe), cpu);
    if std::env::var("LI_METAL_BENCH").as_deref() == Ok("1") {
        assert_eq!(
            auto["provider"], "metal",
            "benchmark requires an active Metal GPU"
        );
        for policy in ["cpu", "metal"] {
            benchmark(chat, &mut probe, policy);
        }
    }
}

// Use an instruct model that answers the capital prompt correctly. Timings
// include prompt ingestion and a fresh context, but exclude loading weights.
fn benchmark(chat: &Value, probe: &mut Value, policy: &str) {
    let mut request = chat.clone();
    probe["ggufAcceleration"] = json!(policy);
    let placement = call(probe);
    assert_eq!(placement["provider"], policy);
    request["ggufAcceleration"] = json!(policy);
    assert!(call(&request).as_str().unwrap().contains("Paris"));
    request["maxTokens"] = json!(64);
    request["prompt"] = json!("List all the integers from 1 through 100 in order, one per line.");
    let warmup = call(&request);
    let mut durations = Vec::new();
    for _ in 0..5 {
        let start = std::time::Instant::now();
        let reply = call(&request);
        durations.push(start.elapsed());
        assert_eq!(reply, warmup);
    }
    durations.sort();
    println!(
        "{placement} median of five warm 64-token-budget requests: {:?} ({} bytes)",
        durations[2],
        warmup.as_str().unwrap().len()
    );
}
