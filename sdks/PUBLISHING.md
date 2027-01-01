# Publishing Local Intelligence

Choose one version group and run its command at the repository root with Python 3.11 or newer. These examples assume SDK 0.3.0 and React Native 0.5.0 are the starting versions.

| Group | Example | GitHub tag | Distribution |
| --- | --- | --- | --- |
| Standalone SDKs | `python3 tools/release/versions.py sdk 0.3.1` | `0.3.1` | Node and web on npm, Flutter mobile archive, Dart bindings, PyPI, NuGet, crates.io, Maven Central, SwiftPM and C++ downloads |
| React Native | `python3 tools/release/versions.py rn 0.5.1` | `v0.5.1` | All packages under `libs/` on npm, starting with core |

Omit the version to validate and print the current one. The tool updates manifests, internal dependencies and lockfiles together. Review the diff and merge the bump into `main`. Use stable `X.Y.Z` versions. A new version is public release authorization.

## Automatic release

[CI](../.github/workflows/ci.yml) checks version consistency and runs the normal tests and mobile builds. The [release planner](../.github/workflows/release.yml) accepts a successful push run from this repository's current `main` commit. It compares each version to the highest stable tag for that group, with floors of SDK 0.1.0 and React Native 0.3.0. The latter was published without a tag. An outstanding bump is picked up by the next green run until tagged. Existing versions, PRs and failed CI runs cannot publish.

Use **Run workflow** on [Publish standalone SDKs](../.github/workflows/sdk-publish.yml) or [Publish React Native to npm](../.github/workflows/publish.yaml) for a rehearsal. Leave the optional `crates_run` field empty. Rehearsals build and check packages without publishing, tagging, signing or requesting registry credentials. Branch rehearsals use the workflow at the selected ref.

The workflows upload tested downloads to a draft GitHub release, verify their hashes, then make the release public and run the registry jobs. React Native keeps GitHub's latest designation. The SDK tag points at a child of the tested commit with a generated root SwiftPM manifest, sources, tests, licenses and `sdks/SHA256SUMS`. Framework URLs pin the tested archives. C++ consumers can extract a CMake archive and link `LocalIntelligence::SDK`. Keep model weights out of the release.

Crates.io rejects credentials from `workflow_run`. After the SDK release succeeds, a separate job dispatches the same workflow on `main` with the release run ID. The dispatch verifies the public SDK tag, the successful release job and the original green CI run, then publishes the four crates from that exact source commit. Check the separate dispatch run for the Rust result. To retry, run `gh workflow run sdk-publish.yml --ref main -f crates_run=RUN_ID` with the numeric ID of the original SDK release run while that version is current.

If an upload fails, use **Re-run failed jobs** on the original Actions run while its artifacts are retained. The tag prevents unrelated pushes from rebuilding that version. A retry checks existing files and skips matching uploads. Investigate any checksum or source conflict before issuing a new version. Never move a public tag or replace published files. If a Central deployment is still processing, check its [status](https://central.sonatype.com/publishing/deployments) before retrying.

npm can accept a tarball before it becomes visible to installers. The workflow waits up to an hour for core, then checks the remaining packages together. If npm reports processing, check the version and integrity before retrying. For authentication failures, audit the publisher settings below first.

### npm recovery and first publication

Run `npm whoami` with the package owner account. Audit every package separately with `python3 tools/release/npm_trust.py`. Add `--web` once the browser package exists. The audit checks the workflow filename, environment and direct publish permission across all connections. An expired or unvalidated connection may still have the expected settings. Review it in the [npm publisher settings](https://docs.npmjs.com/trusted-publishers/) if the job reports `ENEEDAUTH`. Never put an owner token in CI.

For the existing 0.2.1 and v0.4.0 releases, compare GitHub and npm before retrying an interrupted upload. From the repository root, use fresh directories for each set of original tarballs.

```sh
gh release download 0.2.1 --pattern 'local-intelligence-sdk-*.tgz' --dir tmp/sdk-0.2.1
gh release download v0.4.0 --pattern '*.tgz' --dir tmp/rn-0.4.0
python3 tools/release/npm_audit.py sdk 0.2.1 tmp/sdk-0.2.1
python3 tools/release/npm_audit.py rn 0.4.0 tmp/rn-0.4.0
```

The read-only audit checks the GitHub asset digests, archive manifests, npm integrity and latest tags independently of the checkout version. Missing uploads cause exit code 1. Stop on mismatched bytes or a newer release. After checking trust, rerun only the failed npm job from the original release run. Repeat the audit to confirm publication. Never rebuild a released version from a different checkout.

The React Native build installs all tarballs together with strict peer dependencies before uploading. After publishing, each npm job installs the unpinned packages in an empty directory and checks which versions npm selected. Reproduce this with `python3 tools/release/npm_consumer.py rn` (or `sdk` or `web`). Pass a directory as the second argument to verify local tarballs instead.

### Flutter and web

The standalone workflow builds the browser tarball and a mobile Flutter archive from the same AAR and XCFrameworks used by Kotlin and Swift. Both downloads are covered by the SDK checksum list. For the first web release, if the name is unregistered, publish the verified browser tarball with the scope owner account using `npm publish ./local-intelligence-web-VERSION.tgz --access public --ignore-scripts`. Configure its trusted publisher before the next release.

The pub.dev package contains only the Dart bindings. The Flutter archive includes all seven mobile slices and is distributed on GitHub separately. From a clean checkout of the tested main commit, run `dart pub get`, `dart analyze` and `dart pub publish --dry-run` in `sdks/flutter`. Once the matching native artifacts are available, publish with `dart pub publish` using the authorized pub.dev account. Verify a fresh consumer resolves the matching Dart and native versions.

## Publisher settings

Both GitHub environments in `DeBrie/local-intelligence` must allow only the branch `main`, with no tag rules. Keep credentials out of build jobs.

| Environment | Workflow | Registry configuration |
| --- | --- | --- |
| `publish` | `publish.yaml` | npm trusted publishing for each React Native package |
| `publish` | `sdk-publish.yml` | npm trusted publishing for `@local-intelligence/sdk` and `@local-intelligence/web` |
| `publish` | `sdk-publish.yml` | PyPI trusted publisher for `local-intelligence-sdk` |
| `publish` | `sdk-publish.yml` | NuGet policy for new versions of `LocalIntelligence` with environment variable `NUGET_USER` set to the NuGet profile name |
| `publish` | `sdk-publish.yml` | crates.io trusted publishers for `local-intelligence-tokenizer`, `local-intelligence-retrieval`, `local-intelligence` and `local-intelligence-sdk`, in publication order |
| `maven-central` | `sdk-publish.yml` | Sonatype Central Portal for `dev.localintelligence:local-intelligence` |

For npm owner setup, sign in with an npm CLI supporting `npm trust github --allow-publish` (tested with npm 12). Run `python3 tools/release/npm_trust.py` to audit bindings or add `--apply` to create missing ones. It refuses to overwrite a different publisher. New package names may need initial registration before trusted publishing is available. The private Rust mobile crate stays out of the release.

Maven uses three environment secrets. Store the ASCII-armored, passphrase-protected private key in `MAVEN_SIGNING_KEY`, its passphrase in `MAVEN_SIGNING_PASSWORD`, and the Sonatype user-token pair as `username:password` in `CENTRAL_TOKEN`. Rotate the key and token before 26 December 2029. If the key changes, publish its public key and update the pinned fingerprint in [central.py](../tools/release/central.py). The signing job verifies each detached signature and uploads only the expected artifacts, checksums and signatures.
