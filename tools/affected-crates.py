#!/usr/bin/env python3
"""Print the nextest/cargo package flags for what changed since a base commit.

Usage: tools/affected-crates.py [BASE]   (default: main; run inside a worktree)

Changed files (committed since the merge base with BASE, plus uncommitted
ones) are mapped to their workspace package, then every workspace package
that depends on one of them (normal, dev or build, transitively) is added.
If anything under client/ or apps/kizuna-desktop is affected, the desktop
app and the UI gallery are always included: the gallery turns on the kit's
`noto` feature, and feature unification then builds the kit and the app as
CI does. A change to the workspace's own build files (Cargo.toml,
Cargo.lock, .cargo/, .config/, rust-toolchain) prints `--workspace`.
Docs-only changes print nothing.
"""
import json, os, subprocess, sys

base = sys.argv[1] if len(sys.argv) > 1 else "main"
root = subprocess.check_output(["git", "rev-parse", "--show-toplevel"], text=True).strip()

def git(*a):
    return subprocess.check_output(["git", "-C", root, *a], text=True)

mb = git("merge-base", base, "HEAD").strip()
files = set(git("diff", "--name-only", mb).split()) | set(
    git("ls-files", "--others", "--exclude-standard").split())

WHOLE = ("Cargo.toml", "Cargo.lock", ".cargo/", ".config/", "rust-toolchain")
if any(f == w or f.startswith(w) for f in files for w in WHOLE if w.endswith("/") or f == w):
    print("--workspace")
    sys.exit(0)

meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--no-deps", "--offline"],
    cwd=root, text=True))
pkgs = {p["name"]: os.path.relpath(os.path.dirname(p["manifest_path"]), root)
        for p in meta["packages"]}
deps = {p["name"]: {d["name"] for d in p["dependencies"] if d["name"] in pkgs}
        for p in meta["packages"]}

def owner(f):
    best = None
    for name, d in pkgs.items():
        if d != "." and (f == d or f.startswith(d + "/")):
            if best is None or len(d) > len(pkgs[best]):
                best = name
    return best

hit = {o for o in map(owner, files) if o}
changed = True
while changed:
    changed = False
    for name, ds in deps.items():
        if name not in hit and ds & hit:
            hit.add(name); changed = True

if any(pkgs[n].startswith(("client/", "apps/kizuna-desktop")) for n in hit):
    hit |= {"kizuna-desktop", "kizuna-ui-gallery"} & set(pkgs)

print(" ".join(f"-p {n}" for n in sorted(hit)))
