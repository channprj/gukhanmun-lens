// Runs the extension in a real Chrome: node --test apps/chrome/test.mjs
// Set CHROME to the browser to use. It needs `cargo run -p lens-assets` first.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtemp, rm } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, beforeEach, test } from "node:test";
import { isDeepStrictEqual } from "node:util";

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

const TOAST = "document.querySelector('gukhanmun-lens-toast:not([inert])')";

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

beforeEach(async () => {
  await set({ remember: true, toast: true, sites: {} });
  await page.front();
  await page.go(url);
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

test("corrects readings that the dictionary gets wrong", async () => {
  await page.run("document.body.insertAdjacentHTML('beforeend', '<p id=readings>金氏의 第六條, 昨年末 二月八日과 二十六日, 十年前 將軍</p>')");
  await page.press();
  await page.until("document.querySelector('#readings').textContent === '김씨의 제육조, 작년말 이월팔일과 이십육일, 십년전 장군'");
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
  await remembers({ "127.0.0.1": true });
  await page.go(url);
  await page.on();
  await page.go(`${url}another`);
  await page.on();
  const later = await open(`${url}later`);
  await later.on();

  await later.press();
  await remembers({});
  await later.go(url);
  assert.equal(await later.run(CONVERTED), false);
  await later.close();
});

test("turns on a page of the site that the back button brings back", async () => {
  await page.go(`${url}earlier`);
  await page.go(url);
  await page.press();
  await remembers({ "127.0.0.1": true });
  await page.run("history.back()");
  await page.until("location.pathname === '/earlier'");
  await page.on();
});

test("turns a listed domain on with its subdomains, except the ones turned off", async () => {
  const at = (host) => url.replace("127.0.0.1", host);
  await set({ sites: { "korea.test": true } });
  const other = await open(at("notkorea.test"));
  const blog = await open(at("blog.korea.test"));
  await blog.on();
  assert.equal(await other.run(CONVERTED), false);

  await blog.press();
  await remembers({ "blog.korea.test": false, "korea.test": true });
  await blog.go(at("blog.korea.test"));
  await other.go(at("korea.test"));
  await other.until(CONVERTED);
  assert.equal(await blog.run(CONVERTED), false);

  await blog.press();
  await remembers({ "korea.test": true });
  await Promise.all([blog.close(), other.close()]);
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
});

test("remembers nothing when the setting is off", async () => {
  await set({ remember: false });
  await page.press();
  await page.until(CONVERTED);
  await remembers({});
});

test("shows a toast for three seconds, or as long as the pointer is on it", async () => {
  const pressed = Date.now();
  await page.press();
  await page.until(TOAST);
  assert.equal(await page.run(`${TOAST}.shadowRoot.querySelector(".text").textContent`), "Translated gukhanmun");
  const { top, left, right } = await page.run(`${TOAST}.getBoundingClientRect().toJSON()`);
  assert.equal(top, 16);
  assert.ok(Math.abs(left + right - (await page.run("innerWidth"))) < 2);
  await page.until(`!${TOAST}`);
  assert.ok(Date.now() - pressed >= 3000);
  await page.press();

  await page.press();
  await page.until(TOAST);
  await page.move(left + 10, top + 10);
  await new Promise((resolve) => setTimeout(resolve, 3500));
  assert.ok(await page.run(`!!${TOAST}`));
  await page.move(0, 300);
  await page.until(`!${TOAST}`);
});

test("shows the toast again while the last one is leaving", async () => {
  for (let i = 0; i < 3; i++) {
    await page.press();
    await page.until(TOAST);
    await page.press();
    await page.until(`!${TOAST}`);
  }
});

test("restores the page and forgets the site from the toast", async () => {
  await page.press();
  await remembers({ "127.0.0.1": true });
  await page.until(TOAST);
  await page.run(`${TOAST}.shadowRoot.querySelector("button").click()`);
  await page.until(`!(${CONVERTED}) && !${TOAST}`);
  await remembers({});
  assert.equal(await page.badge(), "");
});

test("shows no toast when the setting is off or nothing changed", async () => {
  await set({ toast: false });
  await page.press();
  await page.until(CONVERTED);
  await new Promise((resolve) => setTimeout(resolve, 300));
  assert.equal(await page.run(`!!${TOAST}`), false);

  await set({ toast: true, sites: {} });
  await page.go(url);
  await page.run("document.body.textContent = '한글만 있는 글'");
  await page.press();
  await new Promise((resolve) => setTimeout(resolve, 300));
  assert.equal(await page.run(`!!${TOAST}`), false);
});

test("edits the sites and the switches on the settings page", async () => {
  const settings = await open(`chrome-extension://${extension}/options.html`);
  await settings.until("document.body.classList.contains('ready')");
  const add = (text) => settings.run(`domain.value = ${JSON.stringify(text)}; document.forms[0].requestSubmit()`);
  const rows = "[...document.querySelectorAll('li')].map((row) => row.textContent).join()";

  await add(" https://Example.com:8080/path?q ");
  await remembers({ "example.com": true });
  await add("*.korea.test");
  await remembers({ "example.com": true, "korea.test": true });
  await settings.until(`${rows} === "example.com,korea.test" && message.textContent.endsWith(": korea.test")`);
  for (const wrong of ["", "naver", "a b.com", "a..com", "file:///etc/hosts", "*.*.com"]) {
    await add(wrong);
    await settings.until("domain.ariaInvalid === 'true' && message.textContent.includes('example.com처럼')");
  }
  await remembers({ "example.com": true, "korea.test": true });

  const typed = await open(url.replace("127.0.0.1", "korea.test"));
  await typed.on();
  await typed.press();
  await remembers({ "example.com": true });
  await settings.until(`${rows} === "example.com"`);
  await typed.close();

  await settings.run("document.querySelector('li input').click()");
  await remembers({ "example.com": false });
  await settings.run("document.querySelector('.remove').click()");
  await remembers({});
  await settings.until(`${rows} === "" && document.activeElement === domain`);

  const stored = "chrome.storage.local.get().then(({ remember, toast }) => `${remember} ${toast}`)";
  await settings.run("remember.click(), toast.click()");
  await settings.until(`${stored}.then((stored) => stored === "false false")`);
  assert.equal(await settings.run(`!!${TOAST}`), false);
  await settings.run("toast.click()");
  await settings.until(TOAST);
  await settings.close();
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
  const move = (x, y) => send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }, sessionId);
  return { targetId, run, move };
}

function worker() {
  return attach((target) => target.type === "service_worker" && target.url.includes(extension));
}

async function set(settings) {
  const { run } = await worker();
  await run(`chrome.storage.local.set(${JSON.stringify(settings)})`);
  if (settings.sites) await remembers(settings.sites);
}

/** Waits until the worker has stored the sites and registered them: as patterns to turn on, or as exceptions to those. */
async function remembers(expected) {
  const { run } = await worker();
  const hosts = Object.keys(expected);
  const used = hosts.filter((host) => expected[host] || hosts.some((on) => expected[on] && host.endsWith(`.${on}`)));
  await eventually(async () => {
    const { sites } = await run("chrome.storage.local.get({ sites: {} })");
    const scripts = await run("chrome.scripting.getRegisteredContentScripts()");
    const patterns = scripts.flatMap(({ matches, excludeMatches = [] }) => [...matches, ...excludeMatches]);
    return isDeepStrictEqual(sites, expected) && patterns.length === used.length;
  }, `the sites are ${JSON.stringify(expected)}`);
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
  const { run, move } = await attach((target) => target.targetId === targetId);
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
  /** Waits until the page has turned on by itself. */
  const on = async () => {
    await until(CONVERTED);
    await eventually(async () => (await badge()) === "한", "the badge says so");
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
  return { run, move, until, press, badge, on, go, front, close, frame };
}
