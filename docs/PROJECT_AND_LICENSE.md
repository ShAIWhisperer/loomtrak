---
title: Project, License & Credits
description: LoomTrak's MIT license, Terms of Use, third-party dependency notices, credits and contributing links.
---

# Project, License & Credits

## License

LoomTrak is free and open-source software released under the **MIT License**.

```text
MIT License

Copyright (c) 2026 franticnick and LoomTrak contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

Canonical files in the repository:

- [LICENSE](https://github.com/franticnick/loomtrak/blob/main/LICENSE)
- [TERMS_OF_USE.md](https://github.com/franticnick/loomtrak/blob/main/TERMS_OF_USE.md)
  — plain-language and legal terms: no warranty, limitation of liability,
  backup/listening/hearing safety, content rights, third-party components,
  trademarks (FastTracker II, ProTracker and others are compatibility wording
  only; LoomTrak is independent and not endorsed by them).
- [THIRD_PARTY.md](https://github.com/franticnick/loomtrak/blob/main/THIRD_PARTY.md)
  and [THIRD_PARTY_LICENSES.md](https://github.com/franticnick/loomtrak/blob/main/THIRD_PARTY_LICENSES.md)
  — generated inventory and verbatim notices for every dependency.

!!! warning "Use at your own risk"
    Always back up songs, projects and samples, and keep listening volume at a
    safe level. LoomTrak is provided “as is” without warranties; see the Terms
    of Use for the full terms.

---

## Dependencies

LoomTrak is built with a small, permissive Rust dependency set. Direct crates
in `Cargo.toml`:

| Crate | Version | License (SPDX) | Role |
|---|---:|---|---|
| [`cpal`](https://crates.io/crates/cpal) | 0.15.3 | Apache-2.0 | Cross-platform audio output (ALSA on Linux, CoreAudio on macOS, Windows audio APIs) |
| [`font8x8`](https://crates.io/crates/font8x8) | 0.3.1 | MIT | 8×8 bitmap glyphs for the VGA-style UI |
| [`libc`](https://crates.io/crates/libc) | 0.2.191 | MIT OR Apache-2.0 | Small libc call (restores default SIGPIPE in CLI) |
| [`midir`](https://crates.io/crates/midir) | 0.11.2 | MIT | Cross-platform MIDI input (ALSA sequencer, CoreMIDI, WinMM) |
| [`minifb`](https://crates.io/crates/minifb) | 0.29.1 | MIT OR Apache-2.0 | Framebuffer window, input and X11 icon handling |

All transitive Rust packages in `Cargo.lock` use permissive licenses (MIT,
Apache-2.0, BSD, ISC, Unlicense, Zlib, Unicode-3.0 or permissive combinations);
no package is licensed exclusively under GPL, LGPL, AGPL or SSPL. The complete
auto-generated inventory, license expressions and counted lockfile/package
statistics are in [THIRD_PARTY.md](https://github.com/franticnick/loomtrak/blob/main/THIRD_PARTY.md).

### Documentation tooling

Building this website uses Python tooling only (it is not compiled into the
LoomTrak binary):

- [MkDocs](https://www.mkdocs.org/) — BSD-2-Clause
- [Material for MkDocs](https://squidfunk.github.io/mkdocs-material/) — MIT

The docs build pins versions in `docs/requirements.txt` and deploys via GitHub
Actions Pages.

---

## Credits and inspirations

- **FastTracker II** (XM) and **ProTracker** (MOD) define the file formats and
  classic tracker workflows LoomTrak aims to stay compatible with. LoomTrak is
  an independent project, not affiliated with or endorsed by their authors or
  rights holders.
- **Renoise** inspired workflow ergonomics such as edit step, pattern tools,
  copy scopes and the matrix itself, without copying its DSP/phrase engine.
- **Bitwig Studio** inspired the contextual visual help overlay (`F1` / `?`)
  that explains the current screen or dialog with an annotated map.
- **Visualizer (VIS tab)** — the channel scopes, 40-band FFT spectrum, stereo
  vectorscope and deck SCOPE toggle were ported from
  [ShAIWhisperer's LoomTrak fork](https://github.com/ShAIWhisperer/loomtrak)
  (MIT), with thanks.
- **Novation Launchkey Mini MK3** integration follows publicly documented MIDI
  behavior; LoomTrak is independent of Novation.
- The built-in demo, **Starter Kit** (28 instruments) and **Sound Lab** samples
  are synthesized procedurally in Rust — no external sample assets are bundled.

---

## Contributing and support

- **Source:** <https://github.com/franticnick/loomtrak>
- **Issues / feature ideas:** <https://github.com/franticnick/loomtrak/issues>
- **Releases:** <https://github.com/franticnick/loomtrak/releases>
- **Docs:** <https://franticnick.github.io/loomtrak/>

Before sending a change:

```bash
cargo fmt
cargo test
cargo clippy --lib --bins      # existing warnings are being cleaned up gradually
.venv-docs/bin/mkdocs build --strict   # if you changed documentation
```

All source, documentation and original assets are licensed under the MIT
License. By contributing you agree your contributions are provided under the
same license.

---

See also: [Building & CLI](BUILDING_AND_CLI.md) ·
[Back to docs home](index.md)
