#!/usr/bin/env bash
# Pushes the image of the binaries in dist/<arch>/ for both architectures as the
# release TAG, and signs it with cosign, keylessly, as the workflow that runs
# this. It takes the tags image_tags.py says: the minor and the major move to the
# highest release alone. The digest goes to GITHUB_OUTPUT.
set -euo pipefail

: "${REGISTRY:?REGISTRY names the registry and owner, such as ghcr.io/nightworksio}"
: "${TAG:?TAG names the release tag, such as v0.1.0}"
: "${COMMIT:?COMMIT is the commit it is of}"
version="${TAG#v}"
released="$(git ls-remote --tags origin)"
wanted="$(python3 .github/scripts/image_tags.py "$TAG" <<<"$released")"
mapfile -t tags <<<"$wanted"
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
