"""Prints the licenses of the Rust crates inside a Gukhanmun build, for the notices that go with it.

Needs the source of the version in assets.lock:
    python3 experiments/notices.py path/to/gukhanmun gukhanmun-wasm wasm32-unknown-unknown > apps/extension/public/THIRD-PARTY.txt
"""
import json
import subprocess
import sys
from pathlib import Path

source, package, target = sys.argv[1:]


def cargo(*args):
    return subprocess.run(["cargo", *args, "--locked"], cwd=source, capture_output=True, text=True, check=True).stdout


def license_text(crate):
    """Every text when the crate asks for all of them, and the MIT text when it offers a choice: that one is the shortest."""
    files = sorted(p for p in Path(crate["manifest_path"]).parent.iterdir()
                   if p.is_file() and p.name.upper().startswith(("LICENSE", "LICENCE", "COPYING")))
    if not files:
        sys.exit(f"{crate['name']} has no license file")
    if " AND " not in crate["license"]:
        files = [next((p for p in files if "MIT" in p.name.upper()), files[0])]
    return "\n\n".join(p.read_text("utf8").strip() for p in files)


metadata = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", target))
crates = {(p["name"], p["version"]): p for p in metadata["packages"]}
# Procedural macros run only while the program is built.
tree = cargo("tree", "-p", package, "--target", target, "-e", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}")
used = sorted({tuple(line.split()[:2]) for line in tree.splitlines() if line})

texts = {}
for name, version in used:
    crate = crates[name, version.removeprefix("v")]
    if crate["source"] is None:  # Gukhanmun itself
        continue
    text = license_text(crate)
    texts.setdefault(text, []).append(f"{name} {crate['version']} ({crate['license']}) {crate['repository']}")
print("\n\n".join("\n".join(["=" * 80, *names, "-" * 80, text]) for text, names in texts.items()))
