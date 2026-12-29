#!/usr/bin/env bash
# All checks of the project. release.yml uses the same script.
#
# Usage: scripts/check.sh           Do all checks.
#        scripts/check.sh NAME...   Do only these checks, for example `lint test`.
#
# The development container (Containerfile) contains all the tools.
# A missing tool is a failure. The script does not skip a check silently.
set -uo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 1

all=(format lint unsafe test docs dependencies advisories scripts)

# A warning is an error in each check.
export CARGO_BUILD_WARNINGS=deny
export RUSTDOCFLAGS="-D warnings"

check_format() {
  cargo fmt --all --check
}

# The second command examines the code for Windows.
check_lint() {
  cargo clippy --locked --workspace --all-targets --all-features
  cargo clippy --locked --workspace --all-targets --all-features --target x86_64-pc-windows-gnu
}

# ADR 0010: only `gsm-os` can contain `unsafe` code.
check_unsafe() {
  local root missing=0
  for root in crates/*/src/lib.rs crates/*/src/main.rs crates/*/src/bin/*/main.rs; do
    [[ -f $root && $root != crates/gsm-os/* ]] || continue
    if ! grep -qxF '#![forbid(unsafe_code)]' "$root"; then
      echo "$root must contain the line #![forbid(unsafe_code)]" >&2
      missing=1
    fi
  done
  return "$missing"
}

# The test of `gsm-cli` starts the daemon and the launcher. Cargo does not build them for the test of a different crate.
check_test() {
  cargo build --locked --workspace --all-features
  cargo test --locked --workspace --all-features
}

check_docs() {
  cargo doc --locked --workspace --all-features --no-deps --document-private-items
}

# Licenses, sources, duplicates, and forbidden crates.
check_dependencies() {
  cargo deny --locked check
}

check_advisories() {
  cargo audit --deny unsound --deny yanked
}

check_scripts() {
  shellcheck scripts/*.sh scripts/tests/*.sh
  actionlint .github/workflows/*.yml
  local script
  for script in scripts/tests/*.sh; do
    "$script"
  done
}

names=("$@")
[[ $# -gt 0 ]] || names=("${all[@]}")
for name in "${names[@]}"; do
  if [[ " ${all[*]} " != *" $name "* ]]; then
    echo "There is no check with the name $name. Use: ${all[*]}" >&2
    exit 2
  fi
done

failed=()
for name in "${names[@]}"; do
  printf '\n== %s ==\n' "$name"
  # Bash ignores `set -e` in a condition. Thus, the script reads the status after the command.
  (
    set -e
    "check_$name"
  )
  status=$?
  [[ $status -eq 0 ]] || failed+=("$name")
done

printf '\n'
if [[ ${#failed[@]} -gt 0 ]]; then
  echo "These checks failed: ${failed[*]}" >&2
  exit 1
fi
echo "These checks passed: ${names[*]}"
