//! Hands-free English conversations. The capture thread only runs endpoint
//! detection. A serial background worker owns each ASR, chat and speech turn.
use super::{
    error, json, kokoro, pcm16,
    vad::{Event, Vad},
    PcmTranscriber, Result, SdkError, Value, KOKORO_RATE, RATE, VOICES,
};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
};

#[derive(Default)]
struct State {
    vad: Vad,
    turn: u64,
    pending: Option<Vec<i16>>,
    busy: bool,
    paused: bool,
    closed: bool,
    history: VecDeque<Value>,
    events: VecDeque<Value>,
    playback: VecDeque<i16>,
}

impl State {
    fn notify(&mut self, kind: &str, data: Value) {
        if self.events.len() == 256 {
            self.events.pop_front();
        }
        self.events
            .push_back(json!({"type":kind,"turn":self.turn,"data":data}));
    }

    fn interrupt(&mut self) {
        if self.busy || !self.playback.is_empty() {
            self.notify("interrupted", Value::Null);
        }
        self.turn += 1;
        self.pending = None;
        self.busy = false;
        self.playback.clear();
    }
}

type Shared = Arc<(Mutex<State>, Condvar)>;

/// Feed echo-cancelled 16 kHz PCM16 input and pull 24 kHz PCM16 reply audio.
/// Input and output are mono little-endian bytes. Drop or shutdown to stop.
#[cfg_attr(feature = "mobile", derive(uniffi::Object))]
pub struct VoiceSession {
    shared: Shared,
}

#[cfg_attr(feature = "mobile", uniffi::export)]
impl VoiceSession {
    #[cfg_attr(feature = "mobile", uniffi::constructor)]
    pub fn new(
        model_root: String,
        voice: String,
        max_tokens: u32,
    ) -> std::result::Result<Arc<Self>, SdkError> {
        if !VOICES.contains(&voice.as_str()) || !(1..=128).contains(&max_tokens) {
            return Err(error("Expected a Kokoro voice and 1–128 reply tokens"));
        }
        let root = PathBuf::from(model_root).canonicalize().map_err(error)?;
        for (op, graph) in [
            ("chat", "model_quantized.onnx"),
            ("transcribe", "model_quantized.onnx"),
            ("speech", "model.onnx"),
        ] {
            if !directory(&root, op).join(graph).is_file() {
                return Err(error(
                    "Install the voice profile before starting a conversation",
                ));
            }
        }
        let shared = Arc::new((Mutex::new(State::default()), Condvar::new()));
        let worker = shared.clone();
        std::thread::Builder::new()
            .name("local-voice".into())
            .spawn(move || run(worker, &root, &voice, max_tokens))
            .map_err(error)?;
        Ok(Arc::new(Self { shared }))
    }

    /// Returns true at speech onset. Immediately flush the host playback buffer.
    pub fn feed(&self, pcm: Vec<u8>) -> std::result::Result<bool, SdkError> {
        if !pcm.len().is_multiple_of(2) || pcm.len() > RATE * 2 {
            return Err(error("Feed up to one second of complete PCM16 samples"));
        }
        let mut state = self.shared.0.lock().unwrap();
        if state.closed {
            return Err(error("Voice session closed"));
        }
        let mut started = false;
        for chunk in pcm.chunks_exact(2) {
            match state.vad.push(i16::from_le_bytes([chunk[0], chunk[1]])) {
                Some(Event::Start) => {
                    state.interrupt();
                    state.notify("speech_start", Value::Null);
                    started = true;
                }
                Some(Event::End(samples)) => {
                    state.pending = Some(samples);
                    state.busy = true;
                    state.notify("speech_end", Value::Null);
                    self.shared.1.notify_one();
                }
                None => (),
            }
        }
        Ok(started)
    }

    /// Drain up to one second of ready output without blocking on the model.
    pub fn read_audio(&self, frames: u32) -> Vec<u8> {
        let mut state = self.shared.0.lock().unwrap();
        if state.paused {
            return vec![];
        }
        let count = state.playback.len().min(frames.min(KOKORO_RATE) as usize);
        state
            .playback
            .drain(..count)
            .flat_map(i16::to_le_bytes)
            .collect()
    }

    /// Drain text and state notifications as an ordered JSON array.
    pub fn events(&self) -> String {
        let events = std::mem::take(&mut self.shared.0.lock().unwrap().events);
        json!(events).to_string()
    }

    pub fn pause(&self) {
        self.shared.0.lock().unwrap().paused = true;
    }
    pub fn resume(&self) {
        self.shared.0.lock().unwrap().paused = false;
    }

    /// Stop the current turn while preserving previously completed history.
    pub fn interrupt(&self) {
        let mut state = self.shared.0.lock().unwrap();
        state.interrupt();
        state.vad = Vad::default();
    }

    /// End capture, discard all queues and history, and signal the worker to exit.
    pub fn shutdown(&self) {
        let mut state = self.shared.0.lock().unwrap();
        *state = State {
            closed: true,
            turn: state.turn + 1,
            ..State::default()
        };
        self.shared.1.notify_one();
    }
}

impl Drop for VoiceSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn directory(root: &Path, op: &str) -> PathBuf {
    root.join(crate::models::default_directory(op).expect("voice profile operation"))
}

