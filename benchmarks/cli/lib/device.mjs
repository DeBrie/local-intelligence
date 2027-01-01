import { check, median } from './chat.mjs';

// Check the Android runner's summary against the raw BatteryManager counters.
function verifyEnergy(samples, source, mwh) {
  if (
    !['energyNwh', 'chargeUah'].includes(source) ||
    !Number.isFinite(mwh) ||
    mwh <= 0
  )
    return false;
  const values = samples.map((s) => s[source]);
  if (
    !values.every(
      (v, i) => Number.isFinite(v) && v > 0 && (!i || v <= values[i - 1]),
    )
  )
    return false;
  let loss = values[0] - values.at(-1);
  if (source === 'chargeUah') {
    const voltage = samples.map((s) => s.voltageMv);
    if (!voltage.every((v) => Number.isFinite(v) && v > 0)) return false;
    loss *= median(voltage);
  }
  return loss / 1e6 === mwh;
}

function increasing(samples, field) {
  return samples.every(
    (s, i) =>
      Number.isFinite(s[field]) &&
      s[field] >= 0 &&
      (!i || s[field] > samples[i - 1][field]),
  );
}

function android(report) {
  check(
    report.stopReason === 'complete' &&
      report.emulator === false &&
      report.config.emulator === false,
    'Expected a completed physical Android run',
  );
  const { samples, summary, requests, elapsedMs } = report.load;
  check(
    requests.length > 0 &&
      summary.requests === requests.length &&
      samples.length >= 2 &&
      increasing(samples, 'elapsedMs') &&
      increasing(requests, 'endMs') &&
      requests.every((r) => Number.isFinite(r.latencyMs) && r.latencyMs > 0),
    'Missing Android measurements',
  );
  const discharging = samples.every(
    (s) => s.plugged === 0 && s.batteryStatus === 3,
  );
  const energy = summary.deviceMwh;
  const valid =
    discharging &&
    samples.at(-1).elapsedMs - samples[0].elapsedMs >= 30000 &&
    verifyEnergy(samples, summary.energySource, energy);
  const window = Math.floor(requests.length / 5);
  const rate = (rows) =>
    (rows.length * 1000) /
    (rows.at(-1).endMs - rows[0].endMs + rows[0].latencyMs);
  return {
    platform: 'android',
    device: report.deviceModel,
    workload: report.config.workload,
    durationSeconds: elapsedMs / 1000,
    deviceMwh: valid ? energy : null,
    energySource: valid ? summary.energySource : null,
    energyUnavailable: valid
      ? null
      : (summary.energyUnavailable ?? 'invalid samples'),
    thermalStates: samples.map((s) => s.thermalStatus ?? null),
    firstCallsPerSecond: window >= 2 ? rate(requests.slice(0, window)) : null,
    lastCallsPerSecond: window >= 2 ? rate(requests.slice(-window)) : null,
  };
}

function apple(report) {
  check(
    report.environment === 'iOS-device' && report.status === 'complete',
    'Expected a completed physical iOS run',
  );
  const { samples } = report.phases.find((p) => p.name === 'load') ?? {};
  check(
    samples?.length >= 2 &&
      increasing(samples, 'seconds') &&
      samples.every(
        (s, i) =>
          Number.isSafeInteger(s.completed) &&
          s.completed >= 0 &&
          (!i || s.completed >= samples[i - 1].completed),
      ) &&
      report.completed > 0 &&
      report.completed === samples.at(-1).completed,
    'Missing iOS measurements',
  );
  const duration = samples.at(-1).seconds - samples[0].seconds;
  const discharging =
    duration >= 30 &&
    samples.every(
      ({ reading: r }, i) =>
        r.batteryState === 'unplugged' &&
        Number.isFinite(r.batteryPercent) &&
        r.batteryPercent >= 0 &&
        r.batteryPercent <= 100 &&
        (!i || r.batteryPercent <= samples[i - 1].reading.batteryPercent),
    );
  const drop =
    samples[0].reading.batteryPercent - samples.at(-1).reading.batteryPercent;
  const window = Math.floor((samples.length - 1) / 5);
  const rate = (a, b) => (b.completed - a.completed) / (b.seconds - a.seconds);
  return {
    platform: 'ios',
    device: report.hardware,
    workload: report.workload,
    durationSeconds: duration,
    batteryPercentagePoints: discharging ? drop : null,
    thermalStates: samples.map((s) => s.reading.thermal ?? null),
    firstCallsPerSecond: window >= 2 ? rate(samples[0], samples[window]) : null,
    lastCallsPerSecond:
      window >= 2 ? rate(samples.at(-1 - window), samples.at(-1)) : null,
  };
}

/** Show early/late throughput alongside OS thermal readings without inferring causation. */
export function device(report) {
  const summary = report.config ? android(report) : apple(report);
  const { firstCallsPerSecond: first, lastCallsPerSecond: last } = summary;
  check(
    Number.isFinite(summary.durationSeconds) &&
      summary.durationSeconds > 0 &&
      [first, last].every((v) => v === null || (Number.isFinite(v) && v >= 0)),
    'Invalid device timings',
  );
  return {
    ...summary,
    throughputChangePct:
      first > 0 && last !== null ? 100 * (last / first - 1) : null,
  };
}
