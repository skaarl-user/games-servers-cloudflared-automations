#!/usr/bin/env bash
# The version check. It stops the workflow if a build with this version must not exist.
# It also stops the workflow if GitHub would refuse its draft release.
# The rules are in CLAUDE.md, section "Versions".
#
# Usage: scripts/check-version.sh BRANCH
#
# It needs `cargo`, `git`, `jq`, and `gh`. `gh` needs GH_TOKEN and GITHUB_REPOSITORY.
# GitHub shows draft releases only to a token that can write the contents.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

stop() {
  printf 'The version check failed: %s\n' "$*" >&2
  exit 1
}

# Prints the three numbers of a version without leading zeros, or nothing if the text is not a version.
numbers() {
  sed -nE 's/^v?0*([0-9]+)\.0*([0-9]+)\.0*([0-9]+)([-+].*)?$/\1 \2 \3/p' <<<"$1"
}

# Prints the higher one of two versions. Each version is three numbers.
higher() {
  printf '%s\n%s\n' "$1" "$2" | sort -k1,1n -k2,2n -k3,3n | tail -n 1
}

[[ $# -eq 1 ]] || stop "give the name of the branch as the only argument"
branch=$1
: "${GITHUB_REPOSITORY:?set it to OWNER/NAME}"

metadata=$(cargo metadata --no-deps --format-version 1)
versions=$(jq -r '[.packages[].version] | unique | .[]' <<<"$metadata")
[[ $(wc -l <<<"$versions") -eq 1 ]] ||
  stop "the crates have different versions. Use \`version.workspace = true\` in each crate"
version=$versions

[[ $version =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-rc)?$ ]] ||
  stop "$version is not permitted. Use MAJOR.MINOR.PATCH or MAJOR.MINOR.PATCH-rc"
# Windows Installer does not accept larger numbers.
if ((BASH_REMATCH[1] > 255 || BASH_REMATCH[2] > 255 || BASH_REMATCH[3] > 65535)); then
  stop "$version is too large for Windows Installer. The maximum is 255.255.65535"
fi

case $branch in
  develop) [[ $version == *-rc ]] || stop "$version is a stable version, but develop builds only RCs" ;;
  main) [[ $version != *-rc ]] || stop "$version is an RC, but main builds only stable releases" ;;
  *) stop "the branch $branch cannot build a release. Use develop or main" ;;
esac

# If one of these requests fails, the script stops. An empty list must not hide a failure.
tags=$(gh api --paginate "repos/$GITHUB_REPOSITORY/tags?per_page=100" --jq '.[].name')
releases=$(gh api --paginate "repos/$GITHUB_REPOSITORY/releases?per_page=100" --jq '.[].tag_name')

current=$(numbers "$version")
while IFS= read -r name; do
  [[ -n $name ]] || continue
  [[ $name != "v$version" && $name != "$version" ]] ||
    stop "a tag or a release with the version $version exists. Increase the version in Cargo.toml"
  published=$(numbers "$name")
  if [[ -z $published ]]; then
    printf 'Ignored, because it is not a version: %s\n' "$name" >&2
  elif [[ $published == "$current" || $(higher "$published" "$current") == "$published" ]]; then
    stop "$version is not higher than $name. Increase MAJOR, MINOR, or PATCH in Cargo.toml"
  fi
done <<<"$tags"$'\n'"$releases"

# GitHub refuses a draft release if its commit has other workflow files than the default branch, `main`.
# Only a token with the permission "Workflows" can make such a release, and GITHUB_TOKEN cannot get it.
# Without this check, the workflow would fail only after the build and all tests.
expected=$(gh api "repos/$GITHUB_REPOSITORY/contents/.github?ref=main" --jq '.[] | select(.name == "workflows") | .sha')
[[ $(git rev-parse HEAD:.github/workflows) == "$expected" ]] ||
  stop "the workflow files are not the same as on main. Merge develop into main before the build"

printf '%s\n' "$version"
