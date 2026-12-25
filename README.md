# PopTune

A free note-based pitch and timing editor for one voice or one instrument. It works like Flex Pitch in Logic Pro:
the notes are found, shown on a keyboard grid with their pitch curve, and each one can be moved, tuned, stretched,
split, joined or made louder. When a note is moved in time, the held notes and silences around it stretch or shorten, and the pitch stays.
Breaths and sibilants are left as they were sung, and have their own level. The sound is really corrected, and the original file is never changed.

**[Try it in your browser](https://yoda-jm.github.io/poptune/try/)** (nothing is uploaded) · **[Download for Mac and Windows](https://github.com/yoda-jm/poptune/releases/tag/app-v0.1.0)** · [Presentation](https://yoda-jm.github.io/poptune/)

![The editor on a synthetic voice](site/images/editor.png)

## Three parts, and an application

| Part | Folder | State |
| --- | --- | --- |
| **Core**: finds the notes, corrects the sound, exports WAV and MIDI. Rust, no dependency on a system or a screen. | [`core/`](core) | works |
| **Web editor**: the interface, which calls the core compiled for the browser. | [`web/`](web) | works |
| **Plugin**: for Ardour first, and for Audacity as far as it allows. | [`plugin/`](plugin) | prototype: a VST3 effect that shows and corrects the notes in Ardour on Linux |

### Core

`core/poptune-core` is the library, `core/poptune-cli` its command line (`poptune --help`). It gives the same bytes
natively and in the browser. Two correction methods work on the same notes and the same pitch curve, chosen per
project (`--engine`, or "Method" in the editor's Track panel):

- `psola` (default): the voice's own periods, moved and overlapped. Closest to the original sound, and fast.
- `world`: the voice taken apart (pitch, envelope, noise) and synthesised again, after M. Morise's WORLD.

    cargo build --release
    target/release/poptune new take.wav -o take.poptune
    target/release/poptune render take.poptune -o corrected.wav

[`docs/engines.md`](docs/engines.md) compares the methods, with measurements.

### Web editor

    npm install          # once; Node 24 or later, Rust
    npm run build        # the core for the browser, then the editor
    npm start            # http://127.0.0.1:5190, this computer only

To open it from a phone on the same network, see the options `--lan`, `--cert` and `--key` at the top of
`web/server/server.mjs` (HTTPS, private addresses only, no password).

The first build downloads Rust's standard library for the browser into `.toolchain/` (checksum verified).

`web/editor/dist` is a static site that works under any path. Next to the small local server (`web/server`), projects
are folders in `projects/`; without it, they are kept in the browser. To put the editor in another application:

- as a page or in an `iframe`, with `?project=name` to open a project;
- or from its source: `mount(element, { disk, project, lang })` in `web/editor/src/mount.tsx`, where `disk` is an
  object with `list`, `get` and `put` that keeps the projects wherever the application wants. The style sheet
  is made for a whole page, and there is one editor per page.

### Application for Mac and Windows

`app/` puts the web editor in a window of its own with [Tauri](https://tauri.app): one `PopTune.exe` or one `PopTune.dmg` of a few MB,
drawn by the browser that comes with the system (WebView2, WebKit). The projects are folders in `Music/PopTune`. It is not signed
with a paid certificate: [`app/README.md`](app/README.md) says how to open it the first time.

GitHub builds it (`.github/workflows/app.yml`) and tries it in its real window on Windows and on Intel and Apple Silicon Macs
(`app/selftest.js`). A tag `app-v...` publishes it. To build it on your own system: `npm run build`, then
`npx @tauri-apps/cli build` in `app/`.

### Plugin

An effect for a voice track in Ardour: it keeps the voice while the track plays, shows its notes in its window and plays them
corrected. The corrections are saved in the Ardour session. Prototype, Linux only for now.

    node plugin/vst3/install.mjs

Two Ardour scripts do without it: one opens the selected region in the web editor, the other brings it back corrected.

[`plugin/README.md`](plugin/README.md) explains how to use them, what Ardour and Audacity really allow, and what comes next.

## Tests

    make test                                   # core, browser build, one test per control (needs Chromium)
    node tools/shots.mjs                        # the picture above, made again
    python tools/ref_logic.py DIR               # detection against Logic's own analysis
    python tools/quality.py WORKDIR file.wav    # a corrected recording, measured by Praat
    python tools/listen.py WORKDIR page.html Voice=file.wav     # a blind listening page

`make test` takes about ten minutes. No recording enters this repository: the test sounds are made by code.

- [`docs/spec.md`](docs/spec.md): every control, formula and test.
- [`docs/flex-pitch-survey.md`](docs/flex-pitch-survey.md): what Apple documents.

## Licence

AGPL-3.0-or-later. The WORLD method is a port of parts of [WORLD](https://github.com/mmorise/World) by M. Morise
(modified BSD, `LICENSE-WORLD.txt`). The search for breaths and sibilants follows
[PitchNet](https://github.com/SessionLoops/PitchNet) by SessionLoops (AGPL-3.0). PopTune is an independent project, not affiliated with Apple.
