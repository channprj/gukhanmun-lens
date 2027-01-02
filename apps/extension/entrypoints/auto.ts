import { lens } from "../lib/lens";

// Runs on the sites that turn on by themselves. Two entries may cover one page and run this twice.
export default defineUnlistedScript(() => {
  // A page that Chrome loads ahead of time waits until it is shown, because the badge belongs to the page in the tab.
  if (document.prerendering) {
    document.addEventListener("prerenderingchange", () => lens.turn(true), { once: true });
  } else {
    lens.turn(true);
  }
});
