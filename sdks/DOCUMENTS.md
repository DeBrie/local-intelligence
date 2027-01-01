# Offline document import and masking

The shared SDK accepts `document.extract`, `document.fields` and `document.ingest` with the Rust `documents` feature, included in `full`. Use the same JSON requests through any binding. Run these calls on a worker thread. Supply local, application-controlled file paths. Document import never downloads models, follows HTML links or fetches DOCX relationships.

Build from this checkout to use `document.fields`, `redactFields` or the `business` preset. SDK 0.2.1 and React Native 0.4.0 support import and masking without those additions.

## Private document workspace

The [Python reference app](examples/private_documents/README.md) demonstrates masked import, editing, explicit page approval, encrypted storage, scoped search, cited answers, comparisons and text-only PDF export. It requires the SDK built from this checkout. The default strict answer path is unchanged.

Set `reconstructTables: true` on `document.extract` to request tab-separated rows for regular grids in images and OCR-rendered PDF pages. The workspace enables this option. Geometry is applied after masking. A change in the number of lines suppresses reconstruction for that page. Interleaved prose, merged cells and irregular grids can prevent detection. Review the resulting rows and column assignments before indexing. Native PDF text and DOCX have no OCR coordinates.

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

The result contains `id`, `pages` (count), `chunks` (count) and `redactions` (zero when indexing reviewed text). The SDK treats `reviewedPages` as approved for storage and saves it verbatim. Combining that field with `filePath`, `redactPII`, `piiProtection`, `redactTerms`, `redactFields`, `pdfOcr` or `modelRoot` raises an error.

4. Query the same SQLite file using any compatible client. For this example the passage containing the expiry date has `id: "ref-042"` and `metadata.page: 2`.

```json
{
  "op": "rag.answer",
  "databasePath": "./contracts.sqlite",
  "question": "When does the agreement expire?",
  "answerMode": "strict"
}
```

