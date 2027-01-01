// Runs the extension in a real Chrome: node --test apps/chrome/test.mjs
// Set CHROME to the browser to use. It needs `cargo run -p lens-assets` first.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtemp, rm } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";

const CHROME =
  process.env.CHROME ??
  { darwin: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", linux: "google-chrome" }[process.platform];

const PAGE = `<!doctype html><html lang="ko"><meta charset="utf-8"><title>test</title><body>
<h1>大韓民國憲法</h1>
<p>悠久한 歷史와 <a href="#x">傳統</a>에 빛나는</p>
<p>日本語の文章</p>
<p><b>東京</b>へ行く</p>
<p lang="zh">中華人民共和國</p>
<p><ruby>東京<rt>とうきょう</rt></ruby></p>
<textarea>漢字</textarea>
<select><option>漢字</option></select>
</body></html>`;

const CONVERTED = "document.querySelector('h1').textContent === '대한민국헌법'";

let browser, profile, server, url, send, page, extension;

before(async () => {
  // The query is the address of a frame to put in the page.
  server = createServer((request, response) => {
    const frame = request.url.split("?")[1];
    response.setHeader("content-type", "text/html").end(PAGE + (frame ? `<iframe src="${frame}"></iframe>` : ""));
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  url = `http://127.0.0.1:${server.address().port}/`;
  profile = await mkdtemp(join(tmpdir(), "lens-chrome-"));
  browser = spawn(
    CHROME,
    [
      "--headless=new",
      "--no-first-run",
      "--remote-debugging-pipe",
      "--enable-unsafe-extension-debugging",
      "--host-resolver-rules=MAP *.test 127.0.0.1",
      `--user-data-dir=${profile}`,
    ],
    { stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"] },
  );
  send = connect(browser.stdio[3], browser.stdio[4]);
  extension = (await send("Extensions.loadUnpacked", { path: import.meta.dirname })).id;
  // A press before the worker's first run has no listener to go to.
  for (let ready = false; !ready; ) {
    ready = await worker()
      .then(({ run }) => run("chrome.action.onClicked.hasListeners()"))
      .catch(() => false);
  }
  page = await open(url);
});

after(async () => {
  const closed = new Promise((resolve) => browser.once("exit", resolve));
  await send("Browser.close");
  await closed;
  server.close();
  await rm(profile, { recursive: true, force: true, maxRetries: 5 });
});

test("turns hanja into hangul and back", async () => {
  const original = await page.run("document.body.innerHTML");
  await page.press();
  await page.until("document.querySelector('h1').textContent === '대한민국헌법'");
  assert.equal(await page.run("document.querySelector('p').textContent"), "유구한 역사와 전통에 빛나는");
  assert.equal(await page.badge(), "한");

  await page.press();
  assert.equal(await page.run("document.body.innerHTML"), original);
  assert.equal(await page.badge(), "");
});

test("leaves Japanese, Chinese, and form text alone", async () => {
  await page.press();
  await page.until("document.querySelector('h1').textContent === '대한민국헌법'");
  const rest = "[...document.querySelectorAll('p:nth-of-type(n+2), textarea, option')].map((e) => e.textContent)";
  assert.deepEqual(await page.run(rest), ["日本語の文章", "東京へ行く", "中華人民共和國", "東京とうきょう", "漢字", "漢字"]);
  await page.press();
});

test("shows the hangul reading of a word in place of its hanja", async () => {
  const words = "<ruby>二〇二六年<rp>(</rp><rt>2026년</rt><rp>)</rp></ruby>의 <ruby>漢<rt>한</rt>字<rt>자</rt></ruby>";
  await page.run(`document.body.insertAdjacentHTML("beforeend", "<p id=ruby>${words}</p>")`);
  await page.press();
  await page.until("document.querySelector('#ruby').innerText === '2026년의 한자'");
  await page.press();
  assert.equal(await page.run("document.querySelector('#ruby').innerHTML"), words);
});

test("writes a year given digit by digit in digits", async () => {
  await page.run("document.body.insertAdjacentHTML('beforeend', '<p id=date>一九一九年 三月 一日의 三一運動, 二〇二六年 一二月 二三日</p>')");
  await page.press();
  await page.until("document.querySelector('#date').textContent === '1919년 3월 1일의 삼일운동, 2026년 12월 23일'");
  await page.press();
});

test("converts text that the page adds or changes later", async () => {
  await page.press();
  await page.run("document.body.insertAdjacentHTML('beforeend', '<p id=late>自由와 平等</p>')");
  await page.until("document.querySelector('#late').textContent === '자유와 평등'");
  await page.run("document.querySelector('#late').firstChild.data = '正義'");
  await page.until("document.querySelector('#late').textContent === '정의'");
  await page.press();
  assert.equal(await page.run("document.querySelector('#late').textContent"), "正義");
});

test("converts and restores a page longer than one step", async () => {
  const texts = "JSON.stringify([...document.querySelectorAll('#long p')].map((e) => e.textContent))";
  await page.run(`document.body.insertAdjacentHTML("beforeend", "<div id=long>" + "<p>漢字</p>".repeat(50) + "</div>")`);
  await page.press();
  await page.until(`${texts} === JSON.stringify(Array(50).fill("한자"))`);
  await page.press();
  assert.equal(await page.run(texts), JSON.stringify(Array(50).fill("漢字")));
});

test("keeps a site on until it is turned off", async () => {
  await page.press();
  await page.until(CONVERTED);
  await page.go(url);
  await page.until(CONVERTED);
  await eventually(async () => (await page.badge()) === "한", "the badge is back");
  await page.go(`${url}another`);
  await page.until(CONVERTED);
  const later = await open(`${url}later`);
  await later.until(CONVERTED);

  await later.press();
  await later.go(url);
  await settled();
  assert.equal(await later.run(CONVERTED), false);
  assert.deepEqual(await sites(), {});
  await later.close();
  await page.go(url);
});

test("turns on a page of the site that the back button brings back", async () => {
  await page.go(`${url}earlier`);
  await page.go(url);
  await page.press();
  await page.run("history.back()");
  await page.until(`location.pathname === "/earlier" && ${CONVERTED}`);
  await eventually(async () => (await page.badge()) === "한", "the badge is back");
  await page.press();
  await page.go(url);
});

test("turns a listed domain on with its subdomains, except the ones turned off", async () => {
  const at = (host) => url.replace("127.0.0.1", host);
  await set({ sites: { "korea.test": true } });
  const blog = await open(at("blog.korea.test"));
  await blog.until(CONVERTED);
  const other = await open(at("notkorea.test"));
  assert.equal(await other.run(CONVERTED), false);

  await blog.front();
  await blog.press();
  assert.deepEqual(await sites(), { "blog.korea.test": false, "korea.test": true });
  await blog.go(at("blog.korea.test"));
  await other.go(at("korea.test"));
  await other.until(CONVERTED);
  assert.equal(await blog.run(CONVERTED), false);

  await blog.press();
  assert.deepEqual(await sites(), { "korea.test": true });
  await Promise.all([blog.close(), other.close(), set({ sites: {} })]);
});

test("gives every frame the state of the page", async () => {
  await set({ sites: { "framed.test": true } });
  const outer = await open(`${url}?${url.replace("127.0.0.1", "framed.test")}`);
  const frame = await outer.frame("framed.test");
  await frame.until(CONVERTED);
  await outer.press();
  await outer.until(CONVERTED);
  assert.equal(await frame.run(CONVERTED), true);
  await outer.press();
  await frame.until(`!(${CONVERTED})`);
  await outer.close();
  await set({ sites: {} });
});

test("remembers nothing when the setting is off", async () => {
  await set({ remember: false });
  await page.press();
  await page.until(CONVERTED);
  assert.deepEqual(await sites(), {});
  await page.press();
  await set({ remember: true });
});

test("cannot reach the network", async () => {
  const { run } = await worker();
  assert.equal(await run(`fetch("${url}").then(() => "reached", () => "blocked")`), "blocked");
});

test("says so on a page it may not change", async () => {
  const settings = await open("chrome://version/");
  await settings.press();
  assert.equal(await settings.badge(), "!");
});

/** Chrome DevTools Protocol over the pipe: JSON messages that end with a zero byte. */
function connect(input, output) {
  const waiting = new Map();
  let id = 0;
  let buffer = "";
  output.setEncoding("utf8").on("data", (data) => {
    const messages = (buffer + data).split("\0");
    buffer = messages.pop();
    for (const message of messages.map((text) => JSON.parse(text))) {
      const { resolve, reject } = waiting.get(message.id) ?? {};
      waiting.delete(message.id);
      if (message.error) reject?.(new Error(message.error.message));
      else resolve?.(message.result);
    }
  });
  return (method, params = {}, sessionId) =>
    new Promise((resolve, reject) => {
      waiting.set(++id, { resolve, reject });
      input.write(`${JSON.stringify({ id, method, params, sessionId })}\0`);
    });
}

async function attach(matches) {
  const { targetInfos } = await send("Target.getTargets");
  const { targetId } = targetInfos.find(matches);
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  const run = async (expression) => {
    const options = { expression, awaitPromise: true, returnByValue: true };
    const { result, exceptionDetails } = await send("Runtime.evaluate", options, sessionId);
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };
  return { targetId, run };
}

function worker() {
  return attach((target) => target.type === "service_worker" && target.url.includes(extension));
}

async function set(settings) {
  const { run } = await worker();
  await run(`chrome.storage.local.set(${JSON.stringify(settings)})`);
  await settled();
}

async function sites() {
  const { run } = await worker();
  return run("chrome.storage.local.get({ sites: {} }).then(({ sites }) => sites)");
}

/** Waits until the worker has registered every site, as a pattern to turn on or as an exception to one. */
async function settled() {
  const { run } = await worker();
  await eventually(async () => {
    const scripts = await run("chrome.scripting.getRegisteredContentScripts()");
    const patterns = scripts.flatMap(({ matches, excludeMatches = [] }) => [...matches, ...excludeMatches]);
    return patterns.length === Object.keys(await sites()).length;
  }, "the sites are registered");
}

async function eventually(check, condition) {
  for (let i = 0; i < 400; i++) {
    if (await check()) return;
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  assert.fail(`never true: ${condition}`);
}

async function open(address) {
  const { targetId } = await send("Target.createTarget", { url: address });
  const { run } = await attach((target) => target.targetId === targetId);
  // A page that is being replaced cannot answer.
  const until = (condition) => eventually(() => run(condition).catch(() => false), condition);
  const loaded = (address) => until(`location.href === "${address}" && document.readyState === "complete" && !window.left`);
  await loaded(address);
  const tabs = await send("Target.getTargets", { filter: [{ type: "tab" }] });
  const tab = tabs.targetInfos.find((target) => target.url === address);
  const badge = async () => {
    const { run } = await worker();
    return run(
      `chrome.tabs.query({ active: true }).then(([tab]) => chrome.action.getBadgeText({ tabId: tab.id }))`,
    );
  };
  // Every press changes the badge once the page has been told.
  const press = async () => {
    const before = await badge();
    await send("Extensions.triggerAction", { id: extension, targetId: tab.targetId });
    await eventually(async () => (await badge()) !== before, "the badge changed");
  };
  const go = async (address) => {
    await run(`window.left = true; location.href === "${address}" ? location.reload() : location.assign("${address}")`);
    await loaded(address);
  };
  const front = () => send("Target.activateTarget", { targetId });
  const close = () => send("Target.closeTarget", { targetId });
  const frame = async (host) => {
    const { run } = await attach((target) => target.type === "iframe" && target.url.includes(host));
    return { run, until: (condition) => eventually(() => run(condition), condition) };
  };
  return { run, until, press, badge, go, front, close, frame };
}
