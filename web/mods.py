#!/usr/bin/env python3
"""Puts the mods of the page's Options menu (mods.js) into one file for the client: mods.py OUT.json"""
import json, re, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
MODS = HERE.parent / "crates/vana-client/assets/mods"
ids = re.findall(r"^    \['([\w-]+)', ", (HERE / "mods.js").read_text(), re.M)
ids += re.findall(r"'([\w-]+)'", re.search(r"^const FIXED = (.*)$", (HERE / "mods.js").read_text(), re.M)[1])  # not in the menu
out = {}
for i in ids:
    for f in sorted((MODS / i).rglob("*")):
        rel = f.relative_to(MODS)
        if f.is_file() and rel.parts[1] != "tests":
            out[rel.as_posix()] = f.read_text()
    assert f"{i}/mod.toml" in out, i
Path(sys.argv[1]).write_text(json.dumps(out, ensure_ascii=False, separators=(",", ":")))
print(len(ids), "mods,", len(out), "files")
