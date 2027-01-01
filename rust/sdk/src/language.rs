//! Portable sentence embeddings and translation using local ONNX models.
use super::{error, SdkError};
use local_intelligence::{onnx::session_with_options, Error, SessionCache};
use local_intelligence_tokenizer::WordPieceTokenizer;
use ort::{session::Session, value::Tensor};
use sentencepiece_rs::SentencePieceProcessor;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::HashMap, fs, path::Path, sync::LazyLock, time::Duration};

pub(super) static EMBEDDINGS: LazyLock<
    SessionCache<MiniLm, local_intelligence::onnx::SessionOptions>,
> = LazyLock::new(Default::default);
pub(super) static TRANSLATIONS: LazyLock<
    SessionCache<Marian, local_intelligence::onnx::SessionOptions>,
> = LazyLock::new(Default::default);

pub fn unload() -> bool {
    #[cfg(feature = "retrieval")]
    let released = super::hybrid::reranker::unload();
    #[cfg(not(feature = "retrieval"))]
    let released = false;
    released
        | EMBEDDINGS.unload_if_idle(Duration::ZERO)
        | TRANSLATIONS.unload_if_idle(Duration::ZERO)
}

pub fn execute(op: &str, request: &Value) -> Result<Value, SdkError> {
    let options = super::session_options(request)?;
    let field = |key: &str| {
        request[key]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| error(format!("Expected non-empty {key}")))
    };
    let text = field("text")?;
    // Bound preprocessing before allocating a SentencePiece lattice.
    if text.len() > 16384 {
        return Err(error("Text exceeds 16384 bytes"));
    }
    let path = Path::new(field("modelPath")?)
        .canonicalize()
        .map_err(error)?;
    match op {
        "embed" => EMBEDDINGS
            .run_with_options(&path, options, MiniLm::load, |model| model.embed(text))
            .map(|vector| json!(vector))
            .map_err(error),
        "translate" => {
            let source = field("source")?;
            let target = field("target")?;
            if source.eq_ignore_ascii_case(target) {
                return Err(error("Choose distinct source and target languages"));
            }
            let limit = request
                .get("maxTokens")
                .map(usize::deserialize)
                .transpose()
                .map_err(error)?
                .unwrap_or(128);
            if !(1..=256).contains(&limit) {
                return Err(error("Expected maxTokens in 1..=256"));
            }
            TRANSLATIONS
                .run_with_options(&path, options, Marian::load, |model| {
                    model.translate(source, target, text, limit)
                })
                .map(Value::String)
                .map_err(error)
        }
        _ => Err(error("Unknown language operation")),
    }
}

fn engine(e: impl std::fmt::Display) -> Error {
    Error::Engine(e.to_string())
}

pub(super) fn row(values: Vec<i64>) -> Result<Tensor<i64>, Error> {
    Tensor::from_array(([1usize, values.len()], values)).map_err(engine)
}

pub(super) struct MiniLm {
    // At most 32 tool descriptions and 256 examples. Session eviction releases
    // these vectors along with the exact encoder that produced them.
    #[cfg(any(feature = "chat", feature = "portable-chat"))]
    pub(super) tool_descriptions: Vec<(String, Vec<f32>)>,
    #[cfg(feature = "retrieval")]
    pub(super) fingerprint: Option<String>,
    tokenizer: WordPieceTokenizer,
    model: Session,
}

impl MiniLm {
    pub(super) fn load(
        dir: &Path,
        options: local_intelligence::onnx::SessionOptions,
    ) -> Result<Self, Error> {
        Ok(Self {
            #[cfg(feature = "retrieval")]
            fingerprint: None,
            #[cfg(any(feature = "chat", feature = "portable-chat"))]
            tool_descriptions: Vec::new(),
            tokenizer: WordPieceTokenizer::from_file(dir.join("vocab.txt"))?,
            model: session_with_options(&dir.join("model_quantized.onnx"), options)?,
        })
    }

