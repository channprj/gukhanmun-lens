// Runs after content.js on the sites that turn on by themselves. Two entries may cover one page and run this twice.
// A page that Chrome loads ahead of time waits until it is shown, because the badge belongs to the page in the tab.
if (document.prerendering) {
  document.addEventListener("prerenderingchange", () => gukhanmunLens.turn(true), { once: true });
} else {
  gukhanmunLens.turn(true);
}
