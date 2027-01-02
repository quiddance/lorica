// Synthetic DOM adapter. stdout carries only the bounded facts for the Rust test.
// The sample owns its light DOM and numeric slot attributes. Real engines must
// use private node handles and an isolated, replaceable layer.
const assert = require("node:assert/strict");
const { chromium } = require("playwright-core");
(async () => {
  const browser = await chromium.launch({executablePath: process.env.CHROMIUM_HEADLESS_SHELL});
  const lines = require("node:readline").createInterface({ input: process.stdin });
  const replies = lines[Symbol.asyncIterator]();
  try {
    const page = await browser.newPage({serviceWorkers: "block"});
    await page.route("**/*", route => route.request().url() === "https://news.test/"
      ? route.fulfill({contentType:"text/html", body:`<!doctype html>
        <main><div class="card" style="color: green">Sponsored</div>
        <div class="item"><i class="promotion"></i></div><div class="card">Story</div></main>
        <div id="widget"></div>
        <dialog><div class="card">Sponsored</div></dialog>`})
      : route.abort());
    await page.goto("https://news.test/");
    await page.evaluate(() => {
      document.querySelector("#widget").attachShadow({mode:"open"}).innerHTML =
        '<div class="card">Sponsored</div>';
      const layer = new CSSStyleSheet();
      document.adoptedStyleSheets = [layer];
      window.apply = ids => {
        if (ids !== null) layer.replaceSync(ids.map(i => `main > :nth-child(${i+1}){display:none!important}`).join("\n"));
        return [...document.querySelector("main").children].filter(n => getComputedStyle(n).display === "none").length;
      };
    });
    async function pass(enabled = true, mutations = 1) {
      const facts = await page.evaluate(() => {
        const rows = document.querySelector("main").children;
        return Array.from({length:Math.min(rows.length,257)}, (_, i) => {
          const row=rows[i];
          if (row.children.length>16 || row.childNodes.length>16) return null;
          return [row.className, Array.from(row.childNodes,n => n.nodeType===3?n.data:"").join(""),
            Array.from(row.children,n=>n.className)];
        });
      });
      console.log(JSON.stringify([enabled,mutations,facts]));
      const {value} = await replies.next();
      return page.evaluate(ids=>window.apply(ids),JSON.parse(value));
    }
    assert.equal(await pass(false),0);
    assert.equal(await pass(),2);
    for (let i=0;i<5;i++) {
      await page.evaluate(() => {
        const main=document.querySelector("main");
        main.insertAdjacentHTML("beforeend",'<div class="card">Sponsored</div><div class="card">Story</div>');
      });
      assert.equal(await pass(true,2),3+i);
    }
    await page.evaluate(() => {
      history.pushState({}, "", "/second");
      document.querySelector("main").innerHTML='<div class="card" style="color:green">Sponsored</div>';
      document.body.style.overflow="hidden";
      document.querySelector("dialog").showModal();
    });
    assert.equal(await pass(),1);
    for(let i=0;i<3;i++){
      assert.equal(await pass(false),0);
      assert.equal(await pass(),1);
    }
    assert.equal(await page.evaluate(() =>
      document.querySelector("dialog .card").offsetHeight > 0 &&
      document.querySelector("#widget").shadowRoot.querySelector(".card").offsetHeight > 0 &&
      document.body.style.overflow==="hidden" &&
      document.querySelector("main .card").style.color==="green"),true);
    assert.equal(await pass(true,513),0);
    assert.equal(await page.evaluate(()=>document.adoptedStyleSheets[0].cssRules.length),0);
    console.error("Scroll, SPA, shadow, modal, rollback and exhaustion passed",browser.version());
  } finally { lines.close(); process.stdin.destroy(); await browser.close(); }
})().catch(e=>{ console.error(e); process.exitCode=1; });
