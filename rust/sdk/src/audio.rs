//! Portable Kokoro, evaluation-only MMS-TTS and Wav2Vec2 CTC. Audio stays in the caller's
//! filesystem. The host owns playback, recording and user permissions.
use super::{error, session, SdkError};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use ort::value::Tensor;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;

type Result<T> = std::result::Result<T, SdkError>;
const RATE: usize = 16_000;
const WAV: WavSpec = WavSpec {
    channels: 1,
    sample_rate: RATE as u32,
    bits_per_sample: 16,
    sample_format: SampleFormat::Int,
};

mod live;
mod speakers;
pub use live::PcmTranscriber;
#[cfg(feature = "portable-chat")]
mod conversation;
#[cfg(feature = "portable-chat")]
mod vad;
#[cfg(all(feature = "portable-chat", feature = "python"))]
pub(crate) use conversation::PyVoiceSession;
#[cfg(feature = "portable-chat")]
pub use conversation::VoiceSession;

/// One local turn. The host chooses the output path. Transcribed and generated
/// text is never interpreted as an operation, a filename or a tool call.
#[cfg(feature = "portable-chat")]
pub(super) fn voice_turn(request: &Value, emit: impl FnMut(&str) -> bool) -> Result<Value> {
    let root = request["modelRoot"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| error("Expected local modelRoot"))?;
    let output = request["outputPath"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| error("Expected non-empty outputPath"))?;
    if Path::new(output).try_exists().map_err(error)? {
        return Err(error("Expected a new outputPath"));
    }
    if request.get("modelPath").is_some() {
        return Err(error("voice.turn uses the voice profile under modelRoot"));
    }
    let model = |op| Path::new(root).join(crate::models::default_directory(op).unwrap());
    let mut stage = request.clone();
    let transcript = match (request.get("audioPath"), request.get("transcript")) {
        (Some(_), None) => {
            stage["modelPath"] = json!(model("transcribe"));
            execute("transcribe", &stage, |_| true)?
        }
        (None, Some(Value::String(text))) => json!({"text":text,"segments":[]}),
        _ => {
            return Err(error(
                "Provide either an audioPath or a completed transcript",
            ))
        }
    };
    let text = transcript["text"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| error("No speech detected"))?;
    stage["modelPath"] = json!(model("chat"));
    if stage.get("maxTokens").is_none() {
        stage["maxTokens"] = json!(48);
    }
    let reply = super::generate(&stage, text, emit)?;
    stage["modelPath"] = json!(model("speech"));
    stage["text"] = json!(reply);
    let audio = execute("speech", &stage, |_| true)?;
    Ok(json!({"transcript":transcript,"reply":reply,"audio":audio}))
}

pub(super) fn execute(op: &str, request: &Value, emit: impl FnMut(&str) -> bool) -> Result<Value> {
    let options = super::session_options(request)?;
    let field = |key: &str| {
        request[key]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| error(format!("Expected non-empty string field {key}")))
    };
    if op == "audio.diarize" {
        return speakers::run(
            Path::new(field("modelPath")?),
            field("audioPath")?,
            request,
            options,
        );
    }
    let language = if request.get("language").is_some() {
        field("language")?.to_ascii_lowercase()
    } else {
        "en".to_owned()
    };
    let profile = match language.as_str() {
        "en" | "en-us" => "en",
        "es" | "es-es" if op == "transcribe" => "es",
        "fr" | "fr-fr" if op == "transcribe" => "fr",
        _ if op == "transcribe" => {
            return Err(error("Expected English, Spanish or French transcription"))
        }
        _ => return Err(error("This audio profile supports English only")),
    };
    let dir = Path::new(field("modelPath")?);
    match op {
        "speech" => {
            let text = field("text")?;
            let path = field("outputPath")?;
            // Older callers supply an MMS directory with vocab.json. Never fall
            // back to these non-commercial weights for a Kokoro voice request.
            if request.get("modelRoot").is_none()
                && dir.is_dir()
                && dir.join("vocab.json").is_file()
                && !dir.join("model.onnx").exists()
            {
                if request.get("voice").is_some() {
                    return Err(error("Voice selection requires a Kokoro model"));
                }
                synthesize_mms(dir, text, path, options)
            } else {
                let voice = if request.get("voice").is_some() {
                    field("voice")?
                } else {
                    "af_heart"
                };
                kokoro(dir, text, voice, options, |shape, samples| {
                    write_audio(path, shape, samples, KOKORO_RATE)
                })
            }
        }
        "transcribe" => {
            let seconds = request
                .get("windowSeconds")
                .map_or(Some(12), Value::as_u64)
                .filter(|s| (1..=12).contains(s))
                .ok_or_else(|| error("Expected windowSeconds in 1..=12"))?;
            transcribe(
                dir,
                profile,
                field("audioPath")?,
                options,
                seconds as usize * RATE,
                emit,
            )
        }
        _ => Err(error("Unsupported audio operation")),
    }
}

