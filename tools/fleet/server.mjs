import {
  createHash,
  randomBytes,
  randomInt,
  randomUUID,
  timingSafeEqual,
} from 'node:crypto';
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { DatabaseSync } from 'node:sqlite';
import { pathToFileURL } from 'node:url';
import { telemetry, validReport } from './telemetry.mjs';

const models = JSON.parse(
  readFileSync(
    new URL('../../rust/sdk/src/catalog.json', import.meta.url),
    'utf8',
  ),
).map(({ id, name, operation }) => ({ id, name, operation }));
const catalog = new Set(models.map((m) => m.id));
const assets = new Map([
  ['/', ['dashboard.html', 'text/html']],
  ['/dashboard.css', ['dashboard.css', 'text/css']],
  ['/dashboard.mjs', ['dashboard.mjs', 'text/javascript']],
]);
const digest = (token) => createHash('sha256').update(token).digest();
class HttpError extends Error {
  constructor(status, message) {
    super(message);
    this.status = status;
  }
}
function requireInput(valid) {
  if (!valid) throw new HttpError(400, 'Invalid request');
}

async function body(req, keys) {
  requireInput(
    req.headers['content-type']?.split(';')[0] === 'application/json',
  );
  const chunks = [];
  let size = 0;
  for await (const chunk of req) {
    size += chunk.length;
    if (size > 4096) throw new HttpError(413, 'Request too large');
    chunks.push(chunk);
  }
  let value;
  try {
    value = JSON.parse(Buffer.concat(chunks).toString());
  } catch {
    throw new HttpError(400, 'Expected JSON');
  }
  requireInput(
    value &&
      typeof value === 'object' &&
      !Array.isArray(value) &&
      Object.keys(value).every((key) => keys.includes(key)),
  );
  return value;
}

