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

let browser, profile, server, url, send, page, extension;

before(async () => {
  server = createServer((_, response) => response.setHeader("content-type", "text/html").end(PAGE));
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
  const until = (condition) => eventually(() => run(condition), condition);
  await until(`location.href === "${address}" && document.readyState === "complete"`);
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
  return { run, until, press, badge };
}
