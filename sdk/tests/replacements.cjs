// Only intercepted synthetic origins. No service workers, credentials or live hosts.
const assert = require("node:assert/strict");
const { chromium } = require("playwright-core");
const [script, style, integrity, revoked] = JSON.parse(process.env.LORICA_FIXTURE);
const audio = Buffer.alloc(1644, 128);
audio.write("RIFF"); audio.writeUInt32LE(1636, 4); audio.write("WAVEfmt ", 8);
audio.writeUInt32LE(16, 16); audio.writeUInt16LE(1, 20); audio.writeUInt16LE(1, 22);
audio.writeUInt32LE(8000, 24); audio.writeUInt32LE(8000, 28);
audio.writeUInt16LE(1, 32); audio.writeUInt16LE(8, 34);
audio.write("data", 36); audio.writeUInt32LE(1600, 40);

(async () => {
  const b = await chromium.launch({executablePath: process.env.CHROMIUM_HEADLESS_SHELL});
  try {
    const page = await b.newPage({serviceWorkers:"block"});
    const unexpected = [];
    let response = script, attempts = 0;
    await page.route("**/*", async route => {
      const url = route.request().url();
      if (url === "https://news.test/") return route.fulfill({contentType:"text/html",
        body:'<button onclick="location.href=\'/signin\'">Sign in</button><audio src="/tone.wav" muted></audio>'});
      if (url === "https://news.test/tone.wav") return route.fulfill({contentType:"audio/wav",body:audio});
      if (url === "https://news.test/signin") return route.fulfill({contentType:"text/html",body:"Signed in"});
      if (url === "https://ads.test/metrics.js" || url === "https://ads.test/slot.css") {
        attempts++;
        const entry = url.endsWith(".css") ? style : response;
        return entry ? route.fulfill({contentType:entry[0],body:entry[1],headers:{"Cache-Control":"no-store","X-Content-Type-Options":"nosniff"}}) : route.abort();
      }
      unexpected.push(url); return route.abort();
    });
    await page.goto("https://news.test/");
    const load = sri => page.evaluate(sri => new Promise(resolve => {
      const tag = document.createElement("script");
      tag.src = "https://ads.test/metrics.js";
      if (sri) tag.integrity = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
      tag.onload = () => resolve(true); tag.onerror = () => resolve(false);
      document.head.append(tag);
    }), sri);
    assert.equal(await load(false), true);
    await page.addStyleTag({url:"https://ads.test/slot.css"});
    response = integrity; assert.equal(await load(true), false);
    response = revoked; assert.equal(await load(false), false);
    assert.equal(attempts, 4);
    await page.evaluate(async () => {
      const player = document.querySelector("audio");
      await player.play();
      await new Promise((resolve,reject) => {
        player.onended = resolve;
        setTimeout(() => reject(Error("playback stalled")),3000);
      });
    });
    await page.getByText("Sign in").click();
    await page.getByText("Signed in").waitFor();
    assert.deepEqual(unexpected, []);
    console.log("Local replacement, rollback, media and sign-in checks passed", b.version());
  } finally { await b.close(); }
})().catch(e => { console.error(e); process.exitCode = 1; });
