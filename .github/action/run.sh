#!/usr/bin/env bash
# The Action's run of reef. `check` reads the inputs and refuses what they
# cannot ask, saying why as the step's `refused` output, before reef is
# built; `run` reads them again and runs reef with them. The inputs arrive in
# the environment alone, and none is ever read by a shell.
#
# A translation into a pull request pushes a branch with the run's token, so
# it is allowed only in a job that runs the repository's own code: one a
# push, a schedule or workflow_dispatch starts. Every other event is
# refused, an unnamed one too, as a job a pull request's event starts may
# run that pull request's code. The pull-request input is true only where it
# says true, as action.yml reads it when it hands over the token.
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
PULL_REQUEST="${PULL_REQUEST:-false}"
BRANCH="${BRANCH:-reef/translate}"
LUNARLIGHT_REF="${LUNARLIGHT_REF:-}"

if [[ "$PULL_REQUEST" != true && "$PULL_REQUEST" != false ]]; then
  refuse "reef's pull-request input is true or false"
fi
if [[ -n "$LUNARLIGHT_REF" && ! "$LUNARLIGHT_REF" =~ ^[0-9a-f]{40}$ ]]; then
  refuse "reef's lunarlight-ref input is a commit's full SHA, 40 hexadecimal digits"
fi

arguments=("$command" "--config=$CONFIG")
writes=false

# The locales are separated by spaces or lines, and each is one argument.
each_locale() {
  local locale
  local -a locales
  read -r -d '' -a locales <<< "$LOCALES" || true
  for locale in ${locales[@]+"${locales[@]}"}; do
    arguments+=("--locale=$locale")
  done
}

case "$command" in
  doctor)
    if [[ -n "$LOCALES" ]]; then
      refuse "reef's locales input is check's and translate's alone"
    fi
    if [[ -n "$ENGINE$LEVEL" ]]; then
      refuse "reef's engine and level inputs are translate's alone"
    fi
    case "$LAYER" in
      "") ;;
      actions | serverless | container) arguments+=("--layer=$LAYER") ;;
      *) refuse "reef's layer input is actions, serverless or container" ;;
    esac
    arguments+=(--format=github)
    ;;
  check)
    if [[ -n "$ENGINE$LEVEL" ]]; then
      refuse "reef's engine and level inputs are translate's alone"
    fi
    if [[ -n "$LAYER" ]]; then
      refuse "reef's layer input is doctor's alone"
    fi
    each_locale
    arguments+=(--format=github)
    ;;
  translate)
    if [[ -n "$LAYER" ]]; then
      refuse "reef's layer input is doctor's alone"
    fi
    each_locale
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

if [[ "$writes" == true ]]; then
  event="${GITHUB_EVENT_NAME:-}"
  case "$event" in
    push | schedule | workflow_dispatch) ;;
    *) refuse "reef opens a pull request only in a job a push, a schedule or workflow_dispatch starts, which runs the repository's own code, and this job's event is ${event:-not named}: translate there, or set pull-request to false" ;;
  esac
fi

if [[ "$mode" == check ]]; then
  exit 0
fi

: "${REEF:?REEF is the binary to run}"
exec "$REEF" "${arguments[@]}"
