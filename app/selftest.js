// The app tried by itself, in the real window (POPTUNE_SELFTEST): a synthetic voice goes through everything that
// depends on the system: the sound file, the folders, the core, the player, the export.
(async () => {
  const log = [];
  const call = (c, a, o) => window.__TAURI__.core.invoke(c, a, o);
  const wait = async (f, what, s = 60) => {
    for (let i = 0; i < s * 20; i++) {
      if (await f()) return;
      await new Promise((r) => setTimeout(r, 50));
    }
    throw new Error("too long: " + what);
  };
  const check = (what, ok, more = "") => {
    log.push(`${ok ? "ok  " : "FAIL"} ${what} ${more}`);
    if (!ok) throw new Error(what);
  };
  const errors = [];
  addEventListener("error", (e) => errors.push(e.message));
  addEventListener("unhandledrejection", (e) => errors.push(String(e.reason)));
  try {
    log.push(navigator.userAgent);
    await wait(() => window.poptune?.ed.disk, "the page");
    const ed = window.poptune.ed;
    check("secure page", isSecureContext, location.href);
    // two notes with harmonics, 48 kHz, 16 bits
    const R = 48000, N = 3 * R, b = new DataView(new ArrayBuffer(44 + 2 * N));
    [..."RIFF"].forEach((c, i) => b.setUint8(i, c.charCodeAt(0)));
    b.setUint32(4, 36 + 2 * N, true);
    [..."WAVEfmt "].forEach((c, i) => b.setUint8(8 + i, c.charCodeAt(0)));
    b.setUint32(16, 16, true); b.setUint16(20, 1, true); b.setUint16(22, 1, true); b.setUint32(24, R, true);
    b.setUint32(28, 2 * R, true); b.setUint16(32, 2, true); b.setUint16(34, 16, true);
    [..."data"].forEach((c, i) => b.setUint8(36 + i, c.charCodeAt(0)));
    b.setUint32(40, 2 * N, true);
    for (const [s, l, m] of [[0.4, 0.8, 60.3], [1.6, 0.9, 62.2]])
      for (let i = 0; i < l * R; i++) {
        const f = 440 * 2 ** ((m - 69) / 12), g = Math.min(1, i / 500, (l * R - i) / 500);
        let v = 0;
        for (let h = 1; h < 12; h++) v += Math.cos((2 * Math.PI * h * f * i) / R) / h;
        b.setInt16(44 + 2 * (Math.round(s * R) + i), 5000 * g * v, true);
      }
    await ed.create(new File([b.buffer], "essai é.wav"));
    check("a sound opened, its notes found", ed.project?.notes.length === 2, ed.error || `${ed.project?.notes.length} notes`);
    const id = ed.notes()[0].id;
    await ed.edit({ op: "transpose", ids: [id], by: 2 });
    await ed.edit({ op: "move", ids: [id], by: 4800, around: true });
    await wait(() => ed.left <= 0, "the rendering");
    check("a note corrected and moved", ed.notes()[0].semi === 2 && ed.notes()[0].start - ed.notes()[0].srcStart === 4800);
    ed.play();
    await wait(() => ed.playhead > 0.5 * R, "the playback", 15).then(() => check("the sound plays", true), (e) => log.push("no playback here (no sound card?): " + e.message + ` ctx=${ed.player.ctx?.state} rate=${ed.player.ctx?.sampleRate}`));
    if (ed.playing) ed.play();
    await ed.renderFile();
    check("the WAV exported", !ed.error, ed.error);
    await ed.close();
    const l = await call("list");
    check("the project is in its folder", l.length === 1 && l[0].name === "essai é", JSON.stringify(l));
    await ed.open("essai é");
    check("the project opened again", ed.notes()[0]?.semi === 2, ed.error);
    let refused = 0;
    for (const [name, part] of [["../x", "project.json"], ["x", "../../y"], ["x/y", "project.json"], ["a\\b", "project.json"]])
      await call("get", { name, part }).catch((e) => (refused += e === "bad name"));
    check("no path outside the folder", refused === 4);
    ed.select([id]);
    check("no error in the page", errors.length === 0, errors.join(" | "));
    await call("tried", { ok: true, text: log.join("\n") });
  } catch (e) {
    await call("tried", { ok: false, text: [...log, String(e?.stack ?? e), ...errors].join("\n") });
  }
})();
