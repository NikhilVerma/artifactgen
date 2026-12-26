#!/bin/sh
# Copies the browser playground (run tools/build_web.sh first) into the website that hosts it: sh tools/sync_site.sh /path/to/nikhil-verma-com
# It changes files only. Commit and push there to publish.
set -e
cd "$(dirname "$0")/.."
[ -f "$1/astro.config.mjs" ] || { echo "Give the website's folder"; exit 1; }
[ -f dist/web/playground.pack ] || { echo "Run tools/build_web.sh first"; exit 1; }
mkdir -p "$1/public/artifactgen"
rsync -rc --delete dist/web/ "$1/public/artifactgen/"
big=$(find "$1/public/artifactgen" -size +25600k); [ -z "$big" ] || { echo "Cloudflare refuses files over 25 MB: $big"; exit 1; }
du -sh "$1/public/artifactgen"
