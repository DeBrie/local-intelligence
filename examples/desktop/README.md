# Local Intelligence desktop examples

Run one app from its ZIP or use all three from this directory. Each download contains an editable Python entry point, the shared window code, this guide and the project licence. No server, API key, model weights or packaged executable is included.

## Prepare a local environment

Use Python 3.12, stable Rust and the native build tools on Apple silicon macOS or Linux x64. Install Python and model dependencies while connected. The released 0.2.1 wheel predates encrypted indexes and VoiceSession. Build the Python binding from the [SDK checkout](https://github.com/DeBrie/local-intelligence) even if pip reports the same version.

From the directory containing the extracted Python files, run the following. If you already have the repository, skip the clone and replace `./sdk-source/rust/sdk` with the path to its `rust/sdk` directory (`../../rust/sdk` from this example directory).

```sh
python3 -m venv .venv
source .venv/bin/activate
git clone --depth 1 https://github.com/DeBrie/local-intelligence.git sdk-source
python -m pip install './sdk-source/rust/sdk[onnx]' 'PySide6-Essentials>=6.8,<7'
```

Run the commands below from the same directory. The working directory determines where the apps look for `models/`. Use an app-owned location. Only explicit setup and Studio’s Download action need model network access. Run `local-intelligence doctor` to check engine availability.

## Private Document Assistant

```sh
python documents.py
```

Choose **Try sample**, read both pages, confirm review and build the encrypted index. Ask “What is the renewal fee?” and check the £450 quote on page 2. Try “What is the cancellation fee?” for an abstention. The sample is already masked and needs no models.

For your own trusted PDF, DOCX, image or text file, run `local-intelligence setup documents --root ./models` (about 153 MB, including MiniLM, which this example does not need). Choose **Open document**. The SDK reads text or uses OCR on images and PDF pages without text. Check the masks manually, correct any mistakes and review each page before indexing. Editing invalidates search until you rebuild.

The app indexes one reviewed document at a time under an opaque ID. It searches an encrypted temporary snapshot with a random in-memory key. Normal close removes the temporary directory. A crash may leave encrypted files behind. Originals remain unchanged. The demo cannot reopen a previous session. For persistent use, store a separate key in the OS keychain. [Review the limits](https://github.com/DeBrie/local-intelligence/blob/main/rust/retrieval/README.md#encrypted-indexes) before adapting it.

## Offline Voice Assistant

```sh
python -m pip install 'sounddevice>=0.5,<1'
local-intelligence setup voice --root ./models
python voice.py
```

The three models total about 329 MB. Linux also needs the system PortAudio library. Use headphones and a quiet room. Grant microphone permission to your host when prompted. Select **Start listening**, ask “What is the capital of France?” and pause for a second. Interrupt the reply by speaking again or pressing **Interrupt**. **End session** stops both streams and clears the conversation.

The default devices must accept 16 kHz mono input and 24 kHz mono output. The SDK detects speech, transcribes English, maintains chat history and synthesises speech. This host has no echo cancellation. Noise and playback can trigger false turns. [Voice session contract](https://github.com/DeBrie/local-intelligence/blob/main/sdks/models/audio/README.md#hands-free-conversation)

## Local AI Studio

```sh
python studio.py
```

Select a model under **Models**. Download and verify SmolLM2 for chat and MobileNet for photo labels. Unload releases memory while keeping the files. Disconnect, ask a follow-up question, classify a local photo and run **Benchmark**. The app times five complete chat requests after a warmup. Its prompt and token cap differ from the public benchmark. Compare runs using the same machine and settings.

## Adapt and test

Start with `ui.call` for JSON requests or `Audio` for the microphone and speaker boundary. Keep blocking operations off the UI thread. Model output can be incorrect. Review quotes and transcripts before using them.

On macOS 26.6.1 arm64, the apps ran with Python 3.12.8, PySide6 Essentials 6.12.1 and ONNX Runtime 1.32.0. Offscreen checks used the SDK test scan and dog photo, a synthetic email, the two-page sample and the voice profile. A synthesised English question passed through speech detection, transcription, chat and synthesis with simulated device streams. The second turn was interrupted. Manual checks with a real microphone and speaker, and a Linux run, remain open.

In a full checkout with the dependencies installed, run `QT_QPA_PLATFORM=offscreen python -m unittest discover -s examples/desktop` from the repository root. See [SDK tests](https://github.com/DeBrie/local-intelligence/blob/main/sdks/tests/README.md) for model fixtures and hardware checks.
