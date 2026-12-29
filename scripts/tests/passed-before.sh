#!/usr/bin/env bash
# Tests of scripts/passed-before.sh in a small repository. Small programs replace `cargo` and `gh`.
set -euo pipefail
script="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/passed-before.sh"
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
mkdir -p "$root/bin" "$root/work/scripts"
cp "$script" "$root/work/scripts/"
cd "$root/work"

cat >"$root/bin/cargo" <<'STUB'
#!/usr/bin/env bash
[[ $* == "metadata --no-deps --format-version 1" ]] || exit 90
jq -n --arg root "$PWD" '
  def crate($name; $uses): {name: $name, manifest_path: "\($root)/crates/\($name)/Cargo.toml",
    dependencies: ([{name: "serde", path: null}] + [$uses[] | {name: ., path: "\($root)/crates/\(.)"}])};
  {packages: [crate("app"; ["middle"]), crate("middle"; ["base"]), crate("base"; []), crate("other"; ["base"])]}'
STUB
cat >"$root/bin/gh" <<'STUB'
#!/usr/bin/env bash
[[ $RESULT != fail ]] || { echo "HTTP 500" >&2; exit 1; }
case $2 in
  repos/owner/name/actions/workflows/rc.yml/runs\?branch=develop\&*)
    jq -n --arg commit "$COMMIT" '{workflow_runs: [{id: 7, head_sha: $commit, html_url: "run-7"}]}' | jq -r "$4" ;;
  repos/owner/name/actions/runs/7/jobs\?*)
    jq -n --arg result "$RESULT" '{jobs: [{name: "Other", conclusion: "success"}, {name: "Test", conclusion: $result}]}' ;;
  *) exit 90 ;;
esac
STUB
chmod +x "$root/bin/cargo" "$root/bin/gh"

mkdir -p .cargo .github/workflows packaging/windows crates/{app,middle,base,other}
printf 'version = "0.1.0-rc"\n' >Cargo.toml
printf '[[package]]\nname = "app"\nversion = "0.1.0-rc"\n\n[[package]]\nname = "serde"\nversion = "1.0.1"\nchecksum = "a"\n' >Cargo.lock
for file in rust-toolchain.toml .cargo/config.toml .github/workflows/rc.yml packaging/windows/{build-tests,test}.ps1 \
  crates/{app,middle,base,other}/lib.rs README.md; do echo one >"$file"; done
git init -q
git config user.name test
git config user.email test@example.invalid
git config commit.gpgsign false
git add .
git commit -qm first
first=$(git rev-parse HEAD)

tests=0
failures=0

# Usage: expect NAME OUTPUT STATUS RESULT [COMMIT]
expect() {
  local output status=0
  output=$(RESULT=$4 COMMIT=${5-$first} GITHUB_REPOSITORY=owner/name PATH="$root/bin:$PATH" \
    scripts/passed-before.sh Test app packaging/windows/test.ps1 2>/dev/null) || status=$?
  tests=$((tests + 1))
  [[ $output == "$2" && $status -eq $3 ]] || {
    failures=$((failures + 1))
    printf 'FAILED: %s: output "%s", status %s\n' "$1" "$output" "$status" >&2
  }
}

# Usage: change NAME OUTPUT FILE SED_COMMAND. It changes one file, does the test, and removes the change.
change() {
  sed -i "$4" "$3"
  git commit -qam "$1"
  expect "$1" "$2" 0 success
  git reset -q --hard "$first"
}

expect "the same files" run-7 0 success
expect "a failed job" "" 0 failure
expect "a skipped job" "" 0 skipped
expect "a cancelled job" "" 0 cancelled
expect "an unknown commit" "" 0 success 0123456789012345678901234567890123456789
expect "a failed request" "" 1 fail

change "a document" run-7 README.md s/one/two/
change "a crate without a relation" run-7 crates/other/lib.rs s/one/two/
sed -i s/0.1.0-rc/0.2.0-rc/ Cargo.toml
change "only the version of the software" run-7 Cargo.lock s/0.1.0-rc/0.2.0-rc/

for file in crates/{app,middle,base}/lib.rs packaging/windows/{build-tests,test}.ps1 rust-toolchain.toml \
  .cargo/config.toml .github/workflows/rc.yml; do
  change "a change of $file" "" "$file" s/one/two/
done
change "a new dependency version" "" Cargo.lock 's/1.0.1/1.0.2/; s/"a"/"b"/'
change "a new compiler option" "" Cargo.toml 's/$/ # lto/'

git rm -q packaging/windows/test.ps1
git commit -qm removed
expect "a file that does not exist" "" 1 success

printf '%s of %s tests of the earlier results passed.\n' "$((tests - failures))" "$tests"
[[ $failures -eq 0 ]]
