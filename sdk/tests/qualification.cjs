// Corpus v1. Resolve all page traffic in process. Never print page content or API values.
const { chromium } = require("playwright-core");
const os = require("node:os");
const assert = require("node:assert/strict");
const modes = JSON.parse(process.env.CORPUS);
const html = `<!doctype html><title>Store</title>
  <button onclick="this.textContent='Added'">Add to cart</button>
  <label>Notes<textarea></textarea></label>
  <label>Account<input autocomplete="off"></label>
  <a>Product</a><a>Pay</a><a>Authenticate</a>`;

async function run(name, executablePath, rules, control) {
  assert(executablePath);
  const browser = await chromium.launch({ executablePath, headless: true });
  try {
    if (name === "reference") assert.notEqual(browser.version(), control);
    if (name === "on") assert.equal(browser.version(), control);
    const page = await browser.newPage({serviceWorkers: "block"});
    page.setDefaultTimeout(5000);
    let delivered = 0, intercepted = 0;
    await page.route("**/*", route => {
      const url = route.request().url();
      if (url === "https://tracking.test/pixel") {
        intercepted++;
        if (rules.blocked) return route.abort();
        delivered++;
        return route.fulfill({body: "pixel", headers: {"access-control-allow-origin":"*"}});
      }
      if (url === "https://shop.test/" || rules.links.includes(url))
        return route.fulfill({body: html, contentType: "text/html"});
      return route.abort();
    });
    await page.goto("https://shop.test/");
    const attempts = await page.evaluate(async links => {
      document.querySelectorAll("a").forEach((a,i) => a.href = links[i]);
      const cache = await caches.open("corpus-v1");
      if (await cache.match("/item")) return false;
      await cache.put("/item",new Response("warm"));
      const hit = await cache.match("/item");
      const audio = new OfflineAudioContext(1, 1024, 44100);
      const tone = audio.createOscillator();
      tone.connect(audio.destination);
      tone.start();
      const rendered = await audio.startRendering();
      const canvas = document.createElement("canvas").getContext("2d");
      canvas.fillRect(0,0,10,10);
      const read = () => canvas.getImageData(0,0,10,10).data;
      const first = read(), second = read();
      const fetched = await fetch("https://tracking.test/pixel").then(r=>r.ok,()=>false);
      return [await hit.text()==="warm", rendered.getChannelData(0).some(v=>v!==0),
              first.every((v,i)=>v===second[i]), fetched];
    },rules.links);
    const on = name === "on";
    assert.equal(intercepted,1);
    assert.equal(rules.blocked,on);
    assert.deepEqual(attempts,[true,true,true,!on]);
    assert.equal(delivered, on ? 0 : 1);
    await page.keyboard.press("Tab");
    assert(await page.getByRole("button",{name:"Add to cart"}).evaluate(el => document.activeElement===el));
    await page.keyboard.press("Enter");
    await page.getByRole("button",{name:"Added"}).waitFor();
    await page.getByLabel("Notes").fill("draft");
    assert.equal(await page.getByLabel("Notes").inputValue(),"draft");
    const expected = [on ? "https://item.test/?id=2" : "https://item.test/?id=2&gclid=a",
      "https://bank.test/checkout?gclid=a","https://identity.test/oauth?state=2&gclid=a"];
    for (const [i,url] of expected.entries()) {
      await page.getByRole("link").nth(i).click();
      await page.waitForURL(url);
      await page.getByLabel("Account").fill("fixture");
      assert.equal(await page.getByLabel("Account").inputValue(),"fixture");
      await page.goBack();
      await page.evaluate(links => document.querySelectorAll("a").forEach((a,i)=>a.href=links[i]),rules.links);
    }
    console.log(JSON.stringify({corpus:1,name,engine:browser.version(),arch:os.arch(),
      ramGiB:Math.round(os.totalmem()/2**30),delivered,passed:true}));
    return browser.version();
  } finally { await browser.close(); }
}
(async()=>{
  const shell=process.env.CHROMIUM_HEADLESS_SHELL;
  const control = await run("off",shell,modes[0]);
  await run("on",shell,modes[1],control);
  await run("reference",process.env.REFERENCE_CHROMIUM,modes[2],control);
})().catch(e=>{console.error(e.message.split("\n")[0]);process.exitCode=1;});
