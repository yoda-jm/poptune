# Survey: what Flex Pitch has (Logic Pro for Mac)

Sources: Apple's Logic Pro user guide (read 2026-12-25; texts and figures in `refs/apple/`, not committed),
plus third-party pages where Apple is silent. Each line says where it comes from.
[A] = Apple text, [F] = seen in an Apple figure, [3] = third party, [L] = measured by us in real Logic files, [?] = unknown.

## 1. Where it lives
- Show/Hide Flex button (bow tie) in the Audio Track Editor menu bar, key Command-F [A]. Dialog to turn flex on for the track if off [A].
- Flex Mode pop-up: Flex Pitch / Flex Time - Automatic (Polyphonic), Monophonic, Slicing, Rhythmic, Polyphonic, Speed (FX), Tempophone (FX) [F].
- Menu bar, left to right: Edit, Functions, View, automation button, Flex button, Flex Mode, MIDI out button (>palette), Catch playhead, left-click tool, Command-click tool, Snap, waveform zoom, zoom sliders [F][A]. Tabs above: Track / File / Smart Tempo [F].
- Edits are non-destructive [A]. Monophonic material only [A].

## 2. Editor inspector (left column) [F]
- Header: icon, "One note selected in Lead Vocal" / "2 Notes selected" / "All regions selected (1)".
- Time Quantize: pop-up (off, note values) + Q button; Strength slider 0-100, default 100.
- Scale Quantize: root pop-up (Off, C..B) + scale pop-up (Major (Ionian)...) + Q button. Default = chromatic, closest note [A].
- Pitch Correction slider 0-100, default 0; right = more tuning, on the selected notes [A].
- Gain slider, default 0 [F]; -30..+30 dB [3, Sound on Sound 2014].
- Vertical keyboard between inspector and grid; the selected note's key is highlighted [F].

## 3. Track inspector parameters [A]
- Formant Track: interval at which formants are tracked/transposed along with the pitch. Units and range [?].
- Formant Shift: 0 = formants adjusted together with pitch shifts. Range [?].
- Formants: Process always / Keep Unvoiced Formants (sibilants and plosives retained).

## 4. The note
- Semitone lanes like the Piano Roll. A filled block shows where the note really is (cents offset); a thin outline frame shows the
  exact semitone slot. Curve drawn over the note and beyond its end (the glide to the next one). Waveform behind, on the region [F].
- Selected: bright blue, 6 hotspots just outside the corners and the middles of top and bottom [F].
- Hotspots, all dragged vertically, with a help tag "Name value":
  | place | function | source |
  | --- | --- | --- |
  | upper left | Pitch Drift at the start | [A][3] |
  | upper middle | **Fine Pitch** | [3]: a screenshot of Logic with the tag "Fine Pitch -30" on that hotspot; Sound on Sound says the same |
  | upper right | Pitch Drift at the end | [A][3] |
  | lower left | Gain | [A][3] |
  | lower middle | **Vibrato** | [3], same sources |
  | lower right | Formant Shift | [A][F] (tag "Formant Shift 30") |
  **Apple's text swaps the two middle ones** (upper-mid = vibrato, lower-mid = fine pitch). The screenshot of the running app wins; to confirm on a Mac.
- Drag vertically: change pitch, tag "Position: 1.1.4.212 / Pitch: D3" [A][F]. The note is heard while dragging [3]. Middle C = C3 [F].
- Drag horizontally: move in time [A]. Drag left/right edge: resize [A]. Moving or resizing stretches the neighbouring audio [?] detail.
- Scissors tool: split at the click, dotted line preview [A][F]. Join tool or Command-J: merge selected notes [A].
- Vibrato tool, Volume tool: drag up/down anywhere on the note, editor only [A]. No default key for either [A, tool-menu keys].
- Tool menu T; Scissors I, Join J, Eraser E, Mute M, Zoom Y, Flex X, Pencil P ... [A]. Which of these act on Flex Pitch notes [?].
- Double-click a note: back to 0 / original [A for the Tracks area; 3 says "sets tuning to 0" in the editor] -> to confirm.
- Control-click a note: Set to Perfect Pitch, Set to Original Pitch [A]; Reset Pitch Curve [3: resets drift and vibrato, not gain or formant].
- Control-click the region: Set All to Perfect Pitch, Set All to Original Pitch [A]; Reset All [3].
- Shift-double-click a bar: select all [3]. Command-A: select all [3].
- Edit > Create MIDI Track from Flex Pitch Data [A].

## 5. Reduced view (Tracks area) [A]
Bars around a zero line, height = deviation, +/-50 cents, width = note length. Drag the bar towards zero: within the semitone. Drag the part on
the line: next semitone. Double-click: original. Same shortcut menus.

## 6. Detection [L] (files analysed by Logic)
- Analysis stored in the audio file: EAFP (frames + notes) and EAPD (period per frame); per-note corrections in ProjectData (start, length, fine, semitones, detected pitch).
- One frame every 441 samples at 44.1 kHz (10 ms), centred: level (RMS over ~46 ms), pitch (MIDI, float), voiced flag.
- Notes: sample-accurate start, length, pitch = about the median of voiced frames, Energy, Confidence, Score, slur zone (SlurStart / TurningPoint / SlurStop) 20-80 ms around the end. Minimum 40 ms, usually 16 ms apart.
- The curve is continuous through transitions; unvoiced frames inside a note are drawn as spikes, so a note has none.
- Methods tried on 2026-12-13 against Logic (bass 212 notes, soprano 117), note starts within 50 ms:
  | method | bass | soprano |
  | --- | --- | --- |
  | pyin, cut when the pitch moves | 71 % | 73 % |
  | pyin + Viterbi over semitone states | ? | 85 % |
  | + split at level dips >= 4 dB, +10 ms | 84 % | 88 % |
  | same method on Logic's own frames | 82 % | 91 % |
  Pitch: median gap 3 cents (soprano), 9 cents (bass; octave slips). basic-pitch was tried too; no result kept.
- No comparison of correction engines (PSOLA, WORLD, Rubber Band...) was found in our notes: it has to be done.

## 7. Cannot be identical, or unknown
Apple's stretch/shift algorithm and its artefacts; ranges and units marked [?]; full shortcut menus and the exact list of scales; Apple icons and artwork (not to be copied).
