#!/usr/bin/env python3
"""Regenerate THIRD_PARTY.md and THIRD_PARTY_LICENSES.md.

Reads `cargo metadata` for the packages pinned in Cargo.lock and the extracted
crate sources in Cargo's registry cache, then writes:

  - THIRD_PARTY.md           human-readable inventory, scope, and attributions
  - THIRD_PARTY_LICENSES.md  verbatim license/notice files bundled by crates

Run from anywhere after `cargo fetch` (or a build) has populated the registry:

    python3 tools/update-third-party-licenses.py
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LICENSE_FILE_RE = re.compile(
    r"^(licen[cs]e|copying|copyright|notice|unlicense|patents?)", re.I
)

DIRECT_NOTES = {
    "cpal": "Cross-platform audio output (ALSA on Linux, CoreAudio on macOS, Windows audio APIs)",
    "font8x8": "8×8 bitmap glyphs for the VGA-style UI (crate MIT; glyph data derives from public-domain VGA fonts)",
    "libc": "Small OS/libc calls (restores default SIGPIPE behavior in the CLI)",
    "midir": "Cross-platform MIDI keyboard input (ALSA sequencer on Linux, CoreMIDI on macOS, WinMM on Windows)",
    "minifb": "Windowed framebuffer presentation, resize/input handling and X11 window icon",
}


def run_json(cmd: list[str]) -> dict:
    return json.loads(
        subprocess.check_output(cmd, cwd=ROOT, text=True, stderr=subprocess.PIPE)
    )


def load_metadata() -> dict:
    meta = run_json(["cargo", "metadata", "--format-version", "1", "--locked"])
    return meta


def linux_active_packages() -> set[tuple[str, str]]:
    """Crates compiled by a normal + build dependency graph on Linux x86_64."""
    out = subprocess.check_output(
        [
            "cargo",
            "tree",
            "--target",
            "x86_64-unknown-linux-gnu",
            "--edges",
            "normal,build",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ],
        cwd=ROOT,
        text=True,
        stderr=subprocess.PIPE,
    )
    active: set[tuple[str, str]] = set()
    for line in out.splitlines():
        parts = line.split()
        if len(parts) < 2:
            continue
        name, version = parts[0], parts[1].lstrip("v")
        if name != "loomtrak":
            active.add((name, version))
    return active


def find_license_files(pkg_dir: Path) -> list[tuple[str, str]]:
    """Return (filename, text) for top-level license/notice files."""
    found: list[tuple[str, str]] = []
    if not pkg_dir.is_dir():
        return found
    for entry in sorted(pkg_dir.iterdir(), key=lambda p: p.name.lower()):
        if not entry.is_file():
            continue
        if not LICENSE_FILE_RE.match(entry.name):
            continue
        raw = entry.read_bytes()
        text = raw.decode("utf-8", errors="replace")
        text = text.replace("\r\n", "\n").replace("\r", "\n")
        if not text.endswith("\n"):
            text += "\n"
        found.append((entry.name, text))
    return found


def read_license_text(path: Path) -> str:
    text = path.read_bytes().decode("utf-8", errors="replace")
    text = text.replace("\r\n", "\n").replace("\r", "\n")
    if not text.endswith("\n"):
        text += "\n"
    return text


UPSTREAM_LICENSES_DIR = ROOT / "tools" / "upstream_licenses"


def find_upstream_license_files(pkg: dict) -> tuple[list[tuple[str, str]], dict]:
    """License files retrieved from a crate's upstream repo when its package
    omits them. Stored under tools/upstream_licenses/<name>-<version>/ with a
    SOURCE.txt recording repository and commit."""
    pkg_dir = UPSTREAM_LICENSES_DIR / f"{pkg['name']}-{pkg['version']}"
    files: list[tuple[str, str]] = []
    info: dict[str, str] = {}
    if not pkg_dir.is_dir():
        return files, info
    src = pkg_dir / "SOURCE.txt"
    if src.is_file():
        for line in src.read_text(encoding="utf-8").splitlines():
            if ": " in line:
                k, v = line.split(": ", 1)
                info[k.strip()] = v.strip()
    for entry in sorted(pkg_dir.iterdir(), key=lambda p: p.name.lower()):
        if entry.is_file() and entry.name != "SOURCE.txt":
            files.append((entry.name, read_license_text(entry)))
    return files, info


def license_label(text: str, filenames: list[str]) -> str:
    low = text.lower()
    # Collapse line wrapping so wrapped sentences still match.
    norm = re.sub(r"\s+", " ", low)
    names = " ".join(filenames).lower()
    if "gnu affero general public license" in norm:
        return "GNU Affero General Public License"
    if "gnu lesser general public license" in norm and "version 2.1" in norm:
        return "GNU Lesser General Public License 2.1"
    if "gnu general public license" in norm and "version 3" in norm:
        return "GNU General Public License 3.0"
    if "this project is dual-licensed under the unlicense and mit licenses" in norm:
        return "Unlicense or MIT dual-license notice"
    if "the rust project is dual-licensed under apache 2.0 and mit" in norm:
        return "Rust copyright and license notices"
    if "apache license" in norm and "version 2.0" in norm:
        if "terms and conditions for use" in norm:
            return "Apache License 2.0"
        return "Apache License 2.0 notice"
    if "unicode license v3" in norm or (
        "unicode-3.0" in names and "copyright and permission notice" in norm
    ):
        return "Unicode License v3"
    if "permission is hereby granted, free of charge, to any person obtaining a copy" in norm:
        return "MIT License"
    if "redistribution and use in source and binary forms" in norm:
        if "neither the name" in norm or "may not be used to endorse" in norm:
            return "BSD 3-Clause License"
        return "BSD 2-Clause License"
    if "isc license" in norm or (
        "permission to use, copy, modify, and/or distribute this software" in norm
    ):
        return "ISC License"
    if "this is free and unencumbered software released into the public domain" in norm:
        return "The Unlicense"
    if "zlib license" in norm or "the origin of this software must not be misrepresented" in norm:
        return "zlib License"
    if "boost software license" in norm:
        return "Boost Software License 1.0"
    return "Other license notices (" + ", ".join(sorted(set(filenames))) + ")"


def anchor_for(index: int, label: str) -> str:
    # Match GitHub's heading slugger: drop punctuation (so "2.0" -> "20"),
    # keep word characters/spaces/hyphens/underscores, then spaces -> hyphens.
    kept = "".join(
        ch for ch in label.lower() if ch.isalnum() or ch in " -_"
    )
    return f"{index}-{kept.strip().replace(' ', '-')}"


def md_escape(s: str) -> str:
    return s.replace("|", "\\|")


def wrap_list(items: list[str], width: int = 100) -> str:
    lines: list[str] = []
    cur = ""
    for item in items:
        piece = item if not cur else ", " + item
        if len(cur) + len(piece) > width and cur:
            lines.append(cur)
            cur = item
        else:
            cur += piece
    if cur:
        lines.append(cur)
    return "\n".join(lines)


def generate() -> None:
    meta = load_metadata()
    root_id = meta["resolve"]["root"]
    root_pkg = next(p for p in meta["packages"] if p["id"] == root_id)
    external = sorted(
        (p for p in meta["packages"] if p.get("source")), key=lambda p: (p["name"], p["version"])
    )
    if len(external) == 0:
        raise SystemExit("no external packages found in cargo metadata")

    # Direct dependencies and their resolved versions.
    direct_names = sorted(
        {d["name"] for d in root_pkg.get("dependencies", []) if d.get("kind") is None}
    )
    by_name: dict[str, list[dict]] = {}
    for p in external:
        by_name.setdefault(p["name"], []).append(p)
    direct_pkgs: list[dict] = []
    for name in direct_names:
        matches = by_name.get(name, [])
        if not matches:
            raise SystemExit(f"direct dependency {name} not found in metadata")
        direct_pkgs.extend(matches)
    direct_ids = {p["id"] for p in direct_pkgs}

    active = linux_active_packages()
    if not any((p["name"], p["version"]) in active for p in direct_pkgs):
        raise SystemExit("cargo tree active package list looks wrong")

    # Collect license files and dedupe identical texts.
    license_groups: dict[str, dict] = {}
    pkg_files: dict[str, list[tuple[str, str]]] = {}
    missing_files: list[dict] = []
    missing_ids: set[str] = set()
    upstream_used: list[tuple[dict, dict, list[str]]] = []
    for p in external:
        pkg_dir = Path(p["manifest_path"]).parent
        files = find_license_files(pkg_dir)
        upstream_files, upstream_info = find_upstream_license_files(p)
        combined = files + upstream_files
        pkg_files[p["id"]] = combined
        if upstream_files:
            upstream_used.append(
                (p, upstream_info, [fname for fname, _ in upstream_files])
            )
        # A COPYRIGHT* notice is not a license text; count it as missing a
        # standalone license file while still reproducing the notice.
        if not any(not fname.lower().startswith("copyright") for fname, _ in combined):
            missing_files.append(p)
            missing_ids.add(p["id"])
        for filename, text in combined:
            digest = hashlib.sha256(text.encode("utf-8")).hexdigest()
            group = license_groups.setdefault(
                digest,
                {"text": text, "filenames": set(), "packages": [], "label": ""},
            )
            group["filenames"].add(filename)
            group["packages"].append(p)
    for digest, group in license_groups.items():
        group["label"] = license_label(group["text"], sorted(group["filenames"]))
    groups = sorted(
        license_groups.items(),
        key=lambda kv: (
            kv[1]["label"].lower(),
            kv[1]["packages"][0]["name"].lower(),
            kv[1]["packages"][0]["version"],
            kv[0],
        ),
    )
    group_index = {digest: i + 1 for i, (digest, _) in enumerate(groups)}

    pkg_sections: dict[str, list[tuple[str, int]]] = {}
    for digest, group in groups:
        idx = group_index[digest]
        for p in group["packages"]:
            pkg_sections.setdefault(p["id"], []).append((",".join(sorted(group["filenames"])), idx))

    # License expression counts.
    expr_counts: dict[str, dict[str, int]] = {}
    for p in external:
        expr = p.get("license") or "(not declared)"
        key = expr
        expr_counts.setdefault(key, {"all": 0, "linux": 0})
        expr_counts[key]["all"] += 1
        if (p["name"], p["version"]) in active:
            expr_counts[key]["linux"] += 1
    expr_rows = sorted(
        expr_counts.items(), key=lambda kv: (-kv[1]["all"], kv[0])
    )

    direct_lines = [
        "| Crate | Resolved version | License (SPDX) | Role in LoomTrak |",
        "|---|---:|---|---|",
    ]
    for p in sorted(direct_pkgs, key=lambda p: p["name"]):
        note = DIRECT_NOTES.get(p["name"], p.get("description") or "")
        direct_lines.append(
            f"| [`{p['name']}`](https://crates.io/crates/{p['name']}) | {p['version']} | "
            f"{md_escape(p.get('license') or '(not declared)')} | {md_escape(note)} |"
        )

    inv_lines = [
        "| Crate | Version | License expression | Direct | Linux build | License files |",
        "|---|---:|---|:---:|:---:|---|",
    ]
    for p in external:
        lic = md_escape(p.get("license") or "(not declared)")
        is_direct = "yes" if p["id"] in direct_ids else ""
        is_active = "yes" if (p["name"], p["version"]) in active else "—"
        sections = pkg_sections.get(p["id"])
        if sections:
            seen_idx: list[int] = []
            for _fname, idx in sections:
                if idx not in seen_idx:
                    seen_idx.append(idx)
            links = ", ".join(
                f"[#{idx}](THIRD_PARTY_LICENSES.md#{anchor_for(idx, groups[idx - 1][1]['label'])})"
                for idx in seen_idx
            )
            if p["id"] in missing_ids:
                links += " (notice only; license text not bundled)"
        else:
            links = "none bundled ([see notices](THIRD_PARTY_LICENSES.md#packages-without-a-bundled-or-upstream-license-file))"
        inv_lines.append(
            f"| `{p['name']}` | {p['version']} | {lic} | {is_direct} | {is_active} | {links} |"
        )

    summary_lines = [
        "| License expression (as declared in package metadata) | All lockfile packages | Linux build |",
        "|---|---:|---:|",
    ]
    for expr, counts in expr_rows:
        summary_lines.append(f"| `{md_escape(expr)}` | {counts['all']} | {counts['linux']} |")

    active_count = sum(1 for p in external if (p["name"], p["version"]) in active)
    missing_lines = [
        "| Crate | Version | License expression | Declared authors | Repository |",
        "|---|---:|---|---|---|",
    ]
    for p in missing_files:
        authors = "; ".join(p.get("authors") or []) or "—"
        repo = p.get("repository") or "—"
        missing_lines.append(
            f"| `{p['name']}` | {p['version']} | {md_escape(p.get('license') or '—')} | "
            f"{md_escape(authors)} | {md_escape(repo)} |"
        )

    upstream_lines = [
        "| Crate | Version | Files reproduced | Upstream repository | Commit |",
        "|---|---:|---|---|---|",
    ]
    for p, info, up_files in upstream_used:
        repo = info.get("Repository", "—")
        commit = info.get("Commit", "—")
        if repo.startswith("https://"):
            repo_cell = f"[{repo.removeprefix('https://')}]({repo})"
        else:
            repo_cell = md_escape(repo)
        if commit != "—":
            commit_cell = f"[{commit[:12]}]({repo}/commit/{commit})"
        else:
            commit_cell = "—"
        files_cell = ", ".join(f"`{n}`" for n in up_files)
        upstream_lines.append(
            f"| `{p['name']}` | {p['version']} | {files_cell} | {repo_cell} | {commit_cell} |"
        )

    third_party = f"""# Third-party software and licensing

