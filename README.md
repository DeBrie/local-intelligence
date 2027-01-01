# Local Intelligence

**Build private AI applications that work offline.**<br>
Run language, vision, speech and document intelligence locally with a shared Rust runtime.

[Try the interactive guide](https://debrie.github.io/local-intelligence/#quickstart) · [Explore models](https://debrie.github.io/local-intelligence/explore.html#models) · [Download example apps](https://debrie.github.io/local-intelligence/explore.html#apps) · [Roadmap](ROADMAP.md)

Ask about a contract without uploading it. Review the masked text, build an encrypted index and check the answer against the original page.

![Private Document Assistant reviews two sample pages, builds an encrypted index and cites the £450 renewal fee on page 2.](assets/document-assistant.gif)

## Install

In a Python virtual environment on Apple silicon macOS or Linux x64, install the released SDK and try the same question.

```sh
python -m pip install local-intelligence-sdk==0.2.1
local-intelligence demo
```

Look for **“The renewal fee is £450.”** and page **2** in the sources. The CLI uses two sample pages and a temporary SQLite index. It needs no model, server or API key. The desktop app above adds review and encryption using the source build.

[Switch between Python, Node.js and React Native](https://debrie.github.io/local-intelligence/#quickstart) · [All SDKs and installation commands](GUIDE.md#install) · [Verified release downloads](sdks/RELEASE-DOWNLOADS.md)

## Build from an example

The [desktop apps](examples/desktop/README.md) use Python, Qt and the SDK built from this checkout. Install the models you need while connected. Prompts, documents, photos and audio stay on your machine during inference.

| Application | What you can adapt |
| --- | --- |
| [Private Document Assistant](examples/desktop/documents.py) | Read scans with OCR, correct masks, search an encrypted session and cite pages or decline a question. |
| [Offline Voice Assistant](examples/desktop/voice.py) | Detect speech, transcribe a question, chat and interrupt the spoken reply by talking again. |
| [Local AI Studio](examples/desktop/studio.py) | Download and verify models, chat, classify photos and benchmark your device. |

For a mobile app, [run the React Native Playground](GUIDE.md#run-the-playground) or [browse its screenshots](GUIDE.md#screenshots).

## Plan your integration

- [Tested platforms](https://debrie.github.io/local-intelligence/explore.html#platforms) and [verification notes](docs/capabilities.md) distinguish releases, source builds and simulator checks.
- [Benchmark dashboard](https://debrie.github.io/local-intelligence/explore.html#benchmarks) links to the raw timings, scoring rules and limitations.
- [Migrate from RunAnywhere](docs/runanywhere.md) or [install the coding-agent skill](docs/integration-skill.md).
- [Technical guide](GUIDE.md) covers models, packages and development. See the [architecture](docs/architecture.md) and [request reference](rust/README.md#request-examples) for implementation details.

## Contributors

Thank you to everyone who helps improve Local Intelligence, whether through code, tests, documentation, reviews or issue reports.

- [Repository contributors](https://github.com/DeBrie/local-intelligence/graphs/contributors): GitHub's live contribution history.
- [Merged pull requests](https://github.com/DeBrie/local-intelligence/pulls?q=is%3Apr+is%3Amerged): the people behind accepted changes.
- [Release notes](https://github.com/DeBrie/local-intelligence/releases): automatically credit merged pull request authors and recognise first-time contributors when GitHub generates the notes.

Want to contribute? See the [contributing guide](CONTRIBUTING.md).

## License

[MIT](LICENSE) © [Local Intelligence](https://github.com/DeBrie/local-intelligence)

All 11 packages on the [audited model CDN](sdks/models/CDN-LICENSES.md) use Apache 2.0 weights, which permit commercial use. When redistributing a model, include its `LICENSE.txt` and `NOTICE.txt` and identify any changes. Keep the BSD notice for MobileNet's class labels. Models from other sources have their own terms.
