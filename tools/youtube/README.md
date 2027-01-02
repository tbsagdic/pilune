# YouTube in the music tile

An optional extension for Chrome, Edge and other Chromium browsers. It shows the YouTube video you are playing in the
music tile of Pilune, even when its tab or window is hidden, and keeps lyrics on time with the video.

## Set up

1. In Pilune, open **Settings → Pill and panel → Music and lyrics**, turn on **Video preview** and choose **Set up** under YouTube.
2. Pilune opens a folder. In `chrome://extensions` or `edge://extensions`, turn on **Developer mode** and drop the
   **Pilune YouTube** folder there.
3. Reload any YouTube tab that is already open, play a video and open the pill.

To take it away, choose **Remove** in the same place and remove the extension in the browser.

## What it sends, and where

- While a video plays, the extension tells Pilune its title, artist, length and position.
- While the music tile is open, it also sends pictures of the video, up to 640 × 360.
- Everything goes to Pilune on this PC, through a program the browser starts and a pipe only your Windows account can open.
  Nothing is stored or sent over the network. There is no sound, address, cookie or browsing history in it.

Ads, muted or paused videos, live streams and protected videos stay as they were. Incognito windows are left out.
When two tabs play the same title with the same length, pause one.

## For developers

`manifest.json`, `player.js` and `worker.js` are built into Pilune, which writes them to
`%LOCALAPPDATA%\Pilune\youtube` and updates them with itself. The other end is `crates/platform/src/youtube.rs`.
