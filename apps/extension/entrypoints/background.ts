import { loadConverter } from "../lib/convert";
import type { Message } from "../lib/message";
import { isOn, readSettings } from "../lib/settings";

/** Only the tabs of developer tools have no id, and the extension does not run there. */
type Tab = Browser.tabs.Tab & { id: number };

// The browser stops this script when it is idle, which frees the dictionary. The next page loads it again.
let converter: ReturnType<typeof loadConverter> | undefined;

async function convert(texts: string[]) {
  converter ??= loadConverter();
  return texts.map(await converter);
}

function show(tabId: number, text: string, title: string) {
  browser.action.setBadgeText({ tabId, text });
  browser.action.setTitle({ tabId, title });
}

async function toggle(tab: Tab) {
  const target = { tabId: tab.id, allFrames: true };
  let on: boolean;
  try {
    const frames = await browser.scripting.executeScript({ target, files: ["/page.js"] });
    // Chrome answers for the page first, and WebKit for the frame that was done first.
    on = !frames.find(({ frameId }) => frameId === 0)!.result;
    // Every frame gets the state of the page: a frame may already be on because its own site is.
    await browser.scripting.executeScript({ target, func: (on: boolean) => globalThis.gukhanmunLens?.turn(on), args: [on] });
  } catch {
    show(tab.id, "!", "이 페이지에서는 사용할 수 없습니다");
    return;
  }
  if (!tab.incognito) await remember(new URL(tab.url!).hostname, on);
}

async function remember(host: string, on: boolean) {
  const { remember, sites } = await readSettings();
  if (!remember || !host) return;
  delete sites[host];
  if (isOn(sites, host) !== on) sites[host] = on;
  await browser.storage.local.set({ sites });
}

/** The text may have changed in a frame, but the toast belongs to the page. */
async function toast(tabId: number) {
  const { toast } = await readSettings();
  if (toast) await browser.scripting.executeScript({ target: { tabId }, files: ["/toast.js"] });
}

/** The back button shows an earlier page as it was, without running the registered scripts. */
async function turnOnNext({ id }: Tab) {
  const { url } = await browser.tabs.get(id);
  const { sites } = await readSettings();
  if (!isOn(sites, new URL(url!).hostname)) return;
  await browser.scripting.executeScript({ target: { tabId: id, allFrames: true }, files: ["/auto.js"] });
}

// One at a time: registering an id twice fails.
let registering = Promise.resolve();

function register() {
  registering = registering
    .then(async () => {
      const { sites } = await readSettings();
      const hosts = Object.keys(sites);
      // An IPv6 address has no subdomains, and one pattern that the browser rejects would leave every site off.
      const pages = (host: string) => `*://${host.startsWith("[") ? "" : "*."}${host}/*`;
      const wanted = hosts
        .filter((host) => sites[host])
        .map((host) => {
          const off = hosts.filter((other) => !sites[other] && other.endsWith(`.${host}`));
          return {
            id: ["site", host, ...off].join(" "),
            matches: [pages(host)],
            excludeMatches: off.map(pages),
            js: ["auto.js"],
            allFrames: true,
            matchOriginAsFallback: true,
          };
        });
      // WebKit also runs a new script in the open pages, which may have been turned off. Only the changes are new.
      const registered = (await browser.scripting.getRegisteredContentScripts()).map(({ id }) => id);
      const ids = registered.filter((id) => !wanted.some((script) => script.id === id));
      if (ids.length) await browser.scripting.unregisterContentScripts({ ids });
      await browser.scripting.registerContentScripts(wanted.filter(({ id }) => !registered.includes(id)));
    })
    .catch(console.error);
}

export default defineBackground({ type: "module", main });

function main() {
  // The browser would paint the badge in a color of its own. This gray shows on a light and on a dark toolbar.
  browser.action.setBadgeBackgroundColor({ color: "#555" });

  // The browser keeps the registered scripts when it restarts, but not when the extension is updated.
  browser.runtime.onInstalled.addListener(register);
  browser.storage.onChanged.addListener(({ sites }) => sites && register());

  browser.action.onClicked.addListener((tab) => toggle(tab as Tab));

  browser.runtime.onMessage.addListener((message: Message, sender, reply) => {
    const tab = sender.tab as Tab;
    if (message === "on") show(tab.id, "한", "원래 글자로 되돌리기");
    else if (message === "off") show(tab.id, "", "한자를 한글로 바꾸기");
    else if (message === "changed") toast(tab.id);
    else if (message === "toggle") toggle(tab);
    else if (message === "left") turnOnNext(tab).catch(() => {}); // The tab may have closed.
    else {
      convert(message).then(reply, (error) => {
        console.error(error);
        reply(null);
      });
      return true;
    }
  });
}
