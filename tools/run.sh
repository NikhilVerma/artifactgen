#!/bin/sh
# run.sh shots/x.json outdir cols : build, render, contact sheet
cd "$(dirname "$0")/.." && mkdir -p "out/$2" && rm -f out/$2/*.png out/$2.jpg out/crop.jpg
cargo build --release -p playground 2> out/build.log || { grep -E "^error" -A12 out/build.log | head -60; exit 1; }
# With a single shot the playground wants a file name, not a folder.
o=$(python3 -c "import json,sys; j=json.load(open(sys.argv[1])); print('out/'+sys.argv[2]+('/'+j[0]['name']+'.png' if len(j)==1 else ''))" "$1" "$2")
./target/release/playground --shot "$1" "$o" ${QUICK:+--quick} 2>&1 | grep -v "^$" | awk '!s[$0]++' | cut -c1-260 | tail -${4:-14}
PY=.venv/bin/python; [ -x $PY ] || PY=python3 # needs Pillow
$PY tools/sheet.py "out/$2.jpg" "${3:-3}" ${5:-660} out/$2/*.png
