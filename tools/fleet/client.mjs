import { hardware } from './telemetry.mjs';

function outcome(error) {
  const code = error?.code ?? error?.message?.split?.(':', 1)[0];
  if (code === 'MODEL_NOT_FOUND') return 'missing';
  if (code === 'MODEL_INTEGRITY') return 'integrity';
  if (code === 'MODEL_UNSUPPORTED') return 'unsupported';
  return 'failed';
}

// Explicit one-shot management calls. No startup hooks or background polling.
export function fleet(endpoint, token) {
  const url = new URL(endpoint);
  if (
    url.username ||
    url.password ||
    url.search ||
    url.hash ||
    url.pathname !== '/' ||
    (url.protocol !== 'https:' &&
      !(
        url.protocol === 'http:' &&
        ['127.0.0.1', '[::1]'].includes(url.hostname)
      ))
  ) {
    throw new Error('Expected an HTTPS origin or loopback HTTP address');
  }
  async function call(method, path, body) {
    const res = await fetch(new URL(path, url), {
      method,
      redirect: 'error',
      signal: AbortSignal.timeout(15000),
      headers: {
        authorization: 'Bearer ' + token,
        'content-type': 'application/json',
      },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    if (!res.ok) {
      await res.body?.cancel();
      throw new Error('Fleet request failed with status ' + res.status);
    }
    return res.json();
  }
  const assignment = () => call('GET', '/v1/assignment');
  const checkIn = (version, health) =>
    call('POST', '/v1/check-in', { version, health });
  let assigned;
  let epoch = 0;
  const uploads = new Set();
  // A failed upload must not change an inference outcome or leak a raw error.
  async function record(enabled, version, modelId, phase, info, run) {
    if (
      enabled !== true ||
      assigned?.version !== version ||
      !assigned?.modelIds.includes(modelId)
    )
      return run();
    const started = performance.now();
    const current = epoch;
    let status = 'ok';
    try {
      return await run();
    } catch (error) {
      status = outcome(error);
      throw error;
    } finally {
      if (epoch === current) {
        const elapsedMs = Math.min(
          600000,
          Math.round((performance.now() - started) / 10) * 10,
        );
        const upload = call('POST', '/v1/telemetry', {
          consent: true,
          version,
          modelId,
          phase,
          outcome: status,
          elapsedMs,
          hardware: info,
        }).catch(() => null);
        uploads.add(upload);
        await upload;
        uploads.delete(upload);
      }
    }
  }
  return {
    enroll: () => call('POST', '/v1/devices', {}),
    devices: () => call('GET', '/v1/devices'),
    revoke: (id) => call('DELETE', '/v1/devices/' + encodeURIComponent(id)),
    rollout: (config) => call('POST', '/v1/rollouts', config),
    history: () => call('GET', '/v1/rollouts'),
    summary: () => call('GET', '/v1/summary'),
    async withdraw() {
      epoch++;
      assigned = undefined;
      await Promise.all(uploads);
      return call('DELETE', '/v1/telemetry');
    },
    measure({ version, modelId, telemetry }, run) {
      return record(telemetry, version, modelId, 'inference', undefined, run);
    },
    assignment,
    checkIn,
    async sync({ execute, modelRoot, download = false, telemetry = false }) {
      if (telemetry !== true) {
        assigned = undefined;
        epoch++;
      }
      const startedEpoch = epoch;
      const { version, modelIds } = await assignment();
      const catalog = new Set(
        (await execute({ op: 'model.list' })).map((m) => m.id),
      );
      if (
        !Number.isSafeInteger(version) ||
        version < 0 ||
        !Array.isArray(modelIds) ||
        modelIds.length > catalog.size ||
        new Set(modelIds).size !== modelIds.length ||
        !modelIds.every((id) => catalog.has(id))
      ) {
        throw new Error('Fleet assignment incompatible with this SDK');
      }
      await checkIn(version, 'pending');
      const optedIn = telemetry === true && startedEpoch === epoch;
      let info;
      if (optedIn) {
        assigned = { version, modelIds: [...modelIds] };
        try {
          info = hardware(await execute({ op: 'device' }));
        } catch {
          /* Inventory is optional, even for consenting devices. */
        }
      } else {
        assigned = undefined;
      }
      try {
        for (const profile of modelIds) {
          const mode = download === true ? 'download' : 'verify';
          await record(optedIn, version, profile, mode, info, async () => {
            const [installed] = await execute({
              op: 'model.prepare',
              profile,
              mode,
              modelRoot,
            });
            if (installed?.id !== profile || installed.verified !== true)
              throw new Error('SDK did not verify the assigned model');
          });
        }
      } catch {
        await checkIn(version, 'error');
        throw new Error('Local model preparation failed');
      }
      await checkIn(version, 'ready');
      return { version, modelIds };
    },
  };
}
