import { execFileSync, spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';

const root = resolve(__dirname, '../../../..');
if (!process.env.LI_RETRIEVE_BIN) {
  execFileSync(
    'cargo',
    [
      'build',
      '--locked',
      '--manifest-path',
      'rust/Cargo.toml',
      '-p',
      'local-intelligence-retrieval',
      '--example',
      'retrieve',
    ],
    { cwd: root, stdio: 'inherit' },
  );
}
const bin =
  process.env.LI_RETRIEVE_BIN ??
  resolve(
    root,
    process.env.CARGO_TARGET_DIR ?? 'rust/target',
    'debug/examples/retrieve',
  );

// Keep a Rust module alive across calls, just like the mobile bridge. Each
// request gets one line with either the native JSON response or an error.
const child = spawn(bin, ['--stream'], { stdio: ['pipe', 'pipe', 'inherit'] });
const pending: {
  resolve: (response: string) => void;
  reject: (error: Error) => void;
}[] = [];
createInterface({ input: child.stdout }).on('line', (line) => {
  const request = pending.shift();
  if (!request) throw new Error('Unexpected Rust response');
  const response = JSON.parse(line);
  if ('Err' in response) request.reject(new Error(response.Err));
  else request.resolve(response.Ok);
});

function fail(error: Error) {
  for (const request of pending.splice(0)) request.reject(error);
}
child.on('error', fail);
child.on('exit', (code) => fail(new Error(`Retrieval exited with ${code}`)));
afterAll(() => {
  child.stdin.end();
});

export function executeRetrieval(request: string) {
  return new Promise<string>((resolve, reject) => {
    pending.push({ resolve, reject });
    child.stdin.write(request + '\n');
  });
}

export function temporaryDatabase() {
  const directory = mkdtempSync(join(tmpdir(), 'li-storage-'));
  return {
    databasePath: join(directory, 'test.sqlite'),
    cleanup: () => rmSync(directory, { recursive: true, force: true }),
  };
}

export function rustRequest(request: Record<string, unknown>) {
  return JSON.parse(
    execFileSync(bin, [], {
      encoding: 'utf8',
      input: JSON.stringify(request),
    }),
  );
}
