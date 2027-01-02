// One request in flight per tab. Drive the loop here, away from background page timers.
chrome.runtime.onConnect.addListener(page => {
  if (page.sender?.origin !== "https://www.youtube.com" || page.sender.frameId !== 0 ||
      page.sender.tab?.incognito || page.name !== "player") return;
  const host = chrome.runtime.connectNative("org.pilune.youtube");
  let timer, pictures;
  page.onMessage.addListener(sample => { pictures = !!sample.picture; host.postMessage(sample); });
  host.onMessage.addListener(mode => {
    timer = setTimeout(() => page.postMessage(mode), mode !== 2 ? 450 : pictures ? 20 : 150);
  });
  page.onDisconnect.addListener(() => { clearTimeout(timer); host.disconnect(); });
  host.onDisconnect.addListener(() => {
    void chrome.runtime.lastError;
    clearTimeout(timer);
    page.disconnect();
  });
  page.postMessage(0);
});
