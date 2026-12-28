# Optional self-hosted fleet management

Use this small, single-process Node service when an administrator needs to assign catalog models and see whether devices verified them. The SDK runs independently. No startup hook, background reporting or remote inference is added. A device contacts the service only when your application calls the [client](client.mjs).

## Run on a private host

Use Node 22.13 or later with `node:sqlite`. The service reads the [SDK catalog](../../rust/sdk/src/catalog.json) at startup. Run from the repository root. Inject a random admin token through your secret manager. For a local session, you can generate one in the shell.

```sh
export FLEET_ADMIN_TOKEN="$(node -p "require('node:crypto').randomBytes(32).toString('base64url')")"
mkdir -p -m 700 "$HOME/.local-intelligence-fleet"
export FLEET_DB="$HOME/.local-intelligence-fleet/fleet.sqlite"
node tools/fleet/server.mjs
```

The service listens on `127.0.0.1:8787`. Override the port with `FLEET_PORT`. For remote clients use a private HTTPS reverse proxy with access controls, request limits and credential redaction. Avoid logging authorization headers and request or response bodies. The client refuses cleartext connections outside numeric loopback addresses and refuses redirects.

Keep the admin token on the management host. Restarting with a new token replaces admin access. The SQLite database contains device credential hashes, opaque IDs, rollout membership, assignments, timestamps and reported health. Protect the file and backups as operational data. The service has a single administrator role and no built-in TLS, audit trail or high-availability setup.

## Enroll devices and assign models

The following snippets run in separate administrator and device processes. Supply the same admin secret to the service and administrator client. Transfer the one-time enrollment token through your existing secure provisioning channel and save it in the device's secure storage.

```js
import { fleet } from './tools/fleet/client.mjs';

const admin = fleet('http://127.0.0.1:8787', process.env.FLEET_ADMIN_TOKEN);
const { id, token } = await admin.enroll();
// Provision token on the intended device. Keep id for management.
await admin.rollout({ deviceId: id, modelIds: ['pp-ocrv4'] });
const devices = await admin.devices();
const policies = await admin.history();
```

A rollout creates a new version. Omit `deviceId` to target the fleet. Use `percent: 10` to start with a stable, randomly assigned cohort, then publish the same list at `percent: 100` to include everyone. The percentage is a bucket threshold, so a small fleet may have no participants. Each device, including a new enrollment, receives the newest matching policy. A later fleet-wide release supersedes an earlier per-device assignment. Devices without a policy receive version 0 and an empty list.

To roll back, publish the previous model list as a new version. An empty list clears the desired assignment. Neither reassignment nor `await admin.revoke(id)` deletes cached files. Revocation prevents further access with that device token. Re-enroll to issue a fresh credential. Server history returns the latest 100 releases.

## Verify from a device

```js
import { execute } from '@local-intelligence/sdk';
import { fleet } from './tools/fleet/client.mjs';

const client = fleet('https://fleet.example.org', deviceToken);
const { version, modelIds } = await client.sync({
  execute,
  modelRoot: '/private/app/models',
});
```

The client validates IDs against the installed SDK and calls `model.prepare` in offline verification mode for each model. Pass `download: true` explicitly to allow SDK-managed model downloads. The service cannot specify a URL, local path or executable operation. The application still chooses which verified models to use. Check platform compatibility and model licenses before rolling out a package.

By default the client reports only the policy version and `pending`, `ready` or `error`. Readiness indicates model file verification. It does not measure inference quality. If a policy changes mid-run, the server rejects stale reports with HTTP 409. Call `sync` again to pick up the new version. Offline devices retain their installed files. Schedule retries in your application and compare `lastSeen` (Unix milliseconds), `reportedVersion` and `desiredVersion` before relying on a report.

## Admin dashboard

