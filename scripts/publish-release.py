#!/usr/bin/env python3
"""Publish a boot-switcher release: build both binaries and upload assets.

Usage:
    python3 scripts/publish-release.py v0.1.6

Assumes Cargo.toml already says 0.1.6 and that commit is pushed to main.
Uploads four assets: the Linux and Windows binaries plus both autostart
files (assets/boot-switcher.desktop, assets/Install-BootSwitcher.ps1),
so a releases-only user gets everything the README references.

Authenticates with the token stored in ~/.git-credentials (the same
credential git uses). Never prints the token.
"""
import json, os, pathlib, subprocess, sys, urllib.parse, urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
REPO = "getmecoffee/boot-switcher"

def run(*cmd, env=None):
    print("+", " ".join(cmd), flush=True)
    subprocess.run(cmd, check=True, cwd=ROOT, env=env)

def token():
    line = (pathlib.Path.home() / ".git-credentials").read_text().splitlines()[0]
    return urllib.parse.urlparse(line).password

def req(method, url, data=None, headers=None):
    r = urllib.request.Request(url, data=data, method=method,
                               headers={**{"Authorization": f"token {token()}",
                                           "User-Agent": "boot-switcher-release",
                                           "Accept": "application/vnd.github+json"},
                                        **(headers or {})})
    try:
        with urllib.request.urlopen(r, timeout=120) as resp:
            return resp.status, json.load(resp)
    except urllib.error.HTTPError as e:
        return e.code, json.load(e)

def main():
    if len(sys.argv) != 2 or not sys.argv[1].startswith("v"):
        print("usage: python3 scripts/publish-release.py vX.Y.Z", file=sys.stderr)
        return 2
    tag = sys.argv[1]
    version = tag[1:]
    cargo = (ROOT / "Cargo.toml").read_text()
    assert f'version = "{version}"' in cargo, \
        f"Cargo.toml does not say {version} yet - bump and push it first"

    run("cargo", "test", "--release")
    run("cargo", "build", "--release")
    env = dict(os.environ)
    env["PATH"] = f"{pathlib.Path.home()}/.local/zig:{env['PATH']}"
    run("cargo", "zigbuild", "--release", "--target", "x86_64-pc-windows-gnu", env=env)

    status, rel = req("POST", f"https://api.github.com/repos/{REPO}/releases",
        json.dumps({"tag_name": tag, "name": tag, "target_commitish": "main",
                    "draft": False, "prerelease": True,
                    "body": f"Prebuilt binaries plus autostart files for {tag}."}).encode(),
        {"Content-Type": "application/json"})
    if status not in (201, 422):
        print("release creation failed:", status, rel); return 1
    print("release:", status, rel.get("tag_name"), rel.get("html_url"))
    base = rel["upload_url"].split("{")[0]
    assets = [
        ("target/release/boot-switcher", "boot-switcher-linux-x86_64"),
        ("target/x86_64-pc-windows-gnu/release/boot-switcher.exe",
         "boot-switcher-windows-x86_64.exe"),
        ("assets/boot-switcher.desktop", "boot-switcher.desktop"),
        ("assets/Install-BootSwitcher.ps1", "Install-BootSwitcher.ps1"),
    ]
    for local, name in assets:
        data = (ROOT / local).read_bytes()
        s, a = req("POST", f"{base}?name={name}", data,
                   {"Content-Type": "application/octet-stream",
                    "Content-Length": str(len(data))})
        print("asset", name, "->", s, a.get("name"), a.get("size"))
        if s != 201:
            print("upload failed:", a); return 1
    return 0

if __name__ == "__main__":
    sys.exit(main())