[Strict mode](../rust/retrieval/README.md#strict-answers-with-verbatim-citations) returns numbered verbatim quotes. Show the source page alongside each quote. A `no_match` result has a null answer and no citations. It can mean the wording is too indirect, the answer was masked, or the evidence is missing or conflicting. Reindex older documents to get normalized lookup and checks for sentences split across chunks.

To help someone review an abstention, offer a separate passage search. Call `rag.retrieve` on the same database with the original question and no `answerMode`. If the index was built with a local embedding model, include the same `hybrid.modelPath` and optionally a `hybrid.rerankerPath`. With both local models, add [`reviewSentences: true`](../rust/retrieval/README.md#review-a-paraphrase-after-an-abstention) to highlight a candidate within each search hit. Label hits as possible passages and keep the original abstention visible. [Tests of indirect questions](../benchmarks/accuracy/holdout/README.md#use-retrieval-to-review-indirect-questions) found relevant hits even when the requested fact was absent.

Indexing replaces all pages under the same ID in a single transaction. Failure leaves an existing document intact. Use `rag.remove` with that ID to remove the document. Database files and their backups may retain earlier content. Avoid placing sensitive originals in a database in the first place.

## Extract labeled fields with citations

Use `document.fields` for forms with one labeled value per line. Supply reviewed pages or the file options for `document.extract`. The SDK looks for a label followed by `:`, `=`, `：` or `＝` and a nonempty value. It ignores case and repeated whitespace between words in a label. Citations preserve the original spacing inside the line. It reads no database and needs no chat model.

```json
{
  "op": "document.fields",
  "fields": ["Total", "Tax"],
  "reviewedPages": ["", "🌱\nTotal: £25"]
}
```

```json
{
  "fields": [
    {"label":"Total","status":"found","value":"£25","citations":[{"page":2,"quote":"Total: £25","startIndex":3,"endIndex":13}]},
    {"label":"Tax","status":"missing","value":null,"citations":[]}
  ],
  "redactions": 0
}
```

Each citation points to an exact line in the reviewed or masked text. Verify it with `pages[page - 1].slice(startIndex, endIndex) === quote` in JavaScript. Offsets count UTF-16 units from the start of that page. For a reproducible review, pass the same `reviewedPages` you display.

Repeated identical values share the first citation. Distinct values return `ambiguous` with the first two conflicting citations. If any matching value contains a mask such as `[REDACTED]`, `[hidden]`, `[masked]`, `***`, `XXXX` or `███` (even with spaces inside), the field returns `redacted` with no citations, even if another occurrence is visible. Only `found` returns a non-null value. Treat quotes and values as potentially sensitive.

Supply 1–64 unique labels of up to 128 UTF-8 bytes each, without leading or trailing whitespace, control characters, `:` or `=`. A value is the rest of the line, including any embedded punctuation. The extractor does not interpret prose, tables, wrapped values or data types.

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

### Mask fields by label

Use `redactFields` when you know a field label but the value changes. This adds masks on every preset, including `standard`. Use it on `pii`, `pii.redact` or file requests with `redactPII: true`.

```json
{"op":"pii.redact","text":"Case ID: WX-21 MA","redactFields":["case id"],"modelRoot":"./models"}
```

On [24 independently written forms](../benchmarks/accuracy/holdout/README.md#forms-with-known-labels), providing the private labels masked all 48 sensitive values. Only 33 of 48 public fields still had usable citations after masking. For a known form, request the required public fields with `document.fields` on the masked page. If a required field is missing, redacted or ambiguous, send the page for local review. A label alone cannot establish that its value is safe to share.

The rule masks the value after a literal label followed by `:` or `=`, including the fullwidth versions of both delimiters. Matching ignores case and tolerates variable spaces or tabs between words. Single- or double-quoted values may include escaped quotes. Unquoted or unterminated values are masked through the end of the line, including any following fields. Use one field per line or quoted strings in flat JSON. Nested structures and multiline values require separate review.

A file import can split a label from its value, for example in two adjacent HTML table cells. When a configured label occupies a whole line, file masking also protects the immediately following line on the same page. Enhanced, contract and business masking apply this rule to common personal and credential labels. A blank line ends the match. Check adjacent public content when a form contains empty fields.

Supply 1–64 single-line labels of up to 128 UTF-8 bytes each. Include at least one letter or digit and omit quotes, NUL, `:` and `=`. For example, `Case (A+B)` matches those literal characters. Use `redactTerms` alongside these labels to catch known values elsewhere.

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

In “The service agreement expires on 30 June 2027”, the preset can keep the expiry when the model classifies it as a date. This exception requires an explicit English agreement, lease or contract clause. It does not cover general schedules.

The separate `"piiProtection":"business"` preset extends `contract` to some explicit business schedules, such as a delivery window or opening time. It can preserve a weekday, a currency term or a relative duration in context. Select it only when a reviewer needs these details. It may leave private information visible, including transaction dates.

Private labels such as a birth date or patient reference can block the exception. Rules for identifiers, configured fields and literal terms still take precedence. A misleading label, unusual formatting or OCR errors can defeat these checks. Use `enhanced` when schedules or other business details may be private.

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

- `pii.redact` defaults to `piiProtection: "enhanced"`. Choose `standard` for model-only text masking or [`contract`](#review-contract-dates) for local review of agreement dates. All four support `redactTerms` and `redactFields` for additional masks.
- Enhanced, contract and business masking add checks for noisy contact details, explicitly labeled identifiers, grouped payment details, credentials, birth dates, names in several scripts and selected sensitive Markdown table columns. They also recognize some personal disclosures in English, including spoken ages, work assigned to specific people, health conditions and financial details. These checks depend on recognizable labels, context and formatting. [Synthetic tests](../benchmarks/accuracy/holdout/README.md) show gaps in both coverage and retention of ordinary business text. Review output before sharing it.
- Existing `pii` calls default to model-only spans. With `enhanced`, `contract`, `business`, `piiEntityModelPath`, `redactTerms` or `redactFields`, each merged entity reports UTF-16 offsets and a `source` of `model`, `rule` or `mixed`. `minConfidence` filters BERT detections only. A rule-only confidence of 1 denotes a rule match. It is not a calibrated probability. Overlapping matches can change a returned label or boundary.
- On `document.extract` and file-based `document.ingest`, add `"piiProtection":"enhanced"` alongside `"redactPII":true`. This augments the existing document rules and caller-supplied `redactTerms`. The option is rejected for unmasked or already reviewed pages.

### Add a trained local entity model

With the [private-span model](../benchmarks/accuracy/learn_pii.md) available locally, pass its file path to `pii` or `pii.redact`. For `document.extract`, `document.fields` or `document.ingest` supply a file and set `redactPII` to true. The SDK rejects unreadable or invalid weights. Omitting the option keeps the original behavior.

```json
{
  "op": "pii.redact",
  "modelRoot": "./dist/benchmarks",
  "piiProtection": "enhanced",
  "piiEntityModelPath": "./dist/benchmarks/pii-context/latest/model.bin",
  "piiEntityMode": "highRecall",
  "text": "I work as a violin teacher. Classes start next week."
}
```

The sequence model adds regions to existing protections. It reports new spans with type `custom` and source `model`. These spans can overlap public text, including contract and business fields. Its threshold is independent of BERT. The default mode is `balanced`. Choose `highRecall` to lower the threshold and mask more uncertain text. Either explicit mode requires the local model path. The [earlier model comparison](../benchmarks/accuracy/holdout/models/coverage.md) found that high recall hid roughly three times as much unlabelled text as balanced mode. The [follow-up audit](../benchmarks/accuracy/holdout/reliability/README.md) found incomplete labels in 17 of 1,250 prose records. Reviewers classified the remaining fragments as generic wording, labels or punctuation. The audit cannot establish that unlabelled text is safe. Review the masked text before indexing or sharing.

### Limits of automatic masking

In English narratives, enhanced rules also look for explicit disclosures of employment, pay, health, age, religion, political views and other personal attributes. They use contextual cues for names, addresses, credentials and identifiers. These checks can miss indirect statements and unfamiliar wording. Do not infer a person's attributes from the match type. In a [fresh prose sample](../benchmarks/accuracy/README.md#unstructured-prose), 593 of 1,000 messages retained some private text. An empty detection list cannot certify that a message is safe. [Narrative tests](../benchmarks/accuracy/holdout/README.md#paraphrases-and-unstructured-text) count partial masks as misses.

Enhanced rules recognize common contact details, links, numbered street addresses, IP and MAC addresses, coordinates, selected financial identifiers, UUIDs and labeled fields such as capitalized names, medical record numbers, cookies, card security codes, passwords and customer IDs. Coverage depends on format, language and surrounding text. These rules can over-mask ordinary text and still miss sensitive content. Review results before indexing or sharing. See the [synthetic PII evaluation](../benchmarks/accuracy/README.md#measured-pii-accuracy).

### Localized form labels copied from formatted text

Enhanced masking recognizes a list of translated field labels on single lines, including Markdown such as `- **Prénom**: Zoë` and `**学生番号：** X9`. It normalizes Unicode and apostrophe variants in the label while keeping the original value offsets. Headings must match a complete known label. Supply explicit private labels for your own forms and review the result before indexing.

For a small regression, run `python3 benchmarks/accuracy/localized_forms.py rust/target/debug/examples/parity dist/benchmarks` with the ONNX-enabled parity example, BERT fixture and `ORT_DYLIB_PATH`. The 12 synthetic pairs reuse the same placeholder in sensitive and public fields. On macOS with ONNX Runtime 1.32.0, complete placeholder masking at the default 0.5 threshold went from 3/12 to 12/12. BERT changed all 12 public controls in both runs. At a diagnostic threshold of 1.0, masking went from 0/12 to 12/12 and all public controls stayed intact in both runs. Raising that threshold can expose private text missed by rules. This small formatting regression cannot estimate real-world accuracy.
