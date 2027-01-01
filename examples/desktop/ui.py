"""Small shared shell. Only one SDK job may change the window at a time."""

import json
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from local_intelligence_sdk import execute
from PySide6.QtCore import Qt, Signal, Slot
from PySide6.QtWidgets import (
    QApplication,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

ROOT = str(Path("models").resolve())


def call(op, **fields):
    return json.loads(execute(json.dumps(dict(op=op, **fields))))


def label(text, kind=""):
    widget = QLabel(text)
    widget.setTextFormat(Qt.PlainText)
    widget.setWordWrap(True)
    widget.setObjectName(kind)
    return widget


def button(text, action, primary=False):
    widget = QPushButton(text)
    widget.clicked.connect(action)
    if primary:
        widget.setObjectName("primary")
    return widget


def row(*widgets):
    layout = QHBoxLayout()
    for widget in widgets:
        layout.addWidget(widget)
    return layout


class Window(QWidget):
    finished = Signal(object)

    def __init__(self, title, section, description):
        super().__init__()
        self.setWindowTitle(title)
        self.resize(820, 610)
        self.worker = ThreadPoolExecutor(max_workers=1)
        self.finished.connect(self.complete, Qt.QueuedConnection)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(32, 28, 32, 22)
        layout.setSpacing(12)
        layout.addWidget(
            label(f"LOCAL INTELLIGENCE     /     {section.upper()}", "tag")
        )
        layout.addWidget(label(title, "title"))
        layout.addWidget(label(description))
        self.panel = QWidget()
        self.body = QVBoxLayout(self.panel)
        self.body.setContentsMargins(0, 10, 0, 10)
        self.body.setSpacing(12)
        layout.addWidget(self.panel, 1)
        self.status = label("Ready", "status")
        self.status.setAccessibleName("Status")
        layout.addWidget(self.status)

    def run(self, message, work, show):
        if not self.panel.isEnabled():
            return
        self.panel.setDisabled(True)
        self.status.setText(message)
        self.show_result = show
        self.worker.submit(work).add_done_callback(self.finished.emit)

    @Slot(object)
    def complete(self, future):
        self.panel.setEnabled(True)
        self.status.setText("Ready")
        try:
            self.show_result(future.result())
        except (ValueError, OSError, RuntimeError) as error:
            self.status.setText(f"Could not finish. {error}")

    def closeEvent(self, event):
        if not self.panel.isEnabled():
            self.status.setText(
                "Please wait for the current operation to finish before closing."
            )
            event.ignore()
            return
        self.worker.shutdown()
        super().closeEvent(event)


STYLE = """
QWidget { color: #173c34; background: #f7f6ef; font: 15px 'Helvetica Neue', Arial; }
#title { font-size: 32px; font-weight: bold; }
#tag { color: #ac3c15; font-size: 12px; font-weight: bold; letter-spacing: 1px; }
#status { background: #e1ece3; padding: 12px; border-radius: 7px; color: #19493a; }
QPlainTextEdit, QLineEdit, QComboBox {
  background: white; border: 1px solid #b5c6bc; border-radius: 8px; padding: 10px;
  selection-background-color: #185646; selection-color: white;
}
QPushButton, QTabBar::tab { border: 1px solid #bdcbc1; border-radius: 8px;
  padding: 10px 15px; background: #ffffff; font-weight: bold; }
QPushButton:hover, QTabBar::tab:hover { background: #e1ece3; }
QPushButton#primary, QTabBar::tab:selected { background: #154e40; color: white; }
QPushButton#primary:hover { background: #236657; }
QPushButton:disabled, QPushButton#primary:disabled { background: #e4e6df; color: #65756d; }
QPushButton:focus, QLineEdit:focus, QPlainTextEdit:focus { border: 2px solid #bd4017; }
QTabBar::tab { margin: 0 6px 12px 0; }
QTabWidget::pane { border: none; }
"""


def launch(view):
    app = QApplication(sys.argv)
    app.setStyle("Fusion")
    app.setStyleSheet(STYLE)
    window = view()
    window.show()
    sys.exit(app.exec())
