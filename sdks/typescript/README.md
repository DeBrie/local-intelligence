# @local-intelligence/sdk

Synchronous Node.js bindings for the shared Rust runtime. Each local tarball includes a native addon for the OS and architecture that built it. Run expensive calls on a worker thread.

```ts
import { execute } from '@local-intelligence/sdk';

const databasePath = './manual.sqlite';
execute({ op: 'rag.index', databasePath, id: 'guide', text: 'Press reset for four seconds.' });
const result = execute({ op: 'rag.answer', databasePath, question: 'How long do I press reset?' });
console.log(result.answer, result.sources);
```

See the repository's `sdks/README.md` for local builds, model requirements and optional streaming. Only pass trusted file paths.