    pub(super) fn embed(&mut self, text: &str) -> Result<Vec<f32>, Error> {
        let tokens = self.tokenizer.tokenize_strict(text, 256)?;
        // A single unpadded sentence keeps mean pooling independent of padding.
        let count = tokens.token_count as usize;
        let ids = tokens
            .input_ids
            .into_iter()
            .take(count)
            .map(i64::from)
            .collect();
        let outputs = self
            .model
            .run(ort::inputs![
                "input_ids" => row(ids)?,
                "attention_mask" => row(vec![1; count])?,
                "token_type_ids" => row(vec![0; count])?,
            ])
            .map_err(engine)?;
        let (shape, hidden) = outputs
            .get("last_hidden_state")
            .ok_or(Error::Invalid("missing MiniLM last_hidden_state"))?
            .try_extract_tensor::<f32>()
            .map_err(engine)?;
        if shape[..] != [1, count as i64, 384] {
            return Err(Error::Invalid("expected a 384-dimensional MiniLM model"));
        }
        pool(hidden)
    }
}

fn pool(hidden: &[f32]) -> Result<Vec<f32>, Error> {
    // Dividing by the unpadded length cancels when L2-normalizing the mean.
    let mut vector = vec![0.0f32; 384];
    for token in hidden.chunks_exact(384) {
        for (sum, component) in vector.iter_mut().zip(token) {
            *sum += component;
        }
    }
    let norm = vector.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !norm.is_finite() || norm == 0. {
        return Err(Error::Invalid("invalid sentence embedding"));
    }
    for value in &mut vector {
        *value /= norm;
    }
    Ok(vector)
}

#[derive(Deserialize)]
struct MarianConfig {
    #[serde(rename = "_name_or_path")]
    name: String,
    max_position_embeddings: usize,
    decoder_start_token_id: usize,
    pad_token_id: usize,
    eos_token_id: usize,
    vocab_size: usize,
}

pub(super) struct Marian {
    config: MarianConfig,
    source: SentencePieceProcessor,
    target: SentencePieceProcessor,
    vocab: HashMap<String, usize>,
    pieces: Vec<String>,
    encoder: Session,
    decoder: Session,
}

impl Marian {
    pub(super) fn load(
        dir: &Path,
        options: local_intelligence::onnx::SessionOptions,
    ) -> Result<Self, Error> {
        let config: MarianConfig =
            serde_json::from_slice(&fs::read(dir.join("config.json")).map_err(engine)?)
                .map_err(engine)?;
        let vocab: HashMap<String, usize> =
            serde_json::from_slice(&fs::read(dir.join("vocab.json")).map_err(engine)?)
                .map_err(engine)?;
        if vocab.len() != config.vocab_size
            || vocab.get("</s>") != Some(&config.eos_token_id)
            || vocab.get("<pad>") != Some(&config.pad_token_id)
            || config.decoder_start_token_id != config.pad_token_id
            || !vocab.contains_key("<unk>")
        {
            return Err(Error::Invalid("incompatible Marian token configuration"));
        }
        let mut pieces = vec![String::new(); vocab.len()];
        for (piece, &id) in &vocab {
            if id >= pieces.len() || piece.is_empty() || !pieces[id].is_empty() {
                return Err(Error::Invalid("invalid Marian vocabulary"));
            }
            pieces[id].clone_from(piece);
        }
        Ok(Self {
            config,
            vocab,
            pieces,
            source: SentencePieceProcessor::open(dir.join("source.spm")).map_err(engine)?,
            target: SentencePieceProcessor::open(dir.join("target.spm")).map_err(engine)?,
            encoder: session_with_options(&dir.join("encoder_model_quantized.onnx"), options)?,
            decoder: session_with_options(&dir.join("decoder_model_quantized.onnx"), options)?,
        })
    }

    fn translate(
        &mut self,
        source: &str,
        target: &str,
        text: &str,
        limit: usize,
    ) -> Result<String, Error> {
        let name = format!("opus-mt-{source}-{target}");
        if !self
            .config
            .name
            .rsplit('/')
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case(&name))
        {
            return Err(Error::Invalid(
                "translation model does not match language pair",
            ));
        }