fn vocabulary(dir: &Path) -> Result<HashMap<String, usize>> {
    let bytes = fs::read(dir.join("vocab.json")).map_err(error)?;
    serde_json::from_slice(&bytes).map_err(error)
}

// The English VITS tokenizer interleaves a blank at both ends and between
// every pair of graphemes. Its blank ID is also the ID of the letter k.
fn encode(text: &str, vocab: &HashMap<String, usize>) -> Result<Vec<i64>> {
    if text.len() > 4096 {
        return Err(error("Split speech into shorter utterances"));
    }
    let mut normalized = String::new();
    for ch in text.chars() {
        normalized.push(match ch {
            'a'..='z' | 'A'..='Z' | '-' | '\'' => ch.to_ascii_lowercase(),
            '’' => '\'',
            c if c.is_whitespace()
                || c.is_ascii_punctuation()
                || matches!(c, '…' | '–' | '—' | '“' | '”') =>
            {
                ' '
            }
            _ => {
                return Err(error(
                    "Use English letters and spell out numbers for speech",
                ))
            }
        });
    }
    let cleaned = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
    if !cleaned.contains(|c: char| c.is_ascii_alphabetic()) || cleaned.len() > 240 {
        return Err(error("Expected 1–240 English characters for speech"));
    }
    if vocab.get("k") != Some(&0) {
        return Err(error("Expected English MMS-TTS vocabulary"));
    }
    let mut ids = vec![0];
    for c in cleaned.chars() {
        let id = vocab
            .get(&c.to_string())
            .filter(|&&id| id < 38)
            .ok_or_else(|| error("Invalid English MMS-TTS vocabulary"))?;
        ids.extend([*id as i64, 0]);
    }
    Ok(ids)
}

const KOKORO_RATE: u32 = 24_000;
const VOICES: [&str; 4] = ["af_heart", "af_bella", "am_michael", "am_fenrir"];

