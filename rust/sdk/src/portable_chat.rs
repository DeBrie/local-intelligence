//! Portable SmolLM2-Instruct, using the same ONNX Runtime as BERT.
mod tokenizer;
use super::{error, SdkError};
use local_intelligence::{onnx::session_with_options, Error, SessionCache};
use ort::{
    memory::Allocator,
    session::Session,
    value::{DynValue, Tensor},
};
use std::{path::Path, sync::LazyLock, time::Duration};
use tokenizer::Tokenizer;

use super::models::{PREFILL_BATCH, VOCAB};
const CONTEXT: usize = 8192;

pub(super) static CHAT: LazyLock<SessionCache<Model, local_intelligence::onnx::SessionOptions>> =
    LazyLock::new(Default::default);

pub fn unload() -> bool {
    CHAT.unload_if_idle(Duration::ZERO)
}

pub fn generate(
    path: &Path,
    prompt: &str,
    max_tokens: usize,
    options: local_intelligence::onnx::SessionOptions,
    decoder: Option<&mut super::structured::Decoder>,
    emit: impl FnMut(&str) -> bool,
) -> Result<String, SdkError> {
    if prompt.trim().is_empty() || prompt.len() > 65536 || !(1..=4096).contains(&max_tokens) {
        return Err(error("Invalid prompt or generation budget"));
    }
    CHAT.run_with_options(path, options, Model::load, |model| {
        let tokens = model.tokenizer.template(prompt)?;
        model
            .run(&tokens, max_tokens, decoder, emit)
            .map(|result| result.text)
    })
    .map_err(error)
}

struct Completion {
    text: String,
    generated: usize,
}

/// Preserve chat roles and count actual BPE tokens, including partial UTF-8 fragments.
pub(super) fn completion(
    v: &serde_json::Value,
    emit: impl FnMut(&str) -> bool,
) -> Result<serde_json::Value, SdkError> {
    let path = Path::new(
        v["modelPath"]
            .as_str()
            .ok_or_else(|| error("Expected modelPath"))?,
    )
    .canonicalize()
    .map_err(error)?;
    let limit: usize = serde_json::from_value(
        v.get("maxTokens")
            .cloned()
            .unwrap_or(serde_json::json!(128)),
    )
    .map_err(error)?;
    let mut messages = Vec::new();
    let prompt = v.get("prompt");
    if !(1..=4096).contains(&limit) {
        return Err(error("Invalid generation budget"));
    }
    let raw = if let Some(prompt) = prompt {
        let text = prompt
            .as_str()
            .filter(|s| !s.trim().is_empty() && s.len() <= 65536 && v.get("messages").is_none())
            .ok_or_else(|| error("Expected a single text prompt without messages"))?;
        Some(text)
    } else {
        let turns = v["messages"]
            .as_array()
            .filter(|rows| (1..=128).contains(&rows.len()))
            .ok_or_else(|| error("Expected 1 to 128 messages"))?;
        let mut size = 0;
        for (i, row) in turns.iter().enumerate() {
            let role = match row["role"].as_str() {
                Some("system" | "developer") if i == 0 => "system",
                Some(role @ ("user" | "assistant")) => role,
                _ => return Err(error("Invalid message role")),
            };
            let text = row["content"]
                .as_str()
                .filter(|x| !x.trim().is_empty())
                .ok_or_else(|| error("Expected text content"))?;
            size += text.len();
            messages.push((role, text));
        }
        if messages.last().unwrap().0 != "user" || size > 65536 {
            return Err(error("Invalid conversation or generation budget"));
        }
        None
    };
    CHAT.run_with_options(&path, super::session_options(v)?, Model::load, |model| {
        let tokens = if let Some(text) = raw {
            let mut tokens = Vec::new();
            model.tokenizer.encode(text, &mut tokens)?;
            tokens
        } else {
            model.tokenizer.messages(&messages)?
        };
        let result = model.run(&tokens, limit, None, emit)?;
        Ok(serde_json::json!({
            "text": result.text,
            "finishReason": if result.generated == limit { "length" } else { "stop" },
            "usage": {"prompt_tokens": tokens.len(), "completion_tokens":result.generated,
                      "total_tokens": tokens.len() + result.generated}
        }))
    })
    .map_err(error)
}

