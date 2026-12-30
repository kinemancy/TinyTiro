#!/usr/bin/env python3
"""Regenerate catalog/manifest.json from the pinned tinyasr checkout.

For every tinyasr/models/*.tzf.gz this decompresses to a temporary file, asks
tinyasr-cli --probe (tinyasr_load_file + tinyasr_lang_count/tinyasr_lang) for
the exact language codes, hashes the .gz archive and records archive/unpacked
sizes.  Shared files (VAD, tinypar, tinylid) are hashed too.  The result is
validated against catalog/languages.json both ways.

Usage:
  catalog/generate.sh            # write catalog/manifest.json
  catalog/generate.sh --check    # regenerate to temp, diff with committed file
"""
import concurrent.futures
import glob
import gzip
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CATALOG = ROOT / "catalog"
MODELS = ROOT / "tinyasr" / "models"
CLI = ROOT / "build" / "tinyasr-cli"
UPSTREAM = "https://github.com/dkaraush/tinyasr.git"
COMMIT = "c2e03f26442ab2e4b9e14c3919a85eede2f86d84"
BASE_URL = f"https://raw.githubusercontent.com/dkaraush/tinyasr/{COMMIT}/models/"
SHARED = [
    ("silero-vad", "silero_vad.onnx"),
    ("tinypar", "tinypar.tpar"),
    ("tinylid", "tinylid.bin"),
]


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def ensure_cli():
    if CLI.exists():
        return
    subprocess.run([str(ROOT / "scripts" / "build-cli.sh")], check=True)


def tinyasr_version():
    out = subprocess.run([str(CLI), "--version"], check=True, capture_output=True, text=True).stdout
    m = re.search(r"version\s+(\d+)", out)
    if not m:
        raise SystemExit(f"could not parse tinyasr version from {out!r}")
    return int(m.group(1))


def probe_pack(archive_path, vad_path, tmpdir):
    """Returns (id, file, archive, sha256, archive_bytes, size_bytes, languages)."""
    archive_path = Path(archive_path)
    name = archive_path.name
    assert name.endswith(".tzf.gz")
    pack_id = name[: -len(".tzf.gz")]
    file_name = pack_id + ".tzf"
    archive_sha = sha256_file(archive_path)
    archive_bytes = archive_path.stat().st_size
    unpacked = Path(tmpdir) / (pack_id + ".tzf")
    with gzip.open(archive_path, "rb") as src, open(unpacked, "wb") as dst:
        shutil.copyfileobj(src, dst, 1 << 20)
    size_bytes = unpacked.stat().st_size
    proc = subprocess.run(
        [str(CLI), "--probe", "--model", str(unpacked), "--vad", str(vad_path)],
        capture_output=True, text=True,
    )
    unpacked.unlink(missing_ok=True)
    if proc.returncode != 0:
        raise SystemExit(f"probe failed for {name}: {proc.stderr.strip()}")
    langs = [line.strip() for line in proc.stdout.splitlines() if line.strip()]
    if not langs:
        raise SystemExit(f"probe returned no languages for {name}")
    return {
        "id": pack_id,
        "file": file_name,
        "archive": name,
        "archive_sha256": archive_sha,
        "archive_bytes": archive_bytes,
        "size_bytes": size_bytes,
        "languages": langs,
    }


def main():
    check = "--check" in sys.argv[1:]
    ensure_cli()
    languages = json.loads((CATALOG / "languages.json").read_text())
    curated = {e["code"] for e in languages}

    with tempfile.TemporaryDirectory(prefix="tinytiro-manifest-") as tmp:
        vad_archive = MODELS / "silero_vad.onnx.gz"
        vad_path = Path(tmp) / "silero_vad.onnx"
        with gzip.open(vad_archive, "rb") as src, open(vad_path, "wb") as dst:
            shutil.copyfileobj(src, dst)

        archives = sorted(glob.glob(str(MODELS / "*.tzf.gz")))
        if not archives:
            raise SystemExit(f"no model archives in {MODELS}")
        workers = min(6, os.cpu_count() or 4)
        with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as ex:
            futures = [ex.submit(probe_pack, a, vad_path, tmp) for a in archives]
            packs = [f.result() for f in futures]
        packs.sort(key=lambda p: p["id"])

        shared = []
        for sid, file_name in SHARED:
            archive = file_name + ".gz"
            ap = MODELS / archive
            if not ap.exists():
                raise SystemExit(f"missing shared archive {ap}")
            up = Path(tmp) / file_name
            with gzip.open(ap, "rb") as src, open(up, "wb") as dst:
                shutil.copyfileobj(src, dst)
            shared.append({
                "id": sid,
                "file": file_name,
                "archive": archive,
                "archive_sha256": sha256_file(ap),
                "archive_bytes": ap.stat().st_size,
                "size_bytes": up.stat().st_size,
            })

    # Validation: every manifest language is curated; every curated code maps
    # to at least one manifest pack.
    manifest_codes = {c for p in packs for c in p["languages"]}
    missing_curation = sorted(manifest_codes - curated)
    missing_pack = sorted(curated - manifest_codes)
    errors = []
    if missing_curation:
        errors.append("languages in manifest but not curated in languages.json: " + ", ".join(missing_curation))
    if missing_pack:
        errors.append("curated languages not present in any manifest pack: " + ", ".join(missing_pack))
    # One primary per group.
    groups = {}
    for e in languages:
        groups.setdefault(e["group"], []).append(e)
    for g, es in groups.items():
        if sum(1 for e in es if e.get("primary")) != 1:
            errors.append(f"group {g!r} must have exactly one primary code")
    pack_langs = {p["id"]: set(p["languages"]) for p in packs}
    for e in languages:
        preferred = e.get("pack")
        if preferred is not None:
            if preferred not in pack_langs:
                errors.append(f"curated {e['code']} prefers unknown pack {preferred}")
            elif e["code"] not in pack_langs[preferred]:
                errors.append(f"curated {e['code']} prefers pack {preferred} that lacks it")
    if errors:
        raise SystemExit("\n".join(errors))

    manifest = {
        "schema": 1,
        "tinyasr": {"commit": COMMIT, "c_api": tinyasr_version()},
        "base_url": BASE_URL,
        "shared": shared,
        "packs": packs,
    }
    text = json.dumps(manifest, ensure_ascii=False, indent=2) + "\n"
    target = CATALOG / "manifest.json"
    if check:
        if not target.exists():
            raise SystemExit(f"{target} does not exist; run catalog/generate.sh first")
        current = target.read_text()
        if current != text:
            print("catalog/manifest.json is stale; run catalog/generate.sh", file=sys.stderr)
            return 1
        print(f"manifest ok: {len(packs)} packs, {len(manifest_codes)} language codes, {len(shared)} shared files")
        return 0
    target.write_text(text)
    print(f"wrote {target}: {len(packs)} packs, {len(manifest_codes)} language codes, {len(shared)} shared files")
    return 0


if __name__ == "__main__":
    sys.exit(main())
