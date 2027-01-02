import { lens } from "../lib/lens";
import { isOn, readSettings } from "../lib/settings";

// Runs on the sites that turn on by themselves. Two entries may cover one page and run this twice.
export default defineUnlistedScript(async () => {
  // A page that Chrome loads ahead of time waits until it is shown, because the badge belongs to the page in the tab.
  if (document.prerendering) {
    await new Promise((shown) => document.addEventListener("prerenderingchange", shown, { once: true }));
  }
  // WebKit also runs this in tabs that open after it was unregistered. A frame without an address of its own, such as
  // about:blank, has the origin of its page, except in a sandbox, where nothing tells the site.
  const { sites } = await readSettings();
  const { hostname } = new URL(origin === "null" ? location.href : origin);
  if (!hostname || isOn(sites, hostname)) lens.turn(true);
});
