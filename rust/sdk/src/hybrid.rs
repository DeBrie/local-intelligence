//! Bridge the portable MiniLM session into the storage crate without coupling
//! ordinary SQLite-only use to ONNX Runtime or to a particular language binding.
use super::{
    error,
    retrieval::{self, Hybrid, Rag, Retrieval},
    SdkError,
};
use serde_json::Value;

#[cfg(feature = "language")]
pub(super) mod reranker;
#[cfg(feature = "language")]
mod semantic;
#[cfg(feature = "language")]
mod spans;

#[cfg(feature = "language")]
fn fingerprint(path: &std::path::Path) -> Result<String, SdkError> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(b"minilm-wordpiece-mean-v1");
    for name in ["model_quantized.onnx", "vocab.txt"] {
        let mut file = std::fs::File::open(path.join(name)).map_err(error)?;
        hash.update(file.metadata().map_err(error)?.len().to_le_bytes());
        std::io::copy(&mut file, &mut hash).map_err(error)?;
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn with_model<T>(
    request: &Value,
    run: impl FnOnce(Option<&mut Hybrid<'_>>) -> retrieval::Result<T>,
) -> Result<T, SdkError> {
    if request.get("hybrid").is_none() {
        return run(None).map_err(error);
    }
    #[cfg(not(feature = "language"))]
    return Err(error("Hybrid retrieval requires the language feature"));
    #[cfg(feature = "language")]
    {
        use super::{
            language::{MiniLm, EMBEDDINGS},
            models, session_options,
        };
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Config {
            model_path: String,
            rerank: Option<bool>,
        }
        let config: Config = serde::Deserialize::deserialize(&request["hybrid"]).map_err(error)?;
        if config.model_path.trim().is_empty() {
            return Err(error("Expected hybrid.modelPath"));
        }
        let _guard = models::inference_guard("embed")?;
        let path = std::path::Path::new(&config.model_path)
            .canonicalize()
            .map_err(error)?;
        let options = session_options(request)?;
        EMBEDDINGS
            .run_with_options(&path, options, MiniLm::load, |model| {
                // Compute once per loaded session, independent of the directory on
                // this device. A copied database must use exactly the same assets.
                let identity = match &model.fingerprint {
                    Some(hash) => hash.clone(),
                    None => match fingerprint(&path) {
                        Ok(hash) => model.fingerprint.insert(hash).clone(),
                        Err(e) => return Ok(Err(e)),
                    },
                };
                let mut embed = |text: &str| {
                    if text.len() > 16384 {
                        return Err(retrieval::Error::Invalid("Text exceeds 16384 bytes"));
                    }
                    model
                        .embed(text)
                        .map_err(|e| retrieval::Error::Embedding(e.to_string()))
                };
                let mut hybrid = Hybrid {
                    fingerprint: &identity,
                    embed: &mut embed,
                    rerank: config.rerank.unwrap_or(true),
                };
                Ok(run(Some(&mut hybrid)).map_err(error))
            })
            .map_err(error)?
    }
}

fn execute(
    module: Option<&Retrieval>,
    request: &Value,
    directory: &str,
) -> Result<Value, SdkError> {
    if let Some(path) = request.get("reviewModelPath") {
        if request["reviewSentences"] != true || path.as_str().is_none_or(|s| s.trim().is_empty()) {
            return Err(error(
                "reviewModelPath requires reviewSentences and a local model directory",
            ));
        }
    }
    if let Some(review) = request.get("reviewSentences") {
        if review != true
            || request["op"] != "rag.retrieve"
            || request["hybrid"].get("rerankerPath").is_none()
        {
            return Err(error(
                "reviewSentences requires rag.retrieve and a local hybrid.rerankerPath",
            ));
        }
    }
    if request.get("minRerankScore").is_some() {
        return Err(error("Use hybrid.minRerankScore with hybrid.rerankerPath"));
    }
    if request["hybrid"].get("minRerankScore").is_some()
        && request["hybrid"].get("rerankerPath").is_none()
    {
        return Err(error("hybrid.minRerankScore requires hybrid.rerankerPath"));
    }
    let retrieve = |query: &Value| {
        with_model(query, |engine| {
            retrieval::dispatch_with(module, query, directory, engine)
        })
    };
    #[cfg(feature = "language")]
    if let Some(path) = request["hybrid"].get("rerankerPath") {
        // Apply the same sentence filter after neural ranking and its optional
        // cutoff. The internal shortlist is a rag.retrieve request.
        if let Some(strict) = retrieval::StrictQuery::parse(request).map_err(error)? {
            let candidates = reranker::execute(strict.request(), path, |query| {
                with_model(query, |engine| {
                    strict
                        .shortlist(module, query, directory, engine)
                        .map(|hits| (hits, false))
                })
            })?;
            return Ok(strict.finish(candidates));
        }
        return reranker::execute(request, path, |query| {
            with_model(query, |engine| {
                let calibrated = engine.as_ref().is_some_and(|model| {
                    model.fingerprint
                        == "9016f931f470289a28ad80953f898c5bd60be312f10ef604476e045d00d59d86"
                });
                retrieval::dispatch_with(module, query, directory, engine)
                    .map(|hits| (hits, calibrated))
            })
        });
    }
    retrieve(request)
}

pub(super) fn dispatch(request: &Value) -> Result<Value, SdkError> {
    execute(None, request, "")
}

/// Dispatch React Native retrieval calls without losing app-specific database
/// directories or private in-memory handles.
pub fn dispatch_mobile(
    module: &Retrieval,
    request: &str,
    directory: &str,
) -> Result<String, SdkError> {
    let v: Value = serde_json::from_str(request).map_err(error)?;
    execute(Some(module), &v, directory).map(|v| v.to_string())
}

/// Index all pages from a reviewed document in a single transaction.
pub fn index_pages(
    rag: &mut Rag,
    request: &Value,
    id: &str,
    pages: &[String],
    chunk_size: usize,
) -> Result<usize, SdkError> {
    with_model(request, |engine| {
        rag.index_pages_with(id, pages, chunk_size, engine)
    })
}

#[cfg(all(test, feature = "language"))]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    #[ignore = "requires LI_MINILM, LI_RERANKER and ONNX Runtime"]
    fn strict_quotes_follow_the_cross_encoder_and_never_generate() {
        let embed = std::env::var("LI_MINILM").unwrap();
        let reranker = std::env::var("LI_RERANKER").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("terms.sqlite");
        let text = "The service agreement expires on 30 June 2027. The renewal fee is £450.";
        crate::execute(
            json!({"op":"rag.index","id":"doc","databasePath":db,
            "text":text,"metadata":{"page":2},"hybrid":{"modelPath":embed}})
            .to_string(),
        )
        .unwrap();
        let mut req = json!({"op":"rag.answer","databasePath":db,
            "question":"When does the service agreement expire?",
            "modelPath":"missing.gguf","answerMode":"strict",
            "hybrid":{"modelPath":embed,"rerankerPath":reranker,"minRerankScore":0}});
        let mut deltas = Vec::new();
        let answer: Value = serde_json::from_str(
            &crate::dispatch(req.to_string(), |s| {
                deltas.push(s.to_string());
                true
            })
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            deltas,
            ["[1] The service agreement expires on 30 June 2027."]
        );
        assert_eq!(answer["answer"], deltas[0]);
        assert_eq!(answer["sources"][0]["metadata"]["page"], 2);
        assert!(answer["sources"][0]["rerankScore"].as_f64().unwrap() >= 0.);
        assert_eq!(answer["evidence"]["reason"], "accepted");
        assert_eq!(answer["grounding"]["reason"], "supported");
        assert!(crate::dispatch(req.to_string(), |_| false).is_err());
        let no_match = |r: &Value| {
            let raw = crate::dispatch(r.to_string(), |_| panic!("unexpected delta")).unwrap();
            let result: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(result["status"], "no_match");
            assert_eq!(result["grounding"]["reason"], "insufficient_evidence");
            result
        };
        req["hybrid"]["minRerankScore"] = json!(1e6);
        assert_eq!(no_match(&req)["evidence"]["reason"], "below_threshold");
        req["hybrid"]["minRerankScore"] = json!(0);
        req["question"] = json!("What is the early termination fee in the service agreement?");
        assert_eq!(no_match(&req)["evidence"]["reason"], "accepted");
    }

    #[test]
    #[ignore = "requires local MiniLM and ONNX Runtime"]
    fn minilm_recovers_paraphrase_and_rejects_incidental_overlap() {
        let path = std::env::var_os("LI_MINILM")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../dist/parity/language/minilm")
            });
        let root = tempfile::tempdir().unwrap();
        let db = root.path().join("guide.sqlite");
        let call = |mut req: Value| {
            req["databasePath"] = json!(db);
            req["hybrid"] = json!({"modelPath":path});
            let response = crate::execute(req.to_string()).unwrap();
            serde_json::from_str::<Value>(&response).unwrap()
        };
        call(
            json!({"op":"rag.index","id":"bikes","text":"Bicycles travel free on weekend trains."}),
        );
        call(json!({"op":"rag.index","id":"hours","text":"The ticket office closes at six."}));
        let query =
            json!({"op":"rag.answer","question":"Can I bring my bike at no charge on Saturdays?"});
        let answer = call(query.clone());
        assert_eq!(answer["sources"][0]["id"], "bikes");
        assert_eq!(answer["sources"].as_array().unwrap().len(), 1);
        assert_eq!(
            call(json!({"op":"rag.answer","question":"Do children travel free?"}))["status"],
            "no_match"
        );
        let module = Retrieval::default();
        let dir = root.path().to_str().unwrap();
        let mobile = |req: Value| {
            serde_json::from_str::<Value>(&dispatch_mobile(&module, &req.to_string(), dir).unwrap())
                .unwrap()
        };
        let handle = mobile(json!({"op":"rag.open","databasePath":"guide.sqlite"}));
        let answer_mobile = mobile(
            json!({"op":"rag.answer","question":query["question"],"hybrid":{"modelPath":path},"handle":handle}),
        );
        assert_eq!(answer, answer_mobile);
        assert_eq!(
            mobile(json!({"op":"rag.remove","id":"bikes","handle":handle})),
            true
        );
        assert_eq!(call(query)["status"], "no_match");
    }
}
