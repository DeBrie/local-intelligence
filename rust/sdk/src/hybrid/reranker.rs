//! Optional BERT cross-encoder for the fused MiniLM shortlist.
//! The retrieval session and SQLite read transaction end before pair scoring.
use crate::{
    error,
    language::row,
    models,
    retrieval::{Answer, Passage, RetrievalOptions},
    session_options, SdkError,
};
use local_intelligence::{
    onnx::{session_with_options, SessionOptions},
    Error, SessionCache,
};
use local_intelligence_tokenizer::WordPieceTokenizer;
use ort::{
    session::Session,
    value::{TensorElementType, ValueType},
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{path::Path, sync::LazyLock, time::Duration};

const MAX_CANDIDATES: usize = 32;
static CACHE: LazyLock<SessionCache<CrossEncoder, SessionOptions>> =
    LazyLock::new(Default::default);

pub(crate) fn unload() -> bool {
    CACHE.unload_if_idle(Duration::ZERO) | super::spans::unload()
}

struct CrossEncoder {
    tokenizer: WordPieceTokenizer,
    session: Session,
    calibrated: Option<bool>,
}

// Each tokenizer call produces [CLS] tokens [SEP]. Keep only the first CLS,
// and use segment id 1 for the passage and its closing SEP. Dynamic sequence
// length avoids padding several hundred tokens for short passages.
fn pair(
    tokenizer: &WordPieceTokenizer,
    question: &str,
    text: &str,
) -> Result<(Vec<i64>, Vec<i64>), Error> {
    let query = tokenizer.tokenize_strict(question, 256)?;
    let split = query.token_count as usize;
    let passage = tokenizer.tokenize_strict(text, 512 - split + 1)?;
    let mut ids: Vec<_> = query.input_ids[..split]
        .iter()
        .copied()
        .map(i64::from)
        .collect();
    ids.extend(
        passage.input_ids[1..passage.token_count as usize]
            .iter()
            .copied()
            .map(i64::from),
    );
    let mut segments = vec![0; split];
    segments.resize(ids.len(), 1);
    Ok((ids, segments))
}

impl CrossEncoder {
    fn load(dir: &Path, options: SessionOptions) -> Result<Self, Error> {
        let tokenizer = WordPieceTokenizer::from_file(dir.join("vocab.txt"))?;
        let session = session_with_options(&dir.join("model_quantized.onnx"), options)?;
        let inputs = ["input_ids", "attention_mask", "token_type_ids"];
        let valid_inputs = session.inputs().len() == inputs.len()
            && inputs.iter().all(|&name| {
                session.inputs().iter().any(|input| {
                    input.name() == name
                        && matches!(
                            input.dtype(),
                            ValueType::Tensor { ty: TensorElementType::Int64, shape, .. }
                                if matches!(&shape[..], [-1 | 1, -1])
                        )
                })
            });
        let valid_output = session.outputs().iter().any(|output| {
            output.name() == "logits"
                && matches!(
                    output.dtype(),
                    ValueType::Tensor { ty: TensorElementType::Float32, shape, .. }
                        if matches!(&shape[..], [-1 | 1, 1])
                )
        });
        if !valid_inputs || !valid_output {
            return Err(Error::Invalid(
                "Expected a MiniLM cross-encoder with one logit per pair",
            ));
        }
        Ok(Self {
            tokenizer,
            session,
            calibrated: None,
        })
    }

    fn score(&mut self, question: &str, text: &str) -> Result<f32, Error> {
        let (ids, segments) = pair(&self.tokenizer, question, text)?;
        let count = ids.len();
        let outputs = self
            .session
            .run(ort::inputs![
                "input_ids" => row(ids)?,
                "attention_mask" => row(vec![1; count])?,
                "token_type_ids" => row(segments)?,
            ])
            .map_err(|e| Error::Engine(e.to_string()))?;
        let (shape, scores) = outputs
            .get("logits")
            .ok_or(Error::Invalid("Missing cross-encoder logits"))?
            .try_extract_tensor::<f32>()
            .map_err(|e| Error::Engine(e.to_string()))?;
        if shape[..] != [1, 1] || !scores[0].is_finite() {
            return Err(Error::Invalid("Expected one finite reranker logit"));
        }
        Ok(scores[0])
    }
}

/// Rank full passages before enforcing the caller's final limit and combined
/// character budget. A stable sort preserves the existing order on equal logits.
fn finish(
    mut scored: Vec<(f32, Passage)>,
    options: RetrievalOptions,
    answer: bool,
    min_score: Option<f64>,
) -> Value {
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    // The pair model emits a raw logit, not a calibrated probability.
    let best = scored.first().map(|(score, _)| f64::from(*score));
    let mut left = options.max_context_chars;
    let mut scores = Vec::new();
    let mut sources = Vec::new();
    for (score, mut source) in scored {
        if left == 0
            || sources.len() == options.limit
            || min_score.is_some_and(|minimum| f64::from(score) < minimum)
        {
            break;
        }
        if let Some((end, _)) = source.text.char_indices().nth(left) {
            // A prefix may omit the fact that earned the score. Under the
            // evidence policy, keep looking for a complete passage that fits.
            if min_score.is_some() {
                continue;
            }
            source.text.truncate(end);
        }
        left -= source.text.chars().count();
        scores.push(score);
        sources.push(source);
    }
    let mut result = if answer {
        json!(Answer::extracts(sources))
    } else {
        json!(sources)
    };
    let items = if answer {
        &mut result["sources"]
    } else {
        &mut result
    };
    for (i, score) in scores.into_iter().enumerate() {
        items[i]["rerankScore"] = json!(score);
    }
    if let (true, Some(minimum)) = (answer, min_score) {
        let reason = match best {
            None => "no_candidates",
            Some(score) if score < minimum => "below_threshold",
            Some(_) if result["answer"].is_null() => "context_too_small",
            Some(_) => "accepted",
        };
        result["evidence"] = json!({
            "minRerankScore": minimum,
            "bestRerankScore": best,
            "reason": reason,
        });
    }
    result
}

// Review is search only. Do not turn an overlap score into a strict answer.
// Keep the surrounding passage so a reader can check the highlighted sentence.
fn preview(
    text: &str,
    mut score: impl FnMut(&str) -> Result<f32, Error>,
) -> Result<Option<Value>, Error> {
    let mut best = None;
    let mut cursor = 0;
    for sentence in crate::retrieval::sentences(text).take(12) {
        // Find this occurrence, even if a previous question or withheld
        // sentence also contains the same phrase.
        let offset = cursor + text[cursor..].find(sentence).unwrap();
        cursor = offset + sentence.len();
        if crate::retrieval::contains_mask(sentence)
            || sentence.ends_with(['?', '？', ':'])
            || !sentence.contains(char::is_alphanumeric)
        {
            continue;
        }
        let logit = score(sentence)?;
        if best.is_none_or(|(s, _, _)| logit > s) {
            best = Some((logit, sentence, offset));
        }
    }
    Ok(best.map(|(logit, sentence, offset)| {
        let start = text[..offset].encode_utf16().count();
        json!({"quote":sentence, "startIndex":start,
            "endIndex":start + sentence.encode_utf16().count(),"score":logit})
    }))
}

pub(super) fn execute(
    request: &Value,
    path: &Value,
    retrieve: impl FnOnce(&Value) -> Result<(Value, bool), SdkError>,
) -> Result<Value, SdkError> {
    let review = request["reviewSentences"] == true;
    if review && request["op"] != "rag.retrieve" {
        return Err(error("Sentence review requires rag.retrieve"));
    }
    let answer = match request["op"].as_str() {
        Some("rag.answer") => true,
        Some("rag.retrieve") => false,
        _ => {
            return Err(error(
                "hybrid.rerankerPath is only supported for rag.retrieve and rag.answer",
            ))
        }
    };
    if let Some(rerank) = request["hybrid"].get("rerank") {
        if rerank != true {
            return Err(error(
                "With hybrid.rerankerPath omit rerank or set it to true",
            ));
        }
    }
    let path = path
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| error("Expected non-empty hybrid.rerankerPath"))?;
    let question = request["question"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| error("Expected nonempty question"))?;
    let options = RetrievalOptions::deserialize(request).map_err(error)?;
    if options.limit > MAX_CANDIDATES {
        return Err(error("Neural reranking requires limit <= 32"));
    }
    let policy = session_options(request)?;
    let path = Path::new(path)
        .canonicalize()
        .map_err(|e| error(format!("hybrid.rerankerPath: {e}")))?;
    let mut shortlist = request.clone();
    let hybrid = shortlist["hybrid"]
        .as_object_mut()
        .ok_or_else(|| error("Expected hybrid options"))?;
    hybrid.remove("rerankerPath");
    let min_score = hybrid
        .remove("minRerankScore")
        .map(|value| {
            value
                .as_f64()
                .filter(|v| v.is_finite())
                .ok_or_else(|| error("Expected finite number hybrid.minRerankScore"))
        })
        .transpose()?;
    // Score the raw fusion shortlist instead of applying two rerankers.
    hybrid.insert("rerank".into(), json!(false));
    shortlist["op"] = json!("rag.retrieve");
    if options.limit > 0 && options.max_context_chars > 0 {
        shortlist["limit"] = json!((4 * options.limit).clamp(12, MAX_CANDIDATES));
        shortlist["maxContextChars"] = json!(MAX_CANDIDATES * 240);
    }
    let (hits, calibrated_index) = retrieve(&shortlist)?;
    let candidates: Vec<Passage> = serde_json::from_value(hits).map_err(error)?;
    // Validate the requested model even when no passages qualify. Never
    // silently downgrade a neural request to the deterministic reranker.
    let _guard = models::inference_guard("embed")?;
    let mut result = CACHE
        .run_with_options(&path, policy, CrossEncoder::load, |model| {
            let scored = candidates
                .into_iter()
                .map(|passage| Ok((model.score(question, &passage.text)?, passage)))
                .collect::<Result<Vec<_>, Error>>()?;
            // A preview must retain its full passage, even without a cutoff.
            let minimum = if review {
                Some(min_score.unwrap_or(f64::NEG_INFINITY))
            } else {
                min_score
            };
            let mut result = finish(scored, options, answer, minimum);
            if review {
                let items = result
                    .as_array_mut()
                    .ok_or(Error::Invalid("Expected retrieval results"))?;
                for item in items.iter_mut() {
                    let passage_score = item["rerankScore"].as_f64().unwrap() as f32;
                    let text = item["text"].as_str().unwrap();
                    if let Some(highlight) = preview(text, |sentence| {
                        if sentence == text {
                            Ok(passage_score)
                        } else {
                            model.score(question, sentence)
                        }
                    })? {
                        item["review"] = highlight;
                    }
                }
                items.retain(|item| item.get("review").is_some());
                // A caller-supplied cutoff changes the distribution of the shortlist.
                // The support model learned the logit scale of one cross-encoder.
                // Other models still provide search and verbatim highlights.
                if min_score.is_none()
                    && calibrated_index
                    && *model.calibrated.get_or_insert_with(|| {
                        super::fingerprint(&path).is_ok_and(|id| {
                            id == "044400d6d2e6bd9866379b954c68ae78d75da3ea9493a2af451eef17427cc464"
                        })
                    })
                {
                    super::semantic::annotate(question, items, |q, a| model.score(q, a))?;
                }
            }
            Ok(result)
        })
        .map_err(|e| error(format!("Neural reranking failed: {e}")))?;
    if let Some(dir) = request["reviewModelPath"].as_str() {
        let dir = Path::new(dir).canonicalize().map_err(error)?;
        let hits = result
            .as_array_mut()
            .ok_or_else(|| error("Expected review passages"))?;
        super::spans::annotate(&dir, policy, question, hits).map_err(error)?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{hybrid::dispatch_mobile, retrieval::Retrieval};

    #[test]
    fn preview_highlights_original_sentence_and_skips_masks() {
        let text = "🌱 Help? Crop: [hidden]. Open now. Seed packs cost £6.";
        let best = preview(text, |s| match s {
            "Open now." => Ok(-2.),
            "Seed packs cost £6." => Ok(-1.),
            _ => panic!("unexpected candidate: {s}"),
        })
        .unwrap()
        .unwrap();
        let i = "🌱 Help? Crop: [hidden]. Open now. ".encode_utf16().count();
        assert_eq!(
            best,
            json!({"quote":"Seed packs cost £6.","startIndex":i,
            "endIndex":i+19,"score":-1.})
        );
        assert!(preview("Cost? [redacted]", |_| panic!()).unwrap().is_none());
        let repeated = preview("What about £6? £6", |_| Ok(-3.)).unwrap().unwrap();
        assert_eq!(repeated["startIndex"], 15);
    }

    #[test]
    fn wordpiece_pair_keeps_both_separators_and_refuses_overflow() {
        let tokenizer = WordPieceTokenizer::from_vocab(
            "[PAD]\n[UNK]\n[CLS]\n[SEP]\nhow\nmuch\nadmission\nis\nten\ndollars",
        )
        .unwrap();
        let (ids, segments) = pair(&tokenizer, "How much", "Admission is ten dollars").unwrap();
        assert_eq!(ids, [2, 4, 5, 3, 6, 7, 8, 9, 3]);
        assert_eq!(segments, [0, 0, 0, 0, 1, 1, 1, 1, 1]);
        let query = "how ".repeat(254);
        assert_eq!(
            pair(&tokenizer, &query, &"is ".repeat(255))
                .unwrap()
                .0
                .len(),
            512
        );
        assert!(pair(&tokenizer, &query, &"is ".repeat(256)).is_err());
    }

    #[test]
    fn shortlist_is_bounded_and_invalid_options_are_rejected_before_retrieval() {
        let mut query = json!({"op":"rag.answer","question":"admission","hybrid":{"modelPath":"index","rerankerPath":"."}});
        for invalid in [
            json!({"limit":33}),
            json!({"op":"rag.index"}),
            json!({"hybrid":{"rerank":false,"rerankerPath":"."}}),
            json!({"hybrid":{"rerankerPath":""}}),
            json!({"hybrid":{"rerankerPath":null}}),
            json!({"hybrid":{"rerankerPath":".","minRerankScore":null}}),
            json!({"hybrid":{"rerankerPath":".","minRerankScore":"0"}}),
            json!({"hybrid":{"rerankerPath":".","minRerankScore":false}}),
        ] {
            let mut request = query.clone();
            request
                .as_object_mut()
                .unwrap()
                .extend(invalid.as_object().unwrap().clone());
            assert!(
                execute(&request, &request["hybrid"]["rerankerPath"], |_| panic!(
                    "unexpected retrieval"
                ))
                .is_err()
            );
        }
        for (limit, depth) in [(0, 0), (1, 12), (5, 20), (32, 32)] {
            query["limit"] = json!(limit);
            let stop = execute(&query, &query["hybrid"]["rerankerPath"], |request| {
                assert_eq!(request["limit"], depth);
                assert_eq!(request["op"], "rag.retrieve");
                assert_eq!(
                    request["hybrid"],
                    json!({"modelPath":"index","rerank":false})
                );
                Err(error("end of test"))
            });
            assert_eq!(stop.unwrap_err().to_string(), "end of test");
        }
    }

    #[test]
    fn ranked_extracts_keep_metadata_scores_ties_and_unicode_limits() {
        let item = |id: &str| Passage {
            id: id.to_owned(),
            text: format!("🚆{id}"),
            chunk: 1,
            similarity: 0.6,
            metadata: json!({"page":2}),
        };
        let answer = finish(
            vec![(-2., item("a")), (4., item("b")), (4., item("c"))],
            RetrievalOptions {
                max_context_chars: 3,
                ..Default::default()
            },
            true,
            None,
        );
        assert_eq!(answer["answer"], "[1] 🚆b\n[2] 🚆");
        assert_eq!(answer["sources"][0]["rerankScore"], 4.);
        assert_eq!(answer["sources"][0]["metadata"]["page"], 2);
        assert_eq!(answer["sources"][1]["id"], "c");
        assert_eq!(answer["sources"][1]["similarity"], 0.6);
        assert_eq!(answer["sources"].as_array().unwrap().len(), 2);
        assert_eq!(
            finish(vec![], Default::default(), true, None),
            json!({"status":"no_match","answer":null,"sources":[]})
        );
    }

    #[test]
    fn sentence_review_requires_search_and_local_reranker() {
        for request in [
            json!({"op":"rag.retrieve","reviewSentences":true}),
            json!({"op":"rag.answer","reviewModelPath":"."}),
            json!({"op":"rag.retrieve","reviewSentences":true,"reviewModelPath":" "}),
            json!({"op":"rag.answer","answerMode":"strict","reviewSentences":true,"hybrid":{"rerankerPath":"."}}),
            json!({"op":"rag.retrieve","reviewSentences":"true","hybrid":{"rerankerPath":"."}}),
        ] {
            assert!(crate::hybrid::dispatch(&request)
                .unwrap_err()
                .to_string()
                .contains("reviewSentences"));
        }
    }

    #[test]
    fn gate_requires_a_cross_encoder_and_cannot_be_misplaced() {
        for request in [
            json!({"op":"rag.answer","hybrid":{"modelPath":".","minRerankScore":0.0}}),
            json!({"op":"rag.retrieve","minRerankScore":0.0}),
        ] {
            let err = crate::hybrid::dispatch(&request).unwrap_err();
            assert!(err.to_string().contains("hybrid.minRerankScore"));
        }
    }

    #[test]
    fn evidence_requires_whole_passages_at_or_above_the_cutoff() {
        let passage = |text: &str| Passage {
            id: "doc".into(),
            text: text.into(),
            chunk: 0,
            similarity: 0.9,
            metadata: Value::Null,
        };
        let query = |scores, budget| {
            finish(
                scores,
                RetrievalOptions {
                    limit: 1,
                    max_context_chars: budget,
                    ..Default::default()
                },
                true,
                Some(0.),
            )
        };
        let answer = query(vec![(2., passage("long sentence")), (0., passage("🚆"))], 1);
        assert_eq!(answer["answer"], "[1] 🚆");
        assert_eq!(answer["sources"][0]["rerankScore"], 0.);
        assert_eq!(
            answer["evidence"],
            json!({
                "minRerankScore":0., "bestRerankScore":2., "reason":"accepted"
            })
        );
        let short = query(vec![(2., passage("long sentence"))], 1);
        assert_eq!(short["status"], "no_match");
        assert_eq!(short["evidence"]["reason"], "context_too_small");
        let empty = query(vec![], 100);
        assert_eq!(empty["evidence"]["reason"], "no_candidates");
        assert!(empty["evidence"]["bestRerankScore"].is_null());
        let weak = vec![(-1., passage("irrelevant"))];
        assert_eq!(
            finish(weak.clone(), Default::default(), false, Some(0.)),
            json!([])
        );
        assert_eq!(
            query(weak, 100),
            json!({
                "status":"no_match","answer":null,"sources":[],
                "evidence":{"minRerankScore":0.,"bestRerankScore":-1.,"reason":"below_threshold"}
            })
        );
        let hits = finish(
            vec![(1., passage("yes")), (-1., passage("no"))],
            Default::default(),
            false,
            Some(0.),
        );
        assert_eq!(hits.as_array().unwrap().len(), 1);
        assert_eq!(hits[0]["text"], "yes");
    }

    #[test]
    #[ignore = "requires LI_MINILM, LI_RERANKER and ONNX Runtime"]
    fn real_cross_encoder_promotes_the_answer_over_an_faq_heading() {
        let embed = std::env::var("LI_MINILM").unwrap();
        let reranker = std::env::var("LI_RERANKER").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("manual.sqlite");
        let run = |request: &Value| {
            serde_json::from_str::<Value>(&crate::execute(request.to_string()).unwrap()).unwrap()
        };
        let facts = "The admission fee is ten dollars per person.";
        for (id, text) in [
            (
                "heading",
                "What is the price of admission? Read the following guide.",
            ),
            ("fee", facts),
        ] {
            run(
                &json!({"op":"rag.index","id":id,"text":text,"databasePath":db,"hybrid":{"modelPath":embed}}),
            );
        }
        let mut query = json!({"op":"rag.answer","databasePath":db,"question":"How much is admission?",
            "limit":1,"hybrid":{"modelPath":embed}});
        let original = run(&query);
        assert_eq!(original["sources"][0]["id"], "heading");
        assert!(original["sources"][0].get("rerankScore").is_none());
        query["hybrid"]["rerankerPath"] = json!(reranker);
        let ranked = run(&query);
        assert_eq!(ranked["answer"], format!("[1] {facts}"));
        assert_eq!(ranked["sources"][0]["id"], "fee");
        assert_eq!(ranked["sources"].as_array().unwrap().len(), 1);
        query["op"] = json!("rag.retrieve");
        query["limit"] = json!(2);
        let hits = run(&query);
        let mut review = query.clone();
        review["reviewSentences"] = json!(true);
        let suggestions = run(&review);
        assert_eq!(suggestions[0]["review"]["quote"], facts);
        assert!(suggestions[0]["review"]["supportScore"].is_number());
        assert!(suggestions[0]["review"]["recommended"].is_boolean());
        let mut filtered = review.clone();
        filtered["hybrid"]["minRerankScore"] = json!(-100.);
        let filtered = run(&filtered);
        assert_eq!(filtered[0]["review"]["quote"], facts);
        assert!(filtered[0]["review"].get("recommended").is_none());
        assert_eq!(suggestions[0]["text"], facts);
        review["maxContextChars"] = json!(3);
        assert_eq!(run(&review), json!([]));
        assert!(hits[0].get("review").is_none());
        assert_eq!(hits[0]["id"], "fee");
        assert!(
            hits[0]["rerankScore"].as_f64().unwrap() > hits[1]["rerankScore"].as_f64().unwrap()
        );

        let module = Retrieval::default();
        let mobile = |req: &Value| {
            serde_json::from_str::<Value>(
                &dispatch_mobile(&module, &req.to_string(), dir.path().to_str().unwrap()).unwrap(),
            )
            .unwrap()
        };
        let mut handle = query.clone();
        handle.as_object_mut().unwrap().remove("databasePath");
        handle["handle"] = mobile(&json!({"op":"rag.open","databasePath":"manual.sqlite"}));
        assert_eq!(mobile(&handle), hits);
        let mut gated = query.clone();
        gated["op"] = json!("rag.answer");
        gated["hybrid"]["minRerankScore"] = json!(0.);
        let accepted = run(&gated);
        assert_eq!(accepted["evidence"]["reason"], "accepted");
        assert_eq!(accepted["sources"][0]["id"], "fee");
        assert_eq!(
            accepted["evidence"]["bestRerankScore"],
            hits[0]["rerankScore"]
        );

        gated["hybrid"]["minRerankScore"] = json!(1e6);
        let rejected = run(&gated);
        assert_eq!(rejected["status"], "no_match");
        assert_eq!(rejected["evidence"]["reason"], "below_threshold");
        handle["op"] = json!("rag.answer");
        handle["hybrid"]["minRerankScore"] = json!(1e6);
        assert_eq!(mobile(&handle), rejected);
        #[cfg(any(feature = "portable-chat", feature = "chat"))]
        {
            // Generation would fail on a missing model. No partial stream may escape.
            gated["modelPath"] = json!(dir.path().join("missing.gguf"));
            let response =
                crate::dispatch(gated.to_string(), |_| panic!("unexpected delta")).unwrap();
            assert_eq!(serde_json::from_str::<Value>(&response).unwrap(), rejected);
        }

        query["minSimilarity"] = json!(1.);
        assert_eq!(run(&query), json!([]));
        assert!(crate::language::unload());
        assert!(!unload());
        query["hybrid"]["rerankerPath"] = json!(embed);
        let err = crate::execute(query.to_string()).unwrap_err().to_string();
        assert!(err.contains("cross-encoder"), "{err}");
    }
}
