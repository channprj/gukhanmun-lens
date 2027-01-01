// Says at the top of the page that its text was changed. The light that runs around the border is the timer: it takes
// three seconds, and it waits while the pointer or the focus is on the toast. One that is leaving is inert.
if (!document.querySelector("gukhanmun-lens-toast:not([inert])")) {
  const style = new CSSStyleSheet();
  style.replaceSync(`
    :host {
      all: initial !important;
      position: fixed !important;
      inset: 16px 0 auto !important;
      z-index: 2147483647 !important;
      width: fit-content !important;
      margin-inline: auto !important;
    }
    .toast {
      --accent: oklch(0.84 0.078 172);
      --spring: linear(0, 0.009, 0.035 2.1%, 0.141, 0.281 6.7%, 0.723 12.9%, 0.938 16.7%, 1.017, 1.077, 1.121, 1.149 24.3%,
        1.159, 1.163, 1.161, 1.154 29.9%, 1.129 32.8%, 1.051 39.6%, 1.017 43.1%, 0.991, 0.977 51%, 0.974 53.8%, 0.975 57.1%,
        0.997 69.8%, 1.003 76.9%, 1.004 83.8%, 1);
      position: relative;
      display: flex;
      align-items: center;
      box-sizing: border-box;
      height: 38px;
      padding: 0 15px 0 6px;
      border-radius: 19px;
      color: #f3f6f5;
      background:
        radial-gradient(80px circle at var(--x, 50%) var(--y, -60px), rgb(255 255 255 / 0.18), transparent),
        rgb(12 15 14 / 0.94);
      backdrop-filter: blur(16px) saturate(1.6);
      box-shadow:
        inset 0 0 0 1px rgb(255 255 255 / 0.12),
        0 2px 4px rgb(0 0 0 / 0.12),
        0 14px 36px -10px rgb(0 0 0 / 0.5);
      font: 500 13px/1 "Pretendard Variable", Pretendard, system-ui, "Apple SD Gothic Neo", "Malgun Gothic", "Noto Sans KR",
        sans-serif;
      letter-spacing: -0.01em;
      white-space: nowrap;
      cursor: default;
      user-select: none;
      animation: enter 0.8s var(--spring) backwards;
    }
    :host([inert]) .toast {
      animation: leave 0.24s cubic-bezier(0.5, 0, 0.9, 0.4) forwards;
    }
    .border {
      position: absolute;
      inset: 0;
      padding: 1.5px;
      border-radius: inherit;
      mask: linear-gradient(#000 0 0) content-box exclude, linear-gradient(#000 0 0);
      pointer-events: none;
    }
    .border::before {
      content: "";
      position: absolute;
      width: 64px;
      aspect-ratio: 1;
      background: radial-gradient(closest-side, #fff, var(--accent) 35%, transparent);
      offset-path: rect(0 auto auto 0 round 19px);
      animation: lap 3s linear forwards;
    }
    .toast:is(:hover, :focus-within) .border::before {
      animation-play-state: paused;
    }
    .seal {
      display: grid;
      width: 26px;
      height: 26px;
      margin-right: 9px;
      border-radius: 50%;
      color: #06281e;
      background: var(--accent);
      font-size: 14px;
      font-weight: 700;
      perspective: 60px;
    }
    .seal span {
      grid-area: 1 / 1;
      place-self: center;
      backface-visibility: hidden;
      animation: turn-in 0.8s 0.66s var(--spring) backwards;
    }
    .seal .hanja {
      font-family: "Noto Serif KR", AppleMyungjo, Batang, "Noto Serif CJK KR", serif;
      animation: turn-out 0.2s 0.45s ease-in forwards;
    }
    .text {
      color: transparent;
      background: linear-gradient(100deg, #f3f6f5 42%, var(--accent) 50%, #f3f6f5 58%) 100% 0 / 300% 100%;
      background-clip: text;
      line-height: 1.5;
      animation: shine 1.3s 0.66s ease-out backwards;
    }
    .more {
      display: grid;
      grid-template-columns: 0fr;
      opacity: 0;
      transition: grid-template-columns 0.5s var(--spring), opacity 0.2s, margin 0.3s ease-out;
    }
    .toast:is(:hover, :focus-within) .more {
      grid-template-columns: 1fr;
      margin: 0 -9px 0 12px;
      opacity: 1;
    }
    .clip {
      min-width: 0;
      overflow: hidden;
      border-radius: 13px;
    }
    button {
      all: unset;
      box-sizing: border-box;
      height: 26px;
      padding: 0 11px;
      border-radius: 13px;
      background: rgb(255 255 255 / 0.12);
      font-size: 12px;
      line-height: 26px;
      cursor: pointer;
      transition: background 0.15s;
    }
    button:hover {
      background: rgb(255 255 255 / 0.22);
    }
    button:focus-visible {
      box-shadow: inset 0 0 0 2px var(--accent);
    }
    @media (hover: none) {
      .more {
        grid-template-columns: 1fr;
        margin: 0 -9px 0 12px;
        opacity: 1;
      }
    }
    @keyframes enter {
      from {
        opacity: 0;
        transform: translateY(-62px) scale(0.86);
      }
      20% {
        opacity: 1;
      }
    }
    @keyframes leave {
      to {
        opacity: 0;
        filter: blur(4px);
        transform: translateY(-18px) scale(0.94);
      }
    }
    @keyframes lap {
      from {
        offset-distance: 18%;
      }
      to {
        offset-distance: 118%;
      }
    }
    @keyframes turn-out {
      to {
        transform: rotateX(-90deg);
        visibility: hidden;
      }
    }
    @keyframes turn-in {
      from {
        transform: rotateX(90deg);
        visibility: hidden;
      }
    }
    @keyframes shine {
      to {
        background-position: 0 0;
      }
    }
    @media (prefers-reduced-motion: reduce) {
      .toast,
      .more {
        animation-timing-function: ease-out;
        transition-timing-function: ease-out;
      }
      .border,
      .seal .hanja {
        visibility: hidden;
      }
      .seal span,
      .text {
        animation: none;
      }
      @keyframes enter {
        from {
          opacity: 0;
        }
      }
      @keyframes leave {
        to {
          opacity: 0;
        }
      }
    }
  `);

  const element = (name: string, className: string, ...children: (Node | string)[]) => {
    const element = Object.assign(document.createElement(name), { className });
    element.append(...children);
    return element;
  };

  const host = document.createElement("gukhanmun-lens-toast");
  const original = element("button", "", "원문 보기");
  const seal = element("span", "seal", element("span", "hanja", "漢"), element("span", "", "한"));
  const toast = element(
    "div",
    "toast",
    element("span", "border"),
    seal,
    element("span", "text", "Translated gukhanmun"),
    element("span", "more", element("span", "clip", original)),
  );
  seal.ariaHidden = "true";
  toast.role = "status";

  const leave = () => (host.inert = true);
  toast.addEventListener("animationend", ({ animationName }) => {
    if (animationName === "lap") leave();
    if (animationName === "leave") host.remove();
  });
  toast.addEventListener("pointermove", (event) => {
    const box = toast.getBoundingClientRect();
    toast.style.setProperty("--x", `${event.clientX - box.x}px`);
    toast.style.setProperty("--y", `${event.clientY - box.y}px`);
  });
  original.addEventListener("click", () => {
    leave();
    // The settings page shows the toast as a sample and has no text to restore.
    if (location.protocol !== "chrome-extension:") chrome.runtime.sendMessage<Message>("toggle");
  });
  host.addEventListener("leave", leave);

  const shadow = host.attachShadow({ mode: "open" });
  shadow.adoptedStyleSheets = [style];
  shadow.append(toast);
  // The top layer keeps it above everything in the page.
  host.popover = "manual";
  document.documentElement.append(host);
  host.showPopover();
}
