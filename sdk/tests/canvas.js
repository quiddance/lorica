// Synthetic fixture only. Compare pixels in memory and never report a pattern.
async function loricaCanvasProbe(canvas, enabled) {
  canvas.width = 128;
  canvas.height = 4;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  const input = ctx.createImageData(128, 4);
  for (let i = 0; i < input.data.length; i += 4) {
    input.data.set([57, 103, 1 + (i / 4) % 128, 255], i);
  }
  const ensure = (ok, stage) => { if (!ok) throw Error(stage); };
  const exportPng = async () => {
    const blob = canvas.convertToBlob ? await canvas.convertToBlob() :
      await new Promise(resolve => canvas.toBlob(resolve));
    return new Uint8Array(await blob.arrayBuffer());
  };
  const equal = (a, b) => a.length === b.length && a.every((v,i) => v === b[i]);
  ctx.putImageData(input, 0, 0);
  const full = ctx.getImageData(0, 0, 128, 4);
  const read = full.data;
  ensure(equal(input.data, read) !== enabled, "toggle");
  ensure(read.every((v,i) => Math.abs(v - input.data[i]) <= (i % 4 === 2 ? 1 : 0)), "fidelity");
  ensure(equal(ctx.getImageData(11, 1, 48, 1).data, read.slice(44, 236)), "crop");
  ensure(ctx.getImageData(-1, -1, 1, 1).data.every(v => !v), "padding");
  ensure(equal(read, ctx.getImageData(0, 0, 128, 4).data), "repeat");
  for (const pixelFormat of ["rgba-float16", "rgba-float32"]) {
    const image = ctx.getImageData(0, 0, 128, 4, {pixelFormat});
    ensure(image.pixelFormat === pixelFormat, "format");
    ensure(image.data.every((v,i) => Math.round(v * 255) === read[i]), pixelFormat);
  }
  const url = canvas.toDataURL?.();
  const blob = exportPng();
  ctx.clearRect(0, 0, 128, 4);
  ctx.putImageData(full, 0, 0);
  ensure(equal(await blob, await exportPng()), "blob");
  ensure(url === canvas.toDataURL?.(), "url");
  ensure(equal(read, ctx.getImageData(0, 0, 128, 4).data), "redraw");
  input.data.set([57, 103, 129, 127]);
  ctx.putImageData(input, 0, 0);
  const translucent = ctx.getImageData(0, 0, 1, 1);
  for (let i=0; i<5; ++i) {
    ctx.putImageData(translucent, 0, 0);
    ensure(equal(translucent.data, ctx.getImageData(0, 0, 1, 1).data), "alpha");
  }
  return Array.from(read.slice(0, 512)).join();
}

async function loricaCheckCanvas(enabled) {
  const result = await loricaCanvasProbe(document.createElement("canvas"), enabled);
  const offscreen = await loricaCanvasProbe(new OffscreenCanvas(1, 1), enabled);
  if (result !== offscreen) throw Error("offscreen");
  const script = `(${loricaCanvasProbe})(new OffscreenCanvas(1,1), ${enabled})
    .then(r => postMessage({result:r}), e => postMessage({error:e.message}));`;
  const uri = URL.createObjectURL(new Blob([script], {type:"text/javascript"}));
  const worker = new Worker(uri);
  try {
    const data = await new Promise((resolve, reject) => {
      worker.onmessage = event => resolve(event.data);
      worker.onerror = () => reject(Error("worker"));
    });
    if (data.result !== result) throw Error("worker-" + (data.error || "scope"));
  } finally {
    worker.terminate();
    URL.revokeObjectURL(uri);
  }
  return result;
}

// Provide a cross-origin, non-CORS image from the local test server.
async function loricaCanvasTaint(url) {
  const image = new Image();
  image.src = url;
  await image.decode();
  for (const canvas of [document.createElement("canvas"), new OffscreenCanvas(2, 2)]) {
    const ctx = canvas.getContext("2d");
    ctx.drawImage(image, 0, 0);
    const reads = [() => ctx.getImageData(0, 0, 1, 1)];
    if (canvas.convertToBlob) {
      reads.push(() => canvas.convertToBlob());
    } else {
      reads.push(() => canvas.toDataURL(), () => canvas.toBlob(() => {}));
    }
    for (const read of reads) {
      try {
        await read();
      } catch (error) {
        if (error.name === "SecurityError") continue;
        throw error;
      }
      throw Error("taint");
    }
  }
}

// Exercise the same read/write boundary used by photo adjustments, canvas
// charts and pen tools. Check errors without retaining any image data.
async function loricaCanvasWorkloads() {
  const canvas = document.createElement("canvas");
  canvas.width = 2048;
  canvas.height = 1024;
  const ctx = canvas.getContext("2d", {willReadFrequently:true});
  const gradient = ctx.createLinearGradient(0, 0, canvas.width, canvas.height);
  gradient.addColorStop(0, "#121e47");
  gradient.addColorStop(1, "#ffb858");
  ctx.fillStyle = gradient;
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  const photo = ctx.getImageData(0, 0, canvas.width, canvas.height);
  for (let i=0; i<photo.data.length; i+=4) photo.data[i] = 255 - photo.data[i];
  ctx.putImageData(photo, 0, 0);
  const edited = ctx.getImageData(0, 0, canvas.width, canvas.height);
  for (let i=0; i<photo.data.length; ++i) {
    if (Math.abs(edited.data[i] - photo.data[i]) > 1) throw Error("editor");
  }
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  ctx.fillStyle = "#198ae0";
  for (let bar=0; bar<24; ++bar) ctx.fillRect(20*bar, 0, 12, 4*(bar+1));
  ctx.lineWidth = 3;
  ctx.beginPath();
  ctx.moveTo(16, 218);
  ctx.bezierCurveTo(44, 88, 120, 444, 202, 198);
  ctx.stroke();
  const chart = ctx.getImageData(0, 0, 480, 96);
  if (chart.data[3] !== 255 || chart.data[4*18+3] !== 0) throw Error("chart");
  const pen = ctx.getImageData(0, 100, 224, 300);
  if (!pen.data.some((v,i) => i%4 === 3 && v > 0 && v < 255)) throw Error("pen");
  const blob = await new Promise(resolve => canvas.toBlob(resolve));
  if (!blob || !blob.size) throw Error("large-export");
}
