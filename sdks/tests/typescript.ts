import assert = require('node:assert/strict');
import { readFileSync } from 'node:fs';
import { execute, models, stream, type Request } from '../typescript';

assert.ok(execute({ op: 'device' }).cpuThreads > 0);
assert.ok(models('list').some((entry) => entry.operation === 'chat'));
function checkRequestTypes() {
  // @ts-expect-error a tokenizer always needs a vocabulary
  execute({ op: 'tokenize', text: 'Hello' });
  // @ts-expect-error a device request does not return tokens
  void execute({ op: 'device' }).inputIds;
}
void checkRequestTypes;

for (const line of readFileSync(0, 'utf8').trim().split('\n')) {
  const request: Request = JSON.parse(line);
  if (
    (request.op === 'chat' || request.op === 'rag.answer') &&
    (request.modelPath || request.modelRoot)
  ) {
    const path = request.modelPath;
    assert.ok(path || request.modelRoot);
    const generation = path
      ? { ...request, modelPath: path, modelRoot: undefined }
      : {
          ...request,
          modelRoot: request.modelRoot ?? '',
          modelPath: undefined,
        };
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