fn run(shared: Shared, root: &Path, voice: &str, max_tokens: u32) {
    loop {
        let (turn, samples, history) = {
            let mut state = shared.0.lock().unwrap();
            while state.pending.is_none() && !state.closed {
                state = shared.1.wait(state).unwrap();
            }
            if state.closed {
                return;
            }
            (
                state.turn,
                state.pending.take().unwrap(),
                state.history.clone(),
            )
        };
        let result = answer(&shared, turn, samples, history, root, voice, max_tokens);
        let mut state = shared.0.lock().unwrap();
        if state.turn != turn {
            continue;
        }
        state.busy = false;
        match result {
            Ok((transcript, reply)) => {
                state
                    .history
                    .push_back(json!({"role":"user","content":transcript}));
                state
                    .history
                    .push_back(json!({"role":"assistant","content":reply}));
                while state.history.len() > 8 {
                    state.history.pop_front();
                }
                state.notify("done", json!(reply));
            }
            Err(e) => {
                state.playback.clear();
                state.notify("error", json!(e.to_string()));
            }
        }
    }
}

fn answer(
    shared: &Shared,
    turn: u64,
    samples: Vec<i16>,
    mut history: VecDeque<Value>,
    root: &Path,
    voice: &str,
    max_tokens: u32,
) -> Result<(String, String)> {
    let _guard = crate::models::inference_guard("transcribe")?;
    let current = || shared.0.lock().unwrap().turn == turn;
    let cancelled = || error("Voice turn cancelled");
    let mut asr = PcmTranscriber::open(&directory(root, "transcribe"), 3, Default::default())?;
    let mut words = Vec::new();
    for part in samples.chunks(RATE) {
        if !current() {
            return Err(cancelled());
        }
        words.extend(asr.push(part)?);
    }
    words.extend(asr.finish()?);
    let transcript = words
        .into_iter()
        .map(|word| word.text)
        .collect::<Vec<_>>()
        .join(" ");
    if transcript.is_empty() {
        return Err(error("No speech detected"));
    }
    {
        let mut state = shared.0.lock().unwrap();
        if state.turn != turn {
            return Err(cancelled());
        }
        state.notify(
            "transcript",
            json!({"text":transcript,"previousTurns":history.len()/2}),
        );
    }
    history.push_back(json!({"role":"user","content":transcript}));
    let request =
        json!({"messages":history,"modelPath":directory(root,"chat"),"maxTokens":max_tokens});
    let speak = |text: &str| {
        if !current() {
            return Err(cancelled());
        }
        if !text.contains(|c: char| c.is_alphanumeric()) {
            return Ok(());
        }
        kokoro(
            &directory(root, "speech"),
            text.trim(),
            voice,
            Default::default(),
            |shape, samples| {
                let pcm = pcm16(shape, samples)?.collect::<Vec<_>>();
                let mut state = shared.0.lock().unwrap();
                if state.turn != turn {
                    return Err(cancelled());
                }
                if state.playback.len() + pcm.len() > 60 * KOKORO_RATE as usize {
                    return Err(error("Voice playback queue full"));
                }
                state.notify(
                    "audio",
                    json!({"frames":pcm.len(),"sampleRate":KOKORO_RATE}),
                );
                state.playback.extend(pcm);
                Ok(())
            },
        )
    };
    let mut sentence = String::new();
    let mut failure = None;
    let result = crate::portable_chat::completion(&request, |delta| {
        {
            let mut state = shared.0.lock().unwrap();
            if state.turn != turn {
                return false;
            }
            state.notify("delta", json!(delta));
        }
        sentence.push_str(delta);
        if sentence.trim_end().ends_with(['.', '?', '!'])
            || (sentence.len() >= 120 && delta.starts_with(char::is_whitespace))
        {
            if let Err(e) = speak(&sentence) {
                failure = Some(e);
                return false;
            }
            sentence.clear();
        }
        current()
    });
    if let Some(e) = failure {
        return Err(e);
    }
    let result = result?;
    let reply = result["text"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| error("Empty voice reply"))?;
    speak(&sentence)?;
    Ok((transcript, reply.into()))
}

#[cfg(feature = "python")]
#[pyo3::pyclass(name = "VoiceSession")]
pub(crate) struct PyVoiceSession(Arc<VoiceSession>);

#[cfg(feature = "python")]
#[pyo3::pymethods]
impl PyVoiceSession {
    #[new]
    #[pyo3(signature=(model_root, voice="af_heart", max_tokens=48))]
    fn new(model_root: String, voice: &str, max_tokens: u32) -> pyo3::PyResult<Self> {
        VoiceSession::new(model_root, voice.into(), max_tokens)
            .map(Self)
            .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))
    }

    fn feed(&self, pcm: &[u8]) -> pyo3::PyResult<bool> {
        self.0
            .feed(pcm.to_vec())
            .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))
    }
    fn events(&self) -> String {
        self.0.events()
    }
    fn read_audio<'py>(
        &self,
        py: pyo3::Python<'py>,
        frames: u32,
    ) -> pyo3::Bound<'py, pyo3::types::PyBytes> {
        pyo3::types::PyBytes::new(py, &self.0.read_audio(frames))
    }
    fn pause(&self) {
        self.0.pause()
    }
    fn resume(&self) {
        self.0.resume()
    }
    fn interrupt(&self) {
        self.0.interrupt()
    }
    fn shutdown(&self) {
        self.0.shutdown()
    }
}
