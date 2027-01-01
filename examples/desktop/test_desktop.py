"""Offline UI and native SDK smoke checks. No devices or network required."""

import time
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

from documents import Documents
from PySide6.QtWidgets import QApplication
from studio import Studio
from voice import Audio, Voice

APP = QApplication.instance() or QApplication([])


def wait(view):
    deadline = time.monotonic() + 10
    while not view.panel.isEnabled():
        APP.processEvents()
        if time.monotonic() > deadline:
            raise TimeoutError("SDK job did not finish")
        time.sleep(0.01)


class DesktopTests(unittest.TestCase):
    def test_review(self):
        view = Documents()
        self.addCleanup(view.close)
        view.sample()
        self.assertFalse(view.approve.isEnabled())
        view.next.click()
        view.approve.click()
        view.save.click()
        wait(view)
        path = Path(view.review.location["encryptedPath"])
        self.assertNotIn(b"renewal", path.read_bytes())
        view.question.setText("What is the renewal fee?")
        view.submit.click()
        wait(view)
        self.assertIn("£450", view.answer.toPlainText())
        self.assertIn("·   2", view.answer.toPlainText())
        self.assertIn("No supporting", view.review.ask("What is the cancellation fee?"))
        view.editor.setPlainText("The renewal fee is £600.")
        self.assertFalse(view.submit.isEnabled())
        self.assertFalse(view.save.isEnabled())
        self.assertFalse(view.answer.toPlainText())
        view.approve.click()
        view.save.click()
        wait(view)
        self.assertIn("£600", view.review.ask("What is the renewal fee?"))
        view.close()
        self.assertFalse(path.exists())

    def test_studio(self):
        view = Studio()
        self.addCleanup(view.close)
        wait(view)
        self.assertIn("smollm2", view.info.text())
        view.models.setCurrentIndex(1)
        wait(view)
        self.assertIn("mobilenet", view.info.text())
        with patch("studio.chat", return_value={"text": "Paris"}) as chat:
            for question in ("Capital of France?", "Where is that?"):
                view.prompt.setText(question)
                view.send()
                wait(view)
            self.assertEqual(chat.call_args.args[0][1]["content"], "Paris")
        view.reset()
        self.assertFalse(view.history)

    @patch("voice.VoiceSession")
    def test_interrupt_and_cleanup(self, session):
        devices = Mock()
        audio = Audio(devices)
        self.addCleanup(audio.close)
        audio.mic.read_available = 320
        audio.mic.read.return_value = (bytes(640), False)
        session.return_value.events.return_value = "[]"
        session.return_value.feed.return_value = True
        self.assertEqual(audio.poll(), (0, []))
        audio.speaker.abort.assert_called_once()
        audio.interrupt()
        session.return_value.interrupt.assert_called_once()
        self.assertEqual(audio.speaker.abort.call_count, 2)
        session.return_value.read_audio.return_value = b"ab"
        out = bytearray(960)
        audio.play(out, 480, None, None)
        self.assertEqual(out, b"ab" + bytes(958))
        view = Voice()
        self.addCleanup(view.close)
        view.audio = audio
        view.display("transcript", {"text": "France"})
        view.display("delta", "Paris")
        self.assertIn("Paris", view.log.toPlainText())
        view.stop()
        self.assertFalse(view.log.toPlainText())
        audio.mic.close.assert_called_once()
        audio.speaker.close.assert_called_once()
        session.return_value.shutdown.assert_called_once()

    @patch("voice.VoiceSession")
    def test_mic_failure_closes_speaker(self, session):
        devices = Mock()
        devices.RawInputStream.side_effect = OSError("permission denied")
        with self.assertRaises(OSError):
            Audio(devices)
        devices.RawOutputStream.return_value.close.assert_called_once()
        session.return_value.shutdown.assert_called_once()
