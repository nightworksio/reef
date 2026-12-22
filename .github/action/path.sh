#!/usr/bin/env bash
# Puts REEF's directory on the job's PATH, so a later step runs `reef`, and
# writes its path and version as the step's `binary` and `version` outputs.
set -euo pipefail

: "${REEF:?REEF is the binary the Action built}"
said=$("$REEF" --version)
dirname "$REEF" >> "$GITHUB_PATH"
{
  echo "binary=$REEF"
  echo "version=${said#reef }"
} >> "$GITHUB_OUTPUT"
