import { parentPort, workerData } from 'node:worker_threads';
import { execute, stream } from './index';

// Keep synchronous native inference and network I/O off the event loop.
// Native code checks the shared flag between chunks, even while JS is blocked.
if (!parentPort) throw new Error('SDK worker needs a parent thread');
const port = parentPort;
const { request, flag } = workerData;
const result =
  request.op === 'model.download'
    ? stream(request, (bytes) => {
        if (Atomics.load(flag, 0)) return false;
        port.postMessage({ bytes });
        return true;
      })
    : execute(request);
port.postMessage({ result });