fn kokoro<T>(
    location: &Path,
    text: &str,
    voice: &str,
    options: local_intelligence::onnx::SessionOptions,
    sink: impl FnOnce(&[i64], &[f32]) -> Result<T>,
) -> Result<T> {
    if !VOICES.contains(&voice) {
        return Err(error(
            "Unknown Kokoro voice. Use af_heart, af_bella, am_michael or am_fenrir",
        ));
    }
    // React Native's downloadModel returns a graph path. Standalone SDKs can
    // also pass an unpacked directory with the original CDN filenames.
    let graph = if location.is_dir() {
        location.join("model.onnx")
    } else {
        location.to_owned()
    };
    let dir = graph
        .parent()
        .ok_or_else(|| error("Expected a Kokoro graph or directory"))?;
    let tokenizer: Value =
        serde_json::from_slice(&fs::read(dir.join("tokenizer.json")).map_err(error)?)
            .map_err(error)?;
    let vocab = &tokenizer["model"]["vocab"];
    if vocab["$"] != 0 || vocab[" "] != 16 {
        return Err(error("Expected the Kokoro v1.0 tokenizer"));
    }
    let phonemes = super::phonemes::english(text).map_err(error)?;
    let mut ids = vec![0_i64];
    for symbol in phonemes.chars() {
        let id = vocab[symbol.to_string()]
            .as_i64()
            .filter(|n| (1..178).contains(n))
            .ok_or_else(|| error(format!("Unsupported Kokoro phoneme {symbol:?}")))?;
        ids.push(id);
    }
    let length = ids.len() - 1;
    if !(1..=510).contains(&length) {
        return Err(error(
            "Split Kokoro input into utterances of at most 510 phonemes",
        ));
    }
    ids.push(0);
    // Each of the 510 rows contains a 256-float style for one sequence length.
    let data = fs::read(dir.join(format!("{voice}.bin"))).map_err(error)?;
    if data.len() != 510 * 256 * 4 {
        return Err(error("Invalid Kokoro voice size"));
    }
    let style: Vec<f32> = data[(length - 1) * 1024..length * 1024]
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    if style.iter().any(|v| !v.is_finite()) {
        return Err(error("Invalid Kokoro voice data"));
    }
    let mut model = session(&graph, options)?;
    let output = model
        .run(ort::inputs![
            "input_ids" => Tensor::from_array(([1,ids.len()],ids)).map_err(error)?,
            "style" => Tensor::from_array(([1,256],style)).map_err(error)?,
            "speed" => Tensor::from_array(([1],vec![1.0_f32])).map_err(error)?
        ])
        .map_err(error)?;
    let (shape, samples) = output
        .get("waveform")
        .ok_or_else(|| error("Missing Kokoro waveform"))?
        .try_extract_tensor::<f32>()
        .map_err(error)?;
    sink(shape, samples)
}

fn synthesize_mms(
    dir: &Path,
    text: &str,
    path: &str,
    options: local_intelligence::onnx::SessionOptions,
) -> Result<Value> {
    let ids = encode(text, &vocabulary(dir)?)?;
    let shape = [1, ids.len()];
    let mut model = session(&dir.join("model_quantized.onnx"), options)?;
    let output = model
        .run(ort::inputs![
            "input_ids" => Tensor::from_array((shape, ids)).map_err(error)?,
            "attention_mask" => Tensor::from_array((shape, vec![1_i64; shape[1]])).map_err(error)?
        ])
        .map_err(error)?;
    let (shape, samples) = output
        .get("waveform")
        .ok_or_else(|| error("Missing waveform output"))?
        .try_extract_tensor::<f32>()
        .map_err(error)?;
    write_audio(path, shape, samples, RATE as u32)
}

fn pcm16<'a>(shape: &[i64], samples: &'a [f32]) -> Result<impl Iterator<Item = i16> + 'a> {
    if !matches!(shape, [1, _]) || samples.is_empty() || samples.iter().any(|x| !x.is_finite()) {
        return Err(error("Invalid speech waveform"));
    }
    let peak = samples.iter().fold(1_f32, |p, x| p.max(x.abs()));
    Ok(samples
        .iter()
        .map(move |sample| (sample / peak * i16::MAX as f32).round() as i16))
}

fn write_audio(path: &str, shape: &[i64], samples: &[f32], rate: u32) -> Result<Value> {
    let pcm = pcm16(shape, samples)?;

    // Never truncate an existing file, including the input model or a symlink.
    let file = File::create_new(path).map_err(error)?;
    let write = || -> hound::Result<()> {
        let spec = WavSpec {
            sample_rate: rate,
            ..WAV
        };
        let mut writer = WavWriter::new(BufWriter::new(file), spec)?;
        for sample in pcm {
            writer.write_sample(sample)?;
        }
        writer.finalize()
    };
    if let Err(e) = write() {
        let _ = fs::remove_file(path);
        return Err(error(e));
    }
    Ok(
        json!({"outputPath": path, "sampleRate": rate, "duration": samples.len() as f64 / rate as f64}),
    )
}

