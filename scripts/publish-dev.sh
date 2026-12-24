#!/usr/bin/env bash
# Replaces the dev build in the rolling pre-release "dev-latest":
#   scripts/publish-dev.sh <folder with the installer and latest.json>
# Needs gh with GH_TOKEN and GH_REPO, as well as VERSION, SETUP, NOTES and
# GITHUB_SHA. The build already there stays installable if anything fails: the
# new files are uploaded first, then latest.json switches over, and only then
# do the old files go.
set -euo pipefail

folder=$1
release=dev-latest
manifest=latest.json
incoming=latest-new.json
outgoing=latest-old.json

if ! id=$(gh api "repos/$GH_REPO/releases/tags/$release" --jq .id); then
  # The very first one. gh publishes it only once all files are there.
  exec gh release create "$release" "$folder/$SETUP" "$folder/$manifest" --prerelease --latest=false \
    --target "$GITHUB_SHA" --title "Dev-Build $VERSION" --notes "$NOTES"
fi

assets() { gh api "repos/$GH_REPO/releases/$id/assets?per_page=100" --jq '.[] | "\(.id) \(.name)"'; }
asset() { assets | awk -v name="$1" '$2 == name { print $1 }'; }
rename() { gh api -X PATCH "repos/$GH_REPO/releases/assets/$1" -f name="$2" --silent; }
delete() { gh api -X DELETE "repos/$GH_REPO/releases/assets/$1" --silent; }

# Left over from a run that failed between the two renames below.
old=$(asset "$manifest")
if [[ -z "$old" ]]; then
  old=$(asset "$outgoing")
  [[ -z "$old" ]] || rename "$old" "$manifest"
fi

cp "$folder/$manifest" "$folder/$incoming"
gh release upload "$release" "$folder/$SETUP" "$folder/$incoming" --clobber
new=$(asset "$incoming")

# Asset names are unique, so there is no manifest for a moment.
stale=$(asset "$outgoing")
[[ -z "$stale" ]] || delete "$stale"
[[ -z "$old" ]] || rename "$old" "$outgoing"
if ! rename "$new" "$manifest" && ! { sleep "${RETRY_AFTER:-5}" && rename "$new" "$manifest"; }; then
  [[ -z "$old" ]] || rename "$old" "$manifest"
  echo "::error::The dev channel still offers the previous build."
  exit 1
fi

assets | while read -r asset_id name; do
  [[ "$name" == "$SETUP" || "$name" == "$manifest" ]] || delete "$asset_id"
done
gh api -X PATCH "repos/$GH_REPO/git/refs/tags/$release" -f sha="$GITHUB_SHA" -F force=true --silent
gh release edit "$release" --title "Dev-Build $VERSION" --notes "$NOTES"
