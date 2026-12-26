//! CPU inference for the repository's DistilBERT SST-2 and BERT PII exports.
use super::Error;
use local_intelligence_tokenizer::{Tokenized, WordPieceTokenizer};
use ort::{session::Session, value::Tensor};
use serde::Serialize;
use std::path::Path;

const WIDTH: usize = 512;
const LABELS: [&str; 25] = [
    "o",
    "age",
    "coordinate",
    "credit_card",
    "date_time",
    "email_address",
    "financial",
    "iban_code",
    "imei",
    "ip_address",
    "location",
    "mac_address",
    "nrp",
    "organization",
    "password",
    "person",
    "phone_number",
    "title",
    "url",
    "us_bank_number",
    "us_driver_license",
    "us_itin",
    "us_license_plate",
    "us_passport",
    "us_ssn",
];

pub struct Bert {
    tokenizer: WordPieceTokenizer,
    session: Session,
}

#[derive(Debug, Serialize)]
pub struct Sentiment {
    pub label: &'static str,
    pub confidence: f32,
    pub positive: f32,
    pub negative: f32,
    pub truncated: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entity {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub start_index: i32,
    pub end_index: i32,
    pub confidence: f32,
}

fn engine(e: impl std::fmt::Display) -> Error {
    Error::Engine(e.to_string())
}

fn best(scores: &[f32]) -> Result<(usize, f32), Error> {
    if scores.iter().any(|v| !v.is_finite()) {
        return Err(Error::Invalid("non-finite logits"));
    }
    let (id, &maximum) = scores
        .iter()
        .enumerate()
        .reduce(|a, b| if b.1 > a.1 { b } else { a })
        .ok_or(Error::Invalid("empty logits"))?;
    Ok((
        id,
        1.0 / scores.iter().map(|&v| (v - maximum).exp()).sum::<f32>(),
    ))
}

/// Open a CPU model with the same ORT library and thread policy as BERT.
pub fn session(model: &Path) -> Result<Session, Error> {
    session_with_threads(model, None)
}

pub fn session_with_threads(
    model: &Path,
    intra_op_num_threads: Option<u32>,
) -> Result<Session, Error> {
    open_session(model, resolve_threads(intra_op_num_threads)?)
}

fn open_session(model: &Path, threads: Option<usize>) -> Result<Session, Error> {
    #[cfg(not(target_os = "ios"))]
    {
        // Explicit initialization returns a recoverable error for missing libraries.
        let library = std::env::var_os("ORT_DYLIB_PATH").unwrap_or_else(|| {
            format!(
                "{}onnxruntime{}",
                std::env::consts::DLL_PREFIX,
                std::env::consts::DLL_SUFFIX
            )
            .into()
        });
        ort::init_from(library).map_err(engine)?.commit();
    }
    let mut builder = Session::builder().map_err(engine)?;
    if let Some(count) = threads {
        builder = builder.with_intra_threads(count).map_err(engine)?;
    }
    builder.commit_from_file(model).map_err(engine)
}

impl Bert {
    pub fn load(directory: &Path) -> Result<Self, Error> {
        Self::load_with_threads(directory, None)
    }

    /// Omit the thread count to use ONNX Runtime's default on mobile and two threads on hosts.
    pub fn load_with_threads(
        directory: &Path,
        intra_op_num_threads: Option<u32>,
    ) -> Result<Self, Error> {
        Self::load_files_with_threads(
            &directory.join("model.onnx"),
            &directory.join("vocab.txt"),
            intra_op_num_threads,
        )
    }

    /// The mobile cache prefixes graph and vocabulary filenames with the model ID.
    pub fn load_files(model: &Path, vocab: &Path) -> Result<Self, Error> {
        Self::load_files_with_threads(model, vocab, None)
    }

    pub fn load_files_with_threads(
        model: &Path,
        vocab: &Path,
        intra_op_num_threads: Option<u32>,
    ) -> Result<Self, Error> {
        let threads = resolve_threads(intra_op_num_threads)?;
        for path in [model, &model.with_file_name("model.onnx.data"), vocab] {
            if !path.is_file() {
                return Err(Error::MissingAsset(path.to_owned()));
            }
        }
        let tokenizer = WordPieceTokenizer::from_file(vocab)?;
        let session = open_session(model, threads)?;
        Ok(Self { tokenizer, session })
    }

    fn predict(&mut self, tokens: &Tokenized) -> Result<Vec<f32>, Error> {
        let tensor = |data: &[i32]| {
            Tensor::from_array((
                [1usize, WIDTH],
                data.iter().copied().map(i64::from).collect::<Vec<_>>(),
            ))
            .map_err(engine)
        };
        let outputs = self
            .session
            .run(ort::inputs![
                "input_ids" => tensor(&tokens.input_ids)?,
                "attention_mask" => tensor(&tokens.attention_mask)?
            ])
            .map_err(engine)?;
        let logits = outputs
            .get("logits")
            .ok_or(Error::Invalid("missing logits"))?;
        let (shape, scores) = logits.try_extract_tensor::<f32>().map_err(engine)?;
        if !matches!(&shape[..], [1, 2] | [1, 512, 25] | [1, 512, 49]) {
            return Err(Error::Invalid("unexpected logits shape"));
        }
        Ok(scores.to_vec())
    }

