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
