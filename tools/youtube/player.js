(() => {
  const W = 640, H = 360;
  const canvas = new OffscreenCanvas(W, H);
  const ctx = canvas.getContext("2d", {alpha: false});
  let port, source, track;
  function release() {
    track?.stop();
    track = source = null;
  }
  function close() {
    port?.disconnect();
    port = null;
    release();
  }
  async function picture(video) {
    if (video.mediaKeys || !video.videoWidth || !video.videoHeight) return "";
    // Keep the playing video track live when the source tab is hidden.
    if (source !== video || track?.readyState === "ended") {
      release();
      source = video;
      try {
        const stream = video.captureStream();
        for (const audio of stream.getAudioTracks()) audio.stop();
        track = stream.getVideoTracks()[0];
      } catch { /* Some players only allow drawing to canvas. */ }
    }
    const scale = Math.min(W / video.videoWidth, H / video.videoHeight);
    const w = video.videoWidth * scale, h = video.videoHeight * scale;
    ctx.fillStyle = "black";
    ctx.fillRect(0, 0, W, H);
    ctx.drawImage(video, (W - w) / 2, (H - h) / 2, w, h);
    const blob = await canvas.convertToBlob({type: "image/jpeg", quality: 0.8});
    const bytes = new Uint8Array(await blob.arrayBuffer());
    if (bytes.toBase64) return bytes.toBase64();
    let str = "";
    for (let i = 0; i < bytes.length; i += 8192)
      str += String.fromCharCode(...bytes.subarray(i, i + 8192));
    return btoa(str);
  }
  function current() {
    const video = document.querySelector("#movie_player video.html5-main-video");
    return location.pathname === "/watch" && video && !video.paused && !video.ended &&
      !video.closest(".ad-showing") && !video.muted && video.volume > 0 &&
      Number.isFinite(video.duration) && video.duration > 0 ? video : null;
  }
  function start() {
    if (port || !current() || !chrome.runtime?.id) return;
    const next = chrome.runtime.connect({name: "player"});
    port = next;
    next.onDisconnect.addListener(() => {
      void chrome.runtime.lastError;
      if (port === next) { port = null; release(); }
    });
    next.onMessage.addListener(async mode => {
      if (port !== next) return;
      const video = current();
      if (!video) return close();
      const meta = navigator.mediaSession?.metadata;
      const title = meta?.title || document.querySelector("ytd-watch-metadata h1")?.textContent?.trim();
      const sample = {title: title || "", artist: meta?.artist || "",
        at: Math.round(video.currentTime * 1000), duration: Math.round(video.duration * 1000)};
      if (mode === 2 && video.readyState >= 2 && !video.seeking) {
        try { sample.picture = await picture(video); }
        catch { release(); canvas.width = W; }
      } else release();
      if (port === next) next.postMessage(sample);
    });
  }
  document.addEventListener("playing", start, true);
  document.addEventListener("volumechange", start, true);
  window.addEventListener("pagehide", close);
  setInterval(start, 5000);
  start();
})();
