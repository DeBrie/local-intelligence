//! Anonymous, file-local clustering of non-overlapping ECAPA windows.
use super::{error, session, Result, Tensor, WavReader, RATE, WAV};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

const WINDOW: usize = RATE * 3 / 2;

#[derive(Serialize)]
struct Turn {
    start: f64,
    end: f64,
    speaker: Option<usize>,
}

fn unit(values: &[f32]) -> Result<Vec<f32>> {
    let norm = values.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !norm.is_finite() || norm <= f32::EPSILON {
        return Err(error("Invalid speaker embedding"));
    }
    Ok(values.iter().map(|x| x / norm).collect())
}

// Keep a sum of unit vectors per cluster. IDs start at one. Once the
// budget is full, an unmatched voice remains unassigned.
fn assign(
    groups: &mut Vec<Vec<f32>>,
    features: &[f32],
    threshold: f32,
    limit: usize,
) -> Result<Option<usize>> {
    let voice = unit(features)?;
    let mut best = None;
    let mut highest = threshold;
    for (i, group) in groups.iter().enumerate() {
        let cosine = unit(group)?
            .iter()
            .zip(&voice)
            .map(|(x, y)| x * y)
            .sum::<f32>();
        if cosine >= highest {
            highest = cosine;
            best = Some(i);
        }
    }
    if let Some(i) = best {
        for (sum, x) in groups[i].iter_mut().zip(voice) {
            *sum += x;
        }
        Ok(Some(i + 1))
    } else if groups.len() < limit {
        groups.push(voice);
        Ok(Some(groups.len()))
    } else {
        Ok(None)
    }
}

fn append(turns: &mut Vec<Turn>, start: usize, end: usize, speaker: Option<usize>) {
    let start = start as f64 / RATE as f64;
    let end = end as f64 / RATE as f64;
    if let Some(last) = turns.last_mut() {
        if speaker.is_some() && last.speaker == speaker && last.end == start {
            last.end = end;
            return;
        }
    }
    turns.push(Turn {
        start,
        end,
        speaker,
    });
}

pub(super) fn run(
    dir: &Path,
    path: &str,
    request: &Value,
    options: local_intelligence::onnx::SessionOptions,
) -> Result<Value> {
    let limit = request
        .get("maxSpeakers")
        .map_or(Some(8), Value::as_u64)
        .filter(|n| (1..=32).contains(n))
        .ok_or_else(|| error("Expected maxSpeakers in 1..=32"))?;
    let threshold = request
        .get("minSimilarity")
        .map_or(Some(0.35), Value::as_f64)
        .filter(|n| (0.0..=1.0).contains(n))
        .ok_or_else(|| error("Expected minSimilarity in [0,1]"))?;
    let mut wav = WavReader::open(path).map_err(error)?;
    let length = wav.duration() as usize;
    if wav.spec() != WAV || length < RATE / 2 {
        return Err(error(
            "Expected a mono 16 kHz PCM16 WAV of at least 0.5 seconds",
        ));
    }
    let mut model = session(&dir.join("ecapa.onnx"), options)?;
    let mut groups = Vec::new();
    let mut turns = Vec::new();
    let mut samples = wav.samples::<i16>();
    for start in (0..length).step_by(WINDOW) {
        let count = (length - start).min(WINDOW);
        let mut clip = samples
            .by_ref()
            .take(count)
            .map(|v| v.map(|x| x as f32 / 32768.))
            .collect::<hound::Result<Vec<_>>>()
            .map_err(error)?;
        if clip.len() != count {
            return Err(error("Incomplete speaker window"));
        }
        // Exclude nearly silent windows. Noise can still pass this gate.
        if clip.iter().map(|x| x * x).sum::<f32>() < count as f32 * 0.00001 {
            continue;
        }
        if count < RATE / 2 {
            append(&mut turns, start, start + count, None);
            continue;
        }
        clip.resize(WINDOW, 0.);
        let out = model.run(ort::inputs![
            "wav" => Tensor::from_array(([1,WINDOW],clip)).map_err(error)?,
            "lens" => Tensor::from_array(([1usize],vec![count as f32/WINDOW as f32])).map_err(error)?
        ]).map_err(error)?;
        let (shape, vector) = out
            .get("emb")
            .ok_or_else(|| error("Expected speaker embedding"))?
            .try_extract_tensor::<f32>()
            .map_err(error)?;
        if &shape[..] != [1, 1, 192] {
            return Err(error("Expected ECAPA output [1,1,192]"));
        }
        let speaker = assign(&mut groups, vector, threshold as f32, limit as usize)?;
        append(&mut turns, start, start + count, speaker);
    }
    serde_json::to_value(turns).map_err(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires LI_ECAPA_DIR, dist/parity/audio/jfk.wav and ORT_DYLIB_PATH"]
    fn ecapa_infers_full_and_padded_windows() {
        use sha2::{Digest, Sha256};
        let model = std::path::PathBuf::from(
            std::env::var_os("LI_ECAPA_DIR")
                .expect("Set LI_ECAPA_DIR as described in sdks/models/audio/README.md"),
        );
        let mut graph = std::fs::File::open(model.join("ecapa.onnx")).unwrap();
        let mut hash = Sha256::new();
        std::io::copy(&mut graph, &mut hash).unwrap();
        assert_eq!(
            format!("{:x}", hash.finalize()),
            "880b8a42812266d562950b6890722056c38d0eaacfa8d629ebd3b50ca5ff9222"
        );
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/parity/audio/jfk.wav");
        let mut wav = WavReader::open(source).unwrap();
        assert_eq!(wav.spec(), WAV);
        let voice = wav
            .samples::<i16>()
            .take(WINDOW)
            .collect::<hound::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(voice.len(), WINDOW);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("turns.wav");
        let mut writer = hound::WavWriter::create(&path, WAV).unwrap();
        // Silence prevents adjacent turns being combined. The last second
        // needs padding for ECAPA but must retain its true end time.
        for sample in voice
            .iter()
            .copied()
            .chain(std::iter::repeat_n(0, WINDOW))
            .chain(voice[..RATE].iter().copied())
        {
            writer.write_sample(sample).unwrap();
        }
        writer.finalize().unwrap();
        let request =
            serde_json::json!({"modelPath": model, "audioPath": path, "intraOpNumThreads": 1});
        let turns = super::super::execute("audio.diarize", &request, |_| true).unwrap();
        assert_eq!(
            turns,
            serde_json::json!([
                {"start": 0.0, "end": 1.5, "speaker": 1},
                {"start": 3.0, "end": 4.0, "speaker": 1}
            ])
        );
    }

    #[test]
    fn assigns_recurring_voices_and_abstains_at_budget() {
        let mut groups = vec![];
        for (v, expected) in [
            ([1., 0.], Some(1)),
            ([0., -2.], Some(2)),
            ([3., 0.1], Some(1)),
            ([-1., 0.], None),
        ] {
            assert_eq!(assign(&mut groups, &v, 0.5, 2).unwrap(), expected);
        }
        assert!(assign(&mut groups, &[0., 0.], 0.5, 2).is_err());
        assert!(unit(&[f32::NAN]).is_err());
    }
    #[test]
    fn coalesces_only_adjacent_known_windows() {
        let mut turns = vec![];
        for (i, id) in [
            (0, Some(1)),
            (1, Some(1)),
            (3, Some(1)),
            (4, None),
            (5, None),
        ] {
            append(&mut turns, i * WINDOW, (i + 1) * WINDOW, id);
        }
        assert_eq!(turns.len(), 4);
        assert_eq!(turns[0].end, 3.0);
        assert_eq!(turns[1].start, 4.5);
    }
}
