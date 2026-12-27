#!/usr/bin/env bash
# Sends BudsBar.exe of the latest release to VirusTotal and puts the result on the badge in every README
# and into the text of the release. Needs VT_API_KEY and GH_TOKEN. ANYWAY=true: even with detections.
set -euo pipefail
api=${VT_API:-https://www.virustotal.com/api/v3}
ask() { curl -fsS --retry 5 --retry-delay 20 -H "x-apikey: $VT_API_KEY" "$@"; }

tag=$(gh release view --json tagName --jq .tagName)
work=$(mktemp -d)
gh release download "$tag" --pattern BudsBar.exe --dir "$work"
hash=$(sha256sum "$work/BudsBar.exe" | cut -d' ' -f1)
page=https://www.virustotal.com/gui/file/$hash

id=$(ask -F "file=@$work/BudsBar.exe" "$api/files" | jq -er .data.id)
# The free key allows four requests a minute, and new files wait in a queue.
for _ in {1..60}; do
  sleep "${PAUSE:-20}"
  ask "$api/analyses/$id" > "$work/report.json"
  status=$(jq -r .data.attributes.status "$work/report.json")
  [ "$status" = completed ] && break
done
[ "$status" = completed ] || { echo "::error::VirusTotal has not finished: $page"; exit 1; }

# The same count as on their page: whoever could not read the file is left out.
flagged=$(jq '.data.attributes.stats | .malicious + .suspicious' "$work/report.json")
total=$(jq '.data.attributes.stats | .malicious + .suspicious + .undetected + .harmless' "$work/report.json")
echo "BudsBar $tag: $flagged / $total, $page" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
if [ "$flagged" -gt 0 ]; then
  jq -r '.data.attributes.results[] | select(.category == "malicious" or .category == "suspicious")
    | "- \(.engine_name): \(.result)"' "$work/report.json" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
  if [ "${ANYWAY:-}" != true ]; then
    # Not a failure: false alarms about a small unsigned exe must not paint a good release red.
    echo "::warning::$flagged of $total don't like the file. The badge still shows the previous release."
    exit 0
  fi
fi

sed -i -E "s#(virustotal\.com/gui/file/)[0-9a-f]{64}#\1$hash#g
  s#(badge/VirusTotal-)[^?-]+-#\1$flagged%20%2F%20$total-#g" README*.md
if ! git diff --quiet; then
  git -c user.name='github-actions[bot]' -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
    commit -qam "Show the VirusTotal report of ${tag#v}"
  git push -q origin HEAD:main
fi

gh release view "$tag" --json body --jq .body > "$work/notes.md"
if ! grep -qF "$page" "$work/notes.md"; then
  printf '\nVirusTotal: [%s / %s](%s)\n' "$flagged" "$total" "$page" >> "$work/notes.md"
  gh release edit "$tag" --notes-file "$work/notes.md"
fi
