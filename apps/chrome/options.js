import { readSettings } from "./settings.js";

const HANJA = "國漢文混用으로 쓴 大韓民國의 歷史";
const HANGUL = "국한문혼용으로 쓴 대한민국의 역사";

const $ = (selector) => document.querySelector(selector);
const lens = $("#lens");
const form = $("form");
const input = $("#domain");
const list = $("#sites");
const still = matchMedia("(prefers-reduced-motion: reduce)");

function element(name, properties, ...children) {
  const element = Object.assign(document.createElement(name), properties);
  element.append(...children);
  return element;
}

// One cell for each character keeps the two scripts aligned under the lens.
for (const [className, text] of [["hanja", HANJA], ["hangul", HANGUL]]) {
  const cells = [...text].map((character, i) =>
    element("span", { className: HANJA[i] === HANGUL[i] ? "" : "word", textContent: character }),
  );
  lens.append(element("div", { className }, ...cells));
}

// The lens follows the pointer along the line and only leans up and down, so there is always text under it.
lens.addEventListener("pointermove", ({ clientX, clientY }) => {
  const box = lens.getBoundingClientRect();
  lens.classList.add("held");
  lens.style.setProperty("--x", `${(100 * (clientX - box.x)) / box.width}%`);
  lens.style.setProperty("--y", `${40 + (20 * (clientY - box.y)) / box.height}%`);
});
lens.addEventListener("pointerleave", () => lens.style.setProperty("--y", "50%"));

$(".cards").addEventListener("pointermove", ({ clientX, clientY }) => {
  for (const card of document.querySelectorAll(".card")) {
    const box = card.getBoundingClientRect();
    card.style.setProperty("--x", `${clientX - box.x}px`);
    card.style.setProperty("--y", `${clientY - box.y}px`);
  }
});

/** The domain in what was typed, which may be a whole address. */
function readDomain(text) {
  const address = text.trim().replace(/^\*\./, "");
  try {
    const { protocol, hostname } = new URL(address.includes("://") ? address : `https://${address}`);
    const host = hostname.replace(/\.$/, "");
    // Chrome accepts any text as a host: "a b.com" becomes a%20b.com.
    if (/^https?:$/.test(protocol) && /^([\w-]+(\.[\w-]+)+|localhost|\[.+\])$/.test(host)) return host;
  } catch {
    // Not an address.
  }
}

async function changeSites(change) {
  const { sites } = await readSettings();
  change(sites);
  await chrome.storage.local.set({ sites });
}

function makeRow(host) {
  const toggle = element("input", { type: "checkbox", role: "switch", ariaLabel: `${host} 자동으로 켜기` });
  const remove = element("button", { type: "button", className: "remove", ariaLabel: `${host} 지우기` });
  const row = element("li", {}, element("span", { textContent: host, title: host }), toggle, remove);
  row.dataset.host = host;
  toggle.addEventListener("change", () => changeSites((sites) => (sites[host] = toggle.checked)));
  remove.addEventListener("click", async () => {
    const next = row.nextElementSibling ?? row.previousElementSibling;
    (next?.querySelector(".remove") ?? input).focus();
    await row.animate([{ height: `${row.offsetHeight}px` }, { height: 0, opacity: 0 }], {
      duration: still.matches ? 0 : 200,
      easing: "ease-in-out",
      fill: "forwards",
    }).finished;
    await changeSites((sites) => delete sites[host]);
  });
  return row;
}

async function render() {
  const { sites, ...switches } = await readSettings();
  for (const [id, on] of Object.entries(switches)) document.getElementById(id).checked = on;

  // Rows stay in place, because replacing one would take the focus away from its switch.
  for (const row of [...list.children]) if (!Object.hasOwn(sites, row.dataset.host)) row.remove();
  const fromTheEnd = (host) => host.split(".").reverse().join(".");
  const hosts = Object.keys(sites).sort((a, b) => (fromTheEnd(a) < fromTheEnd(b) ? -1 : 1));
  hosts.forEach((host, i) => {
    if (list.children[i]?.dataset.host !== host) list.insertBefore(makeRow(host), list.children[i] ?? null);
    list.children[i].querySelector("input").checked = sites[host];
  });
}

for (const id of ["remember", "toast"]) {
  document.getElementById(id).addEventListener("change", async ({ target }) => {
    await chrome.storage.local.set({ [id]: target.checked });
    if (id === "toast" && target.checked) document.head.append(element("script", { src: "toast.js" }));
  });
}

function say(text, wrong) {
  $("#message").textContent = text;
  input.ariaInvalid = String(wrong);
}

input.addEventListener("input", () => say("", false));

form.addEventListener("submit", async (event) => {
  event.preventDefault();
  const host = readDomain(input.value);
  if (!host) {
    say("도메인을 알아볼 수 없습니다. example.com처럼 적어 주세요.", true);
    input.focus();
    return;
  }
  input.value = "";
  await changeSites((sites) => (sites[host] = true));
  await render();
  say(`추가했습니다: ${host}`, false);
  const row = [...list.children].find((row) => row.dataset.host === host);
  row.scrollIntoView({ block: "nearest" });
  row.animate([{ backgroundColor: "var(--glow)" }, {}], 1200);
});

chrome.storage.onChanged.addListener(render);
await render();
document.body.classList.add("ready");
