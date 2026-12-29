#!/usr/bin/env bash
# Tells rc.yml if a test job already passed with the same files. Then the job is not necessary again.
# release.yml does not use this script, because a stable release always does all tests.
#
# Usage: scripts/passed-before.sh JOB CRATE FILE...
#   JOB    the name of the job in rc.yml
#   CRATE  the crate that the job tests. The script adds all crates that this crate uses.
#   FILE   the other files that the job uses
#
# It prints the address of the earlier run, or nothing if the job must run.
# It asks GitHub for the results. Thus, a cache or a file of an earlier run cannot supply an incorrect result.
#
# It needs `cargo`, `git` with the full history, `jq`, and `gh` with GH_TOKEN and GITHUB_REPOSITORY.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

job=$1
crate=$2
shift 2
: "${GITHUB_REPOSITORY:?set it to OWNER/NAME}"
# The computers of GitHub and the programs of other publishers also change. Thus, an old result does not count.
days=14

metadata=$(cargo metadata --no-deps --format-version 1)
crates=$(jq -r --arg crate "$crate" --arg root "$PWD/" '
  (.packages | map({key: .name, value: .}) | from_entries) as $all
  | def uses: ., ($all[.].dependencies[] | select(.path) | .name | uses);
  [$crate | uses] | unique[] | $all[.].manifest_path | ltrimstr($root) | rtrimstr("/Cargo.toml")
' <<<"$metadata")
mapfile -t crates <<<"$crates"
files=(Cargo.toml Cargo.lock rust-toolchain.toml .cargo .github/workflows/rc.yml packaging/windows/build-tests.ps1
  "${crates[@]}" "$@")
# A path that does not exist has no changes. An incorrect name must not hide a change.
for file in "${files[@]}"; do
  git cat-file -e "HEAD:$file" || { echo "$file does not exist" >&2; exit 1; }
done

oldest=$(date --utc --date "$days days ago" +%Y-%m-%d)
runs=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/rc.yml/runs?branch=develop&status=completed&created=%3E%3D$oldest&per_page=20" \
  --jq '.workflow_runs[] | [.id, .head_sha, .html_url] | @tsv')
while IFS=$'\t' read -r run commit address; do
  [[ -n $run ]] || continue
  # Someone can delete a commit from the history. Then a comparison is not possible.
  git cat-file -e "$commit^{commit}" 2>/dev/null || continue
  # The version of our software changes before each published build. This change alone needs no new test.
  changes=$(git diff -I '^version = "[0-9]+\.[0-9]+\.[0-9]+(-rc)?"$' "$commit" HEAD -- Cargo.toml Cargo.lock)
  # `-I` is only for these two files. All other changes count.
  changes+=$(git diff "$commit" HEAD -- "${files[@]:2}")
  [[ -z $changes ]] || continue
  # A skipped job does not have the result `success`. Thus, this is always a real test.
  passed=$(gh api "repos/$GITHUB_REPOSITORY/actions/runs/$run/jobs?per_page=100" |
    jq --arg job "$job" 'any(.jobs[]; .name == $job and .conclusion == "success")')
  if [[ $passed == true ]]; then
    printf '%s\n' "$address"
    exit
  fi
done <<<"$runs"