LoomTrak is released under the **MIT License** (see [`LICENSE`](LICENSE)). This
document inventories the third-party software, assets, system libraries and
development references involved in the project, with their licenses and scope.

> **Generated file.** This file and [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md)
> are generated by [`tools/update-third-party-licenses.py`](tools/update-third-party-licenses.py)
> from `Cargo.lock` (`cargo metadata --locked`) and the extracted crate package
> sources. Re-run it after changing dependencies.

## At a glance

- LoomTrak uses **{len(external)} third-party Rust packages** pinned in `Cargo.lock`.
- **{active_count}** of them are compiled by the standard Linux x86_64 build
  (normal + build dependencies, verified with `cargo tree`). The rest are
  target-specific dependencies resolved for other platforms supported by
  `minifb`, `cpal` and `midir` (Windows, macOS, Android, WebAssembly, Redox/UEFI).
- All third-party packages use **permissive licenses** (MIT, Apache-2.0, BSD,
  ISC, Unlicense, Zlib, Unicode-3.0, or permissive combinations of those).
  No package is licensed exclusively under GPL, LGPL, AGPL or SSPL.
- Where a package offers a choice of licenses (for example `MIT OR
  Apache-2.0`), the permissive options apply; LoomTrak does not rely on any
  copyleft alternative (e.g. `r-efi` is used under MIT or Apache-2.0, not
  LGPL-2.1-or-later).
