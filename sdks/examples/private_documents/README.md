# Private document desk

Run a terminal review app on a desktop with Python 3.11+, Rust and a local model directory. It uses the [Python SDK](../../../rust/sdk/python/local_intelligence_sdk/documents.py) from this checkout. No server, API key or remote inference is involved.

On Apple silicon, you can also [ask questions over a small collection of approved pages](../../../benchmarks/accuracy/holdout/extractive/README.md) with the experimental extractive index. The optional [contextual profile](../../../benchmarks/accuracy/holdout/consistent/README.md) includes page context and a larger local verifier. The [edits profile](../../../benchmarks/accuracy/holdout/consistent/edits.md) also checks for changed details in a question. These experimental profiles run in a separate process and leave the desk’s strict answers unchanged.

## Try a two-page example

From the repository root, build the SDK and install the app dependencies in a virtual environment. Prepare the [BERT PII model](../../MODELS.md) at `models/bert-small-pii/latest`. Add [PP-OCRv4](../../models/vision/README.md) at `models/pp-ocrv4` for scans. Downloads and package installation are separate from the offline app.

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install './rust/sdk[documents]' 'textual>=8,<9'
python sdks/examples/private_documents/app.py --models ./models
```

Use a terminal at least 110 columns wide and 30 rows tall. The demo uses a temporary encrypted database and a random key. Quitting discards both. Use synthetic data for this exercise.

1. Choose **Import**. Check the email mask, edit any mistakes and approve the first page. Review the fee on page 2 and approve it. Choose **Index / replace**.
2. Ask `What is the renewal fee? Who paid?` in strict mode. Look for the £450 quote on page 2 and a separate abstention. The editor accepts up to eight questions separated by question marks and whitespace. Each question must stand on its own.
3. Choose **Fields** to see the invoice total and tax on page 1. Try a second import with an edited fee and a different ID. **Compare** displays a page-by-page diff of the last two approvals in this session. Search all documents or provide comma-separated IDs. Reusing an ID replaces that document in one transaction.
4. Type a new output path and choose **Export**. This creates an **unencrypted** text PDF of the last indexed approval. Check it before sharing. The original, images, annotations, attachments and metadata are never copied. Long pages reflow onto additional sheets. Unsupported glyphs cause export to fail. The source remains unchanged.

For persistent storage add `--index /private/path/notes.li` and enter a host-managed 32-byte random key as 64 hex digits at the hidden prompt. Keep the key separately in a secret store. Choose an application-private directory and keep the adjacent lock file. The terminal, original files, memory, backups and exports are outside the [encrypted snapshot](../../../rust/retrieval/README.md#encrypted-indexes). The app keeps the two most recent approvals in memory for comparison and export. Use a private terminal without session recording.

## Configure the workflow

- Use `--preset enhanced` (default), `standard`, `contract` or `business` and repeat `--mask-field "Case ID"` for known private labels. Review all pages. OCR, extraction and masking can omit content or expose private values.
- For [hybrid retrieval](../../../rust/retrieval/README.md#hybrid-search-with-the-sdk), use `--encoder /path/to/minilm --reranker /path/to/ms-marco` from the first import onward. Keep the same encoder when reopening the index. **Assisted** keeps the strict decision visible and highlights possible evidence in the surrounding passage. Add `--reader /path/to/mobilebert` for [optional phrase suggestions](../../../benchmarks/accuracy/READER.md). Without models, assisted mode shows lexical search hits.
- To add the experimental second reader, install `./rust/sdk[evidence]` and pass `--evidence /path/to/checkpoints` using the [four pinned directories](../../../benchmarks/accuracy/holdout/verification/README.md#offline-replay). After strict abstention it may highlight a sentence within the first three passages. Treat it as unverified. It runs in a local worker process. For Python integrations, pass `reviewer=EvidenceReviewer(path)` from `local_intelligence_sdk.evidence`, protect the entry point with `if __name__ == "__main__"` and call `reviewer.close()` on shutdown. Set `LI_EVIDENCE_ROOT` to include this test. Set `LI_OCR_TEST=1` with both OCR and PII models installed for a scanned PDF table test.
- **Generative** requires `--chat /path/to/local-chat-model`. Generated text may misstate a fact or follow instructions in an imported document. Its passages are context. No generated claim is counted as a strict answer.
- Invoice, receipt and contract presets recognize selected one-line English, Spanish and French labels. Try `Termination: 30 days`, `Vencimiento: 15 mayo` or `TVA: 20 €`. They do not interpret legal prose, convert currencies or translate questions. Check missing and conflicting fields with the API. The [format limits](../../DOCUMENTS.md) still apply.

## Embed the workflow

```python
from local_intelligence_sdk.documents import DocumentWorkspace, MaskingPolicy

def import_reviewed(index_path, key, model_root, source, review_pages):
    desk = DocumentWorkspace(index_path, key, model_root=model_root)
    draft = desk.extract(source, MaskingPolicy(fields=("Case ID",), terms=("Example Ltd",)))
    # Your UI returns edited strings in page order, or None on cancellation.
    edited = review_pages(draft.pages)
    if edited is None:
        return
    approved = draft.approve(edited)
    desk.index("ref-042", approved)
    return desk.ask("What is the renewal fee?", document_ids=["ref-042"])
```

The host controls approval. Never construct a reviewed snapshot from unreviewed content. Use `approved.fields(["Tax", "Total"])` for custom labels, `approved.extract("contract")` for a preset, `approved.tables()` for suggested grids and `desk.remove("ref-042")` to remove one ID. Pass [trusted question aliases](../../../rust/retrieval/README.md#application-vocabulary-for-strict-answers) as `aliases=` in strict or assisted mode. Search suggestions retain the original question.

Run the checks with the installed checkout.

```sh
python -m pip install pypdf
LI_MODEL_ROOT=./models python rust/sdk/tests/test_documents.py
python sdks/examples/private_documents/test_app.py
```
