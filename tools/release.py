"""The version of the app, and what is new in it. Used by the workflows in
.github, and explained in docs/releasing.md. Needs Python 3.11 or newer.

    python tools/release.py check [v1.2.3]     do all files, and the tag, have the same version?
    python tools/release.py name               turns "## Next" in CHANGELOG.md into the version
    python tools/release.py notes              prints what is new in this version
    python tools/release.py latest SETUP URL   writes the latest.json that the app looks for,
                                               beside a setup that was signed. URL is where
                                               people will find that setup.
"""

import json
import os
import re
import sys
import tomllib
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).parent.parent
CHANGES = ROOT / "CHANGELOG.md"
# What has changed since the last version. It has no number yet.
NEXT = "Next"


def read(name):
    return (ROOT / name).read_text("utf-8")


def versions():
    """Every place that has the version of the app. The first one leads."""
    yield "Cargo.toml", tomllib.loads(read("Cargo.toml"))["workspace"]["package"]["version"]
    for crate in tomllib.loads(read("Cargo.lock"))["package"]:
        # Our own crates do not come from anywhere.
        if "source" not in crate:
            yield f"Cargo.lock ({crate['name']})", crate["version"]
    yield "app/ui/package.json", json.loads(read("app/ui/package.json"))["version"]
    lock = json.loads(read("app/ui/package-lock.json"))
    yield "app/ui/package-lock.json", lock["version"]
    yield "app/ui/package-lock.json (packages)", lock["packages"][""]["version"]
    yield ".release-please-manifest.json", json.loads(read(".release-please-manifest.json"))["."]


def version():
    return next(versions())[1]


def changes():
    """What CHANGELOG.md says about each version."""
    _, *parts = re.split(r"^## (.+)$", CHANGES.read_text("utf-8"), flags=re.M)
    return {title.strip(): text.strip() for title, text in zip(parts[::2], parts[1::2])}


def check(tag=None):
    now, known = version(), changes()
    wrong = [f"{place} says {other}, but Cargo.toml says {now}." for place, other in versions() if other != now]
    if tag and tag != f"v{now}":
        wrong.append(f"The tag is {tag}, but Cargo.toml says {now}.")
    if not known.get(now):
        wrong.append(f'CHANGELOG.md has nothing about {now}. Write it on main, under "## {NEXT}".')
    if tag and NEXT in known:
        wrong.append(f'CHANGELOG.md still has "## {NEXT}". That belongs to {now} now.')
    if wrong:
        raise SystemExit("\n".join(wrong))
    print(f"Everything says {now}.")
    if "GITHUB_OUTPUT" in os.environ:
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
            print(f"version={now}", f"prerelease={'true' if '-' in now else 'false'}", sep="\n", file=out)


def name():
    text = CHANGES.read_text("utf-8")
    CHANGES.write_text(re.sub(rf"^## {NEXT}[ \t]*$", f"## {version()}", text, count=1, flags=re.M), "utf-8", newline="\n")


def notes():
    sys.stdout.reconfigure(encoding="utf-8")
    print(changes()[version()])


def latest(setup, url):
    now = version()
    about = {
        "version": now,
        "notes": changes()[now],
        "pub_date": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": {"windows-x86_64": {"signature": Path(f"{setup}.sig").read_text("ascii").strip(), "url": url}},
    }
    Path(setup).with_name("latest.json").write_text(json.dumps(about, indent=2) + "\n", "ascii", newline="\n")


COMMANDS = {"check": check, "name": name, "notes": notes, "latest": latest}
if len(sys.argv) < 2 or sys.argv[1] not in COMMANDS:
    raise SystemExit(__doc__)
COMMANDS[sys.argv[1]](*sys.argv[2:])
