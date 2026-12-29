#!/usr/bin/env bash
# Tests of scripts/draft-release.sh. A small program replaces `gh` and writes its arguments.
set -euo pipefail
script="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/draft-release.sh"
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT

mkdir "$root/bin"
printf '#!/usr/bin/env bash\nprintf "%%s\\n" "$@" >"%s/arguments"\n' "$root" >"$root/bin/gh"
chmod +x "$root/bin/gh"

fail() {
  printf 'FAILED: %s\n' "$1" >&2
  exit 1
}

# Usage: draft VERSION FILE...
draft() {
  rm -rf "$root/files" "$root/arguments"
  mkdir "$root/files"
  local file
  for file in "${@:2}"; do echo "$file" >"$root/files/$file"; done
  GITHUB_REPOSITORY=owner/name GITHUB_SHA=0123abc PATH="$root/bin:$PATH" "$script" "$1" "$root/files" 2>/dev/null
}

# Fails if one of the arguments was not an argument of `gh`.
has() {
  local argument
  for argument in "$@"; do
    grep -qxF -e "$argument" "$root/arguments" || return 1
  done
}

draft 0.1.0-rc gsm-0.1.0-rc-x86_64.msi || fail "an RC"
has v0.1.0-rc --draft --prerelease 0123abc || fail "the options of an RC"
has gsm-0.1.0-rc-x86_64.msi SHA256SUMS || fail "the files of an RC"
(cd "$root/files" && sha256sum --check --quiet SHA256SUMS) || fail "the checksums"

draft 0.1.1 gsm-0.1.1-x86_64.msi gsm-0.1.1-x86_64.cdx.json || fail "a stable release"
has --draft || fail "a stable release must also be a draft"
if has --prerelease; then fail "a stable release is not a pre-release"; fi

if draft 0.1.1 gsm-0.1.1-x86_64.msi gsm-0.1.0-x86_64.cdx.json; then fail "a file with a different version"; fi
if draft 0.1.1 gsm-0.1.1-rc-x86_64.msi; then fail "a file of an RC in a stable release"; fi
if draft 0.1.1-rc gsm-0.1.1-x86_64.msi; then fail "a file of a stable release in an RC"; fi
if draft 0.1.1; then fail "no files"; fi
[[ ! -e $root/arguments ]] || fail "a refused release must not start gh"

echo "The tests of the draft release passed."
