#!/bin/sh
# Builds the browser playground into dist/web. Needs the wasm32-unknown-unknown target, wasm-bindgen and (if present) wasm-opt.
set -e
cd "$(dirname "$0")/.."
T=${CARGO_TARGET_DIR:-target}
export RUSTFLAGS="-C target-feature=+simd128 --cfg getrandom_backend=\"wasm_js\""
# No path of the machine that builds goes into the files. Panic messages then name a source as /cargo/..., /artifactgen/..., /target/... or /rust/...
HERE=$(pwd -P)
case "$T" in /*) OUT="$T" ;; *) OUT="$HERE/$T" ;; esac
mkdir -p "$OUT" && OUT=$(cd "$OUT" && pwd -P)
for pair in "${CARGO_HOME:-$HOME/.cargo}=/cargo" "$(rustc --print sysroot)=/rust" "$(pwd)=/artifactgen" "$HERE=/artifactgen" "$OUT=/target"; do
  RUSTFLAGS="$RUSTFLAGS --remap-path-prefix=$pair"
done
cargo build --profile web --target wasm32-unknown-unknown -p baker -p playground
rm -rf dist/web && mkdir -p dist/web/skies
# Only what browsers have had for years. --all-features picks ones that Chrome still refuses.
HAVE="--enable-simd --enable-bulk-memory --enable-bulk-memory-opt --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-reference-types --enable-multivalue"
for n in baker playground; do
  wasm-bindgen --target web --no-typescript --out-dir dist/web "$T/wasm32-unknown-unknown/web/$n.wasm"
  if command -v wasm-opt > /dev/null && [ -z "$QUICK" ]; then
    wasm-opt -O2 $HAVE "dist/web/${n}_bg.wasm" -o "dist/web/$n.tmp" && mv "dist/web/$n.tmp" "dist/web/${n}_bg.wasm"
  fi
done
# The check for the lines above.
for f in dist/web/baker_bg.wasm dist/web/playground_bg.wasm; do
  if grep -a -q -e "$HOME/" -e "$HERE/" -e "$OUT/" "$f"; then echo "$f holds a path of this machine"; exit 1; fi
done
gzip -9 -n -c dist/web/playground_bg.wasm > dist/web/playground.pack && rm dist/web/playground_bg.wasm
cp docs/blender.jpg dist/web/cover.jpg
cp web/index.html web/page.js web/worker.js dist/web/
for s in meadow_2 alps_field autumn_park rainforest_trail; do cp "skies/$s.hdr" dist/web/skies/; done
# All parts of one build carry its number, so a cache does not mix them. An old tab can still meet new workers: then the page says so.
V=$(cat dist/web/*.js dist/web/*.wasm dist/web/*.pack | cksum | cut -d' ' -f1)
sed -E -i.old "s#'(\./)?(worker\.js|baker\.js|playground\.js|baker_bg\.wasm|playground\.pack)'#'\1\2?v=$V'#g" dist/web/page.js dist/web/worker.js
sed -E -i.old "s#src=\"page\.js\"#src=\"page.js?v=$V\"#" dist/web/index.html
rm dist/web/*.old
cp LICENSE THIRD_PARTY.md dist/web/ 2> /dev/null || true
du -sh dist/web; ls -la dist/web/*.wasm dist/web/*.pack
