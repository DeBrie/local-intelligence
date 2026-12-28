//! SmolLM2's Digits + ByteLevel BPE profile, with explicit template control
//! tokens. User content is always encoded as ordinary bytes.
use super::{engine, Error, VOCAB};
use crate::bpe::{alphabet, Merges};
use regex::Regex;
use std::{collections::HashMap, path::Path};

pub(super) struct Tokenizer {
    split: Regex,
    bytes: [Option<usize>; 256],
    pairs: Merges,
    pub(super) pieces: Vec<Vec<u8>>,
}

impl Tokenizer {
    pub(super) fn load(path: &Path) -> Result<Self, Error> {
        let (vocab, pairs) = Merges::load(path, 252)?;
        let invalid = || Error::Invalid("Expected SmolLM2-Instruct tokenizer");
        if vocab.len() != VOCAB
            || vocab.get("<|im_start|>") != Some(&1)
            || vocab.get("<|im_end|>") != Some(&2)
        {
            return Err(invalid());
        }
        let mut bytes = [None; 256];
        let mut reverse = HashMap::new();
        for (byte, symbol) in alphabet() {
            bytes[byte as usize] = vocab.get(&symbol.to_string()).copied();
            reverse.insert(symbol, byte);
        }
        let mut pieces = vec![vec![]; VOCAB];
        for (symbol, &id) in &vocab {
            if id >= VOCAB || !pieces[id].is_empty() || symbol.is_empty() {
                return Err(invalid());
            }
            pieces[id] = symbol
                .chars()
                .map(|ch| reverse.get(&ch).copied().ok_or_else(invalid))
                .collect::<Result<_, _>>()?;
        }
        let split =
            Regex::new(r"^(?:'s|'t|'re|'ve|'m|'ll|'d| ?\p{L}+|\p{N}| ?[^\s\p{L}\p{N}]+|\s+)")
                .map_err(engine)?;
        Ok(Self {
            split,
            bytes,
            pairs,
            pieces,
        })
    }

    pub(super) fn encode(&self, mut text: &str, ids: &mut Vec<i64>) -> Result<(), Error> {
        while !text.is_empty() {
            let mut end = self
                .split
                .find(text)
                .ok_or(Error::Invalid("Unknown token"))?
                .end();
            // The ByteLevel regex reserves the final whitespace for the
            // following non-digit token. Digits are split before this pass.
            if text[..end].trim().is_empty() && text[end..].starts_with(|c: char| !c.is_numeric()) {
                if let Some((i, _)) = text[..end].char_indices().next_back() {
                    if i > 0 {
                        end = i;
                    }
                }
            }
            let piece = &text[..end];
            text = &text[end..];
            if piece.len() > 2048 {
                return Err(Error::Invalid("Overlong BPE input piece"));
            }
            let symbols = piece
                .bytes()
                .map(|b| self.bytes[b as usize].ok_or(Error::Invalid("Unsupported control byte")))
                .collect::<Result<Vec<_>, _>>()?;
            self.pairs.append(symbols, ids);
        }
        Ok(())
    }

    pub(super) fn template(&self, prompt: &str) -> Result<Vec<i64>, Error> {
        self.messages(&[("user", prompt)])
    }

    pub(super) fn messages(&self, turns: &[(&str, &str)]) -> Result<Vec<i64>, Error> {
        let mut ids = vec![1];
        if turns.first().is_none_or(|(role, _)| *role != "system") {
            self.encode(
                "system\nYou are a helpful AI assistant named SmolLM, trained by Hugging Face",
                &mut ids,
            )?;
            ids.extend([2, 198, 1]);
        }
        for (role, text) in turns {
            self.encode(&format!("{role}\n{text}"), &mut ids)?;
            ids.extend([2, 198, 1]);
        }
        self.encode("assistant\n", &mut ids)?;
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires sdks/models/chat/fetch.py"]
    fn reference_tokenizer_ids() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/parity/chat");
        let tokenizer = Tokenizer::load(&dir.join("tokenizer.json")).unwrap();
        // Hugging Face tokenizers 0.21.4 with the pinned tokenizer.json.
        let mut ids = vec![];
        tokenizer
            .encode("Hello,  ça va? 🌱 I'm counting 123.\n\n你好!", &mut ids)
            .unwrap();
        assert_eq!(
            ids,
            [
                19556, 28, 216, 5549, 117, 81, 46316, 47, 15107, 230, 126, 339, 5248, 12641, 216,
                33, 34, 35, 30, 198, 198, 18645, 250, 48392, 138, 17
            ]
        );
        assert_eq!(
            tokenizer
                .template("What is the capital of France?")
                .unwrap(),
            [
                1, 9690, 198, 2683, 359, 253, 5356, 5646, 11173, 3365, 3511, 308, 34519, 28, 7018,
                411, 407, 19712, 8182, 2, 198, 1, 4093, 198, 1780, 314, 260, 3575, 282, 4649, 47,
                2, 198, 1, 520, 9531, 198
            ]
        );
    }
}