Open [the local console](http://127.0.0.1:8787/) and enter the management token. The server delivers a public static login screen. The browser requests fleet data only with an admin credential, keeps the token in memory and clears the console when you lock it or leave the page. Avoid shared browser profiles. The dashboard loads no external assets and manual refresh fetches fresh data.

Choose **New rollout**, select one or more models and set a percentage. Start with a small test cohort and compare verification errors and the number of devices on target before increasing the percentage. **Restore** copies a previous version's model list and scope into a new rollout after confirmation. Restoring a 100% policy targets the entire fleet, including devices with more recent individual assignments. No action deletes model files. Use the admin API for enrollment, revocation, assigning an empty model list or targeting a specific device.

## Optional inventory and measurements

The application obtains and records consent. The client never enables measurements from an assignment. Pass the literal boolean `true` to a sync call only when the device user has opted in. To measure inference, wrap a local function with the same client instance and consent flag. Supply a model ID from the synchronized list.

```js
const telemetry = settings.shareModelDiagnostics === true;
const { version } = await client.sync({ execute, modelRoot, telemetry });
const result = await client.measure(
  { version, modelId: 'pp-ocrv4', telemetry },
  () => execute({ op: 'ocr', modelRoot, imagePath }),
);
```

The local function receives no server instructions. The wrapper returns its original result or rethrows its error. Only opted-in, locally validated assignments can produce measurements. Reporting is best effort. A failed upload can delay the call by the request timeout but does not turn a successful inference into a failure.

- Inventory contains an OS family, CPU architecture family, a thread tier rounded up to 1, 2, 4, 8, 16, 32 or 64 (capped at 64) and SIMD availability. An SDK without these fields skips inventory.
- Each report has an assigned model ID, policy version, phase (`verify`, `download` or `inference`), elapsed time rounded to 10 ms and capped at 600,000 ms, and an outcome (`ok`, `missing`, `integrity`, `unsupported` or `failed`). The server rejects unrecognized fields. No prompts, paths, responses, usernames, hostnames, raw error details or device serial numbers are sent.
- The service stores the latest inventory and the latest measurement for each enrolled device, model and phase, with receipt times. Summaries group by model and phase across rollout versions. Median and p95 use nearest ranks on successful samples only. Measurements from different devices or inputs are observational, unsuitable for controlled speed comparisons. The dashboard reports aggregate counts. Small cohorts can still identify individual devices.

To withdraw, disable the consent setting, stop other clients for that device and call `await client.withdraw()`. This invalidates outstanding measurements from the same client and deletes its optional records. Retry if offline. Any subsequent opt-in sync starts reporting again. Admin revocation also removes those records. Normal assignment and health history remain independent of telemetry.

Set `FLEET_RETENTION_DAYS` to 1–30 (default 7). Optional records expire at startup, before a summary and during hourly cleanup. Backup retention is the operator's responsibility.

## HTTP interface and tests

All API routes require an `Authorization: Bearer <token>` header. POST requests require a JSON object up to 4 KiB.

| Role | Method and path | Request or result |
| --- | --- | --- |
| Admin | POST /v1/devices | Send `{}` to receive an ID and a token once |
| Admin | GET /v1/summary | Model catalog, hardware totals, retention and performance comparisons |
| Admin | GET /v1/devices | Reported health, timestamps and versions |
| Admin | DELETE /v1/devices/{id} | Revoke a credential |
| Admin | POST /v1/rollouts | Send `modelIds` with optional `percent` (1–100) or `deviceId` |
| Admin | GET /v1/rollouts | Recent policies, newest first |
| Device | GET /v1/assignment | Desired `version` and `modelIds` |
| Device | POST /v1/check-in | Send `version` and `health` |
| Device | POST /v1/telemetry | Send `consent: true`, `version`, `modelId`, `phase`, `elapsedMs`, `outcome` and optional `hardware` |
| Device | DELETE /v1/telemetry | Delete optional measurements and inventory for this device |

Run `node --test tools/fleet/fleet.test.mjs` to test real loopback requests against temporary databases. To include a native verification test with an already installed `pp-ocrv4` package, run the following from the repository root.

```sh
cargo build --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features full --example parity
FLEET_TEST_PARITY=rust/target/debug/examples/parity FLEET_TEST_MODELS=./models node --test tools/fleet/fleet.test.mjs
```

With `playwright-core` and Google Chrome available, run `node --test tools/fleet/dashboard.smoke.cjs`. The test uses an isolated in-memory fleet, checks both mobile and desktop widths and verifies authentication, staging, restoration and locking.
