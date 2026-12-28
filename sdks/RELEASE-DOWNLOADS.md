# Install the existing release from GitHub

Use these alternatives when a registry still serves an older version. The [SDK 0.2.1 release](https://github.com/DeBrie/local-intelligence/releases/tag/0.2.1) and [React Native 0.4.0 release](https://github.com/DeBrie/local-intelligence/releases/tag/v0.4.0) were built from [d7b6c39](https://github.com/DeBrie/local-intelligence/commit/d7b6c39173291a9060e3b5ec7713934770eb4153). See the [source capability review](../docs/capabilities.md) for additions after these releases.

## Node.js

Download the tarball and checksum list into an empty directory and verify the archive before installing it. This example uses macOS or Linux with `shasum`.

```sh
base=https://github.com/DeBrie/local-intelligence/releases/download/0.2.1
curl -fLsS -O "$base/local-intelligence-sdk-0.2.1.tgz"
curl -fLsS -O "$base/SHA256SUMS"
grep '  local-intelligence-sdk-0.2.1.tgz$' SHA256SUMS | shasum -a 256 -c - &&
  npm install ./local-intelligence-sdk-0.2.1.tgz &&
  ./node_modules/.bin/local-intelligence demo
```

The demo needs no models. It should return a £450 renewal fee with a quote from page 2. Use `./node_modules/.bin/local-intelligence setup documents --root ./models` to install the document models.

## React Native

In your app, install the matching core archive and each required feature archive together. For example, use the following for document retrieval.

```sh
base=https://github.com/DeBrie/local-intelligence/releases/download/v0.4.0
npm install "$base/local-intelligence-core-0.4.0.tgz" "$base/local-intelligence-rag-0.4.0.tgz"
```

Run `pod install` in the iOS directory and rebuild your app. The release page lists all twelve archives and their SHA-256 digests.

## Rust

Pin the tested commit directly in your project's `Cargo.toml`. Cargo resolves the related workspace crates from the same revision.

```toml
[dependencies]
local-intelligence-sdk = { git = "https://github.com/DeBrie/local-intelligence.git", rev = "d7b6c39173291a9060e3b5ec7713934770eb4153", features = ["full"] }
```

## Python

The [0.2.1 wheels](https://pypi.org/project/local-intelligence-sdk/0.2.1/) are available on PyPI. Try `uvx --from local-intelligence-sdk==0.2.1 local-intelligence demo`. See the [SDK guide](README.md) for platform requirements and the other language clients.
