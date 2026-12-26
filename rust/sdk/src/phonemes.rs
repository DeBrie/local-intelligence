//! US English text to Kokoro's Misaki phoneme alphabet. The lexical data,
//! part-of-speech tagger and neural fallback are all embedded in loqui-g2p.
use loqui_g2p::{Dialect, G2p, OovFallback};
use std::sync::LazyLock;

// Also ship this file with the SDK so downstream apps can display readable
// attributions alongside their other third-party notices.
#[used]
static PHONEME_NOTICES: &[u8] = include_bytes!("../PHONEME-NOTICES.txt");

// Parsing the dictionaries is expensive. The frontend is immutable and shared.
static AMERICAN: LazyLock<Result<G2p, String>> = LazyLock::new(|| {
    // #[used] retains the data in the object, but linkers can strip unreferenced
    // sections from the final binary. Keep a live reference at initialization.
    std::hint::black_box(PHONEME_NOTICES);
    G2p::new(Dialect::American, OovFallback::Neural).map_err(|e| e.to_string())
});

pub(crate) fn english(text: &str) -> Result<String, String> {
    if text.len() > 4096 {
        return Err("Split speech into shorter utterances".into());
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Err("Expected non-empty English speech text".into());
    }
    let frontend = AMERICAN.as_ref().map_err(Clone::clone)?;
    let phonemes = frontend.phonemize(&text);
    if phonemes.contains(loqui_g2p::UNKNOWN) || !phonemes.contains(char::is_alphabetic) {
        return Err("Unable to pronounce this input with the English speech profile".into());
    }
    Ok(phonemes.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kokoro_us_graphemes_and_stress() {
        assert_eq!(
            english("Please open the front door.").unwrap(),
            "plˈiz ˈOpᵊn ðə fɹˈʌnt dˈɔɹ."
        );
        assert_eq!(
            english("Is the water ready?").unwrap(),
            "ˌɪz ðə wˈɔTəɹ ɹˈɛdi?"
        );
    }

    #[test]
    fn retains_sentence_breaks_and_verbalizes_numbers() {
        let input = "Please open the front door, then wait for the green light.\nThe next train arrives in 12 minutes.";
        assert_eq!(
            english(input).unwrap(),
            "plˈiz ˈOpᵊn ðə fɹˈʌnt dˈɔɹ, ðˈɛn wˈAt fɔɹ ðə ɡɹˈin lˈIt. ðə nˈɛkst tɹˈAn əɹˈIvz ɪn twˈɛlv mˈɪnəts."
        );
    }

    #[test]
    fn refuses_empty_or_unpronounceable_utterances() {
        for input in ["  ", "...", "😕", &"a".repeat(4097)] {
            assert!(english(input).is_err());
        }
    }
}
