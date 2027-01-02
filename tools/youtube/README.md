# YouTube in the music tile

Use a build with the YouTube native host. From this directory, run
`./register.ps1 -Pilune 'C:\path\to\pilune.exe'` in PowerShell. Run it again after upgrading.
In chrome://extensions enable developer mode, choose **Load unpacked** and select this directory.
Reload any already open YouTube tab. Enable **Live video** under Music and lyrics.

Play a video at www.youtube.com/watch and change tabs or switch applications. Open the panel containing the music tile.
A matching playing session supplies only its video in a 384 × 216 frame. Switching back to the YouTube tab is unnecessary.
Windows players keep their existing live window view. YouTube Music keeps its audio controls.
Paused, muted, protected, ad, live streams with no duration and suspended tabs may have no picture.
This does not enable background playback when a site or the browser stops playing.

The extension contacts a local native host for the playing title, artist, duration and time.
While the matching panel is open it also sends video frames, with one request outstanding.
When the panel is closed and lyrics are enabled, only timing and track metadata are used.
No audio, cookies, URLs, browsing history or desktop captures are sent. No network service is started.
Frames are ephemeral. If multiple tabs play the same title and duration, pause all but one.
To disable, remove the extension and run `./register.ps1 -Remove` to unregister the user-local host.

If a recording has a different intro, right-click the line being sung in Lyrics and select **Sync now**.
The signed adjustment in the header resets it. Pilune stores up to 100 adjustments by track identifier in state.json.
