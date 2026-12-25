# The plugin: what the hosts allow, and the plan

Studied on 2026-12-25 with Ardour 9.10 and Audacity 3.7.8 / 4.0. Nothing is written yet.

A note editor must see a whole take before it can show or correct a note. An ordinary effect receives the sound in
small blocks while it plays. ARA was made to fill that gap; the hosts we aim at do not have it.

## Ardour

| Way | What is known |
| --- | --- |
| **ARA** | Not available. "Has/is being looked into, but is not on the current plans for the next version" ([forum, October 2025](https://discourse.ardour.org/t/ara-plugins-support/112431)). |
| **Script (Lua)** | Ardour's own `bounce_replace.lua` takes the selected region, renders it and puts the result in its place, as one undoable step. The same can be done around PopTune. The result is an ordinary region: moving, trimming, copying and exporting it need nothing more. |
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

1. **Ardour script "Edit in PopTune".** Select a region, run the action: the editor opens on it. A second action brings
   the corrected sound back in place, undoable. It needs the core and the web editor as they are, plus a small script.
2. **Ardour region effect (LV2).** An effect that plays the correction of its region, so that notes can be changed again
   later without a new file. It is worth writing only once the script has shown what is missing.
3. **Audacity.** By hand for now. The LV2 effect of step 2 is to be tried there; a script when version 4 has its pipe back.

To check before step 2: that the region position reaches the plugin right after a region is trimmed, split or copied, and
that an LV2 effect can find the source of its region without a capture pass.
