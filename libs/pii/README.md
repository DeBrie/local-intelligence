# @local-intelligence/pii

Find and mask personally identifiable information (PII) in text before you save or share it. Detection runs on the device.

**React Native for iOS and Android** · [Node.js SDK](https://www.npmjs.com/package/@local-intelligence/sdk) · [All Local Intelligence SDKs](https://github.com/DeBrie/local-intelligence#choose-an-sdk)

## Installation

```bash
npm install @local-intelligence/pii @local-intelligence/core
```

## Features

- **On-device detection** - All processing happens locally
- **BERT-based model** - Accurate entity recognition
- **Multiple entity types** - Names, emails, phones, addresses, SSNs, credit cards
- **Redaction** - Automatically mask sensitive information

## Usage

```typescript
import { initialize, waitForModel, detectEntities, redact } from '@local-intelligence/pii';

await initialize({ preserveLength: false });
await waitForModel();
const entities = await detectEntities('Contact John Smith at john@email.com');
const result = await redact('Call me at 555-123-4567');
console.log(result.redactedText); // 'Call me at [PHONE_NUMBER]'
```

With ML types enabled, initialization starts the model download by default. To control downloads explicitly, set `autoDownload: false`, then call `downloadModel()` and `waitForModel()`. Regex-only configurations such as `enabledTypes: ['email_address', 'phone_number']` do not need a model.

Offsets are UTF-16 indices, with an exclusive end. The ML path rejects inputs above 510 WordPiece tokens to avoid returning a partially scanned result. Split long inputs at sentence boundaries and review results before relying on redaction. Detection can miss sensitive data. Results also include the original text.

### Shared model management in 0.4.0

Version 0.4.0 adds `prepareModel()` and `unloadModel()`. The published 0.3.0 API above remains available. Preparation reuses installed files, downloads missing weights and waits for the model to load. Releasing the session keeps the files on disk.

```ts
import * as pii from '@local-intelligence/pii';

await pii.prepareModel();
try {
  const result = await pii.redact('Contact Jane at jane@example.com');
  console.log(result.redactedText);
} finally {
  await pii.unloadModel();
  pii.cleanup();
}
```

Pass `{ autoDownload: false }` to `prepareModel` for offline-only use. Supply `modelRoot` to reuse a [verified SDK folder](https://github.com/DeBrie/local-intelligence/blob/main/sdks/MODELS.md#pii-and-sentiment-in-react-native). The optional second argument receives download progress from 0 to 100 for the React Native cache.

### ONNX Runtime threading

Android and iOS select the intra-op thread count automatically. To set a fixed count for this model, call `await initialize({ intraOpNumThreads: 2 })`. Use an integer from 1 to 256. The setting applies to each new session, including reloads. Once the model is ready, `(await getModelStatus()).intraOpNumThreads` reports the override or `undefined` for automatic mode.

Repeated initialization keeps the existing configuration. To change the count, call `cleanup()` first, then initialize again. Omit `intraOpNumThreads` to return to automatic mode.

## Supported Entity Types

| Type          | Examples                |
| ------------- | ----------------------- |
| `PERSON`      | Names                   |
| `EMAIL`       | Email addresses         |
| `PHONE`       | Phone numbers           |
| `ADDRESS`     | Physical addresses      |
| `SSN`         | Social Security Numbers |
| `CREDIT_CARD` | Credit card numbers     |

## Platform Support

| Platform | Minimum Version |
| -------- | --------------- |
| iOS      | 15.0            |
| Android  | API 24          |

## Mask text without returning the original

The source build exposes a one-shot SDK helper for an installed BERT model. It runs independently of the stateful React Native redactor, uses no custom patterns or native redaction events, and returns only `redactedText` and a count of masked regions.

```ts
import { redactLocal } from '@local-intelligence/pii';

const { redactedText, redactions } = await redactLocal(message, {
  modelRoot: '/models',
  piiProtection: 'enhanced',
  redactTerms: ['Zeta+616'],
});
```

To add the optional [local privacy model](https://github.com/DeBrie/local-intelligence/blob/main/benchmarks/accuracy/learn_pii.md), supply `piiEntityModelPath` with the path to its trained binary file. The helper still requires BERT. The optional `piiEntityMode` requires that file path. Its default is `balanced`. Set it to `highRecall` to mask lower-confidence spans at the cost of hiding more ordinary text. Both modes can miss sensitive values.

The default `enhanced` policy combines the model with rules for common identifiers and labeled birth dates. Use `standard` to skip those rules. For human review of contracts, use `contract` to keep explicitly labeled dates such as “Agreement expires on 30 June 2027”. This can reveal sensitive dates in mislabeled documents. Optional `redactTerms` takes 1–64 case-insensitive literal terms, up to 128 UTF-8 bytes each, and overrides the date exception.

Use the [shared SDK model layout](https://github.com/DeBrie/local-intelligence/blob/main/sdks/MODELS.md). See [PII protection](https://github.com/DeBrie/local-intelligence/blob/main/sdks/DOCUMENTS.md#protect-a-text-string) for limitations. Review the masked text before sharing it. A scan failure rejects the call.

## License

MIT
