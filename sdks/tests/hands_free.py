"""Exercise hands-free turns with generated local speech and no device I/O."""
import array
import json
from pathlib import Path
import tempfile
import time
import wave

from local_intelligence_sdk import VoiceSession, execute


ROOT = Path(__file__).resolve().parents[2] / "dist/parity/defaults"


def question(path, text):
    execute(json.dumps(dict(op="speech", modelRoot=str(ROOT), text=text, outputPath=str(path))))
    with wave.open(str(path), "rb") as wav:
        assert wav.getframerate() == 24000
        samples = array.array("h", wav.readframes(wav.getnframes()))
    # Downsample clean synthetic speech for this fixture only.
    return array.array("h", (samples[i * 3 // 2] for i in range(len(samples) * 2 // 3))).tobytes()


def feed(session, clip):
    starts = 0
    data = clip + bytes(24000)
    for start in range(0, len(data), 1038):
        starts += session.feed(data[start:start + 1038])
    assert starts == 1, starts


def wait(session, goal):
    events = []
    deadline = time.monotonic() + 60
    while time.monotonic() < deadline:
        events.extend(json.loads(session.events()))
        assert all(e["type"] != "error" for e in events), events
        if any(e["type"] == goal for e in events):
            return events
        time.sleep(0.01)
    raise AssertionError(events)


def main():
    with tempfile.TemporaryDirectory() as folder:
        first = question(Path(folder) / "first.wav", "What is the capital of France?")
        second = question(Path(folder) / "second.wav", "What country is it in?")
        session = VoiceSession(str(ROOT), max_tokens=20)
        try:
            assert not session.feed(bytes(32000))
            assert not json.loads(session.events())
            session.pause()
            feed(session, first)
            events = wait(session, "done")
            assert events[0]["type"] == "speech_start" and events[1]["type"] == "speech_end"
            assert events[2]["data"]["previousTurns"] == 0
            assert "FRANCE" in events[2]["data"]["text"]
            assert "".join(e["data"] for e in events if e["type"] == "delta") == events[-1]["data"]
            assert "Paris" in events[-1]["data"], events
            assert any(e["type"] == "audio" for e in events[:-1])
            assert session.read_audio(480) == b""
            session.resume()
            assert len(session.read_audio(480)) == 960
            # New speech interrupts queued playback. Interrupt the next turn
            # during generation and verify its partial text never enters history.
            feed(session, second)
            assert not session.read_audio(480)
            events = wait(session, "delta")
            assert events[0]["type"] == "interrupted", events
            assert next(e for e in events if e["type"] == "transcript")["data"]["previousTurns"] == 1
            session.interrupt()
            assert not session.read_audio(480)
            feed(session, second)
            events = wait(session, "done")
            assert events[-1]["turn"] > events[0]["turn"]
            assert next(e for e in events if e["type"] == "transcript")["data"]["previousTurns"] == 1
            assert any(session.read_audio(24000))
        finally:
            session.shutdown()
        assert not session.read_audio(480)
        try:
            session.feed(bytes(640))
        except ValueError:
            pass
        else:
            raise AssertionError("closed session accepted audio")


if __name__ == "__main__":
    main()
