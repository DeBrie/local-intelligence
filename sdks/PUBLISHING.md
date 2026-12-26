# Standalone SDK distribution

The standalone SDK version comes from `rust/sdk/Cargo.toml`. Keep the Rust crates, Android publication and NuGet package versions in sync. The React Native release uses separate npm workflows and tags prefixed with `v`.

## Release artifacts

Use an isolated `sdk-release/<version>` branch. The [desktop workflow](../.github/workflows/sdk-packages.yml) tests the Rust library, C++ and C# clients, imports each wheel and installs the two-platform NuGet package in a clean consumer. The [Swift workflow](../.github/workflows/sdk-swift.yml) tests the packaged frameworks on a simulator and generates a root manifest with their URL checksums. Run the workflows manually if a change falls outside their path filters.

On the SDK release branch, unpack the Swift package at the repository root and include the framework archives in the GitHub release. The root manifest and both archives must come from the same run. Use a lightweight exact version tag such as `0.1.0` for SwiftPM. Keep the React Native release as GitHub's latest release. C++ consumers can extract the appropriate CMake archive and link `LocalIntelligence::SDK`.

Commit `sdks/SHA256SUMS` with plain asset filenames on the release branch before tagging. Check each release asset against that file. Keep model weights out of the release and include third-party notices.

## Public registries

- **PyPI** uses `local-intelligence-sdk` and the Python import `local_intelligence_sdk`. Use a [pending publisher](https://pypi.org/manage/account/publishing/) for the first upload.
- **NuGet** uses `LocalIntelligence`. Set the GitHub Actions variable `NUGET_USER` to the NuGet profile name for the [trusted publishing policy](https://learn.microsoft.com/nuget/nuget-org/trusted-publishing).
- Both publishers use GitHub owner `DeBrie`, repository `local-intelligence`, workflow `sdk-publish.yml` and environment `publish`. The [publisher workflow](../.github/workflows/sdk-publish.yml) checks the source commit and hashes before requesting registry credentials. Pushing `sdk-pypi-<version>` or `sdk-nuget-<version>` at the matching public release commit triggers a **live publication** for that registry.
- **crates.io** requires [initial authentication](https://crates.io/docs/trusted-publishing) for new crates. From an unchanged release checkout, verify with `cargo package --manifest-path rust/Cargo.toml --workspace --exclude local-intelligence-mobile --locked`. Publish the tokenizer and retrieval crates first, then the runtime (`local-intelligence`), then `local-intelligence-sdk`. The internal mobile crate stays private.
- **Maven Central** uses `dev.localintelligence:local-intelligence`. Run `apps/playground/android/gradlew -p sdks/android publishSdkPublicationToStagingRepository` from the exact release checkout. This only writes to `sdks/android/build/staging`. Set `MAVEN_SIGNING_KEY` and `MAVEN_SIGNING_PASSWORD` through secure local or CI configuration for signing. Verify all signatures, package just the version directory with its full group path and upload the bundle to the [Central Portal](https://central.sonatype.com/publishing/deployments). Never include signing keys in the bundle.
