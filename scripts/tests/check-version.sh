#!/usr/bin/env bash
# Tests of scripts/check-version.sh. Small programs replace `cargo`, `git`, and `gh`.
set -euo pipefail
script="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/check-version.sh"
stubs=$(mktemp -d)
trap 'rm -rf "$stubs"' EXIT

cat >"$stubs/cargo" <<'STUB'
#!/usr/bin/env bash
[[ $* == "metadata --no-deps --format-version 1" ]] || exit 90
[[ $VERSIONS != fail ]] || exit 1
jq -n --arg versions "$VERSIONS" '{packages: [$versions | split(" ")[] | {version: .}]}'
STUB
cat >"$stubs/git" <<'STUB'
#!/usr/bin/env bash
[[ $* == "rev-parse HEAD:.github/workflows" ]] || exit 90
echo same
STUB
# It answers with the JSON format of GitHub, so that the test also examines the `--jq` filters.
cat >"$stubs/gh" <<'STUB'
#!/usr/bin/env bash
if [[ $1 == api && $2 == "repos/owner/name/contents/.github?ref=main" && $3 == --jq ]]; then
  [[ $WORKFLOWS != fail ]] || { echo "HTTP 500" >&2; exit 1; }
  jq -n --arg sha "$WORKFLOWS" '[{name: "CODEOWNERS", sha: "file"}, {name: "workflows", sha: $sha}]' | jq -r "$4"
  exit
fi
[[ $1 == api && $2 == --paginate && $4 == --jq ]] || exit 90
case $3 in
  "repos/owner/name/tags?per_page=100") names=$TAGS filter='[.[] | {name: .}]' ;;
  "repos/owner/name/releases?per_page=100") names=$RELEASES filter='[.[] | {tag_name: ., draft: true}]' ;;
  *) exit 90 ;;
esac
[[ $names != fail ]] || { echo "HTTP 500" >&2; exit 1; }
jq -n --arg names "$names" '$names | split(" ") | map(select(. != ""))' | jq "$filter" | jq -r "$5"
STUB
chmod +x "$stubs/cargo" "$stubs/git" "$stubs/gh"

tests=0
failures=0

# Usage: run BRANCH VERSIONS TAGS RELEASES [WORKFLOWS]. It sets `status`, `output`, and `message`.
# WORKFLOWS identifies the workflow files on `main`. The files of the build have the identity `same`.
run() {
  status=0
  output=$(VERSIONS=$2 TAGS=$3 RELEASES=$4 WORKFLOWS=${5-same} GITHUB_REPOSITORY=owner/name \
    PATH="$stubs:$PATH" "$script" "$1" 2>"$stubs/message") || status=$?
  message=$(<"$stubs/message")
  tests=$((tests + 1))
}

fail() {
  failures=$((failures + 1))
  printf 'FAILED: %s\n  status %s, output "%s", message "%s"\n' "$1" "$status" "$output" "$message" >&2
}

accepts() {
  run "${@:2}"
  [[ $status -eq 0 && $output == "$3" ]] || fail "$1"
}

# The first argument is a part of the message that the script must give.
refuses() {
  run "${@:2}"
  [[ $status -eq 1 && -z $output && $message == *"$1"* ]] || fail "refuses: $1 (${*:2})"
}

accepts "the first RC" develop 0.1.0-rc "" ""
accepts "the first stable release" main 0.1.0 "" ""
accepts "the sequence of CLAUDE.md, second RC" develop 0.4.2-rc "v0.4.1-rc" "v0.4.1-rc"
accepts "the sequence of CLAUDE.md, stable release" main 0.4.3 "v0.4.1-rc v0.4.2-rc" "v0.4.2-rc v0.4.1-rc"
accepts "a number comparison, not a text comparison" develop 0.10.0-rc "v0.9.0 v0.2.30" ""
accepts "a higher major version" develop 1.0.0-rc "v0.255.65535" ""
accepts "a tag that is not a version" develop 0.1.1-rc "archive v0.1.0-rc" ""

# Condition 1: the version must be higher than all published versions, stable and RC.
refuses "not higher than v0.4.1-rc" develop 0.4.0-rc "v0.4.1-rc" ""
refuses "not higher than v0.4.1" develop 0.4.0-rc "" "v0.4.1"
refuses "not higher than v0.4.1-rc" main 0.4.1 "v0.4.1-rc" ""
refuses "not higher than v0.4.1" develop 0.4.1-rc "v0.4.1" ""
refuses "not higher than v0.4.10" develop 0.4.9-rc "v0.4.1 v0.4.10 v0.3.99" ""
refuses "not higher than v1.0.0" develop 0.9.9-rc "v1.0.0" ""
refuses "not higher than v0.2.0-beta" develop 0.2.0-rc "v0.2.0-beta" ""
refuses "not higher than 0.08.0" develop 0.8.0-rc "0.08.0" ""

# Condition 2: a tag or a release with this version must not exist. A draft release is also a release.
refuses "with the version 0.4.1-rc exists" develop 0.4.1-rc "v0.4.1-rc" ""
refuses "with the version 0.4.1-rc exists" develop 0.4.1-rc "" "v0.4.1-rc"
refuses "with the version 0.4.1 exists" main 0.4.1 "0.4.1" ""

# Condition 3: the branch must agree with the version type.
refuses "develop builds only RCs" develop 0.4.1 "" ""
refuses "main builds only stable releases" main 0.4.1-rc "" ""
refuses "cannot build a release" claude/work 0.4.1-rc "" ""
refuses "cannot build a release" "" 0.4.1-rc "" ""

# The format of the version.
for version in 0.4.1-rc.1 0.4.1-beta 0.4 01.4.1-rc 0.4.1+5 v0.4.1-rc; do
  refuses "is not permitted" develop "$version" "" ""
done
refuses "too large for Windows Installer" develop 256.0.0-rc "" ""
refuses "too large for Windows Installer" develop 0.256.0-rc "" ""
refuses "too large for Windows Installer" develop 0.0.65536-rc "" ""
refuses "different versions" develop "0.4.1-rc 0.4.2-rc" "" ""

# GitHub refuses a draft release if the workflow files are not the same as on `main`.
refuses "not the same as on main" develop 0.4.1-rc "" "" different
refuses "not the same as on main" develop 0.4.1-rc "" "" ""

# A failed request must stop the check. If not, a published version could stay hidden.
refuses "HTTP 500" develop 0.4.1-rc fail ""
refuses "HTTP 500" develop 0.4.1-rc "" fail
refuses "HTTP 500" develop 0.4.1-rc "" "" fail
refuses "" develop fail "" ""

printf '%s of %s tests of the version check passed.\n' "$((tests - failures))" "$tests"
[[ $failures -eq 0 ]]
