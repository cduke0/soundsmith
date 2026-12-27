"""Writes THIRD-PARTY.md: everything the finished app contains, and its licence.
Also writes THIRD-PARTY-LICENCES.txt, with the full text of each one and where
its source code is. That file goes in the installer.

Run it from the project folder after `npm install`. Needs cargo and node_modules.
"""

import json
import re
import subprocess
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).parent.parent
MODULES = ROOT / "app/ui/node_modules"


class Part(NamedTuple):
    name: str
    version: str
    licence: str
    # Where its source code is.
    source: str
    folder: Path


def cargo(*args):
    return subprocess.run(["cargo", *args], cwd=ROOT, capture_output=True, text=True, encoding="utf-8",
                          check=True).stdout


def crates():
    system = "x86_64-pc-windows-msvc"
    about = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", system))
    known = {(p["name"], p["version"]): p for p in about["packages"]}
    # Only what ends up in the program: no build or test helpers, no other systems.
    tree = cargo("tree", "--workspace", "--exclude", "dev-bridge", "-e", "normal", "--target", system,
                 "--prefix", "none", "--format", "{p}")
    for name, version in sorted(set(re.findall(r"^(\S+) v(\S+)", tree, re.M))):
        crate = known[name, version]
        # Our own crates do not come from anywhere.
        if crate["source"]:
            licence = (crate["license"] or "").replace(" / ", "/").replace("/", " OR ")
            source = crate["repository"] or crate["homepage"] or f"https://crates.io/crates/{name}/{version}"
            yield Part(name, version, licence, source, Path(crate["manifest_path"]).parent)


def packages():
    lock = json.loads((ROOT / "app/ui/package-lock.json").read_text("utf-8"))
    for path, info in lock["packages"].items():
        if path and not info.get("dev") and not info.get("optional") and not info.get("peer"):
            folder = ROOT / "app/ui" / path
            # One package can sit inside the folder of another.
            name = path.split("node_modules/")[-1]
            about = json.loads((folder / "package.json").read_text("utf-8"))
            where = about.get("repository") or ""
            where = where if isinstance(where, str) else where.get("url", "")
            where = re.sub(r"^(git\+)?(git|ssh|https?)://(git@)?", "https://", where).removesuffix(".git")
            where = re.sub(r"^(github:)?([\w.-]+/[\w.-]+)$", r"https://github.com/\2", where)
            source = where if where.startswith("https://") else f"https://www.npmjs.com/package/{name}"
            yield Part(name, info["version"], info.get("license") or about.get("license") or "", source, folder)


def table(parts):
    lines = ["| Name | Version | Licence |", "|---|---|---|"]
    lines += [f"| [{p.name}]({p.source}) | {p.version} | {p.licence} |" for p in parts]
    return "\n".join(lines)


def texts(parts):
    """Every licence text once, with what it covers. Also what has no text."""
    found, missing = {}, []
    for part in parts:
        named = [f for f in sorted(part.folder.iterdir())
                 if f.is_file() and f.name.upper().startswith(("LICEN", "COPYING", "NOTICE", "UNLICENSE"))]
        for file in named:
            text = "\n".join(line.rstrip() for line in file.read_text("utf-8", "replace").strip().splitlines())
            found.setdefault(text, []).append(part)
        if not named:
            missing.append(part)
    for part in list(missing):
        # Some projects only put the text in one of their packages. That of the
        # Mozilla licence is the same for everyone.
        same = [covered for covered in found.values()
                if any(other.source == part.source and other.licence == part.licence for other in covered)]
        if not same and part.licence == "MPL-2.0":
            same = [covered for covered in found.values() if all(other.licence == "MPL-2.0" for other in covered)][:1]
        for covered in same:
            covered.append(part)
        if same:
            missing.remove(part)
    return found, missing


def entries(parts):
    return "\n".join(f"{p.name} {p.version}, {p.licence}\n    {p.source}" for p in sorted(set(parts)))


screens, program = sorted(set(packages())), sorted(set(crates()))
nameless = [f"{p.name} {p.version}" for p in screens + program if not p.licence]
if nameless:
    raise SystemExit("These do not say what their licence is: " + ", ".join(nameless))

text = f"""# Third-party software

Soundsmith is MIT licensed. It is built with the software below, which keeps its own licences. The names link to the source code. This file is made by `tools/third-party.py`.

## Screens

{table(screens)}

## Program

{table(program)}
"""
(ROOT / "THIRD-PARTY.md").write_text(text, "utf-8", newline="\n")

found, missing = texts(screens + program)
blocks = ["Licences of the software inside Soundsmith, and where its source code is. THIRD-PARTY.md is the short list."]
mozilla = [p for p in screens + program if "MPL-2.0" in p.licence]
if mozilla:
    blocks.append("These files are under the Mozilla Public License 2.0, which is further down. Soundsmith uses them "
                  "unchanged,\nand you can get their source code here:\n\n" + entries(mozilla))
if missing:
    blocks.append("These name their licence but include no text of it:\n\n" + entries(missing))
blocks += [entries(parts) + "\n\n" + body
           for body, parts in sorted(found.items(), key=lambda f: min(f[1]))]
rule = "\n\n" + "=" * 78 + "\n\n"
(ROOT / "THIRD-PARTY-LICENCES.txt").write_text(rule.join(blocks) + "\n", "utf-8", newline="\n")
print(len(screens) + len(program), "entries,", len(found), "texts,", len(missing), "without text")
