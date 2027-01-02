import { readSettings, type Sites } from "../../lib/settings";
import { showToast } from "../../lib/toast";

const HANJA = "國漢文混用으로 쓴 大韓民國의 歷史";
const HANGUL = "국한문혼용으로 쓴 대한민국의 역사";

const $ = <E extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<E>(selector)!;
const lens = $("#lens");
const form = $("form");
const input = $<HTMLInputElement>("#domain");
const list = $("#sites");
const still = matchMedia("(prefers-reduced-motion: reduce)");

function element<Name extends keyof HTMLElementTagNameMap>(
  name: Name,
  properties: Partial<HTMLElementTagNameMap[Name]>,
  ...children: Node[]
) {
  const element = document.createElement(name);
  Object.assign(element, properties);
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
  for (const card of document.querySelectorAll<HTMLElement>(".card")) {
    const box = card.getBoundingClientRect();
    card.style.setProperty("--x", `${clientX - box.x}px`);
    card.style.setProperty("--y", `${clientY - box.y}px`);
  }
});

/** The domain in what was typed, which may be a whole address. */
function readDomain(text: string) {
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

async function changeSites(change: (sites: Sites) => void) {
  const { sites } = await readSettings();
  change(sites);
  await browser.storage.local.set({ sites });
}

function makeRow(host: string) {
  const toggle = element("input", { type: "checkbox", role: "switch", ariaLabel: `${host} 자동으로 켜기` });
  const remove = element("button", { type: "button", className: "remove", ariaLabel: `${host} 지우기` });
  const row = element("li", {}, element("span", { textContent: host, title: host }), toggle, remove);
  row.dataset.host = host;
  toggle.addEventListener("change", () => changeSites((sites) => (sites[host] = toggle.checked)));
  remove.addEventListener("click", async () => {
    const next = row.nextElementSibling ?? row.previousElementSibling;
    (next?.querySelector<HTMLElement>(".remove") ?? input).focus();
    await row.animate([{ height: `${row.offsetHeight}px` }, { height: 0, opacity: 0 }], {
      duration: still.matches ? 0 : 200,
      easing: "ease-in-out",
      fill: "forwards",
    }).finished;
    await changeSites((sites) => delete sites[host]);
  });
  return row;
}

const rows = () => [...list.children] as HTMLElement[];

async function render() {
  const { sites, ...switches } = await readSettings();
  for (const [id, on] of Object.entries(switches)) $<HTMLInputElement>(`#${id}`).checked = on;

  // Rows stay in place, because replacing one would take the focus away from its switch.
  for (const row of rows()) if (!Object.hasOwn(sites, row.dataset.host!)) row.remove();
  const fromTheEnd = (host: string) => host.split(".").reverse().join(".");
  const hosts = Object.keys(sites).sort((a, b) => (fromTheEnd(a) < fromTheEnd(b) ? -1 : 1));
  hosts.forEach((host, i) => {
    if (rows()[i]?.dataset.host !== host) list.insertBefore(makeRow(host), list.children[i] ?? null);
    list.children[i].querySelector("input")!.checked = sites[host];
  });
}

for (const id of ["remember", "toast"]) {
  const box = $<HTMLInputElement>(`#${id}`);
  box.addEventListener("change", async () => {
    await browser.storage.local.set({ [id]: box.checked });
    if (id === "toast" && box.checked) showToast();
  });
}

function say(text: string, wrong: boolean) {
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
  const row = rows().find((row) => row.dataset.host === host)!;
  row.scrollIntoView({ block: "nearest" });
  row.animate([{ backgroundColor: "var(--glow)" }, {}], 1200);
});

browser.storage.onChanged.addListener(render);
await render();
document.body.classList.add("ready");
