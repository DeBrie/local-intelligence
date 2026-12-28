"""Offline streaming and spoken-turn tests for an installed full Python SDK."""
import json
from pathlib import Path
import tempfile
import wave

from local_intelligence_sdk import PcmTranscriber, execute, stream


ROOT = Path(__file__).resolve().parents[2] / "dist/parity"
MODELS = ROOT / "defaults"


def call(op, **fields):
    return json.loads(execute(json.dumps(dict(op=op, modelRoot=str(MODELS), **fields))))


def rejects(action, message):
    try:
        action()
    except ValueError as exc:
        assert message.lower() in str(exc).lower(), exc
    else:
        raise AssertionError(f"Expected {message}")


def main():
    profile = call("model.prepare", profile="voice", mode="plan")
    assert [item["operation"] for item in profile] == ["transcribe", "chat", "speech"]
    clip = str(ROOT / "audio/jfk.wav")
    path = str(MODELS / profile[0]["id"])
    live = PcmTranscriber(path, window_seconds=2)
    rejects(lambda: live.push(b"\x00"), "complete PCM16")
    words = []
    with wave.open(clip, "rb") as wav:
        assert (wav.getframerate(), wav.getnchannels(), wav.getsampwidth()) == (16000, 1, 2)
        while pcm := wav.readframes(1152):
            words.extend(live.push(pcm))
    assert words and "YOUR" in [w[0] for w in words]
    words.extend(live.finish())
    rejects(live.finish, "closed")
    rejects(lambda: live.push(b""), "closed")

    request = json.dumps(dict(op="transcribe", audioPath=clip, modelPath=path, windowSeconds=2))
    parts = []
    result = json.loads(stream(request, lambda part: parts.append(part) or True))
    assert len(parts) > 1 and "".join(parts) == result["text"]
    assert result["segments"] == [dict(text=t, start=a, end=b) for t, a, b in words]
    rejects(lambda: stream(request, lambda _: False), "cancelled")

    with tempfile.TemporaryDirectory() as folder:
        source = str(Path(folder) / "question.wav")
        output = Path(folder) / "answer.wav"
        call("speech", text="What is the capital of France?", outputPath=source)
        turn = dict(op="voice.turn", audioPath=source, outputPath=str(output),
                    modelRoot=str(MODELS), maxTokens=8)
        rejects(lambda: stream(json.dumps(turn), lambda _: False), "cancelled")
        assert not output.exists()
        parts = []
        result = json.loads(stream(json.dumps(turn), lambda part: parts.append(part) or True))
        assert "FRANCE" in result["transcript"]["text"]
        assert "".join(parts) == result["reply"] and "Paris" in result["reply"]
        with wave.open(str(output), "rb") as wav:
            assert wav.getframerate() == result["audio"]["sampleRate"] == 24000
            assert wav.getnframes() > 0
        rejects(lambda: execute(json.dumps(turn)), "new outputPath")
        answer = call("voice.turn", transcript=result["transcript"]["text"],
                      outputPath=str(Path(folder) / "spoken.wav"), maxTokens=8)
        assert answer["reply"] == result["reply"]


if __name__ == "__main__":
    main()
