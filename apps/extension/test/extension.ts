import assert from "node:assert/strict";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import { after, before, beforeEach, test } from "node:test";
import { isDeepStrictEqual } from "node:util";

import { type Browser, eventually, type Page } from "./browser.ts";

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

type Sites = Record<string, boolean>;

let launch: () => Promise<Browser>, browser: Browser, server: Server, url: string, page: Page;

/** Runs the tests below in a browser. Every browser has a file of its own, so that they run at the same time. */
export function testIn(program: () => Promise<Browser>) {
  launch = program;
}

before(async () => {
  // The query is the address of a frame to put in the page.
  server = createServer((request, response) => {
    const frame = request.url!.split("?")[1];
    response.setHeader("content-type", "text/html").end(PAGE + (frame ? `<iframe src="${frame}"></iframe>` : ""));
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  url = `http://127.0.0.1:${(server.address() as AddressInfo).port}/`;
  browser = await launch();
  page = await browser.open(url);
});

beforeEach(async () => {
  await set({ remember: true, toast: true, sites: {} });
  await page.front();
  await page.go(url);
});

after(async () => {
  server.close();
  await browser?.close();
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
  await page.run("document.body.insertAdjacentHTML('beforeend', '<p id=readings>金氏의 第六條, 昨年末 二月八日과 二十六日, 十年前 將軍, 同一年齡의 全州李氏, 千兩</p>')");
  await page.press();
  await page.until("document.querySelector('#readings').textContent === '김씨의 제육조, 작년말 이월팔일과 이십육일, 십년전 장군, 동일연령의 전주이씨, 천냥'");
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
  await turnsOn(page);
  await page.go(`${url}another`);
  await turnsOn(page);
  const later = await browser.open(`${url}later`);
  await turnsOn(later);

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
  await turnsOn(page);
});

test("turns a listed domain on with its subdomains, except the ones turned off", async () => {
  const at = (host: string) => url.replace("127.0.0.1", host);
  await set({ sites: { "korea.localhost": true } });
  const other = await browser.open(at("notkorea.localhost"));
  const blog = await browser.open(at("blog.korea.localhost"));
  await turnsOn(blog);
  assert.equal(await other.run(CONVERTED), false);

  await blog.press();
  await remembers({ "blog.korea.localhost": false, "korea.localhost": true });
  await blog.go(at("blog.korea.localhost"));
  await other.go(at("korea.localhost"));
  await other.until(CONVERTED);
  assert.equal(await blog.run(CONVERTED), false);

  await blog.press();
  await remembers({ "korea.localhost": true });
  await Promise.all([blog.close(), other.close()]);
});

test("gives every frame the state of the page", async () => {
  await set({ sites: { "framed.localhost": true } });
  const outer = await browser.open(`${url}?${url.replace("127.0.0.1", "framed.localhost")}`);
  const frame = await outer.frame("framed.localhost");
  await frame.until(CONVERTED);
  await outer.press();
  await outer.until(CONVERTED);
  assert.equal(await frame.run(CONVERTED), true);
  await outer.press();
  await frame.until(`!(${CONVERTED})`);
  await outer.close();
});

test("turns on frames without an address of their own", async () => {
  await set({ sites: { "127.0.0.1": true } });
  await page.go(url);
  const tell =
    "new MutationObserver(([{ target }]) => parent.postMessage(target.data, '*')).observe(document.body, { subtree: true, characterData: true })";
  const frame = (sandbox: string) => `<iframe ${sandbox} srcdoc="<p>漢字</p><script>${tell}</script>"></iframe>`;
  await page.run("(window.told = [], addEventListener('message', ({ data }) => told.push(data)))");
  await page.run(`document.body.insertAdjacentHTML("beforeend", ${JSON.stringify(frame("") + frame("sandbox=allow-scripts"))})`);
  await page.until("told.join() === '한자,한자'");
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
  // Firefox looks for what is under the pointer only when it moves, and the toast comes in from above.
  await page.until(`!${TOAST}.shadowRoot.querySelector(".toast").getAnimations().length`);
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
  const settings = await browser.open(browser.settings);
  await settings.until("document.body.classList.contains('ready')");
  const add = (text: string) => settings.run(`domain.value = ${JSON.stringify(text)}, document.forms[0].requestSubmit()`);
  const rows = "[...document.querySelectorAll('li')].map((row) => row.textContent).join()";

  await add(" https://Example.com:8080/path?q ");
  await remembers({ "example.com": true });
  await add("*.korea.localhost");
  await remembers({ "example.com": true, "korea.localhost": true });
  await settings.until(`${rows} === "example.com,korea.localhost" && message.textContent.endsWith(": korea.localhost")`);
  for (const wrong of ["", "naver", "a b.com", "a..com", "file:///etc/hosts", "*.*.com"]) {
    await add(wrong);
    await settings.until("domain.ariaInvalid === 'true' && message.textContent.includes('example.com처럼')");
  }
  await remembers({ "example.com": true, "korea.localhost": true });

  const typed = await browser.open(url.replace("127.0.0.1", "korea.localhost"));
  await turnsOn(typed);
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
  assert.equal(await browser.run(`fetch("${url}").then(() => "reached", () => "blocked")`), "blocked");
});

test("says so on a page it may not change", async () => {
  const forbidden = await browser.open(browser.forbidden);
  await forbidden.press();
  assert.equal(await forbidden.badge(), "!");
});

/** Waits until the page has turned on by itself. */
async function turnsOn(page: Page) {
  await page.until(CONVERTED);
  await eventually(async () => (await page.badge()) === "한", "the badge says so");
}

async function set(settings: { remember?: boolean; toast?: boolean; sites?: Sites }) {
  await browser.run(`chrome.storage.local.set(${JSON.stringify(settings)})`);
  if (settings.sites) await remembers(settings.sites);
}

/** Waits until the worker has stored the sites and registered them: as patterns to turn on, or as exceptions to those. */
async function remembers(expected: Sites) {
  const hosts = Object.keys(expected);
  const used = hosts.filter((host) => expected[host] || hosts.some((on) => expected[on] && host.endsWith(`.${on}`)));
  await eventually(async () => {
    const { sites } = await browser.run("chrome.storage.local.get({ sites: {} })");
    const scripts: { matches: string[]; excludeMatches?: string[] }[] = await browser.run(
      "chrome.scripting.getRegisteredContentScripts()",
    );
    const patterns = scripts.flatMap(({ matches, excludeMatches = [] }) => [...matches, ...excludeMatches]);
    return isDeepStrictEqual(sites, expected) && patterns.length === used.length;
  }, `the sites are ${JSON.stringify(expected)}`);
}
