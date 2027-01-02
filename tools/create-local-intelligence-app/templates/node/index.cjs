const { dirname, join } = require('node:path');
const { LocalAI } = require('@local-intelligence/sdk');

// Use the CPU library shipped with the pinned onnxruntime-node package.
const runtime = {
  darwin:
    process.arch === 'x64'
      ? 'libonnxruntime.1.22.0.dylib'
      : 'libonnxruntime.1.dylib',
  linux: 'libonnxruntime.so.1',
  win32: 'onnxruntime.dll',
};
process.env.ORT_DYLIB_PATH ??= join(
  dirname(require.resolve('onnxruntime-node/package.json')),
  'bin',
  'napi-v6',
  process.platform,
  process.arch,
  runtime[process.platform],
);

async function main() {
  const chat = process.argv.includes('--chat');
  const embed = process.argv.includes('--embed');
  const ai = await LocalAI.create({
    offline: !chat && !embed,
    maxDownloadBytes: 200_000_000,
    acceleration: 'cpu',
  });
  if (chat || embed) {
    // The limit selects the smaller chat model for a quick first download.
    const stop = new AbortController();
    process.once('SIGINT', () => stop.abort());
    let last;
    const install = {
      signal: stop.signal,
      onProgress({ modelId, bytesDownloaded, totalBytes, stage }) {
        const line =
          modelId +
          ' ' +
          stage +
          ' ' +
          Math.round((100 * bytesDownloaded) / totalBytes) +
          '%';
        if (last !== line) process.stderr.write('\r' + line + '    ');
        last = line;
      },
    };
    try {
      if (embed) {
        const vector = await ai.embed('Find the renewal fee', install);
        console.log(
          '\nEmbedding dimensions:',
          vector.length,
          'First values:',
          vector.slice(0, 4),
        );
      } else {
        const reply = await ai.chat('What is the capital of France?', {
          ...install,
          maxTokens: 24,
        });
        console.log('\n' + reply);
      }
    } finally {
      await ai.unload();
    }
    return;
  }
  const review = ai.documents.fromPages('example', [
    'Service agreement',
    'The renewal fee is £450.',
  ]);
  const document = await review.index();
  const result = await document.ask('What is the renewal fee?');
  console.log(result.answer, 'Page', result.citations[0]?.metadata.page);
}

main().catch((error) => {
  console.error(error.message);
  process.exitCode = 1;
});
