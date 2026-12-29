#!/usr/bin/env bash
# Tag only tested files. The generated SwiftPM sources live on the SDK tag, never main.
set -euo pipefail
version=$(python3 tools/release/versions.py "$1")
if [[ "$1" == sdk ]]; then
  git config user.name 'github-actions[bot]'
  git config user.email '41898282+github-actions[bot]@users.noreply.github.com'
  git add Package.swift Sources Tests ONNX-LICENSE.txt PHONEME-NOTICES.txt PDF-FONT-NOTICES.txt LICENSE sdks/SHA256SUMS
  git commit -m "release: pin SwiftPM binaries and SDK checksums for $version"
  tag=$version
  files=(assets-out/* sdks/SHA256SUMS)
  options=(--latest=false --title "Local Intelligence SDKs $version")
else
  tag=v$version
  files=(packs/*.tgz)
  options=(--latest --title "Local Intelligence React Native $tag")
fi
if git ls-remote --exit-code --tags origin "refs/tags/$tag" >/dev/null; then
  git fetch origin "refs/tags/$tag:refs/tags/$tag"
  test "$(git rev-parse "$tag^{tree}")" = "$(git rev-parse 'HEAD^{tree}')"
else
  git push origin "HEAD:refs/tags/$tag"
fi
if ! gh release view "$tag" >/dev/null 2>&1; then
  # Count merged PRs from the previous release on this train, not from an interleaved SDK/RN tag.
  previous=$(git ls-remote --tags --refs origin | python3 tools/release/notes.py "$1" "$version")
  note_options=(--generate-notes)
  if [[ -n "$previous" ]]; then
    note_options+=(--notes-start-tag "$previous")
  fi
  gh release create "$tag" --verify-tag --draft "${options[@]:1}" "${note_options[@]}"
fi
# Resume interrupted uploads without replacing files.
gh release view "$tag" --json assets --jq '.assets[].name' > "$RUNNER_TEMP/uploaded"
for file in "${files[@]}"; do
  if ! grep -Fxq "$(basename "$file")" "$RUNNER_TEMP/uploaded"; then
    gh release upload "$tag" "$file"
  fi
done
gh release view "$tag" --json assets --jq '.assets[] | [.digest, .name] | @tsv' > "$RUNNER_TEMP/digests"
for file in "${files[@]}"; do
  grep -Fxq "sha256:$(sha256sum "$file" | cut -d' ' -f1)"$'\t'"$(basename "$file")" "$RUNNER_TEMP/digests"
done
if [[ $(gh release view "$tag" --json isDraft --jq '.isDraft') == true ]]; then
  gh release edit "$tag" --draft=false "${options[@]}"
fi
