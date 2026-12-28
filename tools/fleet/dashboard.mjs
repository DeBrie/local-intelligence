const el = (id) => document.getElementById(id);
const modal = document.querySelector('dialog');
let key = '';
let restore;
let generation = 0;
async function api(path, body) {
  const response = await fetch('/v1/' + path, {
    method: body ? 'POST' : 'GET',
    redirect: 'error',
    headers: {
      authorization: 'Bearer ' + key,
      'content-type': 'application/json',
    },
    body: body ? JSON.stringify(body) : undefined,
  });
  if (!response.ok)
    throw new Error(
      response.status === 401
        ? 'Admin token rejected.'
        : 'Request failed (' + response.status + ').',
    );
  return response.json();
}
function table(id, headers, rows, empty) {
  const dest = el(id);
  dest.replaceChildren();
  if (!rows.length) {
    const msg = document.createElement('p');
    msg.textContent = empty;
    dest.append(msg);
    return;
  }
  const grid = document.createElement('table');
  const head = grid.createTHead().insertRow();
  for (const title of headers) {
    const th = document.createElement('th');
    th.textContent = title;
    head.append(th);
  }
  const body = grid.createTBody();
  for (const row of rows) {
    const tr = body.insertRow();
    for (const value of row)
      tr.insertCell().append(
        value instanceof Node ? value : String(value ?? '—'),
      );
  }
  dest.append(grid);
}
function openDialog(policy) {
  restore = policy;
  el('title').textContent = policy
    ? 'Restore version ' + policy.version
    : 'New rollout';
  el('scope').textContent = policy
    ? (policy.modelIds.join(', ') || 'Clear assignment') +
      ' · ' +
      (policy.deviceId || policy.percent + '% of fleet')
    : 'Start with a small cohort. Increase the percentage in a later rollout to include more devices.';
  el('selection').hidden = Boolean(policy);
  el('models').disabled = el('percent').disabled = Boolean(policy);
  el('apply').textContent = policy ? 'Restore policy' : 'Assign models';
  modal.showModal();
}
function render(devices, history, summary) {
  const active = devices.filter((d) => !d.revoked);
  const health = (d) =>
    d.revoked
      ? 'revoked'
      : d.reportedVersion === d.desiredVersion
        ? d.health
        : 'pending';
  el('active').textContent = active.length;
  el('ready').textContent = active.filter((d) => health(d) === 'ready').length;
  el('errors').textContent = active.filter((d) => health(d) === 'error').length;
  el('sharing').textContent = summary.hardware.reduce(
    (a, h) => a + h.devices,
    0,
  );
  el('retention').textContent =
    'Latest opt-in result per device, model and phase over ' +
    summary.retentionDays +
    ' days. Latency percentiles include successful reports only.';
  const names = new Map(summary.models.map((m) => [m.id, m]));
  el('models').replaceChildren(
    ...summary.models.map((m) => new Option(m.name, m.id)),
  );
  table(
    'comparison',
    [
      'Model',
      'Operation',
      'Phase',
      'Passed',
      'Median (ms)',
      'P95 (ms)',
      'Errors',
    ],
    summary.comparisons.map((m) => [
      names.get(m.modelId)?.name ?? m.modelId,
      names.get(m.modelId)?.operation,
      m.phase,
      m.successful + ' / ' + m.devices,
      m.p50Ms,
      m.p95Ms,
      Object.entries(m.errors)
        .map(([code, n]) => code + ' × ' + n)
        .join(', ') || '—',
    ]),
    'No opt-in measurements yet.',
  );
  table(
    'hardware',
    ['OS', 'CPU', 'Thread tier', 'SIMD', 'Devices'],
    summary.hardware.map((h) => [
      h.platform,
      h.architecture,
      h.threads,
      h.simd ? 'Yes' : 'No',
      h.devices,
    ]),
    'No devices have shared hardware details.',
  );
  table(
    'history',
    ['Version', 'Models', 'Target', 'Action'],
    history.map((p) => {
      const button = document.createElement('button');
      button.type = 'button';
      button.textContent = 'Restore';
      button.setAttribute('aria-label', 'Restore version ' + p.version);
      button.onclick = () => openDialog(p);
      return [
        p.version,
        p.modelIds.join(', ') || 'Clear assignment',
        p.deviceId ? p.deviceId.slice(0, 8) : p.percent + '%',
        button,
      ];
    }),
    'No rollouts yet.',
  );
  table(
    'devices',
    ['Device ID', 'Health', 'Assigned', 'Reported', 'Last check-in'],
    devices.map((d) => [
      d.id,
      health(d),
      d.desiredVersion,
      d.reportedVersion,
      d.lastSeen ? new Date(d.lastSeen).toLocaleString() : null,
    ]),
    'No enrolled devices.',
  );
}
function lock() {
  key = '';
  generation++;
  el('token').value = '';
  el('console').hidden = true;
  document.querySelector('nav').hidden = true;
  el('login').hidden = false;
  for (const id of [
    'devices',
    'hardware',
    'history',
    'comparison',
    'models',
    'notice',
    'scope',
    'ready',
    'active',
    'sharing',
    'errors',
  ])
    el(id).replaceChildren();
  restore = undefined;
  modal.close();
}
async function refresh(config) {
  const id = ++generation;
  el('notice').textContent = '';
  for (const button of document.querySelectorAll('button:not(#logout)'))
    button.disabled = true;
  try {
    if (config) await api('rollouts', config);
    if (generation !== id) return;
    const data = await Promise.all(
      ['devices', 'rollouts', 'summary'].map((path) => api(path)),
    );
    if (generation !== id) return;
    render(...data);
    el('login').hidden = true;
    el('console').hidden = false;
    document.querySelector('nav').hidden = false;
  } catch (error) {
    if (generation === id) {
      lock();
      el('notice').textContent = error.message;
    }
  } finally {
    for (const button of document.querySelectorAll('button'))
      button.disabled = false;
  }
}
el('login').onsubmit = (event) => {
  event.preventDefault();
  key = el('token').value;
  el('token').value = '';
  refresh();
};
el('logout').onclick = lock;
el('refresh').onclick = () => refresh();
el('open').onclick = () => openDialog();
el('cancel').onclick = () => modal.close();
el('rollout').onsubmit = (event) => {
  event.preventDefault();
  const policy = restore
    ? {
        modelIds: restore.modelIds,
        percent: restore.percent,
        deviceId: restore.deviceId ?? undefined,
      }
    : {
        modelIds: Array.from(el('models').selectedOptions, (o) => o.value),
        percent: +el('percent').value,
      };
  modal.close();
  refresh(policy);
};
window.addEventListener('pagehide', lock);
