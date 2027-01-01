import { loadConverter } from "./convert.js";

// Chrome stops this worker when it is idle, which frees the dictionary. The next page loads it again.
let converter;

async function convert(texts) {
  converter ??= loadConverter(async (name) => {
    const response = await fetch(chrome.runtime.getURL(`vendor/${name}`));
    return response.arrayBuffer();
  });
  return texts.map(await converter);
}

chrome.action.onClicked.addListener(async (tab) => {
  const show = (text, title) => {
    chrome.action.setBadgeText({ tabId: tab.id, text });
    chrome.action.setTitle({ tabId: tab.id, title });
  };
  try {
    const [page] = await chrome.scripting.executeScript({
      target: { tabId: tab.id, allFrames: true },
      files: ["content.js"],
    });
    if (page.result) show("한", "원래 글자로 되돌리기");
    else show("", "한자를 한글로 바꾸기");
  } catch {
    show("!", "이 페이지에서는 사용할 수 없습니다");
  }
});

chrome.runtime.onMessage.addListener((texts, _sender, reply) => {
  convert(texts).then(reply, (error) => {
    console.error(error);
    reply(null);
  });
  return true;
});
