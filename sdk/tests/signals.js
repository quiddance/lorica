// Synthetic local-server fixture. No permission prompts, physical capture,
// speech playback, device names, language lists or font metrics in reports.
async function loricaSignalsContext(enabled, echoURL) {
  const require = (value, stage) => { if (!value) throw Error(stage); };
  const response = await fetch(echoURL, {cache:"no-store"});
  const echo = await response.json();
  const primary = navigator.language;
  require(response.redirected && primary === navigator.languages[0], "redirect");
  require(echo.first.toLowerCase() === primary.toLowerCase(), "header");
  if (enabled) {
    require(echo.single && navigator.languages.length === 1, "languages");
    require([1,2,4,8].includes(navigator.hardwareConcurrency), "cpu");
    require(navigator.deviceMemory === undefined || navigator.deviceMemory <= 8, "memory");
  }
  if (echo.memory !== null && navigator.deviceMemory !== undefined)
    require(Number(echo.memory) === navigator.deviceMemory, "hint");
  const formatter = new Intl.DateTimeFormat();
  require(formatter.format(new Date(0)).length > 0, "date");
  require(new Intl.NumberFormat("de-DE").format(1.5).includes(","), "number");
  require(new Intl.DateTimeFormat("ar-EG").resolvedOptions().locale.startsWith("ar"), "rtl");

  const ctx = new OffscreenCanvas(200, 100).getContext("2d");
  const width = family => {
    ctx.font = "24px " + family;
    return ctx.measureText("MWil 12345").width;
  };
  if (enabled) require(width('"Papyrus", monospace') === width("monospace"), "metrics");
  for (const text of ["العربية", "ქართული", "中文", "हिन्दी", "🎨"]) {
    ctx.font = "24px sans-serif";
    require(ctx.measureText(text).width > 0, "shaping");
  }
  return {
    signals: [primary, formatter.resolvedOptions().locale,
              navigator.hardwareConcurrency, navigator.deviceMemory].join("|"),
    hint: echo.memory !== null && navigator.deviceMemory !== undefined
  };
}

async function loricaCheckSignals(enabled, initial, fakeCapture = false) {
  try {
    return await runSignalChecks(enabled, initial, fakeCapture);
  } catch (error) {
    // Only fixed stage numbers leave the page, even for engine errors.
    const stages = ["redirect", "header", "languages", "cpu", "memory", "hint",
      "date", "number", "rtl", "metrics", "shaping", "initial", "initial-list",
      "worker", "depth", "geometry", "screen", "dpr", "css", "zoom", "local",
      "webfont", "pregrant", "inventory", "voices", "capture", "labels", "switch"];
    await fetch("/lorica-signals-error-" + (1 + stages.indexOf(error.message)));
    throw Error("signals");
  }
}

