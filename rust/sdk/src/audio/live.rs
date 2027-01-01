//! One local Wav2Vec2 session per incoming PCM stream.
use super::{error, AcousticModel, Decoder, Path, Result, Word, FIELD, RATE};

/// Incremental mono 16 kHz PCM16 transcription. Push arbitrary chunks and call
/// finish once to flush the final word. Drop the stream to cancel.
pub struct PcmTranscriber {
    model: AcousticModel,
    decoder: Decoder,
    samples: Vec<f32>,
    start: usize,
    window: usize,
}

impl PcmTranscriber {
    /// Open an installed Wav2Vec2 directory with a 1–12 second inference window.
    pub fn open(
        dir: &Path,
        window_seconds: usize,
        options: local_intelligence::onnx::SessionOptions,
    ) -> Result<Self> {
        if !(1..=12).contains(&window_seconds) {
            return Err(error("Expected window_seconds in 1..=12"));
        }
        let _guard = crate::models::inference_guard("transcribe")?;
        Ok(Self {
            model: AcousticModel::open(dir, "en", options)?,
            decoder: Decoder::default(),
            samples: Vec::new(),
            start: 0,
            window: window_seconds * RATE,
        })
    }

    fn decode(&mut self, length: usize) -> Result<()> {
        let left = self.start.saturating_sub(RATE);
        self.model.decode(
            self.samples.clone(),
            left,
            self.start..self.start + length,
            &mut self.decoder,
        )?;
        self.start += length;
        let discard = self.start.saturating_sub(RATE) - left;
        self.samples.drain(..discard);
        Ok(())
    }

    /// Return only newly committed words. Keep one second of context on each
    /// side so chunk boundaries cannot change the decoded frame sequence.
    pub fn push(&mut self, mut input: &[i16]) -> Result<Vec<Word>> {
        while !input.is_empty() {
            let need = self.window + RATE + self.start.min(RATE) - self.samples.len();
            let (part, rest) = input.split_at(input.len().min(need));
            self.samples
                .extend(part.iter().map(|&x| x as f32 / 32768.0));
            input = rest;
            if part.len() == need {
                self.decode(self.window)?;
            }
        }
        Ok(std::mem::take(&mut self.decoder.words))
    }

    /// Flush the remaining context, including a final word without a boundary.
    pub fn finish(mut self) -> Result<Vec<Word>> {
        if self.samples.len() < FIELD {
            return Err(error("Expected at least 25 ms of PCM16 audio"));
        }
        let remaining = self.samples.len() - self.start.min(RATE);
        // Match file decoding even when the last window has < 1s of lookahead.
        if remaining > self.window {
            self.decode(self.window)?;
        }
        self.decode(self.samples.len() - self.start.min(RATE))?;
        self.decoder.boundary();
        Ok(self.decoder.words)
    }
}
