"""Private document desk. Run with a local model root and a host-managed key."""

import argparse
import asyncio
import re
import secrets
import warnings
from getpass import GetPassWarning, getpass
from pathlib import Path
from tempfile import TemporaryDirectory

from local_intelligence_sdk.documents import DocumentWorkspace, MaskingPolicy
from rich.text import Text
from textual.app import App, ComposeResult
from textual.containers import Horizontal, Vertical
from textual.widgets import Button, Footer, Input, Label, RichLog, Select, TextArea


def visible(text):
    # Keep terminal control sequences out of both the editor and rendered evidence.
    return re.sub(
        r"[\x00-\x08\x0b-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]",
        "�",
        text.replace("\r\n", "\n").replace("\r", "\n"),
    )


def citation(hit):
    """Highlight the reviewed sentence within its passage, using UTF-16 offsets."""
    text = hit["text"]
    review = hit.get("review")
    line = Text(f"{visible(hit['id'])}  ·  page {hit['metadata']['page']}\n", style="bold cyan")
    if review:
        units = text.encode("utf-16-le")
        start, end = 2 * review["startIndex"], 2 * review["endIndex"]
        if not 0 <= start < end <= len(units) or units[start:end].decode("utf-16-le") != review["quote"]:
            raise ValueError("Invalid highlight")
        line.append(visible(units[:start].decode("utf-16-le")), "white")
        line.append(visible(review["quote"]), "black on bright_cyan")
        line.append(visible(units[end:].decode("utf-16-le")), "white")
        if "span" in review:
            line.append("\nReader suggestion  " + visible(review["span"]["text"]), "yellow")
    else:
        line.append(visible(text), "white")
    return line


