#!/usr/bin/env python3
"""Build ui/icons.json from the Material Design Icons package (Apache-2.0).

    npm pack @mdi/svg@7.4.47 && mkdir mdi && tar xzf mdi-svg-7.4.47.tgz -C mdi
    python3 -I tools/make-icons.py mdi/package ui/icons.json

Leaves out company logos and icons marked as deprecated.
"""
import json
import re
import sys
from pathlib import Path

src, out = Path(sys.argv[1]), Path(sys.argv[2])
icons = []
for m in json.loads((src / "meta.json").read_text()):
    if m["deprecated"] or "Brand / Logo" in m["tags"] or not re.fullmatch(r"[a-z0-9-]+", m["name"]):
        continue
    svg = (src / "svg" / f"{m['name']}.svg").read_text()
    path = re.fullmatch(r'<svg[^>]*viewBox="0 0 24 24"[^>]*><path d="([MmLlHhVvCcSsQqTtAaZz0-9 .,-]+)" ?/></svg>', svg.strip())
    if not path:
        print("skipped", m["name"])
        continue
    words = " ".join(dict.fromkeys(" ".join(m["aliases"]).replace("-", " ").split()))
    icons.append([m["name"].replace("-", " "), m["tags"][0] if m["tags"] else "Other", words, path[1]])
icons.sort(key=lambda i: i[0])
rows = ",\n".join(json.dumps(i, separators=(",", ":")) for i in icons)
out.write_text(f"[\n{rows}\n]\n")
print(len(icons), "icons,", out.stat().st_size // 1024, "KB")