fn engine(e: impl std::fmt::Display) -> Error {
    Error::Engine(e.to_string())
}

pub(super) struct Model {
    tokenizer: Tokenizer,
    session: Session,
    layers: usize,
    heads: usize,
}

impl Model {
    pub(super) fn load(
        path: &Path,
        options: local_intelligence::onnx::SessionOptions,
    ) -> Result<Self, Error> {
        let session = session_with_options(&path.join("model_quantized.onnx"), options)?;
        let key = session
            .inputs()
            .iter()
            .find(|input| input.name() == "past_key_values.0.key")
            .and_then(|input| input.dtype().tensor_shape())
            .map(|shape| &shape[..]);
        let (layers, heads) = match (session.inputs().len(), key) {
            (63, Some([_, 3, _, 64])) => (30, 3),
            (67, Some([_, 5, _, 64])) => (32, 5),
            (51, Some([_, 32, _, 64])) => (24, 32),
            _ => {
                return Err(Error::Invalid(
                    "Expected SmolLM2 135M, 360M or 1.7B INT8 graph",
                ))
            }
        };
        Ok(Self {
            tokenizer: Tokenizer::load(&path.join("tokenizer.json"))?,
            session,
            layers,
            heads,
        })
    }

    fn choose(
        tokenizer: &Tokenizer,
        row: &[f32],
        decoder: Option<&mut super::structured::Decoder>,
    ) -> Result<usize, Error> {
        if let Some(decoder) = decoder {
            return Ok(decoder
                .select(row, |i| {
                    if i < 17 {
                        &[][..]
                    } else {
                        tokenizer.pieces[i].as_slice()
                    }
                })?
                .unwrap_or(0));
        }
        Ok((1..VOCAB).fold(0, |best, i| if row[i] > row[best] { i } else { best }))
    }

    fn run(
        &mut self,
        tokens: &[i64],
        max_tokens: usize,
        mut decoder: Option<&mut super::structured::Decoder>,
        mut emit: impl FnMut(&str) -> bool,
    ) -> Result<Completion, Error> {
        if tokens.len() + max_tokens > CONTEXT {
            return Err(Error::Invalid(
                "Prompt and generation exceed context window",
            ));
        }
        // Per-request cache. Reusing the model must never reuse another conversation.
        let mut state = State::new(self.layers, self.heads)?;
        // Prefill in bounded batches to avoid allocating 8192 x 49152 logits.
        let mut token = 0;
        for batch in tokens.chunks(PREFILL_BATCH) {
            let last = state.length + batch.len() == tokens.len();
            token = state.advance(&mut self.session, batch, |row| {
                if last {
                    Self::choose(&self.tokenizer, row, decoder.as_deref_mut())
                } else {
                    Ok(0)
                }
            })?;
        }
        let mut output = String::new();
        let mut pending = Vec::new();
        let mut generated = 0;
        for index in 0..max_tokens {
            if token < 17 {
                break;
            } // EOS, ChatML delimiters and other reserved IDs
            generated += 1;
            pending.extend_from_slice(&self.tokenizer.pieces[token]);
            let delta = complete_utf8(&pending)?;
            if !delta.is_empty() {
                if !emit(delta) {
                    return Err(Error::Cancelled);
                }
                output.push_str(delta);
                pending.drain(..delta.len());
            }
            if index + 1 < max_tokens {
                if decoder.as_ref().is_some_and(|d| d.complete()) {
                    break;
                }
                token = state.advance(&mut self.session, &[token as i64], |row| {
                    Self::choose(&self.tokenizer, row, decoder.as_deref_mut())
                })?;
            }
        }
        Ok(Completion {
            text: output,
            generated,
        })
    }
}

