"""Review one document at a time. Never persist the source or the session key."""

import secrets
from pathlib import Path
from tempfile import TemporaryDirectory

from PySide6.QtWidgets import (
    QCheckBox,
    QFileDialog,
    QLineEdit,
    QPlainTextEdit,
    QSplitter,
    QVBoxLayout,
    QWidget,
)
from ui import ROOT, Window, button, call, label, launch, row


def extract(path):
    return call("document.extract", filePath=path, modelRoot=ROOT, redactPII=True)


class Review:
    def __init__(self):
        self.folder = TemporaryDirectory()
        self.location = {
            "encryptedPath": str(Path(self.folder.name) / "session.li"),
            "keyHex": secrets.token_hex(32),
        }

    def save(self, pages):
        return call(
            "document.ingest",
            databasePath=self.location,
            reviewedPages=pages,
            id="review",
        )

    def ask(self, question):
        result = call(
            "rag.answer",
            databasePath=self.location,
            question=question,
            answerMode="strict",
        )
        if not result["answer"]:
            return "No supporting quote found. Check the wording or review the source."
        pages = [str(source["metadata"]["page"]) for source in result["sources"]]
        return result["answer"] + "\n\nSource pages   ·   " + ", ".join(pages)


class Documents(Window):
    def __init__(self):
        super().__init__(
            "Private Document Assistant",
            "Documents",
            "Review the masked text before indexing. Closing the window clears your session.",
        )
        self.review = Review()
        self.pages = []
        self.visited = set()
        self.body.addLayout(
            row(
                button("Open document", self.browse, True),
                button("Try sample", self.sample),
            )
        )
        columns = QSplitter()
        self.body.addWidget(columns, 1)
        left, right = QWidget(), QWidget()
        columns.addWidget(left)
        columns.addWidget(right)
        review, search = QVBoxLayout(left), QVBoxLayout(right)
        self.previous = button("‹ Back", lambda: self.move(-1))
        self.next = button("Next ›", lambda: self.move(1))
        self.page = label("Review", "tag")
        review.addLayout(row(self.page, self.previous, self.next))
        self.editor = QPlainTextEdit()
        self.editor.setPlaceholderText(
            "Open a PDF, DOCX, image or text file to run local OCR and masking."
        )
        self.editor.textChanged.connect(self.invalidate)
        review.addWidget(self.editor)
        self.approve = QCheckBox("I reviewed all pages for private details")
        review.addWidget(self.approve)
        self.save = button("Build encrypted index", self.index, True)
        self.approve.toggled.connect(self.save.setEnabled)
        review.addWidget(self.save)
        search.addWidget(label("ASK THIS DOCUMENT", "tag"))
        self.question = QLineEdit()
        self.question.setPlaceholderText("What is the renewal fee?")
        self.question.returnPressed.connect(self.ask)
        search.addWidget(self.question)
        self.answer = QPlainTextEdit(readOnly=True)
        self.answer.setPlaceholderText(
            "Verbatim quotes and page numbers appear here after indexing."
        )
        search.addWidget(self.answer)
        self.submit = button("Find evidence", self.ask, True)
        search.addWidget(self.submit)
        self.load({"pages": [], "redactions": 0})

    def browse(self):
        path, _ = QFileDialog.getOpenFileName(
            self,
            "Open trusted document",
            "",
            "Documents (*.pdf *.docx *.txt *.png *.jpg *.jpeg)",
        )
        if path:
            self.run("Reading and masking locally…", lambda: extract(path), self.load)

    def sample(self):
        self.load(
            {
                "pages": [
                    "Service agreement\n\nContact  [REDACTED]",
                    "The renewal fee is £450.",
                ],
                "redactions": 0,
            }
        )
        self.status.setText(
            "Pre-masked sample   /   Review both pages, then build your index."
        )

    def load(self, result):
        self.pages = result["pages"]
        self.visited.clear()
        self.position = 0
        self.question.clear()
        self.editor.setEnabled(bool(self.pages))
        self.invalidate()
        self.display()
        self.status.setText(
            f"{result['redactions']} masked spans   /   Check every page for missed text."
            if self.pages
            else "Open a trusted file or try the two-page sample."
        )

    def display(self):
        i = self.position
        count = len(self.pages)
        self.page.setText(f"PAGE {i + 1} / {count}" if count else "REVIEW")
        self.previous.setEnabled(i > 0)
        self.next.setEnabled(i + 1 < count)
        self.editor.blockSignals(True)
        self.editor.setPlainText(self.pages[i] if count else "")
        self.editor.blockSignals(False)
        if count:
            self.visited.add(i)
        self.approve.setEnabled(bool(count) and len(self.visited) == count)

    def move(self, step):
        self.pages[self.position] = self.editor.toPlainText()
        self.position += step
        self.display()

    def invalidate(self):
        self.approve.setChecked(False)
        self.save.setEnabled(False)
        self.question.setEnabled(False)
        self.submit.setEnabled(False)
        self.answer.clear()
        self.status.setText("Review the changes and rebuild the index to search.")

    def index(self):
        self.pages[self.position] = self.editor.toPlainText()
        self.run(
            "Encrypting reviewed pages…",
            lambda: self.review.save(self.pages),
            self.ready,
        )

    def ready(self, result):
        self.status.setText(
            f"{result['pages']} pages indexed   /   Encrypted for this session"
        )
        self.submit.setEnabled(True)
        self.question.setEnabled(True)
        self.question.setFocus()

    def ask(self):
        question = self.question.text().strip()
        if question and self.submit.isEnabled():
            self.answer.clear()
            self.run(
                "Checking evidence…",
                lambda: self.review.ask(question),
                self.answer.setPlainText,
            )

    def closeEvent(self, event):
        super().closeEvent(event)
        if event.isAccepted():
            self.review.folder.cleanup()


if __name__ == "__main__":
    launch(Documents)
