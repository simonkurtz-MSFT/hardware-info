#!/usr/bin/env bash
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
source_file="$root/scripts/dev.rs"
binary="$root/target/developer-cli/dev"

show_menu() {
  local page=home heading=Home key row_page row_key target label platform action status
  local cyan= yellow= reset=
  local -A targets labels
  if [[ -n "${TERM:-}" && "$TERM" != dumb && -z "${NO_COLOR:-}" ]]; then
    cyan=$'\e[36m' yellow=$'\e[33m' reset=$'\e[0m'
  fi
  while true; do
    targets=() labels=()
    printf '\n%sHardware Info Developer CLI\n===========================%s\n\n%s%s%s\n' "$cyan" "$reset" "$yellow" "$heading" "$reset"
    printf '\n'
    while IFS='|' read -r row_page row_key target label platform; do
      if [[ "$row_page" == "$page" && -z "$platform" ]]; then
        targets[$row_key]="$target"
        labels[$row_key]="$label"
        printf '   [%s]  %s\n' "$row_key" "$label"
      fi
    done < "$root/scripts/dev-menu.txt"
    printf '\n'
    if [[ "$page" != home ]]; then printf '%s\n' '   [b]  Back'; fi
    printf '%s\n' '   [h]  Help' '   [q]  Quit'
    printf '\nSelect an option: '
    while true; do
      if ! IFS= read -rsn 1 key; then
        printf '\n'
        return 0
      fi
      if [[ "$key" == $'\e' ]]; then
        # Ignore terminal escape sequences rather than treating their digits as shortcuts.
        if IFS= read -rsn 1 -t 0.1 key && [[ "$key" == '[' || "$key" == O ]]; then
          while IFS= read -rsn 1 -t 0.1 key && [[ "$key" != [[:alpha:]~] ]]; do :; done
        fi
      elif [[ "$key" == [a-zA-Z0-9] ]]; then
        break
      fi
    done
    key="${key,,}"
    printf '%s\n' "$key"
    if [[ "$key" == q ]]; then
      return 0
    elif [[ "$key" == h ]]; then
      cat "$root/scripts/dev-help.txt"
    elif [[ "$key" == b && "$page" != home ]]; then
      page=home heading=Home
    elif [[ ! -v targets[$key] ]]; then
      printf 'Unknown choice: %s.\n' "$key"
    elif [[ "$page" == home ]]; then
      page="${targets[$key]}" heading="${labels[$key]}"
    else
      action="${targets[$key]}"
      printf '\n>>> bash start.sh %s\n' "$action"
      if bash "$root/start.sh" "$action"; then
        :
      else
        status=$?
        printf '%s exited with code %s.\n' "$action" "$status" >&2
      fi
    fi
  done
}

if (($# == 0)) && [[ -t 0 && -t 1 ]]; then
  show_menu
  exit 0
fi
if (($# == 0)) || { (($# == 1)) && [[ "$1" == help || "$1" == --help || "$1" == -h ]]; }; then
  cat "$root/scripts/dev-help.txt"
  exit 0
fi
if [[ "$1" == install-build-tools ]]; then
  if (($# != 1)); then printf '%s\n' 'Usage: install-build-tools' >&2; exit 2; fi
  if ! command -v apt-get >/dev/null 2>&1 && ! command -v dnf >/dev/null 2>&1; then
    printf '%s\n' 'No supported package manager found. Install a native C compiler, linker and util-linux with your distribution package manager.' >&2
    exit 1
  fi
  elevate=()
  if ((EUID != 0)); then
    if ! command -v sudo >/dev/null 2>&1; then
      printf '%s\n' 'sudo is not available. Run this command as root or ask an administrator to install the build tools.' >&2
      exit 1
    fi
    elevate=(sudo)
  fi
  if command -v apt-get >/dev/null 2>&1; then
    printf '%s\n' 'Refreshing package lists and installing build-essential and util-linux through APT.'
    "${elevate[@]}" apt-get update
    exec "${elevate[@]}" apt-get install build-essential util-linux
  else
    printf '%s\n' 'Installing gcc, glibc-devel, binutils and util-linux through DNF.'
    exec "${elevate[@]}" dnf install gcc glibc-devel binutils util-linux
  fi
elif [[ "$1" == setup ]]; then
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
  printf 'Installing Rust %s and components via rustup.\n' "$channel"
  rustup toolchain install "$channel" --no-self-update --profile minimal --component clippy --component rustfmt
  mkdir -p -- "$(dirname -- "$binary")"
  rustup run "$channel" rustc --edition 2024 -D warnings "$source_file" -o "$binary" || {
    status=$?
    printf '%s\n' 'If the linker is missing, run bash start.sh install-build-tools.' >&2
    exit "$status"
  }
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
