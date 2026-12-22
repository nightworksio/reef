#!/usr/bin/env bash
# The Action's run of reef. `check` reads the inputs and refuses what they
# cannot ask, saying why as the step's `refused` output, before reef is
# built; `run` reads them again and runs reef with them. The inputs arrive in
# the environment alone, and none is ever read by a shell. A translation into
# a pull request writes to the repository, so it is refused in a job a
# pull_request or pull_request_target event starts, which may run a pull
# request's code.
set -euo pipefail

refuse() {
  local message="$1"
  echo "::error::$message"
  if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
    echo "refused=$message" >> "$GITHUB_OUTPUT"
  fi
  exit 1
}

mode="${1:-}"
case "$mode" in
  check | run) ;;
  *) refuse "run.sh takes check or run" ;;
esac

command="${COMMAND:-check}"
CONFIG="${CONFIG:-reef.toml}"
LAYER="${LAYER:-}"
LOCALES="${LOCALES:-}"
ENGINE="${ENGINE:-}"
LEVEL="${LEVEL:-}"
PULL_REQUEST="${PULL_REQUEST:-true}"
BRANCH="${BRANCH:-reef/translate}"

if [[ "$PULL_REQUEST" != true && "$PULL_REQUEST" != false ]]; then
  refuse "reef's pull-request input is true or false"
fi

arguments=("$command" "--config=$CONFIG")
writes=false
case "$command" in
  check | doctor)
    if [[ -n "$LOCALES$ENGINE$LEVEL" ]]; then
      refuse "reef's locales, engine and level inputs are translate's alone"
    fi
    if [[ -n "$LAYER" ]]; then
      if [[ "$command" != doctor ]]; then
        refuse "reef's layer input is doctor's alone"
      fi
      case "$LAYER" in
        actions | serverless | container) arguments+=("--layer=$LAYER") ;;
        *) refuse "reef's layer input is actions, serverless or container" ;;
      esac
    fi
    arguments+=(--format=github)
    ;;
  translate)
    if [[ -n "$LAYER" ]]; then
      refuse "reef's layer input is doctor's alone"
    fi
    # The locales are separated by spaces or lines, and each is one argument.
    read -r -d '' -a locales <<< "$LOCALES" || true
    for locale in ${locales[@]+"${locales[@]}"}; do
      arguments+=("--locale=$locale")
    done
    if [[ -n "$ENGINE" ]]; then
      arguments+=("--engine=$ENGINE")
    fi
    case "$LEVEL" in
      "") ;;
      0 | 1 | 2 | 3) arguments+=("--level=$LEVEL") ;;
      *) refuse "reef's level input is 0, 1, 2 or 3" ;;
    esac
    if [[ "$PULL_REQUEST" == true ]]; then
      arguments+=(--pull-request "--branch=$BRANCH")
      writes=true
    fi
    ;;
  *) refuse "reef's command input is check, doctor or translate" ;;
esac

case "${GITHUB_EVENT_NAME:-}" in
  pull_request | pull_request_target)
    if [[ "$writes" == true ]]; then
      refuse "reef opens no pull request in a job a ${GITHUB_EVENT_NAME} event starts, which may run a pull request's code: translate on a push, a schedule or by hand, or set pull-request to false"
    fi
    ;;
  *) ;;
esac

if [[ "$mode" == check ]]; then
  exit 0
fi

: "${REEF:?REEF is the binary to run}"
exec "$REEF" "${arguments[@]}"