    pub fn sentiment(&mut self, text: &str, threshold: f32) -> Result<Sentiment, Error> {
        check_threshold(threshold)?;
        let tokens = self.tokenizer.tokenize(text, WIDTH, true)?;
        let scores = self.predict(&tokens)?;
        if scores.len() != 2 {
            return Err(Error::Invalid("expected sentiment graph"));
        }
        let (id, confidence) = best(&scores)?;
        let positive = if id == 1 {
            confidence
        } else {
            1.0 - confidence
        };
        Ok(Sentiment {
            label: if confidence < threshold {
                "neutral"
            } else {
                ["negative", "positive"][id]
            },
            confidence,
            positive,
            negative: 1.0 - positive,
            truncated: tokens.truncated,
        })
    }

    /// Return spans in UTF-16 code units, as used by React Native. Fail closed
    /// on truncation instead of silently ignoring any suffix of the input.
    pub fn detect(&mut self, text: &str, threshold: f32) -> Result<Vec<Entity>, Error> {
        check_threshold(threshold)?;
        let tokens = self.tokenizer.tokenize_strict(text, WIDTH)?;
        let scores = self.predict(&tokens)?;
        let width = scores.len() / WIDTH;
        if !matches!(width, 25 | 49) {
            return Err(Error::Invalid("expected PII graph"));
        }
        let bio = width == 49;
        let mut spans: Vec<Entity> = vec![];
        let mut previous = None;
        for (i, row) in scores
            .chunks_exact(width)
            .take(tokens.token_count as usize)
            .enumerate()
        {
            let start = tokens.token_to_char_start[i];
            if start < 0 {
                continue;
            }
            let (id, confidence) = best(row)?;
            if id == 0 || confidence < threshold {
                continue;
            }
            let kind = LABELS[if bio { id.div_ceil(2) } else { id }];
            let end = tokens.token_to_char_end[i];
            if let Some(last) = spans.last_mut().filter(|last| {
                last.kind == kind
                    && previous == i.checked_sub(1)
                    && (!bio || id % 2 == 0 || last.start_index == start)
            }) {
                last.end_index = end;
                last.confidence = last.confidence.min(confidence);
            } else {
                spans.push(Entity {
                    kind,
                    start_index: start,
                    end_index: end,
                    confidence,
                });
            }
            previous = Some(i);
        }
        Ok(spans)
    }
}

/// Validate before replacing a cached session or opening model assets.
pub fn validate_intra_op_num_threads(count: u32) -> Result<u32, Error> {
    if !(1..=256).contains(&count) {
        return Err(Error::Invalid(
            "intraOpNumThreads must be an integer from 1 to 256",
        ));
    }
    Ok(count)
}

fn resolve_threads(requested: Option<u32>) -> Result<Option<usize>, Error> {
    match requested {
        Some(count) => Ok(Some(validate_intra_op_num_threads(count)? as usize)),
        None if cfg!(any(target_os = "ios", target_os = "android")) => Ok(None),
        None => Ok(Some(2)),
    }
}

fn check_threshold(threshold: f32) -> Result<(), Error> {
    if !(0.0..=1.0).contains(&threshold) {
        return Err(Error::Invalid("confidence must be in [0, 1]"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thread_policy_validates_explicit_counts_and_preserves_platform_defaults() {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        assert_eq!(resolve_threads(None).unwrap(), None);
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        assert_eq!(resolve_threads(None).unwrap(), Some(2));
        for count in [1, 2, 4, 256] {
            assert_eq!(resolve_threads(Some(count)).unwrap(), Some(count as usize));
        }
        for count in [0, 257, u32::MAX] {
            assert!(resolve_threads(Some(count)).is_err());
        }
    }
    #[test]
    fn stable_scores() {
        assert_eq!(best(&[9999., 9999.]).unwrap(), (0, 0.5));
        assert!(best(&[f32::NAN, 0.]).is_err());
        assert!(check_threshold(-1.).is_err());
    }
    #[test]
    #[ignore = "requires local benchmark models and ONNX Runtime"]
    fn real_models() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/benchmarks");
        let mut model = Bert::load(&root.join("distilbert-sst2/latest")).unwrap();
        for (text, label) in [
            ("I love this film!", "positive"),
            ("I hate this film!", "negative"),
        ] {
            let result = model.sentiment(text, 0.5).unwrap();
            println!("{result:?}");
            assert_eq!(result.label, label);
            assert!(result.confidence > 0.9);
        }
        drop(model);
        let mut model = Bert::load(&root.join("bert-small-pii/latest")).unwrap();
        let text = "🌱 My name is John Smith and I live in London.";
        let entities = model.detect(text, 0.5).unwrap();
        println!("{entities:?}");
        assert!(entities
            .iter()
            .any(|e| e.kind == "person" && e.start_index == 14));
        assert!(matches!(
            model.detect(&"hello ".repeat(511), 0.5),
            Err(Error::Tokenizer(_))
        ));
    }
}