fn seconds(samples: usize) -> f64 {
    samples as f64 / RATE as f64
}

// The seven Wav2Vec2 convolution layers have a 400-sample receptive field
// and produce a CTC emission every 320 samples (20 ms).
const FIELD: usize = 400;
const STRIDE: usize = 320;

#[derive(Default, Serialize)]
pub struct Word {
    pub text: String,
    /// Approximate start in seconds from the beginning of the audio.
    pub start: f64,
    pub end: f64,
}

#[derive(Default)]
struct Decoder {
    previous: usize,
    word: Word,
    words: Vec<Word>,
}

impl Decoder {
    fn boundary(&mut self) {
        if !self.word.text.is_empty() {
            self.words.push(std::mem::take(&mut self.word));
        }
    }

    fn emit(&mut self, label: usize, token: &str, sample: usize) {
        // Collapse consecutive repeats *before* removing blank/special IDs.
        // A blank between identical letters makes both letters audible.
        if token == "|" {
            self.boundary();
        } else if label >= 4 {
            if self.word.text.is_empty() {
                self.word.start = seconds(sample);
            }
            if label != self.previous {
                self.word.text.push_str(token);
            }
            self.word.end = seconds(sample + FIELD);
        }
        self.previous = label;
    }

    fn finish(mut self) -> Value {
        self.boundary();
        let text = self
            .words
            .iter()
            .map(|word| word.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        json!({"text": text, "segments": self.words})
    }
}

fn ctc_labels(dir: &Path, profile: &str) -> Result<Vec<String>> {
    let count = match profile {
        "en" => 32,
        "es" => 41,
        "fr" => 59,
        _ => return Err(error("Unsupported transcription profile")),
    };
    if profile != "en" {
        let manifest = fs::read(dir.join("export_manifest.json"))
            .map_err(|_| error("Expected a language-specific XLSR model directory"))?;
        let meta: Value = serde_json::from_slice(&manifest).map_err(error)?;
        if meta["language"] != profile {
            return Err(error("Transcription model language mismatch"));
        }
    }
    let vocab = vocabulary(dir)?;
    let mut labels = vec![String::new(); count];
    for (symbol, id) in vocab {
        if id >= count || symbol.is_empty() || !labels[id].is_empty() {
            return Err(error("Invalid CTC token ID"));
        }
        labels[id] = symbol;
    }
    if labels[..5] != ["<pad>", "<s>", "</s>", "<unk>", "|"]
        || labels[5..]
            .iter()
            .any(|s| s.chars().count() != 1 || s.contains(char::is_control))
    {
        return Err(error("Invalid Wav2Vec2 vocabulary"));
    }
    Ok(labels)
}

fn normalize(samples: &mut [f32]) {
    let n = samples.len() as f64;
    let mean = samples.iter().map(|&x| x as f64).sum::<f64>() / n;
    let variance = samples
        .iter()
        .map(|&x| (x as f64 - mean).powi(2))
        .sum::<f64>()
        / n;
    let scale = (variance + 1e-7).sqrt();
    for x in samples {
        *x = ((*x as f64 - mean) / scale) as f32;
    }
}

// Wav2Vec2 needs 16 kHz. Filter before reducing Kokoro audio by 2/3.
// The sampling positions alternate between integer and half-sample phases.
fn downsample(samples: &[f32], length: usize) -> Vec<f32> {
    use std::f64::consts::PI;
    const HALF: usize = 16;
    let phases = [0.0, 0.5].map(|phase| {
        let mut taps = [0_f32; 2 * HALF + 1];
        for (i, tap) in taps.iter_mut().enumerate() {
            let x = i as f64 - HALF as f64 - phase;
            let sinc = if x == 0. {
                0.625
            } else {
                (0.625 * PI * x).sin() / (PI * x)
            };
            *tap = (sinc * (0.5 + 0.5 * (PI * x / HALF as f64).cos())) as f32;
        }
        let sum: f32 = taps.iter().sum();
        taps.map(|v| v / sum)
    });
    (0..length)
        .map(|i| {
            let center = i * 3 / 2;
            phases[i % 2]
                .iter()
                .enumerate()
                .map(|(n, tap)| {
                    let j = (center + n).saturating_sub(HALF).min(samples.len() - 1);
                    samples[j] * tap
                })
                .sum()
        })
        .collect()
}

struct AcousticModel {
    model: ort::session::Session,
    labels: Vec<String>,
}

impl AcousticModel {
    fn open(
        dir: &Path,
        profile: &str,
        options: local_intelligence::onnx::SessionOptions,
    ) -> Result<Self> {
        Ok(Self {
            labels: ctc_labels(dir, profile)?,
            model: session(
                &dir.join(if profile == "en" {
                    "model_quantized.onnx"
                } else {
                    "model_int8.onnx"
                }),
                options,
            )?,
        })
    }

