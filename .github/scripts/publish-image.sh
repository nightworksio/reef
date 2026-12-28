#!/usr/bin/env bash
# Pushes the image of the binaries in dist/<arch>/ for both architectures as the
# release TAG, and signs it with cosign, keylessly, as the workflow that runs
# this. A pre-release takes its own version's tag alone; a release moves its
# minor and major tags too. The digest goes to GITHUB_OUTPUT.
set -euo pipefail

: "${REGISTRY:?REGISTRY names the registry and owner, such as ghcr.io/nightworksio}"
: "${TAG:?TAG names the release tag, such as v0.1.0}"
: "${COMMIT:?COMMIT is the commit it is of}"
version="${TAG#v}"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "image: ${TAG} names no version" >&2
  exit 1
fi
tags=("$version")
if [[ "$version" != *-* ]]; then
  tags+=("${version%.*}" "${version%%.*}")
fi
named=()
for tag in "${tags[@]}"; do named+=(--tag "${REGISTRY}/reef:${tag}"); done
docker buildx create --use --name reef-release >/dev/null
docker buildx build --platform linux/amd64,linux/arm64 --file Containerfile \
  --label "org.opencontainers.image.version=${version}" \
  --label "org.opencontainers.image.revision=${COMMIT}" \
  --provenance=false --sbom=false \
  --metadata-file "${RUNNER_TEMP}/image.json" --push "${named[@]}" .
digest="$(jq -r '."containerimage.digest"' "${RUNNER_TEMP}/image.json")"
cosign sign --yes "${REGISTRY}/reef@${digest}"
printf 'digest=%s\n' "$digest" >> "$GITHUB_OUTPUT"