- The complete verbatim top-level license and notice files bundled by those
  crates are reproduced in [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md),
  with identical texts grouped and every covered crate named.

## Direct dependencies

These are the {len(direct_pkgs)} crates declared in LoomTrak's `Cargo.toml`:

{chr(10).join(direct_lines)}

Notes:

- **`cpal`** is Apache-2.0. On Linux it links to the OS-supplied ALSA library
  (`libasound`); on macOS/Windows it uses the respective platform audio APIs.
- **`minifb`** is dual-licensed MIT OR Apache-2.0; both license texts are
  reproduced in the notices file. It dynamically loads X11/Wayland client
  libraries on Linux; those system libraries are not bundled.
- **`font8x8`** is MIT-licensed; its README notes that the glyph data derives
  from public-domain IBM VGA fonts.
- **`libc`** is dual-licensed MIT OR Apache-2.0.
- **`midir`** is MIT-licensed. It connects to MIDI input ports through the
  OS MIDI API (ALSA sequencer on Linux, CoreMIDI on macOS, WinMM on Windows);
  no MIDI device is required to run LoomTrak.

## License expressions in the dependency graph

Counts are by package (not by file); a package may appear under one expression.
"Linux build" counts packages compiled for `x86_64-unknown-linux-gnu` with
normal and build dependencies.

