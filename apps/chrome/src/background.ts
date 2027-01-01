import { loadConverter } from "./convert.js";
import { isOn, readSettings } from "./settings.js";

/** Only the tabs of developer tools have no id, and the extension does not run there. */
type Tab = chrome.tabs.Tab & { id: number };

// Chrome stops this worker when it is idle, which frees the dictionary. The next page loads it again.
let converter: ReturnType<typeof loadConverter> | undefined;

async function convert(texts: string[]) {
  converter ??= loadConverter(async (name) => {
    const response = await fetch(chrome.runtime.getURL(name));
    return response.arrayBuffer();
  });
  return texts.map(await converter);
}

// Chrome would paint the badge in a color of its own. This gray shows on a light and on a dark toolbar.
chrome.action.setBadgeBackgroundColor({ color: "#555" });

function show(tabId: number, text: string, title: string) {
  chrome.action.setBadgeText({ tabId, text });
  chrome.action.setTitle({ tabId, title });
}

async function toggle(tab: Tab) {
  const target = { tabId: tab.id, allFrames: true };
  let on: boolean;
  try {
    const [page] = await chrome.scripting.executeScript({ target, files: ["content.js"] });
    on = !page.result;
    // Every frame gets the state of the page: a frame may already be on because its own site is.
    await chrome.scripting.executeScript({ target, func: (on: boolean) => globalThis.gukhanmunLens?.turn(on), args: [on] });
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
  await chrome.storage.local.set({ sites });
}

/** The text may have changed in a frame, but the toast belongs to the page. */
async function toast(tabId: number) {
  const { toast } = await readSettings();
  if (toast) await chrome.scripting.executeScript({ target: { tabId }, files: ["toast.js"] });
}

/** The back button shows an earlier page as it was, without running the registered scripts. */
async function turnOnNext({ id }: Tab) {
  const { url } = await chrome.tabs.get(id);
  const { sites } = await readSettings();
  if (!isOn(sites, new URL(url!).hostname)) return;
  await chrome.scripting.executeScript({ target: { tabId: id, allFrames: true }, files: ["content.js", "auto.js"] });
}

// One at a time: registering an id twice fails.
let registering = Promise.resolve();

function register() {
  registering = registering
    .then(async () => {
      const { sites } = await readSettings();
      const hosts = Object.keys(sites);
      // An IPv6 address has no subdomains, and one pattern that Chrome rejects would leave every site off.
      const pages = (host: string) => `*://${host.startsWith("[") ? "" : "*."}${host}/*`;
      await chrome.scripting.unregisterContentScripts();
      await chrome.scripting.registerContentScripts(
        hosts
          .filter((host) => sites[host])
          .map((host) => ({
            id: `site ${host}`,
            matches: [pages(host)],
            excludeMatches: hosts.filter((other) => !sites[other] && other.endsWith(`.${host}`)).map(pages),
            js: ["content.js", "auto.js"],
            allFrames: true,
            matchOriginAsFallback: true,
          })),
      );
    })
    .catch(console.error);
}

// Chrome keeps the registered scripts when it restarts, but not when the extension is updated.
chrome.runtime.onInstalled.addListener(register);
chrome.storage.onChanged.addListener(({ sites }) => sites && register());

chrome.action.onClicked.addListener((tab) => toggle(tab as Tab));

chrome.runtime.onMessage.addListener((message: Message, sender, reply) => {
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
