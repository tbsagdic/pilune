(() => {
  const canvas = new OffscreenCanvas(384, 216);
  const ctx = canvas.getContext("2d", {alpha: false, willReadFrequently: true});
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
  function pixels(video) {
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
    const scale = Math.min(384 / video.videoWidth, 216 / video.videoHeight);
    const w = video.videoWidth * scale, h = video.videoHeight * scale;
    ctx.fillStyle = "black";
    ctx.fillRect(0, 0, 384, 216);
    ctx.drawImage(video, (384 - w) / 2, (216 - h) / 2, w, h);
    const rgba = ctx.getImageData(0, 0, 384, 216).data;
    if (Uint8Array.prototype.toBase64) return new Uint8Array(rgba.buffer).toBase64();
    let str = "";
    for (let i = 0; i < rgba.length; i += 8192)
      str += String.fromCharCode(...rgba.subarray(i, i + 8192));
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
    next.onMessage.addListener(mode => {
      if (port !== next) return;
      const video = current();
      if (!video) return close();
      const meta = navigator.mediaSession?.metadata;
      const title = meta?.title || document.querySelector("ytd-watch-metadata h1")?.textContent?.trim();
      const sample = {title: title || "", artist: meta?.artist || "",
        at: Math.round(video.currentTime * 1000), duration: Math.round(video.duration * 1000)};
      if (mode === 2 && video.readyState >= 2 && !video.seeking) {
        try { sample.pixels = pixels(video); }
        catch { release(); canvas.width = 384; }
      } else release();
      next.postMessage(sample);
    });
  }
  document.addEventListener("playing", start, true);
  document.addEventListener("volumechange", start, true);
  window.addEventListener("pagehide", close);
  setInterval(start, 5000);
  start();
})();
