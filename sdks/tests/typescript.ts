import assert = require('node:assert/strict');
import { readFileSync } from 'node:fs';
import { execute, stream, type Request } from '../typescript';

assert.ok(execute({ op: 'device' }).cpuThreads > 0);
if (false) {
  // @ts-expect-error a tokenizer always needs a vocabulary
  execute({ op: 'tokenize', text: 'Hello' });
  // @ts-expect-error a device request does not return tokens
  execute({ op: 'device' }).inputIds;
}

for (const line of readFileSync(0, 'utf8').trim().split('\n')) {
  const request: Request = JSON.parse(line);
  if (
    (request.op === 'chat' || request.op === 'rag.answer') &&
    (request.modelPath || request.modelRoot)
  ) {
    const generation = request.modelRoot
      ? { ...request, modelRoot: request.modelRoot, modelPath: undefined }
      : { ...request, modelPath: request.modelPath!, modelRoot: undefined };
    let text = '';
    const result = stream(generation, (part) => {
      text += part;
      return true;
    });
    assert.ok(text.length > 0);
    assert.equal(typeof result === 'string' ? result : result.answer, text);
    assert.throws(() => stream(generation, () => false), /cancelled/);
    console.log(JSON.stringify(result));
  } else {
    console.log(JSON.stringify(execute(request)));
  }
}
