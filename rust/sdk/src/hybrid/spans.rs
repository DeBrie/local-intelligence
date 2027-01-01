//! Optional extractive QA for the first search highlight. It never supplies
//! strict answers, changes ranking, or sends the text to a generator.
use crate::language::row;
use local_intelligence::{
    onnx::{session_with_options, SessionOptions},
    Error, SessionCache,
};
use local_intelligence_tokenizer::{Tokenized, WordPieceTokenizer};
use ort::{
    session::Session,
    value::{TensorElementType, ValueType},
};
use serde_json::{json, Value};
use std::{path::Path, sync::LazyLock, time::Duration};

// This is a conservative display cutoff for the evaluated reader. It is
// independent of the reranker and never authorizes an automatic answer.
const MIN_MARGIN: f64 = 9.0;

struct Reader {
    tokenizer: WordPieceTokenizer,
    session: Session,
}

static CACHE: LazyLock<SessionCache<Reader, SessionOptions>> = LazyLock::new(Default::default);

pub(super) fn unload() -> bool {
    CACHE.unload_if_idle(Duration::ZERO)
}

impl Reader {
    fn load(dir: &Path, options: SessionOptions) -> Result<Self, Error> {
        let tokenizer = WordPieceTokenizer::from_file(dir.join("vocab.txt"))?;
        let session = session_with_options(&dir.join("model_quantized.onnx"), options)?;
        let valid = |ty: &ValueType, expected| {
            matches!(ty,
            ValueType::Tensor { ty, shape, .. }
            if *ty == expected && matches!(&shape[..], [-1 | 1, -1]))
        };
        if session.inputs().len() != 3
            || !["input_ids", "attention_mask", "token_type_ids"]
                .iter()
                .all(|&key| {
                    session
                        .inputs()
                        .iter()
                        .any(|i| i.name() == key && valid(i.dtype(), TensorElementType::Int64))
                })
            || !["start_logits", "end_logits"].iter().all(|&key| {
                session
                    .outputs()
                    .iter()
                    .any(|o| o.name() == key && valid(o.dtype(), TensorElementType::Float32))
            })
        {
            return Err(Error::Invalid(
                "Expected a BERT question answering model with start and end logits",
            ));
        }
        Ok(Self { tokenizer, session })
    }

    fn highlight(&mut self, question: &str, review: &mut Value) -> Result<(), Error> {
        let Some(quote) = review["quote"].as_str() else {
            return Ok(());
        };
        let query = self.tokenizer.tokenize_strict(question, 256)?;
        let split = query.token_count as usize;
        let words = self.tokenizer.tokenize_strict(quote, 513 - split)?;
        let count = split + words.token_count as usize - 1;
        let ids = query.input_ids[..split]
            .iter()
            .chain(&words.input_ids[1..words.token_count as usize])
            .copied()
            .map(i64::from)
            .collect();
        let mut segments = vec![0; split];
        segments.resize(count, 1);
        let outputs = self
            .session
            .run(ort::inputs![
                "input_ids" => row(ids)?,
                "attention_mask" => row(vec![1; count])?,
                "token_type_ids" => row(segments)?,
            ])
            .map_err(|e| Error::Engine(e.to_string()))?;
        let logits = |name: &str| {
            let (shape, scores) = outputs
                .get(name)
                .ok_or(Error::Invalid("Missing QA logits"))?
                .try_extract_tensor::<f32>()
                .map_err(|e| Error::Engine(e.to_string()))?;
            if shape[..] != [1, count as i64] || scores.iter().any(|x| !x.is_finite()) {
                return Err(Error::Invalid("Invalid QA logits"));
            }
            Ok(scores)
        };
        let start = logits("start_logits")?;
        let end = logits("end_logits")?;
        let offset = review["startIndex"]
            .as_u64()
            .ok_or(Error::Invalid("Missing review offset"))?;
        if let Some(span) = select(quote, &words, offset, split, start, end) {
            review["span"] = span;
        }
        Ok(())
    }
}

fn select(
    quote: &str,
    words: &Tokenized,
    offset: u64,
    split: usize,
    starts: &[f32],
    ends: &[f32],
) -> Option<Value> {
    // SQuAD 2 models use CLS for an unanswerable pair. Compare to that
    // baseline and only consider contiguous tokens inside the evidence.
    let null = f64::from(starts[0]) + f64::from(ends[0]);
    let mut best = 0.0;
    let mut indices = None;
    let last = starts.len() - 1; // closing SEP
    for i in split..last {
        for j in i..last.min(i + 32) {
            let margin = f64::from(starts[i]) + f64::from(ends[j]) - null;
            if margin > best {
                best = margin;
                indices = Some((i - split + 1, j - split + 1));
            }
        }
    }
    if best < MIN_MARGIN {
        return None;
    }
    let (a, b) = indices?;
    let start = usize::try_from(words.token_to_char_start[a]).ok()?;
    let end = usize::try_from(words.token_to_char_end[b]).ok()?;
    let units: Vec<_> = quote.encode_utf16().collect();
    let text = String::from_utf16(units.get(start..end)?).ok()?;
    if !text.contains(char::is_alphanumeric) {
        return None;
    }
    Some(json!({"text": text, "startIndex": offset + start as u64,
                "endIndex": offset + end as u64, "margin": best}))
}

pub(super) fn annotate(
    path: &Path,
    policy: SessionOptions,
    question: &str,
    items: &mut [Value],
) -> Result<(), Error> {
    let Some(item) = items
        .first_mut()
        .filter(|hit| hit["review"]["recommended"] == true)
    else {
        return Ok(());
    };
    CACHE.run_with_options(path, policy, Reader::load, |reader| {
        reader.highlight(question, &mut item["review"])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_reader_setup_without_a_recommended_first_passage() {
        let missing = tempfile::tempdir().unwrap();
        let annotate_hits =
            |items: &mut [Value]| annotate(missing.path(), Default::default(), "which?", items);
        annotate_hits(&mut []).unwrap();
        let mut hits = [
            json!({"review":{"recommended":false}}),
            json!({"review":{"recommended":true,"quote":"red box"}}),
        ];
        let before = hits.clone();
        annotate_hits(&mut hits).unwrap();
        assert_eq!(hits, before);
        assert!(annotate_hits(&mut hits[1..]).is_err());
    }

    #[test]
    fn excludes_query_special_tokens_and_ties_and_preserves_utf16() {
        let tokenizer =
            WordPieceTokenizer::from_vocab("[UNK]\n[PAD]\n[CLS]\n[SEP]\nred\nbox").unwrap();
        let text = "🌱 red box";
        let words = tokenizer.tokenize_strict(text, 16).unwrap();
        let starts = [2., 99., 99., 0., 9., 0., 99.];
        let ends = [2., 99., 99., 0., 0., 6., 99.];
        let span = select(text, &words, 12, 3, &starts, &ends).unwrap();
        assert_eq!(
            span,
            json!({"text":"red box","startIndex":15,"endIndex":22,"margin":11.0})
        );
        assert_eq!(select(text, &words, 12, 3, &[2.; 7], &[2.; 7]), None);
        assert_eq!(select(text, &words, 12, 3, &[2.; 7], &ends), None);
    }
}