// BPE splits some code points across tokens. Hold back the incomplete suffix
// until another token finishes it, including when a budget cuts a word short.
fn complete_utf8(data: &[u8]) -> Result<&str, Error> {
    match std::str::from_utf8(data) {
        Ok(text) => Ok(text),
        Err(e) if e.error_len().is_none() => {
            std::str::from_utf8(&data[..e.valid_up_to()]).map_err(engine)
        }
        Err(_) => Err(Error::Invalid("Invalid UTF-8 generated by model")),
    }
}

struct State {
    length: usize,
    kv: Vec<(String, DynValue)>,
}

impl State {
    fn new(layers: usize, heads: usize) -> Result<Self, Error> {
        let mut kv = Vec::with_capacity(layers * 2);
        for layer in 0..layers {
            for kind in ["key", "value"] {
                let empty = Tensor::<f32>::new(&Allocator::default(), [1usize, heads, 0, 64])
                    .map_err(engine)?;
                kv.push((format!("past_key_values.{layer}.{kind}"), empty.into_dyn()));
            }
        }
        Ok(Self { length: 0, kv })
    }

    fn advance(
        &mut self,
        model: &mut Session,
        ids: &[i64],
        select: impl FnOnce(&[f32]) -> Result<usize, Error>,
    ) -> Result<usize, Error> {
        let length = self.length + ids.len();
        let mut inputs = std::mem::take(&mut self.kv);
        let cache_count = inputs.len();
        let positions = (self.length as i64..length as i64).collect::<Vec<_>>();
        for (key, row) in [
            ("input_ids", ids.to_vec()),
            ("position_ids", positions),
            ("attention_mask", vec![1_i64; length]),
        ] {
            inputs.push((
                key.to_owned(),
                Tensor::from_array(([1, row.len()], row))
                    .map_err(engine)?
                    .into_dyn(),
            ));
        }
        let out = model.run(inputs).map_err(engine)?;
        let (shape, logits) = out
            .get("logits")
            .ok_or(Error::Invalid("Missing chat logits"))?
            .try_extract_tensor::<f32>()
            .map_err(engine)?;
        if shape[..] != [1, ids.len() as i64, VOCAB as i64] {
            return Err(Error::Invalid("Invalid chat output dimensions"));
        }
        let row = &logits[logits.len() - VOCAB..];
        if row.iter().any(|x| !x.is_finite()) {
            return Err(Error::Invalid("Invalid chat logits"));
        }
        let token = select(row)?;
        // Transfer ONNX handles to the next invocation without copying tensors.
        for (name, tensor) in out {
            if let Some(suffix) = name.strip_prefix("present.") {
                self.kv.push((format!("past_key_values.{suffix}"), tensor));
            }
        }
        if self.kv.len() != cache_count {
            return Err(Error::Invalid("Missing chat key/value cache"));
        }
        self.length = length;
        Ok(token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn streams_complete_code_points() {
        let parts = "a🌱".as_bytes();
        assert_eq!(complete_utf8(&parts[..3]).unwrap(), "a");
        assert_eq!(complete_utf8(&parts[1..3]).unwrap(), "");
        assert_eq!(complete_utf8(&parts[1..]).unwrap(), "🌱");
        assert!(complete_utf8(&[0xff]).is_err());
    }
    #[test]
    #[ignore = "requires sdks/models/chat/fetch.py and ORT_DYLIB_PATH"]
    fn real_chat() {
        let dir = std::env::var_os("LI_PORTABLE_CHAT_MODEL")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/parity/chat")
            });
        let question = "What is the capital of France?";
        let mut full = String::new();
        let answer = generate(&dir, question, 7, Some(2).into(), None, |s| {
            full.push_str(s);
            true
        })
        .unwrap();
        assert_eq!(answer, full);
        assert!(answer.contains("Paris"), "{answer}");
        let err = generate(&dir, question, 7, Some(2).into(), None, |_| false).unwrap_err();
        assert_eq!(err.to_string(), "Generation cancelled");
        assert!(unload());
    }
}