class Desk(App):
    """Review every page before storing a document. Keep exports tied to approval."""

    CSS = """
    Screen { background: #101923; }
    #title { background: #123942; color: #b6f5e1; width: 100%; padding: 1 2; }
    Vertical { width: 1fr; padding: 0 1; }
    Horizontal { height: auto; }
    #body { height: 1fr; }
    Button { min-width: 9; width: auto; }
    Input { width: 1fr; }
    #mode { width: 17; }
    #kind { width: 16; }
    #status { height: 2; color: #f8cb82; }
    #page { margin-top: 1; color: #b6f5e1; }
    TextArea, RichLog { height: 1fr; border: round #357173; }
    """
    BINDINGS = (("ctrl+q", "quit", "Quit"),)

    def __init__(self, workspace, policy, demo=""):
        super().__init__()
        self.workspace, self.policy, self.demo = workspace, policy, demo
        self.draft = None
        self.history = []

    def compose(self) -> ComposeResult:
        title = "PRIVATE DOCUMENTS   /   Local review" + ("   ·   Temporary demo" if self.demo else "")
        yield Label(title, id="title")
        with Horizontal(id="body"):
            with Vertical():
                with Horizontal():
                    yield Input(self.demo, placeholder="Local path", id="path")
                    yield Button("Import", id="load")
                yield Label("Inspect each page and edit missed masks.", id="page")
                yield TextArea(id="editor", disabled=True)
                with Horizontal():
                    yield Button("Discard", id="discard", disabled=True)
                    yield Button("Approve page", id="approve", variant="success", disabled=True)
                with Horizontal():
                    yield Input(placeholder="Opaque ID", id="doc")
                    yield Button("Index / replace", id="save", disabled=True)
            with Vertical():
                with Horizontal():
                    yield Select(
                        [(x.title(), x) for x in ("strict", "assisted", "generative")],
                        value="strict",
                        allow_blank=False,
                        id="mode",
                    )
                    yield Input(placeholder="All documents or IDs separated by commas", id="scope")
                with Horizontal():
                    yield Input(placeholder="Ask the encrypted collection", id="question")
                    yield Button("Ask", variant="primary", id="ask")
                yield RichLog(id="results", wrap=True, markup=False, highlight=False)
                with Horizontal():
                    yield Select(
                        [(x.title(), x) for x in ("invoice", "receipt", "contract")],
                        value="invoice",
                        allow_blank=False,
                        id="kind",
                    )
                    yield Button("Fields", id="fields", disabled=True)
                    yield Button("Compare", id="compare", disabled=True)
                with Horizontal():
                    yield Input(placeholder="New plaintext PDF path", id="output")
                    yield Button("Export", id="export", disabled=True)
        yield Label(
            "Import masks text in memory. Fields and export use the last indexed document.", id="status"
        )
        yield Footer()

    def status(self, text):
        self.query_one("#status", Label).update(Text(text))

    def show_page(self):
        index = len(self.edits)
        self.query_one("#page", Label).update(
            f"Page {index + 1} of {len(self.draft.pages)}   ·   {self.draft.redactions} masks in file"
        )
        editor = self.query_one(TextArea)
        editor.disabled = False
        editor.load_text(visible(self.draft.pages[index]))
        self.query_one("#approve").disabled = False
        self.query_one("#discard").disabled = False
        self.status("Edit private text before approving. Blank pages retain their number.")

    def reset_review(self):
        self.draft, self.edits = None, []
        self.query_one(TextArea).load_text("")
        self.query_one(TextArea).disabled = True
        self.query_one("#page", Label).update("Inspect each page and edit missed masks.")
        for name in ("approve", "discard", "save"):
            self.query_one("#" + name).disabled = True
        self.query_one("#load").disabled = False

    async def on_button_pressed(self, event: Button.Pressed):
        def value(name):
            return self.query_one("#" + name, Input).value.strip()

        log = self.query_one(RichLog)
        action = event.button.id
        self.query_one("#body").disabled = True
        self.status("Working locally…")
        try:
            if action == "load":
                self.draft = await asyncio.to_thread(self.workspace.extract, Path(value("path")), self.policy)
                self.edits = []
                self.query_one("#doc", Input).value = secrets.token_hex(5)
                self.query_one("#load").disabled = True
                self.show_page()
            elif action == "discard":
                self.reset_review()
                self.status("Draft discarded.")
            elif action == "approve":
                self.edits.append(self.query_one(TextArea).text)
                if len(self.edits) < len(self.draft.pages):
                    self.show_page()
                else:
                    self.query_one(TextArea).disabled = True
                    self.query_one("#approve").disabled = True
                    self.query_one("#save").disabled = False
                    self.status("All pages approved. Reusing an ID replaces that document.")
            elif action == "save":
                doc = value("doc")
                if not re.fullmatch(r"[a-zA-Z0-9_-]{1,64}", doc):
                    self.status("Use an ID with letters, digits, hyphens or underscores.")
                    return
                approved = self.draft.approve(self.edits)
                await asyncio.to_thread(self.workspace.index, doc, approved)
                self.history = [*self.history[-1:], (doc, approved)]
                output = self.query_one("#output", Input)
                output.value = ""
                output.placeholder = f"Plaintext PDF for {doc}"
                self.reset_review()
                self.query_one("#export").disabled = self.query_one("#fields").disabled = False
                self.query_one("#compare").disabled = len(self.history) < 2
                log.write(Text(f"Indexed {doc}   ·   {len(approved.pages)} pages", "green"))
                self.status(f"Fields and export now use {doc}. Compare uses the last two approvals.")
            elif action == "ask":
                ids = [s.strip() for s in value("scope").split(",")] if value("scope") else None
                mode = self.query_one("#mode", Select).value
                answers = await asyncio.to_thread(
                    self.workspace.ask_parts, value("question"), document_ids=ids, mode=mode
                )
                log.clear()
                for result in answers:
                    log.write(Text(visible(result["question"]), "bold"))
                    if mode == "generative":
                        log.write(Text("Generated draft · verify every claim", "bold yellow"))
                        log.write(Text(visible(result["generated"] or "No match")))
                    else:
                        log.write(
                            Text("Strict quotes" if result["answer"] else "Strict · no match", "bold green")
                        )
                    for hit in result["sources"]:
                        log.write(citation(hit))
                    if result.get("highlight"):
                        log.write(Text("Reader highlight · unverified", "bold yellow"))
                        log.write(citation(result["highlight"]))
                    if result.get("suggestions"):
                        log.write(Text("Possible passages · unverified", "bold yellow"))
                        for hit in result["suggestions"]:
                            log.write(citation(hit))
                self.status("Check the source before acting on a result.")
            elif action == "fields":
                doc, approved = self.history[-1]
                kind = self.query_one("#kind", Select).value
                log.clear()
                log.write(Text(f"{doc}   ·   {kind}", "bold green"))
                for item in approved.extract(kind):
                    if item["status"] != "missing":
                        log.write(Text(f"{item['label']}  ·  {item['status']}", "cyan"))
                        for ref in item["citations"]:
                            log.write(Text(f"Page {ref['page']}   {ref['quote']}"))
                for table in approved.tables():
                    log.write(Text(f"Suggested table   ·   page {table['page']}", "yellow"))
                    for row in table["rows"]:
                        log.write(Text("  |  ".join(row)))
                self.status("Showing matching labels and table suggestions only.")
            elif action == "compare":
                (first, before), (last, after) = self.history
                log.clear()
                log.write(Text(f"{first} → {last}", "cyan"))
                for page, lines in before.compare(after):
                    log.write(Text(f"Page {page}", "bold"))
                    for line in lines:
                        log.write(Text(line, {"+": "green", "-": "red"}.get(line[:1], "white")))
                self.status("Only changed pages are shown.")
            elif action == "export":
                doc, approved = self.history[-1]
                await asyncio.to_thread(approved.export_pdf, Path(value("output")))
                self.status(f"Exported {doc} as an unencrypted reviewed text PDF.")
        except FileExistsError:
            self.status("Choose a new file. Export never overwrites an existing file.")
        except (ValueError, OSError, ImportError):
            self.status("Operation failed. Check text, paths, key, model files and selected mode.")
        finally:
            self.query_one("#body").disabled = False


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--models", required=True, type=Path)
    parser.add_argument("--index", type=Path, help="Omit for temporary synthetic demo")
    for option in ("encoder", "reranker", "reader", "chat"):
        parser.add_argument("--" + option, type=Path)
    parser.add_argument("--evidence", type=Path, help="Local experimental evidence models")
    parser.add_argument(
        "--preset", default="enhanced", choices=["enhanced", "business", "contract", "standard"]
    )
    parser.add_argument("--mask-field", action="append", default=[])
    args = parser.parse_args()
    policy = MaskingPolicy(args.preset, fields=tuple(args.mask_field))
    with TemporaryDirectory() as folder:
        root = Path(folder)
        demo = ""
        if args.index:
            with warnings.catch_warnings():
                warnings.simplefilter("error", GetPassWarning)
                try:
                    key = bytes.fromhex(getpass("Index key (64 hex digits): "))
                except (GetPassWarning, ValueError):
                    parser.error("Use an interactive terminal and a 64-digit hexadecimal key")
        else:
            key = secrets.token_bytes(32)
            sample = root / "example.txt"
            sample.write_text(
                "Email: demo@example.org\nTotal: £450\nTax: £0\fThe renewal fee is £450.", encoding="utf-8"
            )
            demo = str(sample)
        reviewer = None
        if args.evidence:
            from local_intelligence_sdk.evidence import EvidenceReviewer

            reviewer = EvidenceReviewer(args.evidence)
        workspace = DocumentWorkspace(
            args.index or root / "demo.li",
            key,
            model_root=args.models,
            encoder=args.encoder,
            reranker=args.reranker,
            reader=args.reader,
            chat=args.chat,
            reviewer=reviewer,
        )
        try:
            Desk(workspace, policy, demo).run()
        finally:
            if reviewer:
                reviewer.close()


if __name__ == "__main__":
    main()
