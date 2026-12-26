//! SmolLM2's Digits + ByteLevel BPE profile, with explicit template control
//! tokens. User content is always encoded as ordinary bytes.
use super::{engine, Error, VOCAB};
use regex::Regex;
use serde::Deserialize;
use std::{collections::HashMap, fs, path::Path};

#[derive(Deserialize)]
struct TokenizerFile {
    model: Bpe,
}

#[derive(Deserialize)]
struct Bpe {
    vocab: HashMap<String, usize>,
    merges: Vec<String>,
}

pub(super) struct Tokenizer {
    split: Regex,
    bytes: [Option<usize>; 256],
    pairs: HashMap<(usize, usize), usize>,
    pub(super) pieces: Vec<Vec<u8>>,
}

impl Tokenizer {
    pub(super) fn load(path: &Path) -> Result<Self, Error> {
        let data = fs::read(path).map_err(engine)?;
        let TokenizerFile {
            model: Bpe { vocab, merges },
        } = serde_json::from_slice(&data).map_err(engine)?;
        let invalid = || Error::Invalid("Expected SmolLM2-135M-Instruct tokenizer");
        if vocab.len() != VOCAB
            || vocab.get("<|im_start|>") != Some(&1)
            || vocab.get("<|im_end|>") != Some(&2)
        {
            return Err(invalid());
        }
        // GPT-2 keeps printable bytes and remaps others into U+0100 and up.
        let mut next = 256;
        let mut bytes = [None; 256];
        let mut alphabet = HashMap::new();
        for byte in 0..=u8::MAX {
            let code = match byte {
                33..=126 | 161..=172 | 174..=255 => byte as u32,
                _ => {
                    next += 1;
                    next - 1
                }
            };
            let symbol = char::from_u32(code).ok_or_else(invalid)?;
            bytes[byte as usize] = vocab.get(&symbol.to_string()).copied();
            alphabet.insert(symbol, byte);
        }
        let mut pieces = vec![vec![]; VOCAB];
        for (symbol, &id) in &vocab {
            if id >= VOCAB || !pieces[id].is_empty() || symbol.is_empty() {
                return Err(invalid());
            }
            pieces[id] = symbol
                .chars()
                .map(|ch| alphabet.get(&ch).copied().ok_or_else(invalid))
                .collect::<Result<_, _>>()?;
        }
        let mut pairs = HashMap::with_capacity(merges.len());
        for (rank, pair) in merges.iter().enumerate() {
            let (left, right) = pair.split_once(' ').ok_or_else(invalid)?;
            let id = *vocab.get(&format!("{left}{right}")).ok_or_else(invalid)?;
            // This tokenizer assigns merged IDs in rank order.
            if id != rank + 252 {
                return Err(invalid());
            }
            pairs.insert(
                (
                    *vocab.get(left).ok_or_else(invalid)?,
                    *vocab.get(right).ok_or_else(invalid)?,
                ),
                id,
            );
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

    fn encode(&self, mut text: &str, ids: &mut Vec<i64>) -> Result<(), Error> {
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
            let mut symbols = piece
                .bytes()
                .map(|b| self.bytes[b as usize].ok_or(Error::Invalid("Unsupported control byte")))
                .collect::<Result<Vec<_>, _>>()?;
            // Merge all non-overlapping occurrences of the lowest rank,
            // then reconsider the newly formed neighbours.
            while let Some((id, pair)) = symbols
                .windows(2)
                .filter_map(|w| self.pairs.get(&(w[0], w[1])).map(|&id| (id, (w[0], w[1]))))
                .min()
            {
                let mut read = 0;
                let mut write = 0;
                while read < symbols.len() {
                    if symbols[read] == pair.0 && symbols.get(read + 1) == Some(&pair.1) {
                        symbols[write] = id;
                        read += 2;
                    } else {
                        symbols[write] = symbols[read];
                        read += 1;
                    }
                    write += 1;
                }
                symbols.truncate(write);
            }
            ids.extend(symbols.into_iter().map(|id| id as i64));
        }
        Ok(())
    }

    pub(super) fn template(&self, prompt: &str) -> Result<Vec<i64>, Error> {
        let mut ids = vec![1];
        self.encode(
            "system\nYou are a helpful AI assistant named SmolLM, trained by Hugging Face",
            &mut ids,
        )?;
        ids.extend([2, 198, 1]);
        self.encode(&format!("user\n{prompt}"), &mut ids)?;
        ids.extend([2, 198, 1]);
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
