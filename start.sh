#!/usr/bin/env bash
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
source_file="$root/scripts/dev.rs"
binary="$root/target/developer-cli/dev"
if (($# == 0)) || { (($# == 1)) && [[ "$1" == help || "$1" == --help || "$1" == -h ]]; }; then
  cat "$root/scripts/dev-help.txt"
  exit 0
fi
if [[ "$1" == setup ]]; then
  if [[ $# != 1 && ( $# != 3 || ${2-} != --target || ${3-} != native ) ]]; then
    printf '%s\n' 'Linux setup accepts only --target native.' >&2
    exit 2
  fi
  if ! command -v rustup >/dev/null 2>&1; then
    printf '%s\n' 'Install Rust with rustup, reopen your shell, then rerun setup. See docs/developer-cli.md.' >&2
    exit 1
  fi
  channel="$(sed -n 's/^channel = "\([^"]*\)"$/\1/p' "$root/rust-toolchain.toml")"
  if [[ -z "$channel" ]]; then printf '%s\n' 'Cannot read Rust channel.' >&2; exit 1; fi
  printf 'Installing Rust %s and components via rustup; this may use the network.\n' "$channel"
  rustup toolchain install "$channel" --no-self-update --profile minimal --component clippy --component rustfmt
  mkdir -p -- "$(dirname -- "$binary")"
  rustup run "$channel" rustc --edition 2024 -D warnings "$source_file" -o "$binary"
  printf '%s\n' 'Restoring locked Cargo dependencies for native.'
  set -- restore --target native
elif [[ ! -x "$binary" || "$source_file" -nt "$binary" ]]; then
  if (($# == 1)) && [[ "$1" == check ]]; then
    for tool in rustup rustc cargo; do
      if location="$(command -v "$tool")"; then printf '%s: %s\n' "$tool" "$location"
      else printf '%s: not found on PATH\n' "$tool" >&2
      fi
    done
  fi
  printf '%s\n' 'Developer CLI is missing or out of date. Run bash start.sh setup first.' >&2
  exit 1
fi
if ! command -v setsid >/dev/null 2>&1; then
  printf '%s\n' 'setsid (util-linux) is required for owned-process cancellation.' >&2
  exit 1
fi
setsid "$binary" "$root" "$@" &
pid=$!
cancel() {
  trap '' INT TERM
  kill -TERM -- "-$pid" 2>/dev/null || true
  sleep 0.5
  kill -KILL -- "-$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  exit 130
}
trap cancel INT TERM
set +e
wait "$pid"
status=$?
set -e
exit "$status"
