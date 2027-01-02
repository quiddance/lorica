// Run only in an isolated synthetic fixture. Compare outputs in memory.
// Report pass/fail and capability availability, never identity or samples.
async function loricaGpuProbe(enabled, scoped, restore) {
  const check = (ok, stage) => { if (!ok) throw Error(stage); };
  if (!scoped) {
    // Use a trustworthy origin such as loopback for the WebGPU probe.
    const adapter = await navigator.gpu?.requestAdapter();
    if (!adapter) return "unavailable";
    const device = await adapter.requestDevice();
    try {
      for (const key of ["vendor", "architecture", "description", "device"]) {
        check(device.adapterInfo[key] === adapter.info[key], "adapter-match");
        check(!enabled || !adapter.info[key], "adapter-disclosure");
      }
      check(device.limits.maxBufferSize <= adapter.limits.maxBufferSize, "limits");
      check([...device.features].every(feature => adapter.features.has(feature)), "features");
      const buffer = device.createBuffer({
        size: 16, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST
      });
      const input = new Uint32Array([0, 0x12345678, 0xabcdef01, 0xffffffff]);
      device.queue.writeBuffer(buffer, 0, input);
      await buffer.mapAsync(GPUMapMode.READ);
      const data = new Uint32Array(buffer.getMappedRange());
      check(input.every((v,i) => v === data[i]), "gpu-buffer");
      buffer.unmap();
      buffer.destroy();
    } finally {
      device.destroy();
    }
    return "available";
  }

  const results = [];
  for (const name of ["webgl", "webgl2"]) {
    const canvas = new OffscreenCanvas(2, 2);
    const gl = canvas.getContext(name, {antialias:false, preserveDrawingBuffer:true});
    check(gl && gl.getParameter(gl.MAX_TEXTURE_SIZE) >= 2, "webgl-limit");
    const draw = () => {
      gl.disable(gl.DITHER);
      gl.enable(gl.SCISSOR_TEST);
      for (let i = 0; i < 2; ++i) {
        gl.scissor(i, 0, 1, 2);
        gl.clearColor(57/255, 103/255, (1+i)/255, 1);
        gl.clear(gl.COLOR_BUFFER_BIT);
      }
      const data = new Uint8Array(16);
      gl.readPixels(0, 0, 2, 2, gl.RGBA, gl.UNSIGNED_BYTE, data);
      const expected = [57,103,1,255,57,103,2,255];
      check(data.every((v,i) => v === expected[i%8] ||
        (enabled && i%4 === 2 && (v === 1 || v === 2))), "webgl-range");
      check((data[2] === data[6]) === enabled, "webgl-toggle");
      check(data.slice(0,8).every((v,i) => v === data[i+8]), "webgl-repeat");
      if (name === "webgl2") {
        gl.pixelStorei(gl.PACK_ROW_LENGTH, 3);
        gl.pixelStorei(gl.PACK_SKIP_ROWS, 1);
        gl.pixelStorei(gl.PACK_SKIP_PIXELS, 1);
        gl.pixelStorei(gl.PACK_ALIGNMENT, 8);
        const packed = new Uint8Array(51).fill(77);
        gl.readPixels(0, 0, 2, 2, gl.RGBA, gl.UNSIGNED_BYTE, packed, 3);
        const target = new Uint8Array(51).fill(77);
        target.set(data.slice(0,8),23);
        target.set(data.slice(8),39);
        check(packed.every((v,i) => v === target[i]), "webgl-pack");
        gl.pixelStorei(gl.PACK_ROW_LENGTH, 0);
        gl.pixelStorei(gl.PACK_SKIP_ROWS, 0);
        gl.pixelStorei(gl.PACK_SKIP_PIXELS, 0);
        gl.pixelStorei(gl.PACK_ALIGNMENT, 4);
      }
      check(gl.getError() === gl.NO_ERROR, "webgl-error");
      return data.join();
    };
    const before = draw();
    if (restore) {
      const loss = gl.getExtension("WEBGL_lose_context");
      check(loss, "webgl-loss");
      await new Promise(resolve => {
        canvas.addEventListener("webglcontextlost", event => {
          event.preventDefault();
          setTimeout(() => loss.restoreContext(), 30);
        }, {once:true});
        canvas.addEventListener("webglcontextrestored", resolve, {once:true});
        loss.loseContext();
      });
      check(draw() === before, "webgl-restore");
    }
    if (name === "webgl2" && gl.drawingBufferStorage &&
        (gl.getExtension("EXT_color_buffer_float") ||
         gl.getExtension("EXT_color_buffer_half_float"))) {
      gl.drawingBufferStorage(gl.RGBA16F, 2, 2);
      check(gl.getError() === gl.NO_ERROR, "webgl-storage");
      const sentinel = new Uint8Array([57,103,1,255,57,103,2,255]);
      const data = sentinel.slice();
      gl.readPixels(0, 0, 2, 1, gl.RGBA, gl.UNSIGNED_BYTE, data);
      // An implementation may support the format. If it rejects the read,
      // neither the GL error nor existing bytes may be consumed or changed.
      const error = gl.getError();
      if (error !== gl.NO_ERROR)
        check(data.every((v,i) => v === sentinel[i]), "webgl-failure");
      else
        check(data.every(v => v === 0), "webgl-storage-clear");
    }
    results.push(before);
    gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
  check(results[0] === results[1], "webgl-versions");
  return results[0];
}

async function loricaAudioProbe(enabled) {
  const check = (ok, stage) => { if (!ok) throw Error(stage); };
  const rate = 48000, length = 8192;
  const context = new OfflineAudioContext(1, length, rate);
  const input = context.createBuffer(1, length, rate);
  const tone = Float32Array.from({length}, (_,i) => 0.5 * Math.sin(i * 440 * 2 * Math.PI / rate));
  input.copyToChannel(tone, 0);
  const source = context.createBufferSource();
  source.buffer = input;
  const analyser = context.createAnalyser();
  analyser.fftSize = 512;
  analyser.smoothingTimeConstant = 0;
  source.connect(analyser).connect(context.destination);
  source.start();
  const paused = context.suspend(4096/rate);
  const event = new Promise(resolve => {
    context.oncomplete = e => resolve(e.renderedBuffer);
  });
  const pending = context.startRendering();
  await paused;
  const signatures = [];
  for (const kind of ["TimeDomain", "Frequency"]) {
    const count = kind === "Frequency" ? analyser.frequencyBinCount : analyser.fftSize;
    for (const [format, Type] of [["Float", Float32Array], ["Byte", Uint8Array]]) {
      const read = n => {
        const out = new Type(n).fill(19);
        analyser["get"+format+kind+"Data"](out);
        return out;
      };
      const full = read(count+4), part = read(73);
      check(part.every((v,i) => v === full[i]), "analyser-overlap");
      check(full.slice(count).every(v => v === 19), "analyser-tail");
      const values = full.slice(0,count);
      check(values.some(v => v !== values[0]), "analyser-signal");
      if (kind === "TimeDomain") {
        const expected = tone.slice(4096-count,4096);
        if (format === "Byte") {
          for (let i=0; i<count; ++i)
            expected[i] = Math.floor(Math.fround(1+expected[i]) * 128);
        }
        check(values.some((v,i) => v !== expected[i]) === enabled, "analyser-toggle");
        const tolerance = format === "Float" ? 0.000001 : 1;
        check(values.every((v,i) => Math.abs(v-expected[i]) <= tolerance), "analyser-bound");
      }
      if (enabled && format === "Float") {
        check(values.every(v => !Number.isFinite(v) || v === 0 || Math.abs(v) === 1 ||
          (new Uint32Array(new Float32Array([v]).buffer)[0] & 7) === 4), "analyser-rounding");
      }
      signatures.push(values.join());
    }
  }
  await context.resume();
  const output = await pending;
  check(await event === output, "audio-event");
  const channel = output.getChannelData(0);
  check(channel.some((v,i) => v !== tone[i]) === enabled, "audio-toggle");
  check(channel.every((v,i) => Math.abs(v-tone[i]) <= 0.000001), "audio-bound");
  check(input.getChannelData(0).every((v,i) => v === tone[i]), "audio-source");
  const copy = new Float32Array(271);
  output.copyFromChannel(copy, 0, 101);
  check(copy.every((v,i) => v === channel[i+101]), "audio-overlap");
  signatures.push(copy.join());
  // Editor writes must remain exact, even after repeated channel reads.
  output.copyToChannel(tone.subarray(0,73), 0, 101);
  output.copyFromChannel(copy, 0, 101);
  check(copy.slice(0,73).every((v,i) => v === tone[i]), "audio-editor");
  // A muted second speaker and silent output. No microphone or speakers.
  const mix = new OfflineAudioContext(2, 1024, rate);
  const muted = mix.createGain();
  muted.gain.value = 0;
  muted.connect(mix.destination);
  for (let i=0; i<2; ++i) {
    const speaker = mix.createBufferSource();
    speaker.buffer = input;
    speaker.connect(muted);
    speaker.start();
  }
  const silent = await mix.startRendering();
  for (let c=0; c<2; ++c)
    check(silent.getChannelData(c).every(v => v === 0), "audio-mute");
  return signatures.join("|");
}

async function loricaCheckMedia(enabled, scoped, restore) {
  const local = await loricaGpuProbe(enabled, scoped, restore);
  const code = "(" + loricaGpuProbe + ")(" + enabled + "," + scoped +
    ",false).then(value=>postMessage(value),()=>postMessage(null))";
  const url = URL.createObjectURL(new Blob([code], {type:"text/javascript"}));
  const worker = new Worker(url);
  try {
    const result = await new Promise((resolve, reject) => {
      worker.onmessage = event => resolve(event.data);
      worker.onerror = () => reject(Error("gpu-worker"));
    });
    if (local !== result) throw Error("gpu-worker");
  } finally {
    worker.terminate();
    URL.revokeObjectURL(url);
  }
  return scoped ? local + "|" + await loricaAudioProbe(enabled) : local;
}
