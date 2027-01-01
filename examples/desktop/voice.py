"""Hands-free conversation with a local microphone and speaker."""

import json
from contextlib import ExitStack

from local_intelligence_sdk import VoiceSession
from PySide6.QtCore import QTimer
from PySide6.QtGui import QTextCursor
from PySide6.QtWidgets import QPlainTextEdit, QProgressBar
from ui import ROOT, Window, button, label, launch, row

try:
    import sounddevice
    from sounddevice import PortAudioError
except (ImportError, OSError):
    sounddevice = None
    PortAudioError = OSError


class Audio:
    def __init__(self, devices):
        with ExitStack() as stack:
            self.session = VoiceSession(ROOT, max_tokens=48)
            stack.callback(self.session.shutdown)
            self.speaker = devices.RawOutputStream(
                samplerate=24000,
                channels=1,
                dtype="int16",
                blocksize=480,
                latency="low",
                callback=self.play,
            )
            stack.callback(self.speaker.close)
            self.mic = devices.RawInputStream(
                samplerate=16000,
                channels=1,
                dtype="int16",
                blocksize=320,
                latency="low",
            )
            stack.callback(self.mic.close)
            self.speaker.start()
            self.mic.start()
            self.resources = stack.pop_all()

    def play(self, buffer, frames, timing, status):
        buffer[:] = self.session.read_audio(frames).ljust(frames * 2, b"\0")

    def flush(self):
        self.speaker.abort()
        self.speaker.start()

    def interrupt(self):
        self.session.interrupt()
        self.flush()

    def poll(self):
        if not self.mic.active or not self.speaker.active:
            raise RuntimeError("Audio device disconnected")
        peak = 0
        # Bound work per tick so a slow device cannot starve the controls.
        for _ in range(min(10, self.mic.read_available // 320)):
            audio, overflow = self.mic.read(320)
            if overflow:
                raise RuntimeError(
                    "Microphone overflow. Close busy applications and restart listening."
                )
            block = bytes(audio)
            peak = max(peak, max(map(abs, memoryview(block).cast("h"))))
            if self.session.feed(block):
                self.flush()
        return peak, json.loads(self.session.events())

    def close(self):
        self.resources.close()


class Voice(Window):
    def __init__(self):
        super().__init__(
            "Offline Voice Assistant",
            "Conversation",
            "Use headphones to prevent feedback. Speak in English, then pause. Speak again to interrupt.",
        )
        self.audio = None
        self.timer = QTimer(self)
        self.timer.timeout.connect(self.tick)
        self.level = QProgressBar()
        self.level.setRange(0, 32768)
        self.level.setTextVisible(False)
        self.level.setAccessibleName("Microphone level")
        self.level.setStyleSheet(
            "QProgressBar {background:#d6dfd6; border:none; height:8px;} "
            "QProgressBar::chunk {background:#bd4017;}"
        )
        self.body.addLayout(row(label("INPUT LEVEL", "tag"), self.level))
        self.log = QPlainTextEdit(readOnly=True)
        self.log.setPlaceholderText(
            "Your transcript and the assistant’s replies stay in this window. "
            "Ending a session clears the conversation."
        )
        self.body.addWidget(self.log)
        self.toggle = button("Start listening", self.switch, True)
        self.cancel = button("Interrupt", self.interrupt)
        self.cancel.setDisabled(True)
        self.body.addLayout(row(self.toggle, self.cancel))
        self.status.setText("Microphone off")

    def switch(self):
        if self.audio:
            self.stop()
            return
        try:
            if sounddevice is None:
                raise OSError("Install sounddevice and PortAudio.")

            self.audio = Audio(sounddevice)
        except (ValueError, RuntimeError, OSError, PortAudioError) as error:
            self.status.setText(
                f"Check the voice models, audio devices and permissions. {error}"
            )
            return
        self.toggle.setText("End session")
        self.cancel.setEnabled(True)
        self.status.setText("Microphone on   /   Listening")
        self.timer.start(10)

    def interrupt(self):
        try:
            self.audio.interrupt()
            self.status.setText("Microphone on   /   Interrupted")
        except (ValueError, RuntimeError, OSError, PortAudioError) as error:
            self.stop(str(error))

    def tick(self):
        try:
            peak, events = self.audio.poll()
            self.level.setValue(max(peak, int(self.level.value() * 0.9)))
            for event in events:
                self.display(event["type"], event["data"])
        except (ValueError, RuntimeError, OSError, PortAudioError) as error:
            self.stop(str(error))

    def display(self, kind, data):
        states = {
            "speech_start": "Speech detected",
            "speech_end": "Transcribing",
            "transcript": "Thinking",
            "audio": "Speaking",
            "done": "Listening",
            "interrupted": "Interrupted",
        }
        if kind == "error":
            raise RuntimeError(str(data))
        if kind in states:
            self.status.setText("Microphone on   /   " + states[kind])
        if kind == "transcript":
            self.log.appendPlainText(f"You   /   {data['text']}\n\nAssistant   /   ")
        elif kind == "delta":
            self.log.moveCursor(QTextCursor.End)
            self.log.insertPlainText(data)
        elif kind in ("done", "interrupted"):
            self.log.appendPlainText("")

    def stop(self, reason=""):
        self.timer.stop()
        if self.audio:
            self.audio.close()
            self.audio = None
        self.toggle.setText("Start listening")
        self.cancel.setDisabled(True)
        self.level.reset()
        self.log.clear()
        self.status.setText(f"Microphone off   /   {reason or 'Session cleared'}")

    def closeEvent(self, event):
        self.stop()
        super().closeEvent(event)


if __name__ == "__main__":
    launch(Voice)
