# PopTune in Ardour and Audacity

## The plugin: notes in Ardour itself

An effect to put on a voice track. It keeps the voice while the track plays, shows its notes in its own window, and
plays them back corrected at the same place. Prototype, VST3, tried with Ardour 9.10 on Linux.

![The plugin's window in Ardour](../site/images/plugin.png)

### Install

With Rust and Node 24 or later:

    node plugin/vst3/install.mjs

It builds the plugin and puts `PopTune.vst3` in `~/.vst3`. The build needs the development files of X11, xcb, xkbcommon
and OpenGL (the list for Ubuntu is in `.github/workflows/ci.yml`). In Ardour, let the plugin manager look for new
plugins, then add PopTune to a track as an effect, before the others.

### Use

1. Click **Capture**, then play the part to correct in Ardour. The space bar works from the plugin's window.
2. Stop. The notes appear.
3. Correct them as in the web editor: drag a note up or down, sideways, or by an edge; the six points around a selected
   note are its drift, fine pitch, gain, vibrato and formants; a double click gives the original pitch back. The wheel
   scrolls (with Shift in time), Ctrl+wheel zooms in time, Alt+wheel in pitch. Ctrl+Z undoes.
   The breaths (amber) and sibilants (blue) are in the strip at the bottom: drag one up or down to change its level, or
   set them all with the two sliders. The correction never touches them. In a session made with an earlier version, a
   button looks for them; its notes stay as they are.
4. Play: the correction is heard, and it is in the export. **Original sound** compares. **Listen** plays the selected
   notes in a loop while Ardour is stopped.

Good to know:

- The corrections are saved in the Ardour session, undo steps included. The captured sound is a file in
  `~/.local/share/poptune/captures`. If it is missing, on another computer for example, capture the track once and the
  corrections come back.
- A long take needs some seconds when the session opens (about 10 for four minutes). Wait for the notes before exporting:
  until then the track's own sound is played.
- Capturing another part adds to the first one. Where the sound has not changed, the notes stay as corrected.
- The plugin compares what it receives with what it captured. When a region has been moved or replaced, the track's own
  sound is heard and the window says to capture again. A region moved as a whole finds its corrections back when it is
  captured at its new place, if nothing else is in the capture. Fades and gain changed since the capture are followed.
- Without any correction, the sound is the track's own, to the sample.
- One voice at a time: a stereo track is mixed to mono where it was captured. 20 minutes at most.

## Without the plugin: edit a region in the browser

Two actions, tried with Ardour 9.10 on Linux:

- **Edit in PopTune** opens the selected region in the note editor, in the browser.
- **Bring back from PopTune** puts the corrected sound in its place.

### Install

Build PopTune (`npm install`, `npm run build`, `cargo build --release`), start Ardour once, then:

    node plugin/ardour/install.mjs

It writes two scripts in Ardour's settings folder. They name the place of this folder: run it again if you move it.
In Ardour, open Edit > Lua Scripts > Script Manager, choose a free line, click "Add/Set" and pick "Edit in PopTune".
Do the same with "Bring back from PopTune" on another line. The two actions are then in Edit > Lua Scripts and on
the script buttons of the toolbar, and they can have keyboard shortcuts.

### Use

1. Select one region of a mono track and run **Edit in PopTune**. The page opens when the notes are found: about 15 seconds
   for four minutes of singing. You can go on working in Ardour meanwhile.
2. Correct the notes. Everything is saved as you go.
3. Back in Ardour, with the region still selected, run **Bring back from PopTune**. One undo brings the original back.

To correct it again later, select the corrected region and start again at step 1: your notes are as you left them, and
the sound is always computed from the original, never from an earlier correction. The region can have been moved, shortened
or cut in pieces since; select all the pieces to bring them back together.

Good to know:

- The gain, fades and envelope of the region are kept. Effects put on the region itself are not: a message says so.
- A region made longer than what was opened in PopTune becomes a new project.
- PopTune's files are in the `poptune` folder of the session. Ardour's own recordings are never changed. Each return adds a
  file to the session; Session > Clean-up removes those that are no longer used.
- Stereo regions are not taken.

# What the hosts allow, and the plan

Studied on 2026-12-25 with Ardour 9.10 and Audacity 3.7.8 / 4.0.

A note editor must see a whole take before it can show or correct a note. An ordinary effect receives the sound in
small blocks while it plays. ARA was made to fill that gap; the hosts we aim at do not have it.

## Ardour

| Way | What is known |
| --- | --- |
| **ARA** | Not available. "Has/is being looked into, but is not on the current plans for the next version" ([forum, October 2025](https://discourse.ardour.org/t/ara-plugins-support/112431)). |
| **Script (Lua)** | Ardour's own `bounce_replace.lua` takes the selected region, renders it and puts the result in its place, as one undoable step. Our two actions work the same way. The result is an ordinary region: moving, trimming, copying and exporting it need nothing more. |
| **Region effect** | Since version 9, a plugin can sit on a region. It is applied when the region is read from disk, right after the region gain, and it moves with the region ([manual](https://manual.ardour.org/mixing/automation/applying-effects-to-regions-separately/), [author's explanation](https://discourse.ardour.org/t/region-fx-in-nightly-build/110182)). The source of 9.0 shows that the plugin is still called block by block, with the position in the session (`AudioRegion::apply_region_fx`, `RegionFxPlugin::connect_and_run`): it is not given the whole region. |
| **Capture plugin on the track** | What Melodyne does without ARA: play the take once, the plugin records it, then plays its corrected version at the same positions. It works in any host that gives the position, but the capture is out of date as soon as a region moves. This is what our plugin does; it checks what comes in, and says so when it is no longer the capture. |
| **Changing the file under Ardour** | Not safe: Ardour keeps the file open and streams it ([forum](https://discourse.ardour.org/t/external-wav-file-editors-yet-again/106918)). The lead developer's advice there is to export, launch the program, and import again. |

## Audacity

| Way | What is known |
| --- | --- |
| **ARA** | No support found, only a [request](https://forum.audacityteam.org/t/request-add-ara-support-in-audicity-for-in-app-melodyne-editing/65641). |
| **Script** | Audacity 3 has a [scripting pipe](https://manual.audacityteam.org/man/scripting.html), off by default. In 4.0 "Macro Manager and the scripting pipe" are [not available yet](https://www.audacityteam.org/changelog/4.0.0/). |
| **Plugin** | 4.0 hosts VST3, LV2 on Linux and Audio Units on macOS ([changelog](https://www.audacityteam.org/changelog/4.0.0/)). Effects are applied to a selection, or in real time on a track. LV2 covers Linux only, so other systems would need VST3. |
| **By hand** | Export the track, correct it in PopTune, import the WAV at the same place. It works today, in every version. |

### Plugins that already do this on Linux

[PitchNet](https://github.com/SessionLoops/PitchNet) and [Flayr Tune](https://github.com/FlayrLabs/flayr-tune) are capture plugins with a note editor, for VST3 hosts.

## The plan

1. **Ardour scripts**: done.
2. **Capture plugin for Ardour**: works as a prototype, see above. Next: use it on real sessions, then macOS and Windows.
3. **Audacity.** Its version 4 hosts VST3, but gives plugins no position in the track: it stays at zero
   ([issue 12711](https://github.com/audacity/audacity/issues/12711)). The correction in progress
   ([pull request 12144](https://github.com/audacity/audacity/pull/12144)) must be there before the plugin can work.
   By hand until then.