    fn decode(
        &mut self,
        mut samples: Vec<f32>,
        left: usize,
        target: std::ops::Range<usize>,
        decoder: &mut Decoder,
    ) -> Result<()> {
        if samples.len() < FIELD {
            return Err(error("Truncated audio window"));
        }
        normalize(&mut samples);
        let frames = 1 + (samples.len() - FIELD) / STRIDE;
        let output = self
            .model
            .run(ort::inputs![
                "input_values" => Tensor::from_array(([1, samples.len()], samples)).map_err(error)?
            ])
            .map_err(error)?;
        let (shape, scores) = output
            .get("logits")
            .ok_or_else(|| error("Missing CTC logits"))?
            .try_extract_tensor::<f32>()
            .map_err(error)?;
        let labels = self.labels.len();
        if shape[..] != [1, frames as i64, labels as i64] || scores.iter().any(|x| !x.is_finite()) {
            return Err(error("Invalid Wav2Vec2 logits"));
        }
        for (frame, row) in scores.chunks_exact(labels).enumerate() {
            let at = left + frame * STRIDE;
            if target.contains(&at) {
                let id = (1..labels).fold(0, |best, i| if row[i] > row[best] { i } else { best });
                decoder.emit(id, &self.labels[id], at);
            }
        }
        Ok(())
    }
}

fn transcribe(
    dir: &Path,
    profile: &str,
    path: &str,
    options: local_intelligence::onnx::SessionOptions,
    window: usize,
    mut emit: impl FnMut(&str) -> bool,
) -> Result<Value> {
    let mut reader = WavReader::open(path).map_err(error)?;
    let rate = reader.spec().sample_rate;
    let length = (u64::from(reader.duration()) * RATE as u64 / u64::from(rate.max(1))) as usize;
    if !matches!(rate, 16000 | KOKORO_RATE)
        || reader.spec()
            != (WavSpec {
                sample_rate: rate,
                ..WAV
            })
        || length < FIELD
    {
        return Err(error(
            "Expected a mono 16 or 24 kHz PCM16 WAV of at least 25 ms",
        ));
    }
    let mut model = AcousticModel::open(dir, profile, options)?;
    let mut published = 0;
    let mut decoder = Decoder::default();

    // Cap attention memory independently of recording length. Adjacent windows
    // share one second of context on each side, but never emit a frame twice.
    for start in (0..length).step_by(window) {
        let end = (start + window).min(length);
        let left = start.saturating_sub(RATE);
        let right = (end + RATE).min(length);
        let source_index = |index: usize| (index as u64 * u64::from(rate) / RATE as u64) as u32;
        reader.seek(source_index(left)).map_err(error)?;
        let mut samples = reader
            .samples::<i16>()
            .take((source_index(right) - source_index(left)) as usize)
            .map(|x| x.map(|n| n as f32 / 32768.0))
            .collect::<hound::Result<Vec<_>>>()
            .map_err(error)?;
        if rate == KOKORO_RATE {
            samples = downsample(&samples, right - left);
        }
        model.decode(samples, left, start..end, &mut decoder)?;
        if end == length {
            decoder.boundary();
        }
        for word in &decoder.words[published..] {
            let delta = if published == 0 {
                word.text.clone()
            } else {
                format!(" {}", word.text)
            };
            if !emit(&delta) {
                return Err(error("Transcription cancelled"));
            }
            published += 1;
        }
    }
    Ok(decoder.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interleaves_vits_blanks_and_validates_text() {
        let vocab = HashMap::from([("k".into(), 0), ("o".into(), 22), (" ".into(), 19)]);
        assert_eq!(
            encode("OK,  OK!", &vocab).unwrap(),
            [0, 22, 0, 0, 0, 19, 0, 22, 0, 0, 0]
        );
        for bad in ["...", "é", "123", &"o".repeat(241)] {
            assert!(encode(bad, &vocab).is_err());
        }
    }

    #[test]
    fn xlsr_validates_language_and_unicode_labels() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let vocab = path.join("vocab.json");
        let mut tokens = json!({"<pad>":0,"<s>":1,"</s>":2,"<unk>":3,"|":4,"ñ":5});
        for id in 6..41u32 {
            tokens[char::from_u32(0x100 + id).unwrap().to_string()] = json!(id);
        }
        fs::write(&vocab, tokens.to_string()).unwrap();
        assert!(ctc_labels(path, "es").is_err());
        fs::write(path.join("export_manifest.json"), r#"{"language":"es"}"#).unwrap();
        assert_eq!(ctc_labels(path, "es").unwrap()[5], "ñ");
        assert!(ctc_labels(path, "fr").is_err());
        assert!(ctc_labels(path, "en").is_err());
        for invalid in [0, 41] {
            tokens["ñ"] = json!(invalid);
            fs::write(&vocab, tokens.to_string()).unwrap();
            assert!(ctc_labels(path, "es").is_err());
        }
    }

    #[test]
    fn ctc_repeats_and_word_times() {
        let mut decoder = Decoder::default();
        for (frame, (id, label)) in [
            (8, "O"),
            (8, "O"),
            (0, "<pad>"),
            (8, "O"),
            (4, "|"),
            (4, "|"),
            (26, "K"),
        ]
        .into_iter()
        .enumerate()
        {
            decoder.emit(id, label, frame * STRIDE);
        }
        let result = decoder.finish();
        assert_eq!(result["text"], "OO K");
        assert_eq!(
            result["segments"],
            json!([
                {"text":"OO","start":0.0,"end":0.085},
                {"text":"K","start":0.12,"end":0.145}
            ])
        );
        assert_eq!(
            Decoder::default().finish(),
            json!({"text":"","segments":[]})
        );
    }

    #[test]
    fn stream_windows_reject_invalid_values_before_model_loading() {
        for seconds in [json!(0), json!(13), json!(0.5), json!(null), json!("2")] {
            let result = execute(
                "transcribe",
                &json!({
                    "modelPath":"missing", "audioPath":"missing", "windowSeconds":seconds
                }),
                |_| true,
            );
            assert!(result.unwrap_err().to_string().contains("windowSeconds"));
        }
        assert!(PcmTranscriber::open(Path::new("missing"), 0, Default::default()).is_err());
    }

    #[test]
    #[ignore = "requires sdks/models/audio/fetch.py and ORT_DYLIB_PATH"]
    fn pcm_stream_matches_windowed_file_including_the_final_word() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/parity/audio");
        let path = root.join("jfk.wav");
        let model = root.join("asr");
        let options = local_intelligence::onnx::SessionOptions::from(Some(1));
        let mut live = PcmTranscriber::open(&model, 3, options).unwrap();
        let mut wav = WavReader::open(&path).unwrap();
        let samples = wav
            .samples::<i16>()
            .collect::<hound::Result<Vec<_>>>()
            .unwrap();
        let mut words = vec![];
        for chunk in samples.chunks(1407) {
            words.extend(live.push(chunk).unwrap());
        }
        assert!(!words.is_empty());
        words.extend(live.finish().unwrap());
        let request = json!({"op":"transcribe","audioPath":path,"modelPath":model,
            "windowSeconds":3,"intraOpNumThreads":1});
        let mut text = String::new();
        let result: Value = serde_json::from_str(
            &crate::dispatch(request.to_string(), |s| {
                text.push_str(s);
                true
            })
            .unwrap(),
        )
        .unwrap();
        assert_eq!(json!(words), result["segments"]);
        assert_eq!(text, result["text"]);
        let err = crate::dispatch(request.to_string(), |_| false).unwrap_err();
        assert!(err.to_string().contains("cancelled"));
    }

    #[test]
    fn rejects_missing_fields_and_unsupported_languages() {
        assert!(execute("transcribe", &json!({"modelPath":"asr"}), |_| true).is_err());
        assert!(execute("speech", &json!({"language":"es"}), |_| true)
            .unwrap_err()
            .to_string()
            .contains("English"));
    }

    #[test]
    fn kokoro_rejects_unlisted_voices() {
        let request =
            json!({"modelPath":".","text":"Hello","outputPath":"unused","voice":"../other"});
        assert!(execute("speech", &request, |_| true)
            .unwrap_err()
            .to_string()
            .contains("Unknown Kokoro voice"));
    }

    #[test]
    fn converts_kokoro_rate_without_aliasing_high_frequencies() {
        let steady = downsample(&[0.5; 240], 160);
        assert!(steady.iter().all(|v| (v - 0.5).abs() < 0.0001));
        let high: Vec<_> = (0..240)
            .map(|i| (i as f32 * std::f32::consts::PI * 10. / 12.).sin())
            .collect();
        let filtered = downsample(&high, 160);
        assert!(filtered[16..144].iter().all(|v| v.abs() < 0.01));
    }

    #[test]
    #[ignore = "requires sdks/models/audio/fetch.py and ORT_DYLIB_PATH"]
    fn real_audio() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/parity/audio");
        let path =
            std::env::temp_dir().join(format!("local-intelligence-{}.wav", std::process::id()));
        let request = json!({
            "op":"speech", "text":"Please open the front door.", "intraOpNumThreads":1,
            "modelPath":root.join("kokoro-82m-v1-int8"), "outputPath":path
        });
        let result: Value =
            serde_json::from_str(&crate::execute(request.to_string()).unwrap()).unwrap();
        let mut wav = WavReader::open(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(
            wav.spec(),
            WavSpec {
                sample_rate: KOKORO_RATE,
                ..WAV
            }
        );
        assert!(wav.duration() > 8000);
        assert!(
            (result["duration"].as_f64().unwrap() - wav.duration() as f64 / KOKORO_RATE as f64)
                .abs()
                < 1e-6
        );
        assert!(wav
            .samples::<i16>()
            .any(|s| s.unwrap().unsigned_abs() > 500));
        let request = json!({
            "op":"transcribe", "audioPath":root.join("jfk.wav"), "modelPath":root.join("asr"),
            "intraOpNumThreads":1
        });
        let result: Value =
            serde_json::from_str(&crate::execute(request.to_string()).unwrap()).unwrap();
        assert!(result["text"].as_str().unwrap().contains("YOUR COUNTRY"));
        let segments = result["segments"].as_array().unwrap();
        assert!(segments.len() >= 12);
        let mut previous = 0.;
        for segment in segments {
            let start = segment["start"].as_f64().unwrap();
            let end = segment["end"].as_f64().unwrap();
            assert!(start >= previous && end > start && end <= 11.);
            previous = end;
        }
    }
}
