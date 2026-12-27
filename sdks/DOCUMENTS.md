# Offline document import and masking

The shared SDK accepts `document.extract` and `document.ingest` in SDK 0.2.1 with the Rust `documents` feature, included in `full`. Use the same JSON requests through any binding. Run these calls on a worker thread. Supply local, application-controlled file paths. Document import never downloads models, follows HTML links or fetches DOCX relationships.

## Review before saving

For sensitive material, extract into memory, review every page and index the corrected text. Use an opaque document ID. The SDK stores the ID with its passages, so avoid names or other sensitive values in it.

1. Install the [PII model](MODELS.md) under `./models/bert-small-pii/latest`. Set `ORT_DYLIB_PATH` on desktop if your build requires it. For scanned pages, install [PP-OCRv4](models/vision/README.md) under the same model root.

```json
{
  "op": "document.extract",
  "filePath": "./contract.pdf",
  "redactPII": true,
  "modelRoot": "./models"
}
```

2. Check the returned `pages` array in order. The `redactions` count reports merged masked spans across all pages. Edit any missed or incorrectly masked text. Extraction leaves the original document unchanged and does not open an index.

3. Send only the reviewed text. Keep page boundaries, including blank entries, so citations retain their original page numbers.

```json
{
  "op": "document.ingest",
  "id": "ref-042",
  "databasePath": "./contracts.sqlite",
  "reviewedPages": [
    "Supplier [REDACTED] provides equipment.",
    "The agreement expires on 30 June."
  ]
}
```

The result contains `id`, `pages` (count), `chunks` (count) and `redactions` (zero when indexing reviewed text). The SDK treats `reviewedPages` as approved for storage and saves it verbatim. Combining that field with `filePath`, `redactPII`, `piiProtection`, `redactTerms`, `pdfOcr` or `modelRoot` raises an error.

4. Query the same SQLite file using any compatible client. For this example the passage containing the expiry date has `id: "ref-042"` and `metadata.page: 2`.

```json
{
  "op": "rag.answer",
  "databasePath": "./contracts.sqlite",
  "question": "When does the agreement expire?"
}
```

Indexing replaces all pages under the same ID in a single transaction. Failure leaves an existing document intact. Use `rag.remove` with that ID to remove the document. Database files and their backups may retain earlier content. Avoid placing sensitive originals in a database in the first place.

## Direct import

For files that do not require manual review, pass the file options directly to `document.ingest`. This model-free example saves the extracted text without masking.

```json
{
  "op": "document.ingest",
  "filePath": "./manual.docx",
  "redactPII": false,
  "id": "manual",
  "databasePath": "./manual.sqlite"
}
```

- File requests require an explicit boolean `redactPII`. With `true`, also provide `modelRoot`. The English BERT detector scans overlapping windows. Pattern matching covers email addresses and common phone, card and US SSN formats across window boundaries. Overlapping matches become one `[REDACTED]` marker. A missing model or failed scan aborts the request. Detection may miss sensitive data or mask unrelated text. Review material before relying on the result.
- With automatic masking, the SDK passes only the masked pages to indexing and embedding. It stores no file path or caller-supplied metadata. Original files, logs collected by the host and the caller's copies of the text remain the application's responsibility. SQLite storage is unencrypted by default.
- Ingestion accepts an optional `tableName` (default `rag_index`) and `chunkSize` (default 800 Unicode characters, valid range 1–65,536). Supply a persistent `databasePath`, use an ID up to 512 UTF-8 bytes and pass the same table name in later requests.
- For hybrid search, use a build with `language` enabled, such as `full`. Add `"hybrid": {"modelPath": "./models/minilm-onnx"}` to both ingestion and retrieval. Use the same MiniLM weights and vocabulary for both. Hybrid document import requires a chunk size of at least 64 characters. The retrieval engine caps chunks to fit the model.
- Both operations accept `intraOpNumThreads` for inference. On mobile, give the shared SDK absolute app-private paths for both the document and SQLite database.

## Additional masking

When `redactPII` is true the SDK also looks for capitalized names after common English labels and introductions such as “Contact Alex” or “My name is María O’Neill”. These rules can miss names and can mask ordinary words. Review all pages before saving confidential text.

Use `redactTerms` on a masked file request or with `pii` and `pii.redact` for known names, identifiers and local terms that need protection. The following example masks “Alex” and “Zeta+616” regardless of model confidence.

```json
{"op":"document.extract","filePath":"./notes.txt","redactPII":true,"redactTerms":["Alex","Zeta+616"],"modelRoot":"./models"}
```

Supply 1–64 nonblank literal terms, up to 128 UTF-8 bytes each. Matching is case-insensitive, can span whitespace within a page and includes substrings inside larger words. There is no fuzzy OCR correction or Unicode normalization. These terms stay in memory during the request. Do not log request payloads. PII masking changes extracted text only. It leaves the original PDF, images and file metadata intact.

## Review contract dates

The opt-in `contract` preset adds a narrow exception to `enhanced` masking. Use it when your app can show a reviewer the business dates on an agreement. If a business date is itself sensitive, use the regular policy or list the full value in `redactTerms`.

```json
{
  "op": "document.extract",
  "filePath": "./agreement.pdf",
  "modelRoot": "./models",
  "redactPII": true,
  "piiProtection": "contract",
  "redactTerms": ["Zeta+616"]
}
```

In “The service agreement expires on 30 June 2027”, the preset keeps the expiry when the model classifies it as a date. Only explicit English contract, lease or agreement clauses on the same line qualify. Supported forms include `30 June 2027`, `June 30, 2027` and `2027-06-30`. A bare “expires on” or a slash-separated date does not qualify. Other model labels, overlapping identifier rules and literal terms still trigger masking. Both enhanced and contract policies also check labeled birth dates such as “DOB: 1991-04-15”.