export function createFleet({
  database,
  adminToken,
  retentionDays = 7,
  now = Date.now,
}) {
  if (
    typeof adminToken !== 'string' ||
    !/^[A-Za-z0-9_-]{43,128}$/.test(adminToken)
  )
    throw new Error(
      'Provide FLEET_ADMIN_TOKEN as a random base64url secret (at least 32 bytes)',
    );
  const admin = digest(adminToken);
  const db = new DatabaseSync(database);
  const metrics = telemetry(db, retentionDays, now);
  db.exec(`
    CREATE TABLE IF NOT EXISTS devices (
      id TEXT PRIMARY KEY, credential BLOB UNIQUE, bucket INTEGER NOT NULL,
      health TEXT, reportedVersion INTEGER, lastSeen INTEGER
    );
    CREATE TABLE IF NOT EXISTS rollouts (
      version INTEGER PRIMARY KEY, modelIds TEXT NOT NULL, percent INTEGER NOT NULL,
      deviceId TEXT, createdAt INTEGER NOT NULL
    );
  `);
  const assignment = db.prepare(`SELECT version, modelIds FROM rollouts
    WHERE deviceId=? OR (deviceId IS NULL AND percent>?) ORDER BY version DESC LIMIT 1`);
  function desired(device) {
    const row = assignment.get(device.id, device.bucket);
    return row
      ? { version: row.version, modelIds: JSON.parse(row.modelIds) }
      : { version: 0, modelIds: [] };
  }
  async function route(req) {
    const bearer = /^Bearer ([A-Za-z0-9_-]{43,128})$/.exec(
      req.headers.authorization ?? '',
    );
    if (!bearer) throw new HttpError(401, 'Unauthorized');
    const credential = digest(bearer[1]);
    const route = req.method + ' ' + req.url;
    if (
      [
        'GET /v1/assignment',
        'POST /v1/check-in',
        'POST /v1/telemetry',
        'DELETE /v1/telemetry',
      ].includes(route)
    ) {
      // Read before authenticating the final update so revocation during an
      // in-flight upload takes effect before the database mutation.
      const report =
        route === 'POST /v1/telemetry'
          ? await body(req, [
              'consent',
              'version',
              'modelId',
              'phase',
              'outcome',
              'elapsedMs',
              'hardware',
            ])
          : req.method === 'POST'
            ? await body(req, ['version', 'health'])
            : null;
      const device = db
        .prepare('SELECT id,bucket FROM devices WHERE credential=?')
        .get(credential);
      if (!device) throw new HttpError(401, 'Unauthorized');
      if (route === 'DELETE /v1/telemetry') {
        metrics.remove(device.id);
        return { deleted: true };
      }
      const target = desired(device);
      if (!report) return target;
      if (route === 'POST /v1/telemetry') {
        if (target.version !== report.version)
          throw new HttpError(409, 'Assignment changed');
        requireInput(validReport(report, target.modelIds));
        metrics.save(device.id, report);
        return { accepted: true };
      }
      requireInput(
        Number.isSafeInteger(report.version) &&
          ['ready', 'error', 'pending'].includes(report.health),
      );
      if (target.version !== report.version)
        throw new HttpError(409, 'Assignment changed');
      db.prepare(
        'UPDATE devices SET health=?,reportedVersion=?,lastSeen=? WHERE id=?',
      ).run(report.health, report.version, Date.now(), device.id);
      return { accepted: true };
    }
    if (!timingSafeEqual(credential, admin))
      throw new HttpError(401, 'Unauthorized');
    if (route === 'GET /v1/summary') return metrics.summary(models);
    if (route === 'POST /v1/devices') {
      await body(req, []);
      const id = randomUUID();
      const token = randomBytes(32).toString('base64url');
      db.prepare(
        'INSERT INTO devices(id,credential,bucket) VALUES (?,?,?)',
      ).run(id, digest(token), randomInt(100));
      return { id, token };
    }
    if (route === 'GET /v1/devices') {
      return db
        .prepare(
          'SELECT id,bucket,credential IS NULL AS revoked,health,reportedVersion,lastSeen FROM devices ORDER BY id',
        )
        .all()
        .map((row) => ({
          id: row.id,
          revoked: Boolean(row.revoked),
          health: row.health,
          reportedVersion: row.reportedVersion,
          lastSeen: row.lastSeen,
          desiredVersion: row.revoked ? null : desired(row).version,
        }));
    }
    const revoke = /^DELETE \/v1\/devices\/([a-f0-9-]{36})$/.exec(route);
    if (revoke) {
      metrics.remove(revoke[1]);
      const result = db
        .prepare('UPDATE devices SET credential=NULL WHERE id=?')
        .run(revoke[1]);
      if (!result.changes) throw new HttpError(404, 'Unknown device');
      return { revoked: true };
    }
    if (route === 'GET /v1/rollouts') {
      return db
        .prepare('SELECT * FROM rollouts ORDER BY version DESC LIMIT 100')
        .all()
        .map((row) => ({ ...row, modelIds: JSON.parse(row.modelIds) }));
    }
    if (route === 'POST /v1/rollouts') {
      const {
        modelIds,
        percent = 100,
        deviceId,
      } = await body(req, ['modelIds', 'percent', 'deviceId']);
      requireInput(
        Array.isArray(modelIds) &&
          new Set(modelIds).size === modelIds.length &&
          modelIds.every((id) => catalog.has(id)) &&
          Number.isInteger(percent) &&
          percent >= 1 &&
          percent <= 100,
      );
      if (deviceId !== undefined) {
        requireInput(
          percent === 100 &&
            typeof deviceId === 'string' &&
            db
              .prepare(
                'SELECT id FROM devices WHERE id=? AND credential IS NOT NULL',
              )
              .get(deviceId),
        );
      }
      const { lastInsertRowid: version } = db
        .prepare(
          'INSERT INTO rollouts(modelIds,percent,deviceId,createdAt) VALUES (?,?,?,?)',
        )
        .run(JSON.stringify(modelIds), percent, deviceId ?? null, Date.now());
      return { version };
    }
    throw new HttpError(404, 'Unknown endpoint');
  }

  const server = createServer(
    { requestTimeout: 15000, headersTimeout: 10000 },
    async (req, res) => {
      res.setHeader('content-type', 'application/json');
      res.setHeader('cache-control', 'no-store');
      res.setHeader('x-content-type-options', 'nosniff');
      res.setHeader('referrer-policy', 'no-referrer');
      res.setHeader(
        'content-security-policy',
        "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
      );
      try {
        const asset = req.method === 'GET' && assets.get(req.url);
        if (asset) {
          res.setHeader('content-type', asset[1] + '; charset=utf-8');
          return res.end(readFileSync(new URL(asset[0], import.meta.url)));
        }
        res.end(JSON.stringify(await route(req)));
      } catch (error) {
        res.statusCode = error instanceof HttpError ? error.status : 500;
        res.end(
          JSON.stringify({
            error:
              error instanceof HttpError ? error.message : 'Internal error',
          }),
        );
      }
    },
  );
  const cleanup = setInterval(() => {
    try {
      metrics.expire();
    } catch {
      console.error('Fleet telemetry cleanup failed');
    }
  }, 3600000);
  cleanup.unref();
  server.once('close', () => {
    clearInterval(cleanup);
    db.close();
  });
  return server;
}

if (
  process.argv[1] &&
  import.meta.url === pathToFileURL(process.argv[1]).href
) {
  process.umask(0o077);
  const database = process.env.FLEET_DB;
  if (!database)
    throw new Error(
      'Set FLEET_DB to a persistent SQLite path in a private directory',
    );
  const port = Number(process.env.FLEET_PORT ?? 8787);
  const server = createFleet({
    database,
    adminToken: process.env.FLEET_ADMIN_TOKEN,
    retentionDays: Number(process.env.FLEET_RETENTION_DAYS ?? 7),
  });
  server.listen(port, '127.0.0.1', () =>
    console.log(
      'Fleet service listening on 127.0.0.1:' + server.address().port,
    ),
  );
}
