"""Write docs/REFERENCE_CREDITS.md from references/photos/credits.json.

The photos stay on the maker's disk (references/ is ignored by git). The people who took them get named in the open.
Stops if a photo has no author, licence or source, or if a file has no entry.
"""
import json, os, sys
from collections import defaultdict
from urllib.parse import quote
ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
PHOTOS = os.path.join(ROOT, "references", "photos")
credits = json.load(open(os.path.join(PHOTOS, "credits.json")))
files = {os.path.relpath(os.path.join(d, f), PHOTOS) for d, _, fs in os.walk(PHOTOS) for f in fs if f.lower().endswith((".jpg", ".jpeg", ".png"))}
wrong = [f"no credit: {f}" for f in sorted(files - set(credits))]
for name, c in credits.items():
    wrong += [f"{name}: no {k}" for k in ("title", "page", "license", "author") if not c.get(k, "").strip() or c[k].strip().lower() == "see source"]
if wrong:
    sys.exit("\n".join(wrong))
clean = lambda s: " ".join(s.split()).replace("|", "\\|").replace("[", "(").replace("]", ")")
groups = defaultdict(dict)
for name, c in credits.items():
    # The same photo may serve twice. One line is enough.
    topic = name.split("/")[0] if "/" in name else name.rsplit("_", 1)[0]
    groups[topic.replace("_", " ")].setdefault(c["page"], c)
people = {c["author"] for c in credits.values()}
pages = {c["page"] for c in credits.values()}
out = [
    "# Thank you to the photographers", "",
    f"We learn how real things look from photos. These {len(pages)} are by {len(people)} people. We look at them, measure them and compare our own work with them.", "",
    "- The photos are not in this project and in no release. No asset holds any part of them.",
    "- Each photo belongs to its author and keeps its own licence. Follow the link for the terms.",
    "- A few photos do appear next to our renders in the docs. [Picture credits](IMAGE_CREDITS.md) lists those.",
    "- Is your photo here and something is wrong? Open an issue and we fix it or take it out.", "",
    "`python3 tools/reference_credits.py` writes this page. Don't edit it by hand.", "",
]
for topic in sorted(groups):
    out += [f"## {topic.capitalize()}", "", "| Photo | By | Licence |", "|---|---|---|"]
    for page, c in groups[topic].items():
        title = clean(c["title"].removeprefix("File:"))
        out.append(f"| [{title}]({quote(page, safe=':/%?=&@,+')}) | {clean(c['author'])} | {clean(c['license'])} |")
    out.append("")
open(os.path.join(ROOT, "docs", "REFERENCE_CREDITS.md"), "w").write("\n".join(out))
print(len(credits), "entries,", len(files), "files,", len(pages), "photos,", len(people), "authors")