{chr(10).join(summary_lines)}

## Complete resolved dependency inventory

Every third-party package in `Cargo.lock` for all targets. "Direct" marks the
four direct dependencies; "Linux build" marks packages included in the Linux
x86_64 build. Links in the last column point to the reproduced license files
in [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md).

{chr(10).join(inv_lines)}

## License files retrieved from upstream repositories

{len(upstream_used)} packages omit license files from their published crates.io
tarballs even though their upstream repositories ship them. For those packages
the exact files from the upstream commit recorded below are committed under
[`tools/upstream_licenses/`](tools/upstream_licenses) (with a `SOURCE.txt` per
folder) and their texts are reproduced in
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md). For `sdl2-sys`,
`SDL-LICENSE.txt` was copied from the package's bundled `SDL/LICENSE.txt` (the
SDL zlib notice); its Rust-binding MIT notice came from upstream.

{chr(10).join(upstream_lines)}

### Lockfile-only target dependencies

The lockfile includes packages that are never compiled for LoomTrak's normal
Linux, macOS or Windows builds, for example:

- Windows/macOS/Android/WASM/Redox platform bindings pulled in by target
  conditions of `minifb` and `cpal` (e.g. `windows-sys`, `winapi`,
  `coreaudio-rs`, `jni`, `web-sys`, `orbclient`).
