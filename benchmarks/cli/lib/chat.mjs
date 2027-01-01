import { isDeepStrictEqual } from 'node:util';

export const workload = {
  prompt: 'List all the integers from 1 through 100 in order, one per line.',
  maxTokens: 64,
  provider: 'cpu',
  threads: 4,
  template: 'embedded',
  temperature: 0,
  cache: 'fresh-context',
};

export function check(value, message) {
  if (!value) throw new Error(message);
}

export function median(values) {
  if (!values.length) return null;
  const sorted = values.toSorted((a, b) => a - b);
  const mid = Math.floor(values.length / 2);
  return sorted.length % 2
    ? sorted[mid]
    : sorted[mid - 1] + (sorted[mid] - sorted[mid - 1]) / 2;
}

const digest = (value) =>
  typeof value === 'string' && /^[a-f0-9]{64}$/.test(value);
const positive = (value) => Number.isFinite(value) && value > 0;

/** Validate raw observations and always recompute summaries on import. */
export function summarize(report) {
  const { engine, configuration, runnerSha256, raw } = report;
  check(
    report.suite === 'chat' &&
      report.schema === 1 &&
      ['local', 'llama.cpp', 'runanywhere'].includes(engine) &&
      raw.engine === engine,
    'Expected a v1 chat report',
  );
  check(
    Number.isSafeInteger(configuration.memoryBytes) &&
      configuration.memoryBytes > 0 &&
      Number.isSafeInteger(configuration.modelBytes) &&
      configuration.modelBytes > 0,
    'Missing host or model size',
  );
  check(
    digest(configuration.modelSha256) && digest(runnerSha256),
    'Missing model or runner fingerprint',
  );
  for (const field of [
    'device',
    'conditions',
    'quantisation',
    'platform',
    'arch',
    'cpu',
    'os',
  ]) {
    check(
      typeof configuration[field] === 'string' && configuration[field].trim(),
      'Missing ' + field,
    );
  }
  check(
    isDeepStrictEqual(configuration.workload, workload),
    'Unsupported workload',
  );
  const external = engine === 'runanywhere';
  for (const field of [
    'provider',
    'threads',
    'template',
    'temperature',
    'cache',
  ]) {
    if (external && ['threads', 'template', 'cache'].includes(field)) continue;
    check(raw[field] === workload[field], 'Unexpected setting: ' + field);
  }
  check(
    positive(raw.loadMs) &&
      (raw.peakRssBytes === null ||
        (Number.isSafeInteger(raw.peakRssBytes) && raw.peakRssBytes > 0)),
    'Invalid load or peak RSS',
  );
  check(
    Number.isInteger(configuration.repetitions) &&
      configuration.repetitions >= 1 &&
      configuration.repetitions <= 1000 &&
      Array.isArray(raw.rows) &&
      raw.rows.length === configuration.repetitions + 1,
    'Expected one warmup followed by all repetitions',
  );
  check(
    raw.timing === undefined || (!external && raw.timing === 'sampled'),
    'Unknown timing method',
  );
  check(
    (raw.prompt === undefined || raw.prompt === workload.prompt) &&
      (raw.maxTokens === undefined || raw.maxTokens === workload.maxTokens),
    'Unexpected runner workload',
  );
  for (const row of raw.rows) {
    if (raw.timing === 'sampled') {
      check(
        positive(row.lastMs) &&
          row.lastMs <= row.elapsedMs &&
          (row.tokens === 1
            ? row.lastMs === row.firstMs
            : row.lastMs > row.firstMs),
        'Invalid final token timestamp',
      );
    }
    check(
      positive(row.firstMs) &&
        positive(row.elapsedMs) &&
        row.elapsedMs > row.firstMs &&
        (external
          ? Number.isSafeInteger(row.reportedTokens) && row.reportedTokens >= 0
          : Number.isInteger(row.tokens) &&
            row.tokens >= 1 &&
            row.tokens <= workload.maxTokens) &&
        digest(row.outputSha256),
      'Invalid chat sample',
    );
  }
  const timed = raw.rows.slice(1);
  // The pinned RunAnywhere API and native log disagree on output counts.
  const rates = external
    ? []
    : timed
        .filter((row) => row.tokens > 1)
        .map(
          (row) =>
            ((row.tokens - 1) * 1000) /
            ((raw.timing === 'sampled' ? row.lastMs : row.elapsedMs) -
              row.firstMs),
        );
  check(rates.every(positive), 'Invalid decode rate');
  return {
    engine,
    comparisonBlocker: external
      ? 'Unverified context, cache and token accounting'
      : null,
    runnerSha256,
    loadMs: raw.loadMs,
    peakRssBytes: raw.peakRssBytes,
    medianFirstTokenMs: median(timed.map((row) => row.firstMs)),
    medianDecodeTokensPerSecond: median(rates),
    decodeSamples: rates.length,
    medianElapsedMs: median(timed.map((row) => row.elapsedMs)),
  };
}

/** Side-by-side measures only for identical input, environment and output. */
export function compare(reports) {
  check(reports.length >= 2, 'Supply at least two chat reports');
  const summaries = reports.map(summarize);
  check(
    summaries.every((s) => !s.comparisonBlocker),
    'Unverified RunAnywhere context, cache and token accounting. Keep these diagnostics separate.',
  );
  const [first, ...rest] = reports;
  check(
    typeof first.version === 'string' && first.version.trim(),
    'Missing benchmark version',
  );
  check(
    reports.every(
      (r) =>
        r.version === first.version && r.runnerSha256 === first.runnerSha256,
    ),
    'Different suite or Rust runner builds',
  );
  for (const other of rest) {
    check(
      isDeepStrictEqual(first.configuration, other.configuration) &&
        first.raw.timing === other.raw.timing,
      'Incompatible device, model, workload or conditions',
    );
    check(
      first.raw.rows.every(
        (row, i) =>
          row.outputSha256 === other.raw.rows[i].outputSha256 &&
          row.tokens === other.raw.rows[i].tokens,
      ),
      'Different generated output or token count',
    );
  }
  return { configuration: first.configuration, summaries };
}
