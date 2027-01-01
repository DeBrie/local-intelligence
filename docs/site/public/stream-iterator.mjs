// phonemizer uses async iteration to unpack its embedded dictionaries.
// Older WebKit exposes getReader() but may lack Symbol.asyncIterator.
export function ensureStreamAsyncIterator(
  prototype = ReadableStream.prototype,
) {
  if (prototype[Symbol.asyncIterator]) return;
  Object.defineProperty(prototype, Symbol.asyncIterator, {
    configurable: true,
    value: async function* () {
      const reader = this.getReader();
      try {
        for (;;) {
          const { value, done } = await reader.read();
          if (done) return;
          yield value;
        }
      } finally {
        reader.releaseLock();
      }
    },
  });
}