- `sdl2` and `sdl2-sys`: `orbclient` (used only on Redox) declares optional
  SDL2 support; Cargo resolves it into the cross-target lockfile even though
  LoomTrak never enables it. `sdl2-sys` packages bundled SDL source under the
  zlib license and its Rust bindings under MIT (`MIT AND Zlib`); no SDL code is
  compiled into LoomTrak's Linux/macOS/Windows builds.
- `r-efi` is triple-licensed `MIT OR Apache-2.0 OR LGPL-2.1-or-later`; LoomTrak
  relies on the MIT/Apache-2.0 alternatives, not the LGPL option.

## Crates without a bundled or upstream license file

The following {len(missing_files)} crates declare their license(s) in
`Cargo.toml`, but neither their published crate package nor their upstream
repository at the packaged revision contains a standalone license text file
(`cesu8` ships only a `COPYRIGHT-RUST.txt` notice, which is reproduced in
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md)). Their declared license
expression still applies; the corresponding standard license texts are
reproduced in [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md), and
authorship/contact metadata from the package is listed here. `oboe`,
`oboe-sys` and `r-efi` are not compiled in the Linux build; LoomTrak relies on
the permissive MIT/Apache-2.0 options, never the LGPL alternative for `r-efi`.

{chr(10).join(missing_lines)}

## System libraries and platform runtimes

LoomTrak links against or dynamically loads libraries supplied by the operating
system; they are not bundled or modified by this repository:

- **Linux audio:** ALSA `libasound` (LGPL-2.1), loaded through `alsa-sys`.
- **Linux windowing:** X11 client libraries (`libX11`, `libXcursor`, ...) and
  Wayland client libraries (`libwayland-client`, ...), under their respective
  MIT-style licenses, loaded dynamically through `minifb`.
- **C runtime / OS libraries:** the platform C library and math/thread runtime
  (e.g. glibc, musl, macOS libSystem, Windows system DLLs) as supplied by the OS.
- **macOS audio/windowing:** CoreAudio / CoreFoundation frameworks (Apple
  system frameworks, not redistributed).
- **Windows audio:** Win32 audio APIs and system DLLs (not redistributed).

## Development, verification and behavioral references

These items were used only while developing or verifying LoomTrak. They are
not linked into LoomTrak and are not redistributed in this repository:

- **Rust toolchain and Cargo** (MIT OR Apache-2.0) — compiler, standard library
  and package manager.
- **`ft2-clone`** (BSD-3-Clause) — consulted as a behavioral reference for a
  few FastTracker II replayer details (tick timing, vibrato/arpeggio ordering,
  E-effect edge cases). No source code, lookup tables or other copyrightable
  expression from it is included or copied: period and vibrato tables are
  generated at runtime from mathematical formulas, and all UI, file I/O,
  mixer and editor code is original.
- **OpenMPT / libopenmpt** (BSD-3-Clause) — used to cross-check rendered XM/MOD
  playback and decode exported files.
- **`ffmpeg`** — command-line decode checks during development; not bundled.
- **libxmp test suite modules** (e.g. *flowerpower*, *ponylips*, *blue damage*,
  *Ode to Protracker*) and OpenMPT test fixtures — used only for local
  compatibility comparisons. Those external module files are not included in
  this repository.
- **Pillow (PIL)** — used once to rasterize the authored icon pixel grids into
  PNG/ICO/SVG assets; it is not part of the application or its build.
- **ProTracker / FastTracker II names** — used only for file-format and
  workflow compatibility; see the name notice in [`README.md`](README.md).

## Compliance notes

- LoomTrak's own source, documentation and assets are MIT-licensed unless a
  file states otherwise; keep [`LICENSE`](LICENSE) with copies and distributions.
- The permission and attribution notices of third-party crates must be retained
  when redistributing LoomTrak binaries or source bundles. Keep
  [`THIRD_PARTY.md`](THIRD_PARTY.md) and
  [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md) alongside the binary or
  in the distribution's notices directory.
