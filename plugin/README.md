# PopTune in Ardour and Audacity

## In Ardour: edit a region in PopTune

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
| **Capture plugin on the track** | What Melodyne does without ARA: play the take once, the plugin records it, then plays its corrected version at the same positions. It works in any host that gives the position, but the capture is out of date as soon as a region moves. |
| **Changing the file under Ardour** | Not safe: Ardour keeps the file open and streams it ([forum](https://discourse.ardour.org/t/external-wav-file-editors-yet-again/106918)). The lead developer's advice there is to export, launch the program, and import again. |

## Audacity

| Way | What is known |
| --- | --- |
| **ARA** | No support found, only a [request](https://forum.audacityteam.org/t/request-add-ara-support-in-audicity-for-in-app-melodyne-editing/65641). |
| **Script** | Audacity 3 has a [scripting pipe](https://manual.audacityteam.org/man/scripting.html), off by default. In 4.0 "Macro Manager and the scripting pipe" are [not available yet](https://www.audacityteam.org/changelog/4.0.0/). |
| **Plugin** | 4.0 hosts VST3, LV2 on Linux and Audio Units on macOS ([changelog](https://www.audacityteam.org/changelog/4.0.0/)). Effects are applied to a selection, or in real time on a track. LV2 covers Linux only, so other systems would need VST3. |
| **By hand** | Export the track, correct it in PopTune, import the WAV at the same place. It works today, in every version. |

## The plan

1. **Ardour scripts**: done, see above.
2. **Ardour region effect (LV2).** An effect that plays the correction of its region, so that notes can be changed again
   later without a new file. It is worth writing only once the scripts have shown what is missing.
3. **Audacity.** By hand for now. The LV2 effect of step 2 is to be tried there; a script when version 4 has its pipe back.

To check before step 2: that the region position reaches the plugin right after a region is trimmed, split or copied, and
that an LV2 effect can find the source of its region without a capture pass.
