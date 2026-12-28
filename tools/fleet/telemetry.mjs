// All dimensions are closed enums, booleans, quantized durations or catalog IDs.
// Never persist a device payload, even when a report fails validation.
const platforms = ['android', 'ios', 'linux', 'windows', 'macos', 'other'];
const architectures = ['aarch64', 'x86_64', 'arm', 'x86', 'other'];
const phases = ['verify', 'download', 'inference'];
const outcomes = ['ok', 'missing', 'integrity', 'unsupported', 'failed'];
const buckets = [1, 2, 4, 8, 16, 32, 64];

export function hardware(info) {
  if (
    !Number.isSafeInteger(info?.cpuThreads) ||
    info.cpuThreads < 1 ||
    typeof info.simd !== 'boolean'
  )
    return undefined;
  return {
    platform: platforms.includes(info?.platform) ? info.platform : 'other',
    architecture: architectures.includes(info?.architecture)
      ? info.architecture
      : 'other',
    threads: buckets.find((n) => n >= info.cpuThreads) ?? 64,
    simd: info.simd,
  };
}

export function validReport(r, modelIds) {
  const h = r.hardware;
  return (
    r.consent === true &&
    Number.isSafeInteger(r.version) &&
    modelIds.includes(r.modelId) &&
    phases.includes(r.phase) &&
    outcomes.includes(r.outcome) &&
    Number.isInteger(r.elapsedMs) &&
    r.elapsedMs >= 0 &&
    r.elapsedMs <= 600000 &&
    r.elapsedMs % 10 === 0 &&
    (h === undefined ||
      (h &&
        typeof h === 'object' &&
        !Array.isArray(h) &&
        Object.keys(h).length === 4 &&
        platforms.includes(h.platform) &&
        architectures.includes(h.architecture) &&
        buckets.includes(h.threads) &&
        typeof h.simd === 'boolean'))
  );
}

export function telemetry(db, retentionDays, now) {
  if (
    !Number.isInteger(retentionDays) ||
    retentionDays < 1 ||
    retentionDays > 30
  )
    throw new Error('Expected telemetry retention of 1 to 30 days');
  db.exec(`
    PRAGMA secure_delete = ON;
    CREATE TABLE IF NOT EXISTS hardware (
      device TEXT PRIMARY KEY, platform TEXT, architecture TEXT, threads INTEGER, simd INTEGER, seen INTEGER
    );
    CREATE TABLE IF NOT EXISTS measurements (
      device TEXT, model TEXT, phase TEXT, version INTEGER, outcome TEXT, elapsed INTEGER, seen INTEGER,
      PRIMARY KEY (device, model, phase)
    );
  `);
  const remove = (device) => {
    db.prepare('DELETE FROM measurements WHERE device=?').run(device);
    db.prepare('DELETE FROM hardware WHERE device=?').run(device);
  };
  function expire() {
    const cutoff = now() - retentionDays * 86400000;
    db.prepare('DELETE FROM measurements WHERE seen <= ?').run(cutoff);
    db.prepare('DELETE FROM hardware WHERE seen <= ?').run(cutoff);
  }
  expire();
  function save(device, r) {
    const time = now();
    const h = r.hardware;
    if (h)
      db.prepare('INSERT OR REPLACE INTO hardware VALUES (?,?,?,?,?,?)').run(
        device,
        h.platform,
        h.architecture,
        h.threads,
        Number(h.simd),
        time,
      );
    db.prepare(
      'INSERT OR REPLACE INTO measurements VALUES (?,?,?,?,?,?,?)',
    ).run(device, r.modelId, r.phase, r.version, r.outcome, r.elapsedMs, time);
  }
  function summary(models) {
    expire();
    const hardware = db
      .prepare(
        'SELECT platform,architecture,threads,simd,COUNT(*) AS devices FROM hardware GROUP BY platform,architecture,threads,simd ORDER BY devices DESC',
      )
      .all()
      .map((row) => ({ ...row, simd: Boolean(row.simd) }));
    const comparisons = [];
    // One observation per device per model and phase. Sort successful samples
    // before computing nearest-rank percentiles. Failed runs do not skew latency.
    for (const row of db
      .prepare(
        'SELECT model,phase,elapsed,outcome FROM measurements ORDER BY model,phase,elapsed',
      )
      .iterate()) {
      let group = comparisons.at(-1);
      if (!group || group.modelId !== row.model || group.phase !== row.phase) {
        group = {
          modelId: row.model,
          phase: row.phase,
          devices: 0,
          errors: {},
          values: [],
        };
        comparisons.push(group);
      }
      group.devices++;
      if (row.outcome === 'ok') group.values.push(row.elapsed);
      else group.errors[row.outcome] = (group.errors[row.outcome] ?? 0) + 1;
    }
    return {
      retentionDays,
      models,
      hardware,
      comparisons: comparisons.map(({ values, ...row }) => ({
        ...row,
        successful: values.length,
        p50Ms: values[Math.ceil(values.length * 0.5) - 1] ?? null,
        p95Ms: values[Math.ceil(values.length * 0.95) - 1] ?? null,
      })),
    };
  }
  return { remove, expire, save, summary };
}