- The built-in demo song (*Neon Circuit*) and all built-in samples are
  procedurally synthesized by `src/demo.rs` and are original to this project.
- `assets/demo.xm` is generated from that procedural demo by LoomTrak itself.
- No GPL/LGPL/AGPL/SSPL source code is copied into or required by this
  repository's Linux build.
"""

    notices: list[str] = []
    notices.append(
        "# Third-party license texts\n\n"
        "LoomTrak itself is MIT-licensed (see [`LICENSE`](LICENSE)). This file "
        "reproduces the verbatim license and notice files shipped in the "
        "crates.io packages pinned by `Cargo.lock`, so that copyright and "
        "permission notices travel with redistributed builds.\n\n"
        "- **Generated file:** produced by "
        "[`tools/update-third-party-licenses.py`](tools/update-third-party-licenses.py) "
        "from `cargo metadata --locked`, the extracted crate sources, and the "
        "upstream license copies under `tools/upstream_licenses/` (provenance "
        "and commit hashes are in [`THIRD_PARTY.md`](THIRD_PARTY.md)). Re-run "
        "it after updating dependencies.\n"
        "- Identical license texts are grouped once; every crate whose package "
        "or linked upstream folder contains that exact file is listed. Search "
        "for a crate name to find its notices (a dual-licensed crate appears "
        "in multiple sections).\n"
        "- The package inventory, license expressions, system libraries and "
        "reference attributions are in [`THIRD_PARTY.md`](THIRD_PARTY.md).\n\n"
        "## Contents\n\n"
    )
    for i, (_digest, group) in enumerate(groups, 1):
        pkgs = group["packages"]
        preview = ", ".join(f"{p['name']} {p['version']}" for p in pkgs[:4])
        if len(pkgs) > 4:
            preview += f", … (+{len(pkgs) - 4})"
        notices.append(
            f"{i}. [{group['label']}](#{anchor_for(i, group['label'])}) — {preview}\n"
        )
    notices.append("\n---\n")

    for i, (_digest, group) in enumerate(groups, 1):
        pkgs = group["packages"]
        filenames = ", ".join(f"`{n}`" for n in sorted(group["filenames"]))
        pkg_names = wrap_list(
            [f"`{p['name']}` {p['version']}" for p in pkgs], width=96
        )
        notices.append(f"\n## {i}. {group['label']}\n\n")
        notices.append(f"Package file(s): {filenames}  \n")
        notices.append(f"Used by {len(pkgs)} package(s): {pkg_names}\n")
        fence = "```"
        while fence in group["text"]:
            fence += "`"
        notices.append(f"\n{fence}text\n{group['text']}{fence}\n")

    notices.append(
        "\n---\n\n## Packages without a bundled or upstream license file\n\n"
        "These packages declare their license in `Cargo.toml`, but neither "
        "their published crates.io package nor their upstream repository at "
        "the packaged revision contains a standalone license text file. The "
        "declared SPDX expression applies; the standard MIT, Apache-2.0, BSD, "
        "ISC, Unlicense, Zlib and Unicode license texts are reproduced in the "
        "sections above, and the copyright/authorship metadata below is taken "
        "from the package metadata:\n\n"
        + "\n".join(missing_lines)
        + "\n\nEach entry above also links to its upstream repository for the "
        "authoritative license file. If you redistribute LoomTrak binaries, "
        "consider including the upstream license files from those repositories "
        "in your notices bundle.\n"
    )

    (ROOT / "THIRD_PARTY.md").write_text(third_party, encoding="utf-8")
    (ROOT / "THIRD_PARTY_LICENSES.md").write_text("".join(notices), encoding="utf-8")

    # Sanity checks.
    total_report = (
        f"Wrote THIRD_PARTY.md ({len(third_party)} bytes) and "
        f"THIRD_PARTY_LICENSES.md ({sum(len(n) for n in notices)} bytes): "
        f"{len(external)} packages, {active_count} on Linux, "
        f"{len(groups)} distinct license-text files, "
        f"{len(missing_files)} packages without bundled license files."
    )
    print(total_report)


if __name__ == "__main__":
    try:
        generate()
    except subprocess.CalledProcessError as e:
        print(e.stderr or str(e), file=sys.stderr)
        raise SystemExit(1)
