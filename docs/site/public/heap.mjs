let runtime;
export function trackHeap(module) {
  runtime = module;
}

export function allocatedBytes() {
  return runtime?.HEAPU8?.byteLength;
}
