// The pinned ONNX loaders return Emscripten modules. Read the current view
// after each operation because memory growth replaces the previous buffer.
import instantiate from './factory.mjs';
import { trackHeap } from '../heap.mjs';

export default async function load(options) {
  const runtime = await instantiate(options);
  trackHeap(runtime);
  return runtime;
}
