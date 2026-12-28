//! Optional two-state linear-chain conditional random field for private spans.
//! The offline trainer shares these features and exact forward-backward pass.
//! The model estimates sensitivity, never the subtype of a disclosure.
use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::SystemTime,
};

mod sequence;
use sequence::{infer, tokens, MAGIC, SCALE, SIZE};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Balanced,
    HighRecall,
}

impl Mode {
    /// Low marginals are common even in ordinary short notes. Use the
    /// lowest cutoff only when two distinct regions in the same inference
    /// window would already be masked at the balanced setting.
    fn cutoff(self, scores: &[sequence::Marginal]) -> f32 {
        const BALANCED: f32 = 0.4;
        if matches!(self, Self::Balanced) {
            return BALANCED;
        }
        let mut regions = 0;
        let mut inside = false;
        for &(score, _) in scores {
            if score >= BALANCED && !inside {
                regions += 1;
                if regions == 2 {
                    return 0.01;
                }
            }
            inside = score >= BALANCED;
        }
        0.1
    }
}

const CHECKSUM_SIZE: usize = 32;

pub(super) struct Model {
    weights: Vec<u8>,
}

struct Cached {
    path: PathBuf,
    modified: SystemTime,
    model: Arc<Model>,
}

static LAST: Mutex<Option<Cached>> = Mutex::new(None);

pub(crate) fn unload() -> bool {
    LAST.lock()
        .unwrap_or_else(|p| p.into_inner())
        .take()
        .is_some()
}

// Keep explicit structural prefixes separate from the following value
// even if the sequence model places them in a single contiguous region.
fn template_prefix(text: &str, start: usize, end: usize) -> Option<usize> {
    use regex::Regex;
    use std::sync::LazyLock;
    static STAFF: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(staff (?:id|member)[ \t:#]+)(?:[a-z]+[-/])?[a-z]*[0-9]").unwrap()
    });
    let candidate = &text[start..end];
    let after = text.floor_char_boundary((start + 64).min(text.len()));
    let context = &text[start..after];
    if candidate.eq_ignore_ascii_case("dd/mm/yyyy") && text[..start].trim_end().ends_with(':') {
        return Some(end);
    }
    if text[..start]
        .chars()
        .next_back()
        .is_some_and(char::is_alphanumeric)
    {
        return None;
    }
    if candidate.eq_ignore_ascii_case("dob") && text[end..].starts_with(" is ") {
        return Some(end);
    }
    STAFF
        .captures(context)
        .map(|caps| end.min(start + caps[1].len()))
}

// An isolated, weak role prediction inside a field label is often a
// template word. Do not discard any value, other detector or balanced
// prediction, including a name spanning the key/value boundary.
fn public_field(text: &str, start: usize, end: usize) -> bool {
    use regex::Regex;
    use std::sync::LazyLock;
    static KEY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r#"(?i)^[ \t]*(?:[-*•][ \t]+)?[*_"]{0,2}"#,
            r"(?:applicant|account holder|client|patient|",
            r"cardholder|claimant|provider|employee|student|user|",
            r"driver|witness|participant|passenger|member|candidate|customer|guardian)",
            r"(?:['’]s)?[ _-]+(?:full[ _-]+name|name|signature|details|information|id|address)",
            r#"[*_"]{0,2}[ \t]*[:=：]"#,
        ))
        .unwrap()
    });
    // The name of a field also occurs in running text. Require a whole
    // isolated token and an explicit introduction to the following value.
    static INTRO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:religious (?:beliefs?|affiliation|practices?)|political (?:views?|affiliation)|(?:occupation|profession|nationality|religion) (?:is|was|as)|certificate (?:issue date|license number))\b").unwrap()
    });
    if end - start > 72 {
        return false;
    }
    // Keep the amount of surrounding text examined per candidate bounded.
    let before = text.floor_char_boundary(start.saturating_sub(80));
    let after = text.floor_char_boundary((end + 80).min(text.len()));
    if text[start..end].chars().all(char::is_alphabetic)
        && text[end..].starts_with(' ')
        && text[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric())
        && INTRO.is_match(&text[start..after])
    {
        return true;
    }
    // An interrogative introducing a new question isn't a name.
    if text[start..end].eq_ignore_ascii_case("what")
        && (text[end..].starts_with("'s ") || text[end..].starts_with("’s "))
        && text[before..start].trim_end().ends_with(['.', '?', '!'])
        && text[end..after].contains('?')
    {
        return true;
    }
    // A pronoun in a request is separate from the address that follows.
    if &text[start..end] == "me"
        && text[before..start].ends_with("contact ")
        && text[end..].starts_with(" at ")
    {
        return true;
    }
    let line = text[before..start]
        .rfind(['\r', '\n'])
        .map_or(0, |at| before + at + 1);
    start - line <= 72
        && KEY
            .find(&text[line..after])
            .is_some_and(|key| end - line < key.end())
}

