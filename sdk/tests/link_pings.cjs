// Optional offscreen Chromium check. No external traffic or saved profile.
const assert = require("node:assert/strict");
const { chromium } = require("playwright-core");
const [install, areaOnly, both, stop] = JSON.parse(process.env.LORICA_FIXTURE);
const origin = "https://news.test";
const pageHTML = `<!doctype html>
  <meta http-equiv="Content-Security-Policy" content="script-src 'none'; object-src 'none'">
  <div id="__loricaLinkPingsV1"></div>
  <a id="link" href="#landed" ping="/audit"><span>Open article</span></a>
  <img width="60" height="40" usemap="#map" alt="map"
    src="data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==">
  <map name="map"><area shape="default" href="#landed" ping="/audit"></map>
  <iframe src="/child"></iframe>`;

async function test(browser) {
  const page = await browser.newPage({ serviceWorkers: "block" });
  const requests = [];
  await page.route("**/*", async route => {
    const request = route.request();
    const url = new URL(request.url());
    if (url.origin !== origin) return route.abort();
    if (url.pathname === "/audit") {
      requests.push([request.method(), request.postData()]);
      return route.fulfill({ status: 204 });
    }
    await route.fulfill({
      contentType: "text/html",
      body: url.pathname === "/child" ? "<p>Child</p>" : pageHTML,
    });
  });
  await page.goto(origin);
  const client = await page.context().newCDPSession(page);
  async function bind(frameId) {
    const { executionContextId } = await client.send("Page.createIsolatedWorld", {
      frameId, worldName: "lorica-fixture",
    });
    return async expression => {
      const result = await client.send("Runtime.evaluate", {
        expression, contextId: executionContextId, returnByValue: true,
      });
      assert.equal(result.exceptionDetails, undefined);
      return result.result.value;
    };
  }
  const { frameTree } = await client.send("Page.getFrameTree");
  const run = await bind(frameTree.frame.id);
  const child = await bind(frameTree.childFrames[0].frame.id);
  const active = "!!globalThis[Symbol.for('lorica.link-pings.v1')]";
  await child(install);
  assert.equal(await child(active), false);

  async function click(expected, area = false) {
    requests.length = 0;
    await page.evaluate(() => history.replaceState(null, "", "/"));
    if (area) await page.locator("img").click();
    else await page.locator("#link span").click();
    await page.waitForURL(origin + "/#landed");
    await page.waitForTimeout(200);
    assert.deepEqual(requests, expected ? [["POST", "PING"]] : []);
    assert.equal(await page.locator(area ? "area" : "#link").getAttribute("ping"), "/audit");
  }

  await click(true);
  assert.equal(await run("globalThis.__loricaLinkPingsV1 instanceof HTMLElement"), true);
  await run(install);
  await run(install);
  assert.equal(await run(active), true);
  assert.equal(await page.evaluate(() => !!globalThis[Symbol.for('lorica.link-pings.v1')]), false);
  await page.evaluate(() => window.dispatchEvent(new Event("pagehide")));
  await click(false);
  await page.evaluate(() => {
    const link = document.querySelector("#link");
    link.replaceWith(link.cloneNode(true));
  });
  await click(false);
  await click(true, true);
  await run(areaOnly);
  await click(false, true);
  await click(true);
  await run(both);
  await click(false, true);
  await click(false);
  await page.evaluate(() => {
    const link = document.querySelector("#link");
    link.addEventListener("click", e => {
      e.preventDefault();
      link.setAttribute("ping", "/edited");
    }, { once: true });
  });
  await page.locator("#link span").click();
  await page.waitForTimeout(50);
  assert.equal(await page.locator("#link").getAttribute("ping"), "/edited");
  await page.locator("#link").evaluate(link => link.setAttribute("ping", "/audit"));
  await run(stop);
  await run(stop);
  await click(true);
  await run(install);
  await page.reload();
  await assert.rejects(run(active), /context/i);
  await click(true);
  await page.close();
}

(async () => {
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM_HEADLESS_SHELL, headless: true,
  });
  try {
    await test(browser);
    console.log("Isolated link ping checks passed in Chromium " + browser.version());
  } finally {
    await browser.close();
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
