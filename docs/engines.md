# PopTune: methods and engines

Companion of `docs/spec.md`. Written 2026-12-25.

Section 1 compares the existing tools and the research, from the sources linked at the end. The table of 2026-12-13
in the survey is something else: our own tests of detection methods against Logic's analysis (used in section 2).

Words used for the level of proof:
- **published**: stated in a patent, a paper, or the maker's own documentation, which was opened and read today;
- **reported**: stated by a third party (review, interview), opened and read today;
- **measured**: a number we produced, today unless a date is given, with the method beside it;
- **inferred**: our deduction; could be wrong;
- **not checked**: believed, but no source was opened. Kept to a minimum and always marked.

## 1. How the existing tools do it, and what research says

### 1.1 The products

| | Detection | Notes (segmentation) | Model of a note and of its curve | Synthesis | Formants | Timing | Level of proof |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **Melodyne** (Celemony), "Melodic" algorithm | In the time domain, by looking for repeating waveform periods (reported: Neubäcker, Sound on Sound interview) | Automatic "blobs"; a Note Separation tool to cut by hand. Version 5 splits noise-dominated parts off as sibilants (reported: SoS review) | Three layers edited by three tools: **pitch centre** (v5: a "musically weighted" centre, not the plain average; reported), **pitch modulation** = fast, usually intended (vibrato, trills), **pitch drift** = slow, usually unintended. Modulation and drift are scaled in percent: 100 = as sung, 0 = a straight line, -100 = inverted (published: Celemony help). Pitch transitions between notes are shown on the curve and have their own handling | Not published. The interview describes the analysis as isolating periods into "local sound" snapshots, like wavetables. Inferred: pitch-synchronous time-domain resynthesis from those snapshots | Formant tool per note; the original analysed formants "as overall spectral shape", so retuning shifted the whole formant spectrum (reported) | Time tool, attack speed, note length; sibilants are left untouched by pitch, formant and time edits (reported) | Model: published. Signal processing: reported and inferred. The patent found (US 8,022,286) covers the polyphonic method, not this one |
| **Logic Pro Flex Pitch** (Apple) | Not published. Measured in Logic's files: one frame per 10 ms with level, pitch, voiced flag; a separate chunk stores **one period length per frame**, signed for voiced/unvoiced | Automatic. Measured: notes at least 40 ms, about 16 ms apart, a slur zone of 20-80 ms around a note's end; note pitch about the median of its frames. Scissors and Join by hand (published: Apple guide) | Per note: semitone, fine pitch, pitch drift at the start, pitch drift at the end, vibrato, gain, formant shift (published: Apple guide, six hotspots). Stored: start, length, fine, semitones, detected pitch (measured). Units and ranges: not published | Not published, no patent found. Inferred from the stored period per frame: a pitch-synchronous time-domain method | Track settings Formant Track, Formant Shift, and "Keep Unvoiced Formants" (sibilants and plosives retained); per-note Formant Shift (published) | Move and resize notes, Time Quantize with strength (published) | Controls: published. Analysis format: measured by us. Algorithm: unknown |
| **Auto-Tune, Auto mode** (Antares) | Published in the patent US 5,973,252 (Hildebrand, filed 1998, expired 2018): running autocorrelation sums `E(L)`, `H(L)`; a lag `L` is a period when `E - 2H <= eps * E`; search on the signal down-sampled 8:1, then tracking of the period in a small window with a quadratic fit for the fraction | None: it works sample by sample, no notes | No note. The target is the nearest note of the chosen scale (or MIDI). The correction ratio is **smoothed over time** ("Decay" in the patent, **Retune Speed** in the product): 0 = instant (the hard effect), slow = gradual. Product controls (reported: manual copies, vendor articles): Humanize = slower retune on sustained notes; Flex-Tune = correct only near the target; Natural Vibrato = more or less of the existing vibrato | Published in the patent: the output is read from the input at a rate equal to the smoothed ratio; when the read pointer overtakes or lags, **one whole cycle is repeated or dropped**. A time-domain, period-synchronous resampling | The patent's method resamples, so formants move with the pitch. The product has a Formant switch and "Throat Length", described by the maker as a physical model of the vocal tract (published as a claim, method not published) | None in this mode | Detection and synthesis: published (patent). Whether today's product still works this way: not checked |
| **Auto-Tune, Graph mode** | The same detection, drawn as a curve of the detected pitch | "Make Notes" proposes note objects (with a "number of notes" setting); the user can also draw (reported: manual contents) | Correction objects drawn over the detected curve: **curves** (free), **lines**, **notes** (one pitch each). Each object has its own Retune Speed; "Adjust Vibrato"; "Make Curves" and "Import Auto" create curves from the audio or from the Auto settings (reported) | As above (inferred) | Throat Length per object (reported) | Time editing exists in recent versions (not checked) | Reported; details not checked |
| **Waves Tune** | Not published | Automatic segmentation into notes with a Tolerance setting; vibrato can cause over-segmentation; optional vibrato segmentation, off by default, "can create artifacts/clicks" when wrong (published: user guide) | Note segments on a piano roll plus a correction curve. **Note Transition** time, 0.1 to 800 ms: short = jumpy and quantised, long = more of the original glide (published). Speed and vibrato controls | Not published | Not checked | Not a timing tool | Controls: published. Processing: unknown |
| **Cubase VariAudio 3** (Steinberg) | Not published | Automatic segments, editable | Per segment, handles around the segment ("smart controls"): pitch, **Straighten Pitch Curve** with a settable time range, **Tilt** with an anchor to correct drift, **Shift Formant**, and others (published: Steinberg help; reported: SoS). The closest relative of Flex Pitch's hotspots | Not published | Shift Formant per segment | Warp of segment ends (reported) | Controls: published. Processing: unknown |
| **Free software: zita-at1, x42-autotune (fat1.lv2), Autotalent** | Autocorrelation-type period estimators | None | Auto-Tune-style automatic retuning to a scale, with a smoothing and a correction amount | Resampling; zita-at1 has **no formant correction** and is meant for small corrections only (published: package description) | None | None | Published (source code available; code not read today) |

No free note-based editor of this kind was found in today's searches. That is "none found", not proof that none exists.

### 1.2 What the products have in common

1. **Two families.** Automatic retuners (Auto-Tune Auto mode and its free relatives) pull the pitch towards a
   scale with a time constant and have no notes. Note editors (Melodyne, Flex Pitch, VariAudio, Waves Tune,
   Auto-Tune Graph) detect notes first and let the user edit each. PopTune is in the second family; from the
   first it only needs the idea behind the Pitch Correction slider.