        // SentencePiece's local IDs differ from Marian's shared model vocabulary.
        let tokens = self.source.encode(text).map_err(engine)?;
        if tokens.is_empty() || tokens.len() >= self.config.max_position_embeddings.min(512) {
            return Err(Error::Invalid("invalid translation input length"));
        }
        let unknown = self.vocab["<unk>"];
        let mut ids: Vec<_> = tokens
            .iter()
            .map(|piece| self.vocab.get(piece).copied().unwrap_or(unknown) as i64)
            .collect();
        ids.push(self.config.eos_token_id as i64);
        let mask = row(vec![1; ids.len()])?;
        let encoded = self
            .encoder
            .run(ort::inputs![
                "input_ids" => row(ids)?,
                "attention_mask" => &mask,
            ])
            .map_err(engine)?;
        let states = encoded
            .get("last_hidden_state")
            .ok_or(Error::Invalid("missing Marian encoder states"))?;

        let mut prefix = vec![self.config.decoder_start_token_id as i64];
        let mut pieces = vec![];
        for _ in 0..limit.min(self.config.max_position_embeddings) {
            let decoded = self
                .decoder
                .run(ort::inputs![
                    "encoder_attention_mask" => &mask,
                    "input_ids" => row(prefix.clone())?,
                    "encoder_hidden_states" => states,
                ])
                .map_err(engine)?;
            let (shape, logits) = decoded
                .get("logits")
                .ok_or(Error::Invalid("missing Marian logits"))?
                .try_extract_tensor::<f32>()
                .map_err(engine)?;
            let width = self.pieces.len();
            if shape[..] != [1, prefix.len() as i64, width as i64] {
                return Err(Error::Invalid("incompatible Marian decoder output"));
            }
            let step = &logits[logits.len() - width..];
            let next = step
                .iter()
                .enumerate()
                .filter(|(index, score)| *index != self.config.pad_token_id && score.is_finite())
                .max_by(|a, b| a.1.total_cmp(b.1))
                .ok_or(Error::Invalid("no valid translation tokens"))?
                .0;
            if next == self.config.eos_token_id {
                let translated = self.target.decode(&pieces).map_err(engine)?;
                if translated.trim().is_empty() {
                    return Err(Error::Invalid("translation was empty"));
                }
                return Ok(translated);
            }
            pieces.push(&self.pieces[next]);
            prefix.push(next as i64);
        }
        Err(Error::Invalid("translation exceeds maxTokens"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pooling_normalizes_and_rejects_bad_outputs() {
        let mut hidden = vec![0.0; 768];
        assert!(pool(&hidden).is_err());
        hidden[0] = 3.0;
        hidden[385] = 4.0;
        let result = pool(&hidden).unwrap();
        assert_eq!(&result[..2], &[0.6, 0.8]);
        hidden[1] = f32::NAN;
        assert!(pool(&hidden).is_err());
    }

    #[test]
    fn rejects_invalid_requests_before_inference() {
        let mut request = json!({"modelPath":".","text":"Hello","source":"en","target":"EN"});
        assert!(execute("translate", &request)
            .unwrap_err()
            .to_string()
            .contains("distinct"));
        request["target"] = json!("es");
        request["maxTokens"] = json!(257);
        assert!(execute("translate", &request)
            .unwrap_err()
            .to_string()
            .contains("maxTokens"));
        request["text"] = json!(" ");
        assert!(execute("embed", &request)
            .unwrap_err()
            .to_string()
            .contains("text"));
    }

    #[test]
    #[ignore = "requires sdks/models/language/fetch.py and ONNX Runtime"]
    fn real_language_models() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/parity/language");
        let embed = |text| {
            let result = execute(
                "embed",
                &json!({"modelPath":dir.join("minilm"), "text":text, "intraOpNumThreads":1}),
            )
            .unwrap();
            serde_json::from_value::<Vec<f32>>(result).unwrap()
        };
        let query = embed("A cat is looking out of the window.");
        let related = embed("The kitten watches from the windowsill.");
        let other = embed("There are four seasons in a year.");
        let dot = |v: &[f32]| query.iter().zip(v).map(|(x, y)| x * y).sum::<f32>();
        assert!((dot(&query) - 1.0).abs() < 1e-5);
        assert!(dot(&related) > dot(&other) + 0.25);

        let mut request = json!({"modelPath":dir.join("opus-en-es"), "text":"Good morning.", "source":"en","target":"es", "intraOpNumThreads":1});
        let translation = execute("translate", &request).unwrap();

        assert_eq!(translation, "Buenos días.");
        request["target"] = json!("fr");
        assert!(execute("translate", &request).is_err());
        assert!(unload());
    }
}
