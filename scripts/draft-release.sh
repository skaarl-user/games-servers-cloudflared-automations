#!/usr/bin/env bash
# Makes a draft release with all files of a directory. rc.yml and release.yml use this script.
# The owner signs the files, attaches the signatures, and publishes the draft. GitHub then makes the tag.
#
# Usage: scripts/draft-release.sh VERSION DIRECTORY
#
# It needs `gh` with GH_TOKEN, GITHUB_REPOSITORY, and GITHUB_SHA.
set -euo pipefail

version=$1
cd "$2"
: "${GITHUB_REPOSITORY:?}" "${GITHUB_SHA:?}"

# Each file name must contain the version. If not, the files come from different builds.
for file in *; do
  if [[ ! -f $file || ! $file =~ ^[a-z-]+-([0-9]+\.[0-9]+\.[0-9]+(-rc)?)- || ${BASH_REMATCH[1]} != "$version" ]]; then
    echo "The file name $file does not contain the version $version" >&2
    exit 1
  fi
done

sha256sum -- * >SHA256SUMS

options=(--draft --target "$GITHUB_SHA" --title "$version")
[[ $version != *-rc ]] || options+=(--prerelease)
notes="Built from the commit \`$GITHUB_SHA\`. The changes are in \
[CHANGELOG.md](https://github.com/$GITHUB_REPOSITORY/blob/$GITHUB_SHA/CHANGELOG.md).

There is no guarantee of any kind. Read the \
[disclaimer](https://github.com/$GITHUB_REPOSITORY/blob/$GITHUB_SHA/DISCLAIMER.md) before you use this software."

gh release create "v$version" --repo "$GITHUB_REPOSITORY" "${options[@]}" --notes "$notes" -- *