2. **The same note model everywhere it is published**: a centre, a slow component, a fast component, and the
   transition to the next note, each edited separately. Names differ: drift / tilt / straighten; modulation
   / vibrato; transition / note transition time.
3. **Unvoiced sound is kept out of the processing** wherever the maker says anything: Melodyne's sibilants,
   Logic's "Keep Unvoiced Formants".
4. **The monophonic methods that are published are time-domain and period-synchronous**: Auto-Tune's patent
   repeats or drops whole cycles; Melodyne's inventor describes period snapshots; Logic stores a period per
   frame (measured). Only the first is a direct statement about synthesis; the other two are inferences.
5. Nobody publishes ranges and units in a way that maps onto Logic's hotspots. Melodyne's percent scale for
   modulation and drift is the only documented one.

### 1.3 What research says about each type of method

| Type | Principle | Strong points | Known weaknesses | Sources and listening tests |
| --- | --- | --- | --- | --- |
| **Time-domain, pitch-synchronous** (TD-PSOLA and relatives, WSOLA) | Cut the signal into two-period windows centred on pitch marks; re-space them to change pitch, repeat or drop them to change length | Keeps formants by construction; very close to the original for small changes; cheap; exact control of pitch per period | Needs correct pitch marks: errors give roughness; noisy or breathy sound becomes buzzy when periods are repeated; large upward shifts thin the sound; formants cannot be moved without extra resampling; transients double or vanish when stretching (WSOLA) | Moulines and Charpentier 1990 (the method; landing page refused our fetch, cited through the papers below). Driedger and Müller 2016 (review: WSOLA works well on monophonic input; transient doubling). In listening tests on speech it is the classical method that neural systems are measured against and it does well: Morrison et al. 2024, quality 0-100 at +-600 cents: neural 68.9, **TD-PSOLA 61.1**, WORLD 45.0; time-stretching: neural 64.0, **TD-PSOLA 63.3** (difference not significant), WORLD 46.5 |
| **Phase vocoder** (STFT; with phase locking, transient handling, envelope correction) | Change the spacing of STFT frames and repair the phases; pitch = stretch + resample | Handles polyphony and any material; no pitch marks; mature free libraries (Rubber Band, Signalsmith Stretch) | "Phasiness" and smeared transients from lost phase coherence between bins; formants move unless an envelope is estimated and restored, and that estimate is error-prone (Driedger and Müller 2016). For a single voice it loses the waveform shape unless made "shape-invariant" | Driedger and Müller 2016 (no listening test in it). Röbel 2010, shape-invariant phase vocoder: compared perceptually with PSOLA and HNM for speech and "remains acceptable across a wide range" of transformations (reported from the abstract) |
| **Source-filter vocoder** (STRAIGHT, WORLD) | Analyse into f0, spectral envelope, aperiodicity; change f0; re-synthesise everything | Pitch, time and formants fully independent; most exact pitch (WORLD has the lowest pitch error in every table read today) | The whole signal is re-synthesised, so nothing is transparent, even with no change; "robotic" or buzzy colour when envelope or aperiodicity is misjudged; lowest listening scores of the classical methods (numbers above) | Morise et al. 2016 (WORLD: better quality than the earlier vocoders it was compared with, over ten times faster). Morrison et al. 2021 and 2024 (WORLD rated below TD-PSOLA). The 2026 singing paper below: WORLD pitch error smallest, spectral distance largest |
| **Sinusoidal / harmonic plus noise** (SMS, HNM) | Model the voice as harmonics of f0 plus filtered noise; move the harmonics under a kept envelope | Separate handling of the noisy part; smooth for large changes | Analysis is delicate at note starts and for rough voices; high-pitched voices show artefacts | Stylianou 2001: in listening tests for speech synthesis, HNM outperforms TD-PSOLA in intelligibility, naturalness and pleasantness (reported from the paper's record). Babacan et al. 2020 (preprint): four parametric vocoders compared on baritone, counter-tenor, soprano; artefacts at high pitch discussed (abstract only read) |
| **Neural** (Controllable LPCNet, SiFi-GAN, Diff-Pitcher, "fine-grained neural speech editing") | A network generates the waveform from pitch and other features | Can sound more natural than DSP for large shifts on speech | Pitch accuracy clearly worse than PSOLA or WORLD (Morrison 2021, variable-ratio shifting, RMS error: TD-PSOLA 14.2 cents, WORLD 14.0, Controllable LPCNet 58.3); trained on speech; behaviour on unseen singers uncertain; never transparent; heavy; model licences vary | Morrison et al. 2021 (MOS: neural beats WORLD for most ratios; TD-PSOLA wins at pitch ratio 1.5 and time ratio 0.71). Morrison et al. 2024 (numbers above; 35 listeners recruited per test). Singing, 2026 preprint (arXiv 2601.10345): objective measures only, no listening test; among existing systems TD-PSOLA has the best spectral distance (LSD 0.64 against 2.75-3.57) and the best FAD (19.2 against 31-78), WORLD the best pitch accuracy. Its per-shift pitch table gives TD-PSOLA implausibly large errors, so their PSOLA baseline may have failed on some material (inferred) |

What was **not** found: a neutral listening test of these methods on **singing** at the size of change a pitch
editor makes most (under one semitone). All listening numbers above are for speech at 3 to 7 semitones.
That gap is the reason for the blind pages of spec 9.5.

### 1.4 Conclusions used in the spec and below

1. **Note model** (spec 3 and 5.3): centre + slow part + fast part + transition, as in every published note
   editor. Vibrato as a percent scale of the fast part, as Melodyne publishes it. Two drift values, one per
   end, because Flex Pitch has two handles. A transition between notes with a time constant, as Waves Tune's
   Note Transition; ours is a fixed 60 ms window in v1, to be tuned on listening page 6.
2. **Engine family** (section 3 and 4): time-domain pitch-synchronous. It is what the published monophonic
   products do, it is the classical method that listeners rate highest, and it is the only family that can
   leave untouched sound untouched. Its two weaknesses (pitch-mark errors, no formant control) are what the
   tests must watch.
3. **Consonants** (spec 5.1, 5.4): unvoiced frames are not pitch-shifted, keep their formants by default and
   keep their length when a note is stretched.
4. **Pitch centre**: Logic's is about the median (measured), Melodyne 5 moved to a weighted centre because
   the plain one gave wrong corrections on notes with scoops. We keep the median, to match Logic's display,
   and test a level-weighted centre that ignores the first and last 15 % of the note as an option for "Set to
   Perfect Pitch" (inferred to be closer to what is heard; to be judged on listening page 5).
5. **Retune speed** has no place in a note editor; the Pitch Correction slider is an amount per note, not a
   time constant.
6. **Neural engines** are not for v1: worse pitch accuracy, no transparency, speech-trained. Re-examine when
   a singing listening test at small shifts exists.

## 2. Pitch detection and note segmentation

### 2.1 Candidates

"Core" = can be written or linked into a Rust or C++ library with no runtime; "browser" = can run as wasm or
plain JavaScript; "plugin" = usable inside an LV2/CLAP plugin (analysis runs in a worker thread, so speed
matters less than size and dependencies).

| Method | Kind | Licence | Core | Browser | Plugin | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| **YIN** (de Cheveigné and Kawahara 2002) | Time domain: difference function, first dip under a threshold | An algorithm; our own code (`flex.ts` has one, 449 lines with the rest) | yes | yes | yes | No voicing decision of its own; octave slips at note edges need a clean-up pass |
| **pYIN** (Mauch and Dixon 2014) | YIN with several candidates per frame and a Viterbi path over pitch and voicing | An algorithm; librosa's implementation is ISC (not checked today) | yes, a few hundred lines | yes | yes | librosa's default quantises pitch to 10 cents; ours must not |
| **Autocorrelation, Praat style** (Boersma 1993) | Normalised autocorrelation, candidates, path finder | Praat is GPL-3-or-later (published); the method is in the paper | yes (own code) | yes | yes | Very fast in Praat's implementation (measured) |
| **SWIPE / SWIPE'** (Camacho 2008) | Spectral: match against sawtooth harmonic templates | An algorithm | yes | yes | yes | Not measured: no implementation installed. Not checked |
| **WORLD DIO + StoneMask, Harvest** | Time domain with band-pass filters and zero crossings; Harvest is the robust, slow one | Modified BSD (published) | yes (C++) | a JavaScript wrapper is listed by the author (not checked) | yes | Harvest is far too slow (measured) |
| **CREPE**, torchcrepe | Neural network on the 16 kHz waveform | MIT (reported) | no: needs a neural runtime and 22 M parameters for "full" | possible with ONNX in the browser, heavy | no | "full" on this CPU: not finished after 9 minutes for 76 s of audio (measured, stopped) |
| **RMVPE, FCPE, SwiftF0, PESTO** | Newer neural trackers; RMVPE is built for a voice over music; SwiftF0 is small (about 96 k parameters, 42 times faster than CREPE on CPU: published) | RMVPE Apache-2.0, weights with a research-use notice; FCPE MIT (reported); PESTO LGPL-3 (reported from a mirror); SwiftF0: licence not found today | no | possible with ONNX | no | Not installed, not measured. Their strength (noise, accompaniment) is not our case: PopTune gets a dry solo voice |
| **basic-pitch** | Neural note transcription, polyphonic | Not checked | no | - | no | Tried on 2026-12-13, no result kept. Not re-run |

### 2.2 Measurement: agreement with Logic's own frames

Method. The two reference files (bass 76 s, soprano 77 s, 44.1 kHz), whole. Each tracker gives one value per
10 ms. Compared on the frames that lie inside a note of Logic's analysis and that Logic calls voiced
(6073 frames for the bass, 6152 for the soprano). "Median gap" and "within 50 cents" are over the frames
the tracker also calls voiced; "found" is the share of Logic's frames the tracker calls voiced; "octave" is
the share of its voiced frames 6 semitones or more away from Logic. Speed is audio seconds per second of
computing on this machine while other jobs were running (load 6 to 11 on 4 cores): a lower bound, good for
comparing the rows, not as absolute values. Logic is the reference for "same as Flex Pitch", not the truth.

| Tracker | Bass: median gap (cents) | within 50 cents | found | octave | voiced in silence | speed | Soprano: median gap | within 50 cents | found | octave | voiced in silence | speed |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| pYIN (librosa 1.0.0, 10-cent grid) | 8.5 | 89.6 % | 99.5 % | 0.00 % | 61 % | 3.2 | 3.3 | 98.9 % | 99.0 % | 0.00 % | 15 % | 5.4 |
| YIN (librosa; calls every frame voiced) | 8.0 | 89.4 % | 100.0 % | 0.03 % | 100 % | 9.6 | 2.5 | 98.0 % | 100.0 % | 0.86 % | 100 % | 23.7 |
| WORLD Harvest | 3.4 | 98.1 % | 100.0 % | 0.02 % | 16 % | 0.4 | 2.3 | 98.8 % | 99.9 % | 0.02 % | 11 % | 0.8 |
| WORLD DIO + StoneMask | 3.9 | 97.5 % | 99.4 % | 0.02 % | 0 % | 4.2 | 2.4 | 98.9 % | 97.8 % | 0.00 % | 1 % | 6.3 |
| Praat autocorrelation (6.1.38) | 4.3 | 95.5 % | 99.8 % | 0.00 % | 0 % | 64.3 | 2.1 | 99.7 % | 94.2 % | 0.00 % | 0 % | 206.9 |
| CREPE "tiny" (torchcrepe, CPU, Viterbi, periodicity >= 0.3) | 8.9 | 99.4 % | 80.6 % | 0.00 % | 0 % | 2.5 | 8.1 | 99.5 % | 98.5 % | 0.00 % | 5 % | 2.3 |
| **YIN of `flex.ts`** (Node 26) | 9.3 | 89.4 % | 99.9 % | 0.31 % | 5 % | 8.0 | 2.3 | 99.1 % | 99.9 % | 0.00 % | 2 % | 17.2 |
| CREPE "full" (torchcrepe, CPU) | stopped after 9 minutes without a result on the first file | | | | | < 0.14 | not run | | | | | |

What the numbers say:
1. **On the soprano every classical tracker agrees with Logic**: 2 to 3 cents median, 98 to 99.7 % within 50
   cents. `flex.ts` is among the best there (2.3 cents, 99.1 %).
2. **On the bass the YIN family trails.** pYIN, librosa's YIN and `flex.ts` (three programs, two of them from librosa) all
   sit at 8 to 9 cents and 89 to 90 % within 50 cents, while WORLD (98 %), Praat's autocorrelation (95.5 %)
   and DIO (97.5 %) stay close to Logic at the same pitch range (30 to 400 Hz). Why is not established:
   the long window that a 30 Hz floor imposes on YIN is the first suspect (inferred, to test with a floor of
   60 Hz).
3. **Voicing differs more than pitch.** In frames that Logic calls unvoiced and that are quieter than -45 dB,
   librosa's pYIN still reports a pitch in 61 % (bass) and 15 % (soprano) of cases, Harvest in 16 % and 11 %;
   Praat, DIO and CREPE almost never; `flex.ts` in 5 % and 2 % thanks to its level gate.
4. **Speed**: Praat's autocorrelation is 60 to 200 times real time on a busy machine; `flex.ts` 8 to 17;
   pYIN 3 to 5; CREPE "tiny" 2.4; Harvest is slower than real time; CREPE "full" is out of reach on a CPU.
   CREPE "tiny" makes almost no large error on the frames it keeps (99.4 % within 50 cents) but has the
   largest median gap (8 to 9 cents) and drops 19 % of the bass's frames. Praat drops 6 % of the soprano's.
5. The sibling task reports for `flex.ts` a median gap of 5 cents to pYIN. That is a different comparison
   (their claim, not re-measured); against Logic we measure 9.3 cents (bass) and 2.3 (soprano).

### 2.3 Note segmentation

| Method | Onsets within 50 ms of Logic's (bass / soprano) | Source |
| --- | --- | --- |
| Cut when the pitch moves by a threshold | 71 % / 73 % | measured 2026-12-13 |
| pYIN frames, Viterbi over semitone states (switch penalty 16, sigma 0.5 semitone, minimum 8 frames) | ? / 85 % | measured 2026-12-13 |
| The same, plus a split at level dips of 4 dB or more, onsets 10 ms later | 84 % / 88 % | measured 2026-12-13 |
| The same method on Logic's own frames | 82 % / 91 % | measured 2026-12-13 |
| **`flex.ts`** (that method in TypeScript on its own YIN), F-measure at 50 ms and at 20 ms | at 50 ms: 0.78 / 0.90; at 20 ms: 0.54 / 0.47; notes found 196 / 107 against Logic's 212 / 117 | measured today |
| Adding a consonant cue (spectral flux or high-band energy at note starts) | done on 2026-12-25: 2.4 | Logic gets 82 / 91 % from its own frames with our method, so it uses more than pitch and level (inferred) |
| HMM note tracking as in pYIN's note mode / Tony | not tried, not checked | - |
| Neural note transcription | tried once, nothing kept | - |

Most of the remaining misses on 2026-12-13 were repeated notes on the same pitch separated by a level dip of
3 to 5 dB. That is where the next gain is, more than in the pitch tracker.

### 2.4 The second opinion: attacks (2026-12-25)

`segment::rise` measures how much the spectrum rises at each frame: 32 mel bands from 80 Hz to 7.8 kHz, the 20 ms
after against the 20 ms before, falling bands counted as zero, mean in dB. It is used three ways:

- **a missed cut is added** inside a note where the rise reaches 9 dB, or 6 dB if the pitch also changes by more than
  half a semitone;
- **a cut that nothing confirms goes**: under 4 dB of rise around it and no change of pitch;
- **a cut moves to its attack** when a rise of 6 dB or more is within 40 ms.

Measured against Logic's notes on ten recordings of six voices (F-measure of the note starts). The figures were
chosen on all of them together; learned on the other voices and tried on the one left out, the same cue gained on
nine recordings of ten, and lost 0.002 on the last.

| Voice | 50 ms before | after | 20 ms before | after | notes, after / Logic |
| --- | --- | --- | --- | --- | --- |
| Bass 1 | 0.71 | 0.79 | 0.48 | 0.63 | 107 / 120 |
| Bass 2 | 0.81 | 0.83 | 0.60 | 0.76 | 206 / 212 |
| Tenor | 0.82 | 0.85 | 0.63 | 0.71 | 159 / 170 |
| Upper voice 1 | 0.77 | 0.84 | 0.51 | 0.71 | 303 / 317 |
| Upper voice 2 | 0.72 | 0.75 | 0.53 | 0.63 | 161 / 192 |
| Soprano (five takes) | 0.85 to 0.91 | 0.88 to 0.94 | 0.67 to 0.71 | 0.74 to 0.79 | 104 to 111 / 111 to 121 |
| Mean of the ten | 0.82 | 0.86 | 0.62 | 0.73 | |

Both sides gain: Logic's starts found go from 77 to 82 %, and our starts that are also Logic's from 88 to 90 %.

Learning a weight for eight cues (level dip, dip under 1 kHz, change of timbre, share of high frequencies...) did no
better than the rise and the pitch step alone. A neural model (GAME, MIT, 51 MB) was not needed: PitchNet, which
uses it, agrees less with Logic on the bass we could compare (0.58).

### 2.5 Breaths and sibilants (2026-12-25)

`noise::find` is the method of [PitchNet](https://github.com/SessionLoops/PitchNet)'s `BreathSibilanceDetector`
(SessionLoops, AGPL-3.0), rewritten: energy in three bands, spectral centre, periodicity, thresholds relative to
the background and to the level of the voice, then the context (length, distance to the voice) decides between breath
and consonant. Our differences:

- frames of 10 ms instead of 512 samples;
- what is voiced comes from `psola::prepare` (the same test that decides what is shifted), so PitchNet's exception
  for frames wrongly called voiced is not needed;
- the result is kept in the project instead of being computed again when it opens. A project made before has none, and
  does not change until it is asked for.

Checked by eye on spectrograms of four voices, not against a hand-made reference.

## 3. Correction engines for a single voice

### 3.1 Candidates (documented properties)

| Engine | Version, licence | AGPL-3 compatible | Language | Pitch curve changing along the note | Time stretch | Formants independent of pitch | Unvoiced sound | Untouched audio stays untouched | Real time |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **Own pitch-synchronous overlap-add** (TD-PSOLA family) | to write, ours | yes | Rust, in the core | yes, one period at a time | yes: periods repeated or dropped | kept by construction; shifted by resampling each grain (a known technique; to be proved by T-A7) | copied, not processed | yes, by construction: where nothing is edited the source is copied (to be proved by T-A1, T-A2) | yes, about two periods of look-ahead |
| Praat's overlap-add resynthesis | Praat 6.1.38 in parselmouth 0.4.7; GPL-3-or-later (published) | yes | C++ | yes (pitch tier) | yes (duration tier) | kept; no shift control in this path | passed through its own windows | no: every period is re-timed (measured below) | no (offline program) |
| **WORLD** (Harvest or DIO, CheapTrick, D4C) | pyworld 0.3.5; C++ source last changed 2025-02; modified BSD (published) | yes | C++ | yes, per frame | yes | **fully** (the envelope is a separate parameter) | re-synthesised from noise | no: everything is re-synthesised | synthesis yes, Harvest no |
| **Rubber Band** R3 "finer" engine | 4.0.0, 2024-10-25; GPL-2-or-later, or a paid licence (published) | yes (taken as GPL-3) | C++ | only in its real-time mode; in offline mode the pitch is fixed before processing (published). The CLI's `--pitchmap` forces real-time mode, "duration will not be exact" | yes, its main purpose; key-frame map in offline mode only | formant option in R2 and R3; separate formant scale in R3 only (published) | processed like the rest | close to a copy at ratio 1 (measured), not bit-exact | yes |
| Rubber Band R2 "faster" engine | same | yes | C++ | as R3 | yes | option only | processed | close at ratio 1 | yes |
| **Signalsmith Stretch** | 1.4.0, 2026-09-25; MIT (published) | yes | C++ header; official WASM/AudioWorklet package; a Rust binding crate exists (0.1.2, reported) | yes (values can change during processing) | yes | `setFormantFactor`, `setFormantBase`; the author writes that its formant correction is "less sharp than monophonic methods such as PSOLA" (published) | processed | close at ratio 1 (measured) | yes; optional split computation |
| Own phase vocoder with cepstral or true-envelope correction | to write | yes | Rust | yes | yes | yes | processed | no | yes |
| Sinusoidal / harmonic plus noise | no maintained free library identified (not checked further) | - | - | yes | yes | yes | separate noise part | no | - |
| SoundTouch (WSOLA), Bungee (phase vocoder) | LGPL-2.1; MPL-2 (reported) | yes | C++ | - | yes | no | - | - | yes |
| zita-at1, x42-autotune | GPL (not checked) | yes | C++ | automatic retune only | no | **no** (published) | - | - | yes |
| Neural (Controllable LPCNet, SiFi-GAN, Diff-Pitcher) | research code, mixed licences (not checked) | case by case | Python | yes | some | some | generated | no | no on a CPU (not checked) |

Rewriting a phase vocoder ourselves has no point: Rubber Band and Signalsmith are that, mature and free.

### 3.2 Measurement on the two reference files

Method. For each file, the 30 s with the most voiced frames (bass from 40.9 s: 2672 voiced frames, 212 loud
unvoiced frames; soprano from 29.7 s: 2587 voiced frames, only 7 loud unvoiced ones). Each engine shifts the
whole excerpt by 0, +1, -1, +5, -5 semitones, same length. Tools: `rubberband` 4.0.0 command line
(`-3` or `-2`, `-F` for formants, `-p`); pyworld 0.3.5 (Harvest at 5 ms, CheapTrick, D4C, f0 multiplied);
Praat through parselmouth (Manipulation, pitch tier shifted, "overlap-add" resynthesis); Signalsmith Stretch
through the `python-stretch` binding (default preset; this binding has **no formant option**, so this is the
library without its formant correction).

Measures:
- **Pitch**: Praat's autocorrelation tracker on input and output, every 10 ms, on Logic's voiced note frames;
  error = output - input - shift, in cents. Median, 95th percentile, and "gross" = share of frames more than
  50 cents off. (librosa's pYIN was dropped as the meter: it is quantised to 10 cents.)
- **Formants moved**: spectral envelopes of input and output by CheapTrick (each with its own pitch), on a
  log-frequency axis from 150 Hz to 5 kHz; for each frame the shift of the output envelope that best matches
  the input, in steps of 0.25 semitone; median over frames. 0 = formants kept; equal to the pitch shift =
  formants moved with the pitch. **Envelope distance** = median RMS difference of the two envelopes in dB.
  Caveats: CheapTrick is WORLD's own estimator, so this favours WORLD; and for the soprano, whose harmonics
  are 450 to 700 Hz apart, the envelope is poorly defined: WORLD, which cannot move formants, reads +0.25
  to +0.5 there. Trust the bass column; read the soprano column as +-0.75.
- **Level**: RMS of the output against the input.
- **Consonants**: on the bass's 212 loud unvoiced frames, change of the energy between 4 and 12 kHz, median
  of the absolute value in dB.
- **Residual at 0**: RMS of (output - input) relative to the input, after alignment.
- **Speed**: audio seconds per second, same loaded machine as above (lower bound).
- Not measured: clicks, time stretching, a pitch curve that changes within a note, and above all **how it
  sounds**. No listening was done.

Bass (male voice, 87 to 155 Hz, median 109 Hz):

| Engine | Shift | Pitch error median / 95 % (cents) | Gross | Formants moved (st) | Envelope distance (dB) | Level (dB) | Consonants (dB) | Speed |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Rubber Band R3, formants on | +1 | 0.4 / 13.6 | 0.6 % | +0.75 | 4.0 | -0.3 | 0.7 | 5 |
| Rubber Band R3, formants on | -1 | 0.4 / 15.2 | 0.7 % | -0.75 | 4.0 | +0.2 | 0.6 | 5 |
| Rubber Band R3, formants on | +5 | 1.2 / 23.2 | 1.2 % | +0.00 | 5.6 | -0.7 | 1.7 | 4 |
| Rubber Band R3, formants on | -5 | 0.9 / 29.6 | 2.4 % | -0.25 | 5.6 | +1.3 | 1.6 | 6 |
| Rubber Band R3, formants off | +1 | 0.3 / 13.7 | 0.5 % | +1.00 | 5.4 | -0.1 | 0.3 | 5 |
| Rubber Band R3, formants off | -1 | 0.4 / 14.5 | 0.6 % | -1.00 | 5.5 | -0.1 | 0.7 | 6 |
| Rubber Band R3, formants off | +5 | 0.6 / 17.7 | 0.9 % | +5.00 | 9.4 | -0.1 | 0.7 | 5 |
| Rubber Band R3, formants off | -5 | 0.8 / 26.4 | 1.9 % | -5.00 | 10.0 | -0.1 | 2.1 | 7 |
| Rubber Band R2, formants on | +1 | 0.9 / 10.2 | 0.3 % | +1.00 | 4.8 | -0.4 | 1.5 | 9 |
| Rubber Band R2, formants on | -1 | 1.2 / 13.9 | 0.5 % | -1.00 | 4.8 | -0.3 | 1.5 | 9 |
| Rubber Band R2, formants on | +5 | 1.4 / 15.8 | 0.9 % | +4.25 | 7.2 | -2.2 | 2.4 | 9 |
| Rubber Band R2, formants on | -5 | 2.2 / 34.6 | 3.1 % | -4.75 | 7.2 | -1.4 | 2.7 | 9 |
| WORLD | +1 | 2.3 / 18.5 | 0.7 % | +0.00 | 1.8 | +0.3 | 1.8 | 4 |
| WORLD | -1 | 2.2 / 17.1 | 0.6 % | +0.00 | 1.6 | +0.3 | 1.8 | 5 |
| WORLD | +5 | 2.2 / 16.5 | 0.5 % | +0.00 | 2.2 | -0.2 | 1.6 | 4 |
| WORLD | -5 | 2.3 / 15.4 | 0.8 % | +0.00 | 1.3 | +0.3 | 1.8 | 6 |
| Praat overlap-add (TD-PSOLA) | +1 | 1.9 / 18.4 | 1.1 % | +0.00 | 2.1 | -0.2 | 0.9 | 12 |
| Praat overlap-add (TD-PSOLA) | -1 | 1.9 / 20.4 | 1.2 % | +0.00 | 1.9 | -0.7 | 0.9 | 12 |
| Praat overlap-add (TD-PSOLA) | +5 | 1.9 / 19.2 | 1.2 % | +0.00 | 2.4 | -0.4 | 0.9 | 13 |
| Praat overlap-add (TD-PSOLA) | -5 | 2.3 / 27.2 | 2.2 % | +0.00 | 1.6 | -2.2 | 0.9 | 13 |
| Signalsmith Stretch, no formant option | +1 | 1.0 / 5.8 | 0.1 % | +1.00 | 5.3 | -0.1 | 0.6 | 29 |
| Signalsmith Stretch, no formant option | -1 | 1.0 / 3.9 | 0.1 % | -1.00 | 5.4 | -0.1 | 0.6 | 27 |
| Signalsmith Stretch, no formant option | +5 | 1.4 / 8.3 | 0.4 % | +5.00 | 9.3 | -0.2 | 1.1 | 30 |
| Signalsmith Stretch, no formant option | -5 | 1.2 / 19.7 | 1.2 % | -5.00 | 10.0 | -0.1 | 2.0 | 30 |

Soprano (450 to 700 Hz, median 562 Hz):

| Engine | Shift | Pitch error median / 95 % (cents) | Gross | Formants moved (st, +-0.75) | Envelope distance (dB) | Level (dB) | Speed |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Rubber Band R3, formants on | +1 | 0.1 / 1.6 | 0.0 % | +0.75 | 2.1 | -0.6 | 5 |
| Rubber Band R3, formants on | -1 | 0.1 / 1.9 | 0.0 % | -0.50 | 2.1 | -0.0 | 6 |
| Rubber Band R3, formants on | +5 | 0.3 / 2.8 | 0.0 % | +1.25 | 5.0 | -7.3 | 4 |
| Rubber Band R3, formants on | -5 | 0.3 / 2.9 | 0.0 % | +0.00 | 3.0 | -1.2 | 6 |
| Rubber Band R3, formants off | +1 | 0.1 / 1.6 | 0.0 % | +1.00 | 2.2 | -0.0 | 6 |
| Rubber Band R3, formants off | -1 | 0.1 / 1.8 | 0.0 % | -1.00 | 2.2 | -0.0 | 6 |
| Rubber Band R3, formants off | +5 | 0.2 / 1.7 | 0.0 % | +4.50 | 6.4 | -0.0 | 5 |
| Rubber Band R3, formants off | -5 | 0.2 / 2.3 | 0.0 % | -4.50 | 6.8 | -0.0 | 7 |
| Rubber Band R2, formants on | +1 | 0.5 / 6.7 | 0.1 % | +0.75 | 2.7 | -1.1 | 10 |
| Rubber Band R2, formants on | -1 | 0.5 / 7.2 | 0.0 % | -0.75 | 2.6 | -1.1 | 9 |
| Rubber Band R2, formants on | +5 | 0.7 / 6.7 | 0.2 % | +3.50 | 5.9 | -3.9 | 8 |
| Rubber Band R2, formants on | -5 | 0.9 / 9.0 | 0.1 % | -2.25 | 5.2 | -3.1 | 9 |
| WORLD | +1 | 0.7 / 3.8 | 0.0 % | +0.50 | 1.7 | +1.6 | 1 |
| WORLD | -1 | 0.7 / 3.9 | 0.0 % | +0.00 | 1.3 | +1.2 | 1 |
| WORLD | +5 | 0.8 / 4.3 | 0.0 % | +0.25 | 2.2 | -1.0 | 1 |
| WORLD | -5 | 0.7 / 3.8 | 0.0 % | +0.25 | 0.9 | +1.1 | 1 |
| Praat overlap-add (TD-PSOLA) | +1 | 0.6 / 2.0 | 0.0 % | +0.75 | 1.9 | -0.0 | 39 |
| Praat overlap-add (TD-PSOLA) | -1 | 0.6 / 2.0 | 0.0 % | -0.25 | 2.4 | -0.5 | 39 |
| Praat overlap-add (TD-PSOLA) | +5 | 0.6 / 1.9 | 0.0 % | +0.25 | 3.4 | -0.2 | 38 |
| Praat overlap-add (TD-PSOLA) | -5 | 0.5 / 2.0 | 0.0 % | +0.25 | 1.7 | -2.0 | 40 |
| Signalsmith Stretch, no formant option | +1 | 0.7 / 2.1 | 0.0 % | +1.00 | 2.2 | -0.1 | 30 |
| Signalsmith Stretch, no formant option | -1 | 0.7 / 1.8 | 0.0 % | -1.00 | 2.2 | -0.1 | 30 |
| Signalsmith Stretch, no formant option | +5 | 0.8 / 3.0 | 0.0 % | +4.50 | 6.5 | -0.1 | 30 |
| Signalsmith Stretch, no formant option | -5 | 1.1 / 2.7 | 0.0 % | -4.50 | 6.9 | -0.1 | 31 |

Residual at a shift of 0: Rubber Band R3 -63 dB (bass) and -87 dB (soprano); R2 -57 and -80; Signalsmith -57
and -94; WORLD +2.8 and +1.7 (the output is a different waveform with the same sound); Praat overlap-add
+2.5 and -1.0. So **no engine gives back the source when nothing is asked**: the phase vocoders are close but
not exact, the other two rebuild everything. The rule of spec 5.6 (copy every untouched range) is needed
whatever the engine.

What the numbers say:
1. **Pitch accuracy does not separate the engines.** All land within 2.3 cents (median) of the requested
   pitch on both voices. The bass shows more large misses for everyone (95th percentile 4 to 35 cents),
   part of which is the meter itself on a low voice.
2. **Formants at +-1 semitone, the common case.** On the bass, overlap-add and WORLD keep them (0.00);
   Rubber Band R3 with its formant option still moves them by 0.75 of the semitone, and R2 with the option by
   the full semitone: at this size of change the option does little on this voice. At +-5, R3's option works
   (0.00, -0.25); R2's does not (+4.25, -4.75).
3. **Envelope distance at +-1** on the bass: WORLD 1.6-1.8 dB (favoured by the measure), overlap-add 1.9-2.1,
   Rubber Band R3 with formants 4.0, without 5.4, Signalsmith without formants 5.3-5.4.
4. **Consonants** are changed least by overlap-add (0.9 dB at every shift), then R3 at +-1 (0.6-0.75) but
   1.6-1.7 at +-5, WORLD 1.7-1.8 always (it re-synthesises them), R2 1.5-2.7.
5. **Level**: Rubber Band R3 with formants loses 7.3 dB on the soprano at +5, R2 1.4 to 3.9 dB at +-5;
   overlap-add loses about 2 dB at -5 on both voices; the others stay within 1.6 dB.
6. **Speed**: Harvest makes WORLD slower than real time here (0.2-0.3 with analysis); R3 4 to 8; R2 and
   overlap-add 9 to 39; Signalsmith about 30.

## 4. Recommendations

### 4.1 Detection

**Recommended: our own autocorrelation tracker with a path search, in the core** (the method of Boersma
1993, which Praat uses): normalised autocorrelation of each frame on the signal reduced to about 16 kHz,
several candidate periods per frame plus an "unvoiced" candidate, one Viterbi pass that pays for octave
jumps and voicing changes, parabolic interpolation (no 10-cent grid), a level gate, then the clean-up
`flex.ts` already has (octave slips, short gaps bridged, no unvoiced frame inside a note). Segmentation:
semitone-state Viterbi plus level dips (2.3), then a consonant cue as the first experiment.

Why this and not plain YIN: on the low voice, Praat's autocorrelation tracker and WORLD's two trackers agree
with Logic on 95 to 98 % of frames against 89 % for the three YIN programs, and Praat's is also the fastest
by far. Why not WORLD's Harvest: slower than real time. Why not DIO: it is C++ only, so not in the browser
on this machine; it stays the native reference. Why not a neural tracker: no gain seen here (CREPE "tiny"
has the largest median gap and drops frames), heavy, and not possible in a plugin. Why our own code and not Praat's:
Praat is a whole program in C++ (GPL-3-or-later, so reading it is allowed); the method is one paper and a few
hundred lines.

Order of work: M1 starts from a port of `flex.ts` (it exists, is tested by the sibling task and already
passes on the soprano), then replaces the frame scorer and compares on T-L5. The scorer is the only part
that changes; candidates, path, clean-up and segmentation stay.

**Fallback:** keep `flex.ts`'s YIN scorer with a window tied to the voice's range, if the autocorrelation
scorer does not beat it on T-L5 for both voices. A small neural tracker (FCPE or SwiftF0 class, through ONNX)
stays outside the core, in the test tools only, as a second opinion that flags frames where it disagrees by
more than a semitone.

**What would change our mind:** T-L7 or T-L6 of the spec failing on a new kind of voice (breathy, vocal fry,
very low bass) after tuning, i.e. octave errors above 1 % or more than 3 % of Logic's voiced frames missed;
or the owner finding, on the M1 report, notes that Logic shows and we do not for a reason that is the pitch
track and not the segmentation.

### 4.2 Correction engine

**Recommended: our own pitch-synchronous overlap-add engine in the core.** Pitch marks from the stored
period track, refined on the waveform; two-period Hann grains; output marks from the target curve of spec 5;
periods repeated or dropped to follow the time map, voiced frames only; formant shift by resampling each
grain; unvoiced frames copied; untouched ranges copied bit for bit.

Why:
- the products whose method is published or can be inferred are of this family (1.2, point 4);
- in the listening tests found, TD-PSOLA is rated well above WORLD and level with or just under the best
  neural system, at far larger shifts than ours (1.3);
- measured today: it keeps formants at 0.00 on the bass at every shift, changes consonants least, has an
  envelope distance within 0.3 dB of WORLD's and 2 dB or more better than Rubber Band at +-1 semitone on
  the bass, and is fast;
- it is the only family that is exact where nothing is edited, which the null test and the plugin need;
- it is a few hundred lines with no dependency, so it goes into the browser and the plugin unchanged;
- pitch per period is exactly what the note model needs for drift, vibrato and transitions.

Known risks, each with its test: roughness where pitch marks are wrong or the voice is breathy (notes with
a low `score`; T-A10 and listening page 1); loss of level and thinning on large shifts (T-A11; measured -2 dB
at -5); formant shift by grain resampling is unproven here (T-A7); stretching by repeating periods can
sound mechanical beyond about 150 % (T-A13, listening page 4).

(Overtaken by 4.3: Rubber Band is dropped, WORLD is the second engine.)

**Fallback: Rubber Band R3 for native use, Signalsmith Stretch 1.4.0 in the browser**, behind the same
core interface (`render` takes the per-sample curves of spec 5.6 and returns samples), selectable with
`poptune render --engine`. Rubber Band is GPL-2-or-later, which combines with AGPL-3; its command line is
installed here. Signalsmith is MIT and ships an official WASM build with formant controls. Both keep the
rule "untouched ranges are copied". Their measured weak points for our use: formants at +-1 semitone on a
low voice, level at large upward shifts with formant preservation, consonants at large shifts. WORLD is kept
only as a measuring instrument (envelopes) and as the reference for exact pitch.

**What would change our mind:**
1. Listening page 1 (+-1 semitone, blind): our engine fails the acceptance rule of spec 9.5 and the fallback
   passes it.
2. T-A10 (clicks) or audible roughness on more than 5 % of the notes of the two reference files after
   tuning the pitch marks.
3. T-A7 fails: then formant shifts other than 0 are rendered by the fallback, note by note, and the rest by
   our engine.
4. Time stretching beyond +-30 % judged worse than the fallback on listening page 4: then stretched segments
   go through the fallback.

### 4.3 What the ears said (2026-12-25)

- First blind page (extracts of the bass and a soprano, +-1 to +-5 semitones, one listener): of eight stated
  preferences WORLD had 6, our PSOLA 1, "same" 1. Rubber Band had audible gross artefacts and is dropped. WORLD and
  PSOLA had the same level and brightness on that page, so neither explains the choice.
- This contradicts the published tests quoted in 1.3. WORLD is therefore a second engine of the core, on choice
  (spec 5.6, C-36). The default is PSOLA.
- Second listener, on real corrections: Logic preferred to ours, "too quick, too perfect". Found and changed:
  the passages between notes (spec 9.6c).
- Page "four ways" (Logic, ours before and after, WORLD): the second listener hears little difference; on extract 1
  only the first version, WORLD (prototype), is less good. The owner keeps ours with the new passages as the default.
- Measured on 63 s of the bass with Logic's own corrections, against Logic's export: pitch, median and p95, PSOLA
  0.7 and 7.8 cents, WORLD in the core 1.4 and 13.0. Harmonicity: raw 25.8 dB, PSOLA 26.6, WORLD in the core 25.6.
- Cost: a 2 s note in the browser, 86 ms with PSOLA; 1.8 s the first time with WORLD, then 230 ms.

## Sources

Opened and read on 2026-12-25 unless marked.

Products and patents
- Celemony help, "Pitch modulation and drift": https://helpcenter.celemony.com/M5/doc/melodyneStudio5/en/M5tour_ToolModulationDrift_2
- Sound on Sound, review of Melodyne 5: https://www.soundonsound.com/reviews/celemony-melodyne-5
- Sound on Sound, interview with Peter Neubäcker: https://www.soundonsound.com/people/peter-neubacker-melodyne-celemony-next-decade
- US 8,022,286, Neubäcker, polyphonic analysis (search result only): https://patents.google.com/patent/US8022286
- US 5,973,252, Hildebrand, "Pitch detection and intonation correction apparatus and method": https://patents.google.com/patent/US5973252
- Auto-Tune controls: search results quoting the Auto-Tune Pro manual and Antares' articles, e.g. https://www.antarestech.com/blog/auto-tune-effect-using-auto-tune and https://www.soundonsound.com/reviews/antares-auto-tune-pro (search summaries, pages not opened one by one)
- Waves Tune user guide (search summaries of copies of the guide): https://www.fullcompass.com/common/files/28004-WavesTuneRealTimeUserGuide.pdf
- Steinberg help, "Straightening Pitch Curves" and Sound on Sound on VariAudio 3 (search summaries): https://steinberg.help/nuendo/v10/en/cubase_nuendo/topics/sample_editor_variaudio/sample_editor_variaudio_pitch_changes_micropitch_straighten_t.html , https://www.soundonsound.com/techniques/cubase-pro-using-variaudio-3-pitch-correction
- zita-at1 package description (search summary): https://packages.debian.org/sid/zita-at1 ; x42-autotune: https://github.com/x42/fat1.lv2
- Apple's Logic Pro guide pages: local copies in `refs/apple/` (see the survey)

Research
- Moulines, Charpentier, "Pitch-synchronous waveform processing techniques for text-to-speech synthesis using diphones", Speech Communication 9, 1990: https://doi.org/10.1016/0167-6393(90)90021-Z (the publisher's page refused our fetch; cited as the papers below cite it)
- Driedger, Müller, "A Review of Time-Scale Modification of Music Signals", Applied Sciences 6(2), 2016: https://www.mdpi.com/2076-3417/6/2/57
- Röbel, "A Shape-Invariant Phase Vocoder for Speech Transformation", DAFx 2010: https://dafx.de/paper-archive/details/nuzjTGQc-Ps8SNT_pYgTXA ; Interspeech 2010 version: https://www.isca-archive.org/interspeech_2010/robel10_interspeech.html (search summaries)
- Morise, Yokomori, Ozawa, "WORLD: A Vocoder-Based High-Quality Speech Synthesis System for Real-Time Applications", IEICE Trans. E99.D(7), 2016: https://www.jstage.jst.go.jp/article/transinf/E99.D/7/E99.D_2015EDP7457/_article
- Stylianou, "Applying the Harmonic Plus Noise Model in Concatenative Speech Synthesis", IEEE Trans. SAP 9(1), 2001: https://ee.columbia.edu/~dpwe/classes/e6820-2007-05/papers/Styl01-hnm.pdf (search summary)
- Babacan, Drugman, Raitio, Erro, Dutoit, "Parametric Representation for Singing Voice Synthesis: a Comparative Evaluation", 2020: https://arxiv.org/abs/2006.04142 (abstract)
- Morrison, Jin, Bryan, Caceres, Pardo, "Neural Pitch-Shifting and Time-Stretching with Controllable LPCNet", 2021: https://arxiv.org/abs/2110.02360
- Morrison et al., "Fine-Grained and Interpretable Neural Speech Editing", 2024: https://arxiv.org/abs/2407.05471
- "Self-Supervised Restoration of Singing Voice Degraded by Pitch Shifting Using Shallow Diffusion", 2026: https://arxiv.org/abs/2601.10345
- Hai, Elhilali, "Diff-Pitcher", WASPAA 2023 (search summary): https://engineering.jhu.edu/lcap/data/uploads/pdfs/waspaa2023_hai.pdf
- Nieradzik, "SwiftF0: Fast and Accurate Monophonic Pitch Detection", 2025 (search summary): https://arxiv.org/abs/2508.18440

Libraries and hosts
- Rubber Band Library 4.0.0 and its API documentation: https://breakfastquay.com/rubberband/ , https://breakfastquay.com/rubberband/code-doc/classRubberBand_1_1RubberBandStretcher.html
- Signalsmith Stretch (README and tags): https://github.com/Signalsmith-Audio/signalsmith-stretch
- WORLD: https://github.com/mmorise/World , https://www.isc.meiji.ac.jp/~mmorise/world/english/download.html (search summaries)
- Praat licence: https://www.fon.hum.uva.nl/praat/manual/License.html (search summary)
- ARA SDK: https://github.com/Celemony/ARA_SDK
- Ardour and ARA: https://discourse.ardour.org/t/ara-plugins-support/112431 ; release notes https://ardour.org/whatsnew.html (search summary)
- Audacity and ARA, feature request (search summary): https://forum.audacityteam.org/t/request-add-ara-support-in-audicity-for-in-app-melodyne-editing/65641

Our own earlier tests (2026-12-13): the survey, section 6.

