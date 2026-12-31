#!/usr/bin/env python3
"""Build the Windows EXE with offline notices in a fresh output directory."""

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile

from build_app import copy_runtime_licenses
from generate_notices import digest, expected_outputs, json_bytes, load_metadata
from release_policy import project_version


ROOT = Path(__file__).resolve().parents[1]
APP = "Tickeys Redux"
TARGETS = ("x86_64-pc-windows-msvc", "x86_64-pc-windows-gnu")


def output(*args):
    return subprocess.check_output(args, cwd=ROOT, encoding="utf-8").strip()


def compiler_config(target):
    # Panic locations in dependencies otherwise include the builder's home
    # directory. Keep these defaults local to packaging, with Cargo's usual
    # RUSTFLAGS precedence for users who supply their own toolchain flags.
    paths = (
        (Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")), "/cargo"),
        (Path(os.environ.get("RUSTUP_HOME", Path.home() / ".rustup")), "/rustup"),
        (ROOT, "/tickeys"),
    )
    flags = [f"--remap-path-prefix={path.absolute()}={name}" for path, name in paths]
    flags.append("-Cstrip=symbols")
    if target.endswith("-gnu"):
        flags.append("-Clink-arg=-Wl,--no-insert-timestamp")
    return f"target.{target}.rustflags = {json.dumps(flags, ensure_ascii=False)}"


def build(target):
    subprocess.run(["cargo", "fetch", "--locked", "--target", target], cwd=ROOT, check=True)
    subprocess.run([sys.executable, "-X", "utf8", "scripts/generate_audio_assets.py", "--check"],
                   cwd=ROOT, check=True)
    messages = output("cargo", "--config", compiler_config(target), "build",
                      "--release", "--locked", "--target", target,
                      "--bin", "tickeys-redux", "--message-format=json-render-diagnostics")
    for line in messages.splitlines():
        item = json.loads(line)
        if (item["reason"] == "compiler-artifact" and item.get("executable")
                and item["target"]["name"] == "tickeys-redux"):
            return Path(item["executable"])
    raise ValueError("Cargo did not produce the Tickeys Redux executable")


def verify_exe(exe):
    data = exe.read_bytes()
    if not data.startswith(b"MZ"):
        raise ValueError("Missing Windows executable header")
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if (data[pe:pe + 6] != b"PE\0\0\x64\x86"
            or struct.unpack_from("<H", data, pe + 24 + 68)[0] != 2):
        raise ValueError("Expected a Windows x86-64 GUI executable")
    if b"Microsoft.Windows.Common-Controls" not in data:
        raise ValueError("Missing embedded Windows application manifest")
    manifest = json.loads((ROOT / "assets/data/audio-manifest.json").read_bytes())
    for entry in manifest["assets"]:
        wav = (ROOT / "assets/data" / entry["path"]).read_bytes()
        if digest(wav) != entry["sha256"] or wav not in data:
            raise ValueError(f"Missing or changed embedded audio: {entry['path']}")
    return digest(data)


def notices(target, folder):
    entries, outputs = expected_outputs(load_metadata(None, target), target)
    for source, data in outputs.items():
        dest = folder / source.relative_to(ROOT)
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)
    shutil.copy2(ROOT / "LICENSE", folder)
    sysroot = Path(output("rustc", "--print", "sysroot"))
    copy_runtime_licenses(sysroot / "share/doc/rust", folder / "licenses/rust-runtime")

    # WAVs are already linked into the EXE. Distribute attribution, inventory
    # and synthesis source with it without copying the samples a second time.
    shutil.copytree(ROOT / "assets/data", folder / "data",
                    ignore=shutil.ignore_patterns("*.wav"))
    (folder / "scripts").mkdir()
    shutil.copy2(ROOT / "scripts/generate_audio_assets.py", folder / "scripts")
    text = (ROOT / "docs/audio-assets.md").read_text(encoding="utf-8")
    text = text.replace("](../assets/data/", "](data/").replace("](../LICENSE", "](LICENSE")
    text = text.replace("](../scripts/", "](scripts/")
    (folder / "AUDIO_ASSETS.md").write_text(text, encoding="utf-8")
    for entry in entries:
        for notice in entry["files"]:
            if digest((folder / "licenses" / notice["path"]).read_bytes()) != notice["sha256"]:
                raise ValueError(f"Damaged dependency notice: {notice['path']}")
    for doc in ("THIRD_PARTY_NOTICES.md", "AUDIO_ASSETS.md"):
        for link in re.findall(r"\]\(([^)]+)\)", (folder / doc).read_text(encoding="utf-8")):
            if "://" not in link and not (folder / link).exists():
                raise ValueError(f"Broken offline link in {doc}: {link}")
    print(f"Verified {len(entries)} dependency notices for {target}")


def package(target, dest):
    if os.name != "nt" or target not in TARGETS:
        raise ValueError("Build on Windows x64 with the MSVC or GNU Rust toolchain")
    if os.path.lexists(dest):
        raise FileExistsError(f"Choose a new output directory: {dest}")
    version = project_version(ROOT)
    commit = output("git", "rev-parse", "HEAD")
    dirty = bool(output("git", "status", "--porcelain", "--untracked-files=all"))
    source = build(target)
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".tickeys-", dir=dest.parent) as work:
        bundle = Path(work) / APP
        bundle.mkdir()
        exe = bundle / f"{APP}.exe"
        shutil.copy2(source, exe)
        sha = verify_exe(exe)
        folder = bundle / "Notices"
        notices(target, folder)
        info = dict(version=version, commit=commit, dirty=dirty, target=target,
                    rustc=output("rustc", "--version"), cargo=output("cargo", "--version"),
                    sha256=sha)
        (folder / "build-info.json").write_bytes(json_bytes(info))
        # On Windows rename refuses to replace any existing destination.
        bundle.rename(dest)
    print(dest / exe.name)
    print(f"SHA-256 {sha}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=TARGETS)
    parser.add_argument("--output", type=Path, help="New directory for the EXE and notices")
    args = parser.parse_args()
    target = args.target or re.search(r"^host: (\S+)", output("rustc", "-vV"), re.M)[1]
    dest = args.output or ROOT / "dist" / f"{APP}-{project_version(ROOT)}-{target}"
    package(target, dest.absolute())


if __name__ == "__main__":
    main()
