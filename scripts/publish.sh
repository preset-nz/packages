#!/usr/bin/env bash
# Publishes one package at its release tag: its crates to crates.io, then its npm
# package, then the GitHub release. Run it in your own terminal: both registries
# ask for 2FA.
#   scripts/publish.sh <pkg>            publish
#   scripts/publish.sh <pkg> --dry-run  everything but the upload
# It refuses unless the package's newest tag (`just release <pkg>` makes it) is
# on GitHub and in this branch, its folder is unchanged since, and the tree is
# clean: a registry never gets a version that differs from a public commit.
# It checks every login it will need before uploading anything, and skips what a
# registry already has at this version, so a run that stopped halfway can be rerun.
set -euo pipefail
cd "$(dirname "$0")/.."

pkg=${1:-}
dry=()
[ "${2:-}" = "--dry-run" ] && dry=(--dry-run)
[ -n "$pkg" ] || { echo "usage: just publish <pkg> [--dry-run]" >&2; exit 2; }
# A here-string, not a pipe: `grep -q` exits early, and pipefail would read the
# writer's SIGPIPE as a failure.
grep -qxF -- "$pkg" <<<"$(scripts/packages.sh)" \
  || { echo "publish: no package '$pkg'; packages: $(scripts/packages.sh | tr '\n' ' ')" >&2; exit 2; }

tag=$(git tag -l "$pkg/v*" --sort=-v:refname | head -1)
[ -n "$tag" ] || { echo "publish: $pkg has no release tag; run just release $pkg" >&2; exit 1; }
git merge-base --is-ancestor "$tag" HEAD \
  || { echo "publish: $tag isn't in this branch's history" >&2; exit 1; }
# The playground isn't published, and another package's release bumps its lockfile.
git diff --quiet "$tag" HEAD -- "$pkg" ":(exclude)$pkg/playground" \
  || { echo "publish: $pkg/ changed since $tag; release it again (just release $pkg)" >&2; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "publish: the working tree isn't clean" >&2; exit 1; }
git ls-remote --exit-code --tags origin "refs/tags/$tag" >/dev/null \
  || { echo "publish: $tag isn't on GitHub; merge the release PR, then git push origin $tag" >&2; exit 1; }

# The package's crates: workspace members whose manifest sits under its folder.
crates=$(cargo metadata --no-deps --format-version 1 | python3 -c '
import json, os, sys
root, pkg = os.getcwd(), sys.argv[1]
for p in json.load(sys.stdin)["packages"]:
    rel = os.path.relpath(p["manifest_path"], root)
    if rel.startswith(pkg + "/") and p.get("publish") != []:
        print(p["name"])' "$pkg")

npm_name=""
[ -f "$pkg/package.json" ] && npm_name=$(sed -n 's/^  "name": "\(.*\)",$/\1/p' "$pkg/package.json")
npm_version=""
[ -n "$npm_name" ] && npm_version=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' "$pkg/package.json")

# Logins, before anything goes up: a missing one used to stop the run after the
# crates were published, leaving the npm half and the GitHub release undone.
if [ ${#dry[@]} -eq 0 ]; then
  missing=()
  if [ -n "$crates" ] && [ -z "${CARGO_REGISTRY_TOKEN:-}" ] \
     && ! grep -qs '^token' "${CARGO_HOME:-$HOME/.cargo}/credentials.toml"; then
    missing+=("crates.io: run cargo login")
  fi
  if [ -n "$npm_name" ] && ! npm whoami >/dev/null 2>&1; then
    missing+=("npm: run npm login")
  fi
  gh auth status >/dev/null 2>&1 || missing+=("GitHub: run gh auth login")
  if [ ${#missing[@]} -gt 0 ]; then
    echo "publish: not signed in; nothing was published" >&2
    printf '  %s\n' "${missing[@]}" >&2
    exit 1
  fi
fi

# What a registry already has at this version is skipped.
crate_version() {
  cargo metadata --no-deps --format-version 1 | python3 -c '
import json, sys
print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == sys.argv[1]))' "$1"
}
crate_published() {
  # The sparse index: one JSON line per published version.
  local name=$1 version=$2 path
  case ${#name} in
    1) path=1/$name ;;
    2) path=2/$name ;;
    3) path=3/${name:0:1}/$name ;;
    *) path=${name:0:2}/${name:2:2}/$name ;;
  esac
  curl -fsS "https://index.crates.io/$path" 2>/dev/null \
    | grep -q "\"vers\":\"$version\""
}

echo "publish: $tag"
if [ -n "$crates" ]; then
  args=()
  for c in $crates; do
    v=$(crate_version "$c")
    if crate_published "$c" "$v"; then
      echo "crates.io: $c $v is already published; skipping"
    else
      args+=(-p "$c")
    fi
  done
  if [ ${#args[@]} -gt 0 ]; then
    echo "crates.io: $crates"
    cargo publish "${args[@]}" ${dry[@]+"${dry[@]}"}
  fi
fi
if [ -n "$npm_name" ]; then
  if [ "$(npm view "$npm_name@$npm_version" version 2>/dev/null)" = "$npm_version" ]; then
    echo "npm: $npm_name $npm_version is already published; skipping"
  else
    echo "npm: $npm_name"
    (cd "$pkg" && pnpm publish ${dry[@]+"${dry[@]}"})
  fi
fi
if gh release view "$tag" --repo preset-nz/packages >/dev/null 2>&1; then
  echo "GitHub: release $tag already exists; skipping"
elif [ ${#dry[@]} -eq 0 ]; then
  gh release create "$tag" --repo preset-nz/packages --generate-notes
else
  echo "would run: gh release create $tag --repo preset-nz/packages --generate-notes"
fi
