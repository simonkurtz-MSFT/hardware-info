#!/usr/bin/env bash
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
dir="$(mktemp -d "${TMPDIR:-/tmp}/hardware dev test.XXXXXXXX")"
launcher_pid=
child_pid=
cleanup() {
  if [[ -n "$launcher_pid" ]]; then kill "$launcher_pid" 2>/dev/null || true; fi
  if [[ -n "$child_pid" ]]; then kill "$child_pid" 2>/dev/null || true; fi
  rm -rf -- "$dir"
}
trap cleanup EXIT
mkdir -p "$dir/scripts" "$dir/target/developer-cli"
cp "$root/start.sh" "$dir/start.sh"
cp "$root/rust-toolchain.toml" "$dir/rust-toolchain.toml"
cp "$root/scripts/dev.rs" "$dir/scripts/dev.rs"
cp "$root/scripts/dev-help.txt" "$dir/scripts/dev-help.txt"
cp "$root/scripts/dev-menu.txt" "$dir/scripts/dev-menu.txt"
(cd / && bash "$dir/start.sh" </dev/null | cmp "$dir/scripts/dev-help.txt" -)

# Positive and negative tests: isolate PATH so only fake package managers can run.
mkdir "$dir/install-bin"
ln -s "$(command -v dirname)" "$dir/install-bin/dirname"
cat > "$dir/install-bin/sudo" <<'FIXTURE'
#!/bin/bash
exec "$@"
FIXTURE
cat > "$dir/install-bin/apt-get" <<'FIXTURE'
#!/bin/bash
printf '%s\n' "$*" >> "$INSTALL_LOG"
if [[ "$1" == update ]]; then exit "${UPDATE_STATUS:-0}"; fi
FIXTURE
chmod +x "$dir/install-bin/sudo" "$dir/install-bin/apt-get"
install_tools() {
  PATH="$dir/install-bin" INSTALL_LOG="$dir/install.log" "$BASH" "$dir/start.sh" install-build-tools "$@"
}
set +e
install_tools --offline >/dev/null 2>&1
invalid=$?
UPDATE_STATUS=23 install_tools >/dev/null
failed=$?
set -e
[[ "$invalid" == 2 && "$failed" == 23 && "$(cat "$dir/install.log")" == update ]]
: > "$dir/install.log"
install_tools
[[ "$(cat "$dir/install.log")" == $'update\ninstall build-essential util-linux' ]]
mv "$dir/install-bin/apt-get" "$dir/install-bin/dnf"
: > "$dir/install.log"
install_tools
[[ "$(cat "$dir/install.log")" == 'install gcc glibc-devel binutils util-linux' ]]
rm -- "$dir/install-bin/dnf"
if install_tools > "$dir/install.out" 2>&1 || ! grep -q 'No supported package manager' "$dir/install.out"; then
  echo 'Missing package managers must produce installation guidance.' >&2
  exit 1
fi

set +e
(cd / && bash "$dir/start.sh" check >"$dir/check.out" 2>&1)
status=$?
set -e
[[ "$status" == 1 ]] && grep -q 'rustup:' "$dir/check.out" && grep -q 'setup first' "$dir/check.out" || {
  echo 'A fresh checkout must inspect PATH and explain setup.' >&2
  exit 1
}
cat > "$dir/dev-fixture" <<'FIXTURE'
#!/usr/bin/env bash
set -eu
case "$2" in
  restore)
    printf '%s\n' "${@:2}" > "$1/restore.args"
    exit "${FIXTURE_RESTORE_STATUS:-0}"
    ;;
  exit) exit 23 ;;
  validate)
    printf '%s\n' "${@:2}" > "$1/menu.args"
    exit 23
    ;;
  tree)
    bash -c 'trap "" TERM INT; echo "$BASHPID" > "$1/child.pid"; sleep 4; touch "$1/escaped"' _ "$1" &
    wait
    ;;
  *) exit 2 ;;
esac
FIXTURE
chmod +x "$dir/dev-fixture"
mkdir "$dir/bin"
cat > "$dir/bin/rustup" <<'FIXTURE'
#!/usr/bin/env bash
set -eu
case "$1" in
  toolchain)
    [[ "$2" == install ]]
    for arg in "$@"; do [[ "$arg" != --target ]] || exit 3; done
    ;;
  run)
    [[ "$3" == rustc ]]
    cp "$SETUP_FIXTURE" "${!#}"
    ;;
  *) exit 2 ;;
esac
FIXTURE
chmod +x "$dir/bin/rustup" "$dir/dev-fixture"
# Exercise the full setup sequence without requiring network access or installing tools.
(cd / && PATH="$dir/bin:$PATH" SETUP_FIXTURE="$dir/dev-fixture" bash "$dir/start.sh" setup)
[[ "$(cat "$dir/restore.args")" == $'restore\n--target\nnative' ]]
set +e
(cd / && PATH="$dir/bin:$PATH" SETUP_FIXTURE="$dir/dev-fixture" FIXTURE_RESTORE_STATUS=23 bash "$dir/start.sh" setup)
status=$?
set -e
[[ "$status" == 23 ]] || { echo "Setup restore failure returned $status, not 23." >&2; exit 1; }
(cd / && bash "$dir/start.sh" help | grep -q 'Developer CLI')
set +e
(cd / && bash "$dir/start.sh" exit)
status=$?
set -e
[[ "$status" == 23 ]] || { echo "Child failure returned $status, not 23." >&2; exit 1; }
# A pseudo-terminal selects actions without Enter; a function key must not select setup.
(cd / && printf 's\033[15~xblbv1hq' | NO_COLOR=1 MENU_LAUNCHER="$dir/start.sh" \
  timeout 10 script -qec 'bash "$MENU_LAUNCHER"' /dev/null > "$dir/menu.out")
grep -q 'Unknown choice: x' "$dir/menu.out"
grep -q 'Build development targets' "$dir/menu.out"
grep -q 'validate exited with code 23' "$dir/menu.out"
grep -q 'Usage:' "$dir/menu.out"
tr -d '\r' < "$dir/menu.out" > "$dir/menu.clean"
grep -Fq $'Home\n\n   [l]  Run locally' "$dir/menu.clean"
grep -Fq $'Setup\n\n   [1]  Set up Rust' "$dir/menu.clean"
if grep -Eq 'Launch the Hardware Info|Restoring locked Cargo dependencies' "$dir/menu.out"; then
  echo 'The Linux menu showed a Windows action or ran setup without a selection.' >&2
  exit 1
fi
[[ "$(cat "$dir/menu.args")" == validate ]]
bash "$dir/start.sh" tree &
launcher_pid=$!
for _ in {1..200}; do [[ -f "$dir/child.pid" ]] && break; sleep 0.05; done
[[ -f "$dir/child.pid" ]] || { echo 'Fixture child did not start.' >&2; exit 1; }
child_pid="$(cat "$dir/child.pid")"
kill -TERM "$launcher_pid"
set +e
wait "$launcher_pid"
status=$?
set -e
launcher_pid=
[[ "$status" == 130 ]] || { echo "Cancellation returned $status, not 130." >&2; exit 1; }
sleep 1
[[ ! -e "$dir/escaped" ]] || { echo 'Fixture escaped cancellation.' >&2; exit 1; }
echo 'Bash Developer CLI launcher and owned-process cleanup passed.'
