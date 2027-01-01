"""Manage two local models, ask questions and measure end-to-end chat latency."""

from pathlib import Path
from statistics import median
from time import perf_counter

from PySide6.QtCore import Qt
from PySide6.QtGui import QPixmap
from PySide6.QtWidgets import (
    QComboBox,
    QFileDialog,
    QLineEdit,
    QPlainTextEdit,
    QTabWidget,
    QVBoxLayout,
    QWidget,
)
from ui import ROOT, Window, button, call, label, launch, row

CHAT = "smollm2-135m-instruct-int8"
VISION = "mobilenet-v2-12"


def chat(messages):
    return call(
        "chat.completion",
        modelPath=str(Path(ROOT) / CHAT),
        messages=messages,
        maxTokens=48,
        intraOpNumThreads=2,
    )


def classify(path):
    return call("vision.classify", modelRoot=ROOT, imagePath=path, limit=3)


PROMPT = "What is the capital of France?"


def benchmark():
    messages = [{"role": "user", "content": PROMPT}]
    chat(messages)
    times = []
    tokens = 0
    for _ in range(5):
        start = perf_counter()
        response = chat(messages)
        times.append(perf_counter() - start)
        tokens += response["usage"]["completion_tokens"]
    return (
        f"{median(times) * 1000:.1f} ms   /   warm median\n"
        f"{tokens / sum(times):.2f} tokens/s   /   {tokens} completion tokens\n\n"
        "Complete requests in ms\n" + "    ·    ".join(f"{t * 1000:.1f}" for t in times)
    )


class Studio(Window):
    def __init__(self):
        super().__init__(
            "Local AI Studio",
            "Workbench",
            "Install SmolLM2 for chat and timing, or MobileNet for photo labels. Inference runs offline.",
        )
        self.tabs = QTabWidget()
        self.body.addWidget(self.tabs)
        models = self.section("Models")
        self.models = QComboBox()
        self.models.addItem("SmolLM2   /   Chat   ·   139 MB", CHAT)
        self.models.addItem("MobileNet v2   /   Vision   ·   14 MB", VISION)
        models.addWidget(self.models)
        self.info = label("")
        models.addWidget(self.info)
        models.addStretch()
        models.addLayout(
            row(
                *(
                    button(
                        title,
                        lambda checked=False, a=action: self.manage(a),
                        action == "download",
                    )
                    for title, action in [
                        ("Download", "download"),
                        ("Verify", "verify"),
                        ("Load", "load"),
                        ("Unload", "unload"),
                    ]
                )
            )
        )
        self.models.currentIndexChanged.connect(lambda: self.manage("status"))
        self.tabs.currentChanged.connect(self.changed)
        talk = self.section("Chat")
        self.history = []
        self.log = QPlainTextEdit(readOnly=True)
        self.log.setPlaceholderText(
            "Ask a question. Small models can give incorrect answers."
        )
        talk.addWidget(self.log)
        self.prompt = QLineEdit()
        self.prompt.setPlaceholderText(PROMPT)
        self.prompt.returnPressed.connect(self.send)
        talk.addLayout(
            row(
                self.prompt,
                button("Send", self.send, True),
                button("Clear", self.reset),
            )
        )
        vision = self.section("Vision")
        self.photo = label(
            "Select a local JPEG or PNG to see the three highest scoring labels."
        )
        self.photo.setAlignment(Qt.AlignCenter)
        vision.addWidget(self.photo, 1)
        self.labels = label("")
        vision.addWidget(self.labels)
        vision.addWidget(button("Classify photo", self.open_image, True))
        timing = self.section("Benchmark")
        timing.addWidget(label("SMOLLM2   /   135M INT8   ·   TWO THREADS", "tag"))
        timing.addWidget(
            label(
                f"“{PROMPT}”   /   48 tokens max. One warmup, then five full requests."
            )
        )
        self.metrics = QPlainTextEdit(readOnly=True)
        timing.addWidget(self.metrics)
        timing.addWidget(button("Measure local chat", self.measure, True))
        self.manage("status")

    def section(self, title):
        page = QWidget()
        self.tabs.addTab(page, title)
        return QVBoxLayout(page)

    def changed(self, index):
        self.status.setText("Ready")
        if index == 0:
            self.manage("status")

    def manage(self, action):
        model = self.models.currentData()

        def show(result):
            state = "Loaded" if result["loaded"] else "Unloaded"
            self.info.setText(
                f"{model}\n\n{result['state']}   ·   {state}\n{result['path']}"
            )
            if result["verified"]:
                self.status.setText("Model files verified")

        self.info.clear()
        self.run(
            f"{model}   /   {action}…",
            lambda: call(f"model.{action}", modelRoot=ROOT, modelId=model),
            show,
        )

    def reset(self):
        self.history.clear()
        self.log.clear()
        self.prompt.clear()

    def send(self):
        prompt = self.prompt.text().strip()
        if not prompt:
            return
        messages = self.history[-6:] + [{"role": "user", "content": prompt}]

        def show(result):
            text = result["text"]
            self.log.appendPlainText(f"You   /   {prompt}\n\nSmolLM2   /   {text}\n")
            self.history = messages + [{"role": "assistant", "content": text}]
            self.prompt.clear()

        self.run("Generating locally…", lambda: chat(messages), show)

    def open_image(self):
        path, _ = QFileDialog.getOpenFileName(
            self, "Select a photo", "", "Photos (*.png *.jpg *.jpeg)"
        )
        if not path:
            return

        def show(results):
            self.photo.setPixmap(
                QPixmap(path).scaled(
                    520, 195, Qt.KeepAspectRatio, Qt.SmoothTransformation
                )
            )
            self.labels.setText(
                "     /     ".join(
                    f"{r['label']}  {r['confidence']:.1%}" for r in results
                )
            )

        self.photo.clear()
        self.labels.clear()
        self.run("Classifying locally…", lambda: classify(path), show)

    def measure(self):
        self.metrics.clear()
        self.run(
            "Warming up and timing five requests…", benchmark, self.metrics.setPlainText
        )


if __name__ == "__main__":
    launch(Studio)