async function runSignalChecks(enabled, initial, fakeCapture) {
  const require = (value, stage) => { if (!value) throw Error(stage); };
  const echoURL = new URL("/lorica-signals-redirect", location).href;
  require(initial.first.toLowerCase() === navigator.language.toLowerCase(), "initial");
  require(!enabled || initial.single, "initial-list");
  if (initial.memory !== null && navigator.deviceMemory !== undefined)
    require(Number(initial.memory) === navigator.deviceMemory, "hint");
  const local = await loricaSignalsContext(enabled, echoURL);
  const code = "(" + loricaSignalsContext + ")(" + enabled + "," + JSON.stringify(echoURL) +
    ").then(value=>postMessage(value),()=>postMessage(null))";
  const url = URL.createObjectURL(new Blob([code], {type:"text/javascript"}));
  const worker = new Worker(url);
  try {
    const result = await new Promise((resolve, reject) => {
      worker.onmessage = e => resolve(e.data);
      worker.onerror = () => reject(Error("worker"));
    });
    require(result && result.signals === local.signals, "worker");
    local.hint ||= result.hint;
  } finally {
    worker.terminate();
    URL.revokeObjectURL(url);
  }
  if (enabled) {
    if (matchMedia("(color)").matches)
      require(screen.colorDepth === 24 && screen.pixelDepth === 24 &&
        matchMedia("(color: 8)").matches, "depth");
    require(screen.availTop === 0 && screen.availLeft === 0 &&
      screen.availWidth === screen.width && screen.availHeight === screen.height, "geometry");
  }
  require(matchMedia("(device-width: " + screen.width + "px)").matches, "screen");
  require(matchMedia("(resolution: " + devicePixelRatio + "dppx)").matches, "dpr");

  const editor = document.createElement("div");
  editor.contentEditable = "true";
  editor.dir = "rtl";
  editor.style.cssText = "display:inline-block;white-space:nowrap;font:24px monospace";
  editor.textContent = "مرحبا გამარჯობა 漢字 🎨 MWii";
  document.body.append(editor);
  const fallback = editor.getBoundingClientRect().width;
  editor.style.fontFamily = '"Papyrus", monospace';
  const width = editor.getBoundingClientRect().width;
  if (enabled) require(width === fallback, "css");
  editor.style.zoom = "150%";
  require(editor.getBoundingClientRect().width > width, "zoom");
  editor.remove();

  const face = new FontFace("SyntheticLocal", 'local("Papyrus")');
  const resolved = await face.load().then(() => true, () => false);
  if (enabled) require(!resolved, "local");
  // Even a name that is hidden locally may be used for a web font.
  const web = new FontFace("Papyrus", 'url("/lorica-signals-square.ttf")');
  await web.load();
  document.fonts.add(web);
  try {
    const ctx = document.createElement("canvas").getContext("2d");
    ctx.font = '50px "Papyrus"';
    require(document.fonts.check(ctx.font, "A") &&
      Math.abs(ctx.measureText(String.fromCodePoint(65, 0xE000)).width - 80) < 1, "webfont");
  } finally {
    document.fonts.delete(web);
  }
  let speech = "skip";
  if (isSecureContext && self === top) {
    if (fakeCapture) {
      require(location.hostname === "127.0.0.1", "capture");
      await loricaSyntheticCapture(require);
    } else {
      const devices = await navigator.mediaDevices.enumerateDevices();
      require(devices.every(d => !d.label && !d.groupId && !d.deviceId), "pregrant");
      if (enabled) require(devices.length === 0, "inventory");
    }
    if (!speechSynthesis.getVoices().length) {
      await new Promise(resolve => {
        const done = () => {
          speechSynthesis.removeEventListener("voiceschanged", done);
          clearTimeout(timer);
          resolve();
        };
        const timer = setTimeout(done, 400);
        speechSynthesis.addEventListener("voiceschanged", done);
      });
    }
    const voices = speechSynthesis.getVoices();
    speech = voices.length ? "voices" : "unavailable";
    if (enabled) require(voices.every(v => v.default) && voices.length <= 1, "voices");
  }
  return [resolved ? "local" : "hidden", speech,
          local.hint || (initial.memory !== null && navigator.deviceMemory !== undefined)
            ? "hint" : "nohint"].join("-");
}

// Run only with a disposable profile, synthetic devices and a fake grant.
// Never attach streams to a player, collect samples or report identifiers.
async function loricaSyntheticCapture(require) {
  const media = navigator.mediaDevices;
  const first = await media.getUserMedia({video:true, audio:true});
  try {
    const devices = await media.enumerateDevices();
    const cameras = devices.filter(d => d.kind === "videoinput");
    const mics = devices.filter(d => d.kind === "audioinput");
    require(cameras.length >= 2 && mics.length > 0, "capture");
    require([...cameras, ...mics].every(d => d.deviceId && d.groupId && d.label), "labels");
    const current = first.getVideoTracks()[0].getSettings().deviceId;
    const next = cameras.find(d => d.deviceId !== current);
    const mic = mics[mics.length - 1];
    const second = await media.getUserMedia({
      video: {deviceId:{exact:next.deviceId}}, audio: {deviceId:{exact:mic.deviceId}}
    });
    try {
      require(second.getVideoTracks()[0].getSettings().deviceId === next.deviceId, "switch");
      require(second.getAudioTracks()[0].getSettings().deviceId === mic.deviceId, "switch");
    } finally {
      second.getTracks().forEach(t => t.stop());
    }
  } finally {
    first.getTracks().forEach(t => t.stop());
  }
}
