# @local-intelligence/sdk

Synchronous Node.js bindings for the shared Rust runtime. Install with `npm install @local-intelligence/sdk`. The npm release includes native addons for macOS and Linux (glibc) on x64 and arm64. Local development builds target the build host. Run expensive calls on a worker thread.

```ts
import { execute } from '@local-intelligence/sdk';

const databasePath = './manual.sqlite';
execute({ op: 'rag.index', databasePath, id: 'guide', text: 'Press reset for four seconds.' });
const result = execute({ op: 'rag.answer', databasePath, question: 'How long do I press reset?' });
console.log(result.answer, result.sources);
```

Device queries and retrieval work without model files. For inference, set `ORT_DYLIB_PATH` to an ONNX Runtime library with API 20. See the [SDK guide](https://github.com/DeBrie/local-intelligence/blob/0.1.0/sdks/README.md) for model requirements and streaming. Only pass trusted file paths.