impl Model {
    /// A fixed-size, versioned table of signed quantized weights. Reject other
    /// formats before scanning or making any allocation based on file data.
    pub(super) fn load(path: &Path) -> io::Result<Arc<Self>> {
        let path = path.canonicalize()?;
        let metadata = path.metadata()?;
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid PII entity model");
        if !metadata.is_file() || metadata.len() != (MAGIC.len() + SIZE + CHECKSUM_SIZE) as u64 {
            return Err(invalid());
        }
        let modified = metadata.modified().ok();
        let mut cache = LAST.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(entry) = cache.as_ref() {
            if entry.path == path && Some(entry.modified) == modified {
                return Ok(entry.model.clone());
            }
        }
        let mut file = File::open(&path)?;
        let mut magic = [0; 8];
        file.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(invalid());
        }
        let mut weights = vec![0; SIZE];
        file.read_exact(&mut weights)?;
        let mut checksum = [0; CHECKSUM_SIZE];
        file.read_exact(&mut checksum)?;
        let actual: [u8; CHECKSUM_SIZE] = Sha256::new()
            .chain_update(magic)
            .chain_update(&weights)
            .finalize()
            .into();
        if actual != checksum || weights.iter().all(|&w| w == weights[0]) {
            return Err(invalid());
        }
        let model = Arc::new(Self { weights });
        if let Some(modified) = modified {
            *cache = Some(Cached {
                path,
                modified,
                model: model.clone(),
            });
        }
        Ok(model)
    }

    /// Confidence is the lowest token marginal in the returned region. It
    /// cannot be interpreted as a calibrated whole-span probability.
    pub(super) fn scan(
        &self,
        text: &str,
        mode: Mode,
        mut emit: impl FnMut(usize, usize, &'static str, f32),
    ) {
        let mut iter = tokens(text);
        let mut region: Option<(usize, usize, f32, f32)> = None;
        let mut finish = |(start, end, min, max)| {
            let start = template_prefix(text, start, end).unwrap_or(start);
            if start >= end || (max < 0.4 && public_field(text, start, end)) {
                return;
            }
            emit(start, end, "custom", min);
        };
        loop {
            let window: Vec<_> = iter.by_ref().take(512).collect();
            if window.is_empty() {
                break;
            }
            let scores = infer(&window, |k| self.weights[k] as i8 as f32 / SCALE);
            let cutoff = mode.cutoff(&scores);
            for (token, (sensitive, _)) in window.iter().zip(scores) {
                if sensitive < cutoff || token.gap == 2 {
                    if let Some(span) = region.take() {
                        finish(span);
                    }
                }
                if sensitive >= cutoff {
                    let entry =
                        region.get_or_insert((token.start, token.end, sensitive, sensitive));
                    entry.1 = token.end;
                    entry.2 = entry.2.min(sensitive);
                    entry.3 = entry.3.max(sensitive);
                }
            }
        }
        if let Some(span) = region {
            finish(span);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sequence::{features, NODE};

    #[test]
    fn marginal_inference_agrees_with_direct_enumeration() {
        let tokens: Vec<_> = tokens("first second").collect();
        let a = features(&tokens, 0);
        let b = features(&tokens, 1);
        // One lexical feature for each word, plus a shared edge reward.
        let potentials = [(a[1], -1.), (b[1], 2.), (b[NODE], 0.75)];
        let scores = infer(&tokens, |k| {
            potentials
                .iter()
                .find(|(id, _)| *id == k)
                .map_or(0., |pair| pair.1)
        });
        let (u, v, w) = ((-1.0f32).exp(), 2.0f32.exp(), 1.75f32.exp());
        let partition = 1. + u + v + w;
        assert!((scores[0].0 - (u + w) / partition).abs() < 1e-6);
        assert!((scores[1].0 - (v + w) / partition).abs() < 1e-6);
        assert_eq!(scores[0].1, 0.);
        assert!((scores[1].1 - w / partition).abs() < 1e-6);
    }

    #[test]
    fn unicode_offsets_lines_and_window_boundaries() {
        let text = format!("{}Zoë 李\r\n Zoë!", "_".repeat(511));
        let mut weights = vec![0; SIZE];
        let probe: Vec<_> = tokens("Zoë 李").collect();
        let first = features(&probe, 0);
        let second = features(&probe, 1);
        weights[first[0]] = (-64i8) as u8;
        weights[first[1]] = 127;
        weights[second[1]] = 127;
        let model = Model { weights };
        let mut hits = Vec::new();
        model.scan(&text, Mode::Balanced, |a, b, kind, score| {
            assert_eq!(kind, "custom");
            assert!(score > 0.95 && score <= 1.);
            hits.push(&text[a..b]);
        });
        assert_eq!(hits, ["Zoë 李", "Zoë"]);
        model.scan("  \n ", Mode::Balanced, |_, _, _, _| panic!("empty text"));
    }

    #[test]
    fn prefix_does_not_swallow_the_identifier() {
        for (text, value) in [
            ("Staff ID AB-357", "AB-357"),
            ("Staff member 4315", "4315"),
            ("Staff ID: ZX603", "ZX603"),
        ] {
            let start = template_prefix(text, 0, text.len()).unwrap();
            assert_eq!(&text[start..], value);
        }
        assert_eq!(template_prefix("Staff ID", 0, 8), None);
        assert_eq!(template_prefix("DOB 04/05/1990", 0, 14), None);
    }

    #[test]
    fn public_labels_do_not_swallow_values() {
        let text = "📄\n- **Patient Name**: Patient Jones";
        let label = text.find("Patient").unwrap();
        let value = text.rfind("Patient").unwrap();
        assert!(public_field(text, label, label + 7));
        assert!(!public_field(text, value, value + 7));
        assert!(!public_field(text, label, value + 7));
        assert!(public_field("His occupation is welding", 4, 14));
        assert!(public_field("Her religious beliefs are private", 4, 13));
        assert!(!public_field("His occupation is welding", 4, 25));
        assert!(!public_field("I am religious by choice", 5, 14));
        assert!(!public_field("My preoccupation is gaming", 6, 16));
        assert!(!public_field("Client Name", 0, 6));
        assert!(!public_field("Ms Client Name: tag", 3, 9));
        assert!(!public_field("Employee: customer", 10, 18));
    }

    #[test]
    fn sensitivity_counts_separate_runs_in_the_current_window() {
        let strong = (0.8, 0.);
        let weak = (0.02, 0.);
        let dense = [strong, weak, strong, weak, strong];
        assert_eq!(Mode::Balanced.cutoff(&dense), 0.4);
        assert_eq!(Mode::HighRecall.cutoff(&dense), 0.01);
        assert_eq!(Mode::HighRecall.cutoff(&dense[..3]), 0.01);
        assert_eq!(Mode::HighRecall.cutoff(&[strong; 8]), 0.1);
        assert_eq!(Mode::HighRecall.cutoff(&dense[..2]), 0.1);
    }

    #[test]
    fn high_recall_is_per_request_and_preserves_line_boundaries() {
        let text = "Zoë 李\nZoë";
        let tokens: Vec<_> = tokens(text).collect();
        let mut weights = vec![0; SIZE];
        weights[features(&tokens, 0)[0]] = (-32i8) as u8;
        let model = Model { weights };
        let mut hits = Vec::new();
        model.scan(text, Mode::HighRecall, |a, b, _, score| {
            assert!((0.1..0.4).contains(&score));
            hits.push(&text[a..b]);
        });
        assert_eq!(hits, ["Zoë 李", "Zoë"]);
        model.scan(text, Mode::Balanced, |_, _, _, _| panic!("mode leaked"));
    }

    #[test]
    fn loading_checks_header_size_and_payload_before_use() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.bin");
        let mut bytes = MAGIC.to_vec();
        std::fs::write(&path, &bytes).unwrap();
        assert!(Model::load(&path).is_err());
        bytes.resize(MAGIC.len() + SIZE, 0);
        bytes[MAGIC.len()] = 1;
        bytes.extend_from_slice(&Sha256::digest(&bytes));
        bytes[0] ^= 1;
        std::fs::write(&path, &bytes).unwrap();
        assert!(Model::load(&path).is_err());
        bytes[0] ^= 1;
        bytes[42] ^= 1;
        std::fs::write(&path, &bytes).unwrap();
        assert!(Model::load(&path).is_err());
        bytes[42] ^= 1;
        std::fs::write(&path, &bytes).unwrap();
        assert!(Model::load(&path).is_ok());
        unload();
    }
}