Use the [review workflow](#review-before-saving) to check every masked page against the original before saving. A mislabeled or malicious document can present a private date as a contract date. The SDK cannot verify the meaning of a label.

Run `python3 benchmarks/accuracy/contract_dates.py` with the [accuracy driver and BERT fixture](../benchmarks/accuracy/README.md#reproduce). This small synthetic check pairs six business clauses with four birth dates. In a local CPU run, the contract preset retained all 24 business dates and the enhanced preset retained two. Both masked all 24 birth dates. These examples exercise supported formats only. They do not measure performance on customer documents or scanned text.

## Scanned and mixed PDFs

For both operations, `pdfOcr` defaults to `"auto"`. The SDK uses the text layer of each page when it contains non-whitespace text. It renders any remaining pages in memory and runs PP-OCRv4 locally. A document with text on page 1 and a scan on page 2 retains those numbers in search results. Text-only PDFs need no OCR model in this mode.

A printed footer or a partial text layer can make a scan look like a text page. Set `"pdfOcr": "always"` to read the visible contents of every page with OCR. For example, to review a scanned contract before indexing it, send

```json
{
  "op": "document.extract",
  "filePath": "./scan.pdf",
  "modelRoot": "./models",
  "pdfOcr": "always",
  "redactPII": true
}
```

OCR requires `modelRoot` with `pp-ocrv4` installed, including when `redactPII` is false. When masking is enabled, it runs after OCR and before the SDK returns or indexes the text. A missing model, a rendering error or a page with no recognized text (including a blank page) aborts the import. To preserve deliberate blank pages, submit reviewed text with an empty string at each blank page number. Check page order, transcriptions and redactions against the originals. OCR errors can cause masking to miss sensitive data.

The SDK uses Hayro to rasterize one page at a time on CPU, up to 144 dpi and 1,920 pixels on the longer edge. The renderer accepts common embedded JPEG, Flate and CCITT fax images. Inline images, JPEG 2000, JBIG2 and unsupported filter chains can prevent OCR. A render request checks embedded image dimensions (up to 8,192 per side, 24 megapixels per image and 128 megapixels per document). Non-image streams and Flate images share a 128 MiB decoded budget, with at most 8 MiB per stream. Use trusted PDF inputs. These limits do not sandbox PDF parsing. Distributions with the `documents` feature should include the [PDF font notices](../rust/sdk/PDF-FONT-NOTICES.txt).

## File support

| Extension | Extraction and page numbering |
| --- | --- |
| `.txt`, `.md` | UTF-8 text. Form feeds start new pages. Markdown syntax is preserved. |
| `.html`, `.htm` | One page of HTML body text. Excludes scripts, styles, templates and elements with the hidden attribute. Does not evaluate CSS or JavaScript. |
| `.docx` | Main document XML, including table text. Explicit page breaks determine page numbers. Word's automatic pagination, headers, footers, images and embedded files are excluded. |
| `.pdf` | One entry per unencrypted PDF page. Uses native text or [offline OCR](#scanned-and-mixed-pdfs). Complex layout or font encodings can affect reading order and accuracy. |
| `.png`, `.jpg`, `.jpeg` | One upright page using [PP-OCRv4](models/vision/README.md). Provide `modelRoot` containing the installed `pp-ocrv4` package even when masking is off. |

Use up to 256 pages and 2 MiB of UTF-8 text. The local file size limit is 16 MiB, or 2 MiB for text, Markdown and HTML. The DOCX main XML and individual PDF decoding budgets are limited to 8 MiB. OCR also applies the [vision input limits](models/vision/README.md).

## Verification

Run the offline fixture tests from the repository root. The second command checks mixed-page OCR, search citations and masking. It requires [prepared defaults](tests/README.md#full-cdn-default-check), the BERT and MiniLM fixtures, and ONNX Runtime. Set `LI_DOC_FIXTURES` to override the default `dist` directory.

```sh
cargo test --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features full --lib documents::
cargo test --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features full --lib documents:: -- --ignored --test-threads=1
```

## Protect a text string

Use the `pii.redact` operation with an installed BERT model to avoid returning the original string or individual identifiers. Each overlapping group of spans becomes a single `[REDACTED]` marker. The result contains `redactedText` and `redactions`, the number of replacements. An inference error or input over 510 WordPiece tokens fails the request. Never fall back to publishing the input when scanning fails.

```json
{"op":"pii.redact","text":"🌱 https://example.test/ABC","modelRoot":"./models"}
```

- `pii.redact` defaults to `piiProtection: "enhanced"`. Choose `standard` for model-only text masking or [`contract`](#review-contract-dates) for local review of agreement dates. All three support `redactTerms` as additional literal masks.
- Existing `pii` calls default to model-only spans. With `enhanced`, `contract` or `redactTerms`, each merged entity reports UTF-16 offsets and a `source` of `model`, `rule` or `mixed`. `minConfidence` filters model detections only. A rule-only confidence of 1 denotes a rule match. It is not a calibrated probability. Overlapping matches can change a returned label or boundary.
- On `document.extract` and file-based `document.ingest`, add `"piiProtection":"enhanced"` alongside `"redactPII":true`. This augments the existing document rules and caller-supplied `redactTerms`. The option is rejected for unmasked or already reviewed pages.

Enhanced rules recognize common contact details, links, numbered street addresses, IP and MAC addresses, coordinates, selected financial identifiers, UUIDs and labeled fields such as passwords and customer IDs. Coverage depends on format, language and surrounding text. These rules can over-mask ordinary text and still miss sensitive content. Review results before indexing or sharing. See the [synthetic PII evaluation](../benchmarks/accuracy/README.md#measured-pii-accuracy).
