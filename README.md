<div align="center">

<img src="docs/mockup/assets/pilune.svg" width="96" alt="">

# Pilune

**A fast, good-looking taskbar replacement for Windows 11.<br>Made for everyone who loves to customize their taskbar.**

[![Build](https://github.com/JunnDung/pilune/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JunnDung/pilune/actions/workflows/ci.yml)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-e09a78)](LICENSE)
![Windows 11](https://img.shields.io/badge/Windows-11-2b7de9)
![Rust](https://img.shields.io/badge/Rust-stable-b7410e)
[![Good first issues](https://img.shields.io/github/issues/JunnDung/pilune/good%20first%20issue?label=good%20first%20issues&color=7057ff)](https://github.com/JunnDung/pilune/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22)

[Website](https://junndung.github.io/pilune/) · [Install](#install) · [Features](#features) · [Contribute](CONTRIBUTING.md) · [Plugins](docs/plugins.md) · [Tiếng Việt](README.vi.md)

</div>

<a href="docs/media/pilune.mp4"><img src="docs/media/pilune.avif" width="100%" alt="A three-minute film of what Pilune does: the pill, colors from your wallpaper, lyrics, replies, Start, Alt+Tab, window layouts, touchpad gestures, Control Center, clipboard, screenshots, files, focus, task manager, cleanup, 49 widgets, 29 plugins, themes and settings"></a>

<div align="center"><a href="docs/media/pilune.mp4">Watch the film with sound</a> (3:12)</div>

> [!NOTE]
> Pilune is young. It runs on the maintainer's PC but has seen few other machines. Expect rough edges, and please [report them](https://github.com/JunnDung/pilune/issues/new/choose). One command brings the Windows taskbar back at any time.

## Why

The Windows taskbar shows which apps are open. Pilune also shows what you are doing: the song and its lyrics, the timer, the next meeting, the message you can answer without leaving your work.

It is for everyone who wants a taskbar of their own. Choose the edge, the shape, the colors, the widgets and what each click does, and turn off whatever you do not need. A new install starts simple, with Start, your apps and the status icons.

Pilune is native Rust drawing through Direct2D and Windows.UI.Composition. There is no Electron and no web view.

During everyday use on the development PC, the bar held **35 MB** of private memory shortly after starting and **45 to 47 MB** after an hour. One sampled minute took about **0.1 %** of a 16-thread CPU, and the average since startup was 0.27 %.

## Features

Every animation below is Pilune drawing its own interface. Almost everything can be turned off, moved or hidden in Settings, and features that need an account or a tool you do not have stay out of the way.

|  |  |
|---|---|
| **Every day** | [Bar](#bar) · [Pill](#pill) · [Music and lyrics](#music-and-lyrics) · [Notifications](#notifications) · [Start](#start) · [Alt+Tab and window layouts](#alttab-and-window-layouts) · [Control Center](#control-center) · [Clipboard](#clipboard) · [Screenshots and images](#screenshots-and-images) · [Files and downloads](#files-and-downloads) |
| **Make it yours** | [Themes and wallpaper](#themes-and-wallpaper) · [Settings](#settings) |
| **Time and plans** | [Focus and time](#focus-and-time) · [Calendar, mail and subscriptions](#calendar-mail-and-subscriptions) |
| **Looking after the PC** | [Task manager](#task-manager) · [Clean up](#clean-up) |
| **More tools** | [Ask AI](#ask-ai) · [Terminal](#terminal) · [Coding](#coding) |
| **Widgets and plugins** | [All 60 widgets](#all-60-widgets) · [All 54 plugins](#all-54-plugins) |
| **Shortcuts, privacy and recovery** | [Shortcuts](#shortcuts) · [Privacy and recovery](#privacy-and-recovery) |

### Every day

#### Bar

<img src="docs/media/bar.webp" width="100%" alt="Window previews, the app menu, the system tray and the quick menu">

- Replaces the Windows taskbar on any edge, with a separate position for each display. Keep it on every display or only the ones you choose, such as just the second monitor. On shared edges, pause on the last two pixels before crossing to reveal a hidden bar. Each display can show only its own apps.
- Floats away from the edge, or attaches to it with a notch like a MacBook. The pill can sit at the left, center or right of the bar, between the widgets you choose, stand apart, or move to the opposite edge.
- Adjust its height, width, opacity and corners. Maximized windows next to a floating bar can get rounded corners too.
- Pinned and open apps with their real icons. Magnify on hover, labels, one icon per window, a “not responding” mark, custom icons.
- Choose **Only this icon** to enlarge the icon under the pointer while its neighbors stay in place.
- Drop files on an app icon to open them with that app. Hold over the icon to bring its window forward. If several windows are open, hold over a preview, then drag into that window.
- Choose **In use** to follow the active window across displays. Touch another display’s edge with the pointer to bring its bar out temporarily. The space reserved for each bar stays the same.
- The bar can turn solid while a window is maximized on that display and return to its usual background when you restore the window.
- Window previews on hover, also for minimized windows. Turn on **Show the whole window** to see it in its own place while you rest on a preview. Drag to reorder, or drop apps into named groups that open together. A click on an app minimizes or restores it, and can do so for all its windows.
- Pin folders next to your apps: drop one on free space, then click it to see its newest files, open them or drag them out.
- App icons show unread counts, and browsers with several profiles show the picture of each profile.
- Put widgets in four areas of the bar and lock them in place. Apps sit at the start, center or end, or anywhere a slider puts them.
- App menu: the app's own Jump List tasks, new window, run as administrator, open file location, pin, hide, keep a window always on top, move it to another display, uninstall, close all windows, force quit.
- Its own system tray, with icons you can hide, keep visible or walk through with the arrow keys.
- Shows which app is using the microphone or camera.
- CPU, GPU, memory and disk numbers can stay away until they pass a limit you set.
- Status icons for Wi-Fi, sound, battery, keyboard and notifications. Hide any of them, or put them in the order you like. Click the input language to switch it in every app. Vietnamese typing apps such as UniKey, EVKey and OpenKey stay on the bar with their own icon.
- Auto-hide never, always, when a window is maximized or when one overlaps the bar. While music or a video plays, an auto-hidden pill can stay out, show briefly when it changes, or never come out on its own. Browser videos can stay off the pill. Right-click the bar to turn auto-hide on or off.
- In fullscreen apps the bar hides completely, or appears after touching the edge for 0.3 s without taking input from a game.
- Scroll over a playing app to change its volume, with Ctrl for brightness and Shift for 1 % steps. The wheel and the touchpad can each be reversed.
- Wi-Fi, sound, battery and the clock can each open their own page. Turn it on in Settings.
- Double-click or middle-click empty space to show the desktop, open Task manager, mute, take a screenshot, open Start or hide the bar.
- Under **Displays**, choose an action for each corner of the screen. Hold the pointer there briefly to run it. Corners stay off in fullscreen and where displays meet.
- Clock with 12 or 24 hours, seconds, weekday, lunar date, several date formats, on one line or two. The 12 or 24 hour choice also applies to widgets, reminders and Settings.
- Your own command buttons, with the open project folder as a variable.
- Experimental workspaces with optional tiling and your own shortcuts, and a preview before taking over GlazeWM settings. The bar can also list the workspaces of a running GlazeWM. Off by default.
- Experimental Stage groups apps into workspaces and shows waiting windows as live cards on either screen edge.

#### Pill

<img src="docs/media/pill.webp" width="100%" alt="A message, volume, headphones, a download, an agent and a focus session on the pill">

<img src="docs/media/pages.webp" width="100%" alt="Opening the timer, file shelf, layouts, to-do and coding time from the panel">

- The center of the bar. It shows the clock, music, timers, downloads, agents waiting for you, changes in volume or brightness, Caps Lock and Num Lock, and new notifications.
- Right-click the pill to hide it temporarily. Move to the screen edge to bring it back.
- Hover or click to open the panel. Scroll, drag, use the arrow keys or the dots to change pages.
- Build your own pages: add, rename and delete pages, drag tiles between them, choose from every widget and plugin.
- Drop a file on the pill to keep it on the shelf.
- See who is in your Discord voice channel and who is talking. A **Discord** item on the bar shows their avatars; point at it to mute, change volumes or leave. Drag it off the bar and it becomes a bubble at the left or right edge of the screen, one avatar per person, with a green ring around whoever is talking. Drag it back or use **Put on the bar** in the controls; exclusive fullscreen games still cover the floater. [Discord voice](docs/discord-voice.md) is experimental. Only app owners and invited testers can sign in, subject to RPC approval. Controls require a separate grant.
- Add an open app in Settings > Pill > Arrange tiles > + App. Pick a window on its page or drag it onto the open panel. Choose Return to desktop to undo.
- Type “dentist at 15:00” to add an event, or anything else to add a task.

#### Music and lyrics

<img src="docs/media/lyrics.webp" width="100%" alt="Lyrics lighting up word by word over an animated cover">

<img src="docs/media/music.webp" width="100%" alt="Music in the main panel, with colors from the cover">

- Cover, title, progress and controls for any app that reports to Windows media controls, including browsers.
- In **Music and lyrics**, enable **Ignore automatic browser previews** to hide silent previews when the title does not match the foreground browser tab. Other tabs can share the same audio session.
- The pill takes its colors from the cover, with an animated waveform.
- Synced lyrics from Better Lyrics with LRCLIB fallback that light up word by word, on the pill or as a full page. When a song has only line timing, word timing is estimated.
- With lyrics enabled, Pilune asks [Better Lyrics](https://docs.betterlyrics.org/) for cached lyrics by title, artist, album and duration. LRCLIB receives title, artist and duration if word timing is unavailable or the answer has to be checked against a second source. Pilune stores the track details and any lyrics in plain JSON in `%LOCALAPPDATA%\Pilune\lyrics` (up to 32 MiB). It stops using cached lyrics after seven days and empty results after 15 minutes. Files remain until overwritten or deleted.
- Drag to scroll the lyrics, follow again, copy a line or the whole song.
- Lyrics running early or late? Right-click the line being sung and choose **Sync now**. Pilune remembers the timing for that recording.
- Sleep timer: stop the music after 15, 30 or 60 minutes or at the end of the song, from the clock button on the lyrics page or by typing “stop music in 30 minutes” in Start.
- Show the original script, a romanization or both. Chinese and Korean lyrics without a romanization get one on your PC, using a library that ships with Windows.
- Optional animated covers from Apple Music, with three quality levels and a local cache.
- Optional live picture of the browser or player window while a video plays, in the music tile. Nothing is recorded or sent.
- With the optional [YouTube extension](tools/youtube/README.md) for Chrome and Edge, the music tile shows just the video, even behind other tabs, and lyrics stay on time with it.
- Playing music keeps the pill when a video starts elsewhere.

#### Notifications

<img src="docs/media/notifications.webp" width="100%" alt="Answering a message from the pill">

- Windows notifications arrive on the pill. The corner banner is hidden while Pilune runs, and restored when it stops.
- Open a notification to reply, choose an option or press the app's own buttons. Calls, alarms and reminders stay until you act.
- List of recent notifications, with dismiss, clear all, muted apps and a display time from 3 to 15 seconds. Press and hold one to pick several, then mark them read or delete them.
- Hold notifications while an app is fullscreen, then see one short summary when you leave. Off by default.
- Turn on quiet mode for an hour, until this evening, until tomorrow morning or until you turn it off. The bell on the bar is crossed out meanwhile.
- Quiet mode, and a Messages widget for Zalo, Messenger, WhatsApp, Telegram and other chat apps, with the number of unread messages.

#### Start

Choose **Uninstall** in Start to open the registered uninstaller or Steam. Store packages require confirmation. If the match is uncertain, Windows shows the installed apps list.

In **Settings → Start and search**, enable **Open Start from its taskbar button** to keep taskbar icons in place.

<img src="docs/media/start.webp" width="100%" alt="Searching, calculating and adding an event from Start">

- Opens with the Windows key, ready to type. Searches apps, projects, files, Steam games, Windows settings, Pilune settings and widgets. Accents are optional.
- Home shows pinned apps, projects with their Git state and recent files. Drop one pinned app on another to make a folder.
- All apps opens from a button or at the end of the page, as a list or a grid, and can jump by letter.
- Drag an edge to resize Start. It remembers a size for each display.
- Press Space or F3 on a file to preview it.
- Details beside each result, with actions: run as administrator, open file location, pin, hide, uninstall, open in VS Code, T3 Code or the terminal.
- Typing also does things:
  - calculations and units, such as “5 km in miles”
  - “shut down in 30 minutes” or “sleep at 23:30”, with a countdown on the pill
  - a timer or a focus session, by typing minutes
  - a local port, to open it in the browser
  - volume, brightness, Wi-Fi, Bluetooth, dark mode, night light, quiet mode and airplane mode
  - a calendar event or a task
  - `!g`, `!b`, `!ddg`, `!cc`, `!q`, `!k` or your own prefix to search the web
  - a question for the AI
- Sleep, restart and shut down, with a second press to confirm. Hibernate is there too when Windows has it turned on.
- Hold Shift when confirming Restart to open Windows recovery options.
- Open USB drives from Control Center or choose **Eject** and wait for confirmation before unplugging.
- Right-click your name or open Settings → Start to use your Windows picture, choose a local image or show initials.
- Use your own picture as the background of Start, and show a Phone Link card with the titles of your latest phone notifications. Both are off by default.

#### Alt+Tab and window layouts

<img src="docs/media/switcher.webp" width="100%" alt="Switching windows and filtering them by typing">

- Three styles: live previews, icons or a list. Adjust the size, dimming, titles and key hints. Minimized windows show their last picture.
- Type to filter, press 1–9 to jump, Delete to close.
- A quick tap switches directly and never draws the panel. The delay is adjustable.
- It can stay open after you release Alt: choose with the arrow keys, Enter or a click.
- Show windows from all displays or only the one under the pointer.
- Arrange windows in two columns, three columns, one large and two small, or a grid. Save positions under a name and restore them.

#### Control Center

In **Settings → Notifications and focus → Focus and screen time → Modes**, start with Work, Gaming or Night, or create your own. Choose quiet mode, dark mode for apps, power, sound, stay awake, a window layout, bar auto-hide and apps to open. Leave any setting unchanged. Select a mode in Control Center, search its name in Start or record a shortcut. Select it again to end it. You can also choose weekdays and start and end times. Pilune restores settings you left alone and keeps opened apps running.

<img src="docs/media/control.webp" width="100%" alt="Volume, Wi-Fi, Bluetooth, sound and displays">

- **Wi-Fi:** scan, join, disconnect, show or copy the password, or let a phone join by scanning a QR code, signal, channel, speeds, IP and MAC addresses.
- **Mobile hotspot:** turn it on and see its name, password and QR code. PCs with a 4G or 5G modem also get a mobile data switch.
- **Bluetooth:** scan, pair with a code or PIN, connect, disconnect, forget.
- **Switches:** airplane mode, quiet, night light, dark mode.
- **Stay awake:** for an hour, until you turn it off, or until the coding agent finishes.
- **Displays:** duplicate, extend or one screen only. Brightness per display, including external monitors that support it, or one slider for all of them. A new refresh rate reverts by itself if you do not keep it.
- **Sound:** output device, volume per app, microphone mute and sensitivity. Save the output, volume and microphone under a name, then apply them here or by searching for the name in Start. A missing device shows an error.
- Volume and brightness sliders can show their percentage.
- **Power:** saver, balanced, performance, and every Windows power plan.
- **Batteries** of the PC and of connected mice, keyboards, headphones and game controllers, such as Xbox, DualSense, DualShock 4, Switch Pro and Joy-Con. A bolt marks the ones that are charging.
- Screenshot, clipboard, settings, lock, sleep and shut down.

#### Clipboard

<img src="docs/media/clipboard.webp" width="100%" alt="Searching, filtering, previewing and formatting copied items">

- Win+V opens the last 30 items: text, code, commands, links, colors, images and files.
- Use the emoji button by the search box or type `:` first to find an emoji. Enter types it without changing the clipboard. Ctrl+Enter copies the selected emoji or clipboard item without pasting.
- Drag copied files, or an image from its row or preview, to another app or folder. Images arrive as a full-size PNG. A copied screenshot flies to the pill, where you can drag it straight away. Pilune screenshots are also draggable from screenshot history.
- Search, filter by type, preview with Space, paste with 1–9. Ctrl+click or Shift+click picks several items to delete or drag out together. Up to 50 pinned text items are stored encrypted.
- Show copied text or a link as a QR code to open it on a phone.
- Fix text before pasting: format or minify JSON, Base64, URL encoding, trim, change case, sort lines, remove duplicates.

#### Screenshots and images

<img src="docs/media/screenshots.webp" width="100%" alt="Selecting an area and drawing on it">

- Press Win+Shift+S or Print Screen. Drag an area, click a window or take the full screen.
- Pick another shortcut, or give the keys back to Windows, in Settings → Start, windows and keys → Screenshots. You can also include the visible Pilune settings window in captures.
- Arrow, rectangle, pen, text, numbers, mosaic and highlighter, with undo and redo.
- Get text from the image with Windows OCR, or select individual words and lines right on the capture. Scan QR codes to copy their contents or open validated `http`/`https` links. Name the file from its content, if you turn that on.
- HDR screens are captured with natural brightness.
- History of the last 20. Resize or convert to JPEG or PNG, without GPS metadata.
- **Screen recording:** pick an area, a window or a whole display and choose **Record**, or press Win+Shift+R. Include the sound of the PC, your microphone and the pointer as you like. The pill shows the time, pauses and stops, and you can drag the finished MP4 straight from it. It records 30 or 60 frames per second with the video encoder of your graphics card.

#### Files and downloads

<img src="docs/media/files.webp" width="100%" alt="Sorting the Downloads folder and following downloads">

- **File shelf:** drop files on the pill and drag them out later, one or several at once. Press Space to preview pictures, text, PDF and video. Only paths are kept, and a file you rename or move is still found.
- **Sort files:** see what waits, pick by type or by month, and read which files go where. Add your own rules by type, name, age, size and the site a file came from. Preview before moving, sort new files at once, undo, and recover if a run was interrupted.
- **Downloads:** several connections per file, pause and resume. Magnet and torrent links go to hyperdownload when it is running. Browser downloads show on the pill: click a finished one to open it, or find the last five in the Clipboard panel.
- The expanded pill keeps release notes and ready updates clickable. The active notification stays at the same height as the collapsed pill. Scroll over it to move the widget list.
- Expand the pill to see active downloads on its home page. Steam and Epic Games are included. Turn either one off in **Settings → Plugins and services**. These two local integrations only use the pill and need **Downloads on pill**.

### Make it yours

#### Themes and wallpaper

<img src="docs/media/themes.webp" width="100%" alt="Colors following the wallpaper, then five themes">

- Colors from your wallpaper, 17 built-in themes, or 1,276 more in the gallery, including Catppuccin, Nord, Dracula and Tokyo Night.
- The bar can also follow the color of the app you are using.
- When Wallpaper Engine is your desktop, Pilune takes colors and the wallpaper preview from its active wallpaper on each screen.
- Choose dark, light or follow Windows, which can turn dark by itself at sunset or at an hour you set. Pair it with wallpaper, vivid wallpaper, Mica, Mica dark, Acrylic, frosted glass, liquid glass or a solid background. Your own accent and background colors, with contrast fixed for you.
- Adjust corners, outline, shadow, edge gap, bar height, icon size, text size and weight, and animation style and speed.
- Search Settings for **Icon spacing** to adjust the gap between apps from 6 to 18 px (default 9 px). The bar updates as you drag. With 16 px icons, the minimum gap is 12 px to keep each button at least 28 px wide.
- Save themes, or share one as a short `pilune-1:` code.
- Wallpaper per display, from public-domain paintings of the Cleveland Museum of Art, Wallhaven, or your own folder.

#### Settings

Drag any edge or corner to resize Settings. The minimum size is 480 × 320 logical pixels.

Launch Pilune again to open Settings or return to the page you were using.

<img src="docs/media/settings.webp" width="100%" alt="Moving through Settings and searching for “hide bar”">

- An overview with a small picture of your screen: click a part to change it. The search understands phrases such as “hide bar”.
- Changed settings are marked. Reset one page and undo it, or reset everything with a backup.
- Read the release notes in the app, or copy system details for a bug report. Pilune never sends them by itself.
- Export and import a `.pilune` file, without addresses, private paths or secrets.
- New versions download in the background and install the next time Pilune opens. Turn this off in Settings → System → Updates and about.
- Screen readers can read Pilune and use its buttons, and the bar works from the keyboard.
- English, Vietnamese, Spanish, Portuguese (Brazil), French, German, Italian, Polish, Russian, Turkish, Indonesian, Japanese, Korean, Simplified Chinese and Traditional Chinese. Most are first drafts: [corrections are welcome](CONTRIBUTING.md#add-a-language).

### Time and plans

#### Focus and time

<img src="docs/media/focus.webp" width="100%" alt="Starting a focus session">

- Focus for 15, 25, 50 or any number of minutes, linked to a task. Optional breaks of 5 minutes, or 15 after four sessions.
- Minimizes the apps and websites you list while a session runs. Five-minute exceptions from the pill. Seven-day chart.
- Set daily app limits in Screen time or its settings. The pill warns five minutes before time runs out, then offers 15 more minutes or the rest of the day. Apps stay open.
- Timer, stopwatch with laps, countdown to a date, world clock, eye break reminders, screen time, and how much of the day, month and year is gone.
- **Background sounds:** rain, waves, wind, and brown, pink or white noise, with their own volume. They can stop after 15 to 60 minutes or with your focus session. Pilune makes them on your PC.
- **Teleprompter:** a script under the webcam, with speed control, optional pause when you stop speaking, and hiding from screen sharing.

#### Calendar, mail and subscriptions

<img src="docs/media/planning.webp" width="100%" alt="Calendar, mail, subscriptions, to-do and notes">

- The [CalDAV plugin](docs/plugins.md#caldav-in-the-calendar) syncs events into this calendar over HTTPS. Choose which calendars to read in the plugin or under **Calendar and reminders**. In Calendar, Today and pill reminders, click an event with a chevron to show or hide its description, location and meeting link. Join stays available separately.
- **Calendar** from Google, Outlook or any ICS link, with optional Vietnamese lunar dates in Gregorian mode. Two reminders and a Join button for online meetings.
- **Calendar systems:** Settings → Calendar and reminders → Calendar system offers **Gregorian** (default), **Jalali** (Solar Hijri) and **Hijri** (Islamic, Umm al-Qura). The month grid, the **Today** home tile and the dates on the bar follow it. **Keep Gregorian dates** shows both: Gregorian months, with the other date beneath each day.
- **Today week strip:** with both dates on, each of the seven weekday columns shows its Gregorian day in the circle and the other day underneath. For example, December 30, 2026 shows `30` above `9` in Jalali and `21` in Hijri. The first day of a month there also shows the month number, such as `1/11`. Selecting a day shows the events for that same civil day.
- **Date pill and bar date:** both dates also appear here, for example `Wed, Dec 30 / Dey 09`. Side bars use two compact date lines. The existing **Calendar** widget and **Today** tile use the same calendar setting; show the standalone widget with Settings → Widgets → Calendar → Show on bar. Event timestamps and reminders are unchanged. Existing `jalali = true` settings select Jalali mode when `mode` is absent; an explicit `mode` takes precedence.
- **Week starts:** choose **Monday**, **Sunday**, or **Saturday** in Settings → Calendar and reminders → Week starts. The month grid, Today week strip and seven-day charts follow this choice. A new install starts with the day your Windows region uses.
- **Mail:** unread count, senders and subjects from several accounts. You can enter the IMAP host, port, security (TLS, STARTTLS or none on a private network) and sign-in name, or use app passwords and automatic discovery (TLS by default). Google and Microsoft browser sign-in needs an [app registration](docs/mail-sign-in.md).
- **Subscriptions:** renewals and trials with reminders, and totals per month and year for each currency.
- **To-do** wraps long tasks. Pin a task or the full list above other windows and drag the panel between displays.

### Looking after the PC

#### Task manager

<img src="docs/media/taskmgr.webp" width="100%" alt="Processes, performance, history, connections and startup">

- Opens with Ctrl+Shift+Esc in place of the Windows one, if you want.
- **Processes:** grouped, as a tree or flat. Search by name, PID, path or `:port`. Signature, command line, parent, threads, open ports, priority and efficiency mode. Ends one process, several or a whole tree, and refuses to end the ones Windows needs.
- Warns when a process keeps opening handles.
- **Performance:** CPU with performance and efficiency cores, memory, disks, network and GPU.
- **History:** up to 30 days, with sleep and shutdown marked. Click a point to see the top five apps.
- **Connections:** TCP and UDP, with the process behind each one.
- **Speed test:** download, upload and latency from the Network card, with your last results. It uses speed.cloudflare.com and runs only when you press the button.
- **Charge reminder:** the pill tells you to unplug at 80, 90 or 100%. Choose the level in the battery card.
- **Startup:** enable, disable and remove entries, and clear the ones whose file is gone.

#### Clean up

<img src="docs/media/cleanup.webp" width="100%" alt="Scanning, choosing and cleaning">

- Scans temporary files, thumbnails, shader caches, crash reports, browser and app caches, the recycle bin and old Windows updates.
- Finds npm, pnpm, Yarn, Bun, pip, uv, Cargo, Go and Gradle caches, and build folders of projects you have not touched for a while.
- Shows the free space, large files, temporary files and recycle bin of each fixed drive.
- Says for each group whether it is safe, has to be downloaded again or is gone for good. Nothing is deleted before you press twice.
- **Free up RAM:** choose the areas, or do it automatically above 90 %. Automatic runs skip the areas that can cause lag.

### More tools

#### Ask AI

<img src="docs/media/chat.webp" width="100%" alt="Asking a question and reading the answer">

- Alt+C opens a chat that uses Claude Code, Codex, Antigravity, Cursor, Command Code or an API key of your own. Each tool remembers its own model.
- Claude Code can read files, use the web, edit files, run commands or call your MCP servers. Codex can search the web and link to its sources. All of this stays off until you turn it on.
- Shows Markdown, code and math. Chats stay in memory and disappear when Pilune exits.

#### Terminal

<img src="docs/media/terminal.webp" width="100%" alt="Running commands in the drop-down terminal">

- Win+` drops a terminal down from the bar. The session keeps running while hidden.
- Tabs for PowerShell, Command Prompt, Git Bash and WSL. Ctrl+Shift+A opens an administrator tab.
- Tabs show whether a command is running, waiting or done.
- Asks before pasting several lines. Shell, height and font size are adjustable.

#### Coding

<img src="docs/media/coding.webp" width="100%" alt="Git, GitHub, AI usage, the PC and dev ports from the bar">

<img src="docs/media/agents.webp" width="100%" alt="An agent asking for approval, then finishing">

- **Agents:** the coding agents running in T3 Code, and which one waits for approval or an answer. Pilune tells you when one finishes and opens its thread.
- **AI usage:** 5-hour and weekly limits of Claude, Codex, Antigravity and, if you turn them on, Cursor and Command Code, several accounts each, with the reset time and whether the rest will last at your current pace. The ChatGPT and Antigravity apps are enough, no command-line tool is needed. The Claude app needs one extra sign-in.
- **Projects:** branch, uncommitted files and unpushed commits. Open in VS Code, T3 Code or the terminal.
- **GitHub:** pull requests, review requests, checks and your contribution graph, through the `gh` you already signed in to.
- **Dev ports and Docker:** what listens on which port. Open it, stop it, start and stop containers.
- **Servers:** checks your URLs every minute, with response times.
- **Coding time** per editor and day.
- **Tools:** JSON, Base64, URL encoding, hashes, UUID, Unix time, number bases, text and JWT.
- **Color picker:** HEX, RGB, HSL, OKLCH and contrast, from anywhere on screen.

### Widgets and plugins

#### All 60 widgets

**Habits** lets you choose weekdays, check off today’s tasks and track streaks. Pick Today, Grid or Year on the desktop. Click **Touch keyboard** on the bar to open the Windows keyboard.

<img src="docs/media/widgets-time.webp" width="100%" alt="Time and weather widgets">

<img src="docs/media/widgets-work.webp" width="100%" alt="Work and online widgets">

<img src="docs/media/widgets-pc.webp" width="100%" alt="PC widgets">

<img src="docs/media/widgets-code.webp" width="100%" alt="Code widgets">

Widgets go on the bar, in the pill, or on the desktop. The five marked * do not go on the bar.

**Lyrics** follows the song line by line. Choose two lines, a scrolling list or words over the cover. Click to open the lyrics page.

**On the desktop:** put a widget right on your wallpaper in a small, medium or large size. Right-click it in the panel, or choose it in Settings → Bar → Desktop. Drag it where you like: it snaps to a grid, remembers its display and stays behind your windows. Drag widgets between the bar, pill and desktop, or from Add widget in Settings → Bar → Desktop. Drop on the closed pill for the home page. Press Esc to cancel. Turn off Drag widgets anywhere on the same settings page to use clicks. Choose a face for each widget, such as the next few hours of weather, a monthly calendar, clock dials, battery rings or a dot for each day of the year. Try six looks on your wallpaper, then choose the accent and typeface for one widget or the shared style. Hover for the menu, drag the music timeline or use the timer and month buttons directly.

Photos shows a local picture or cycles through a folder every 5 minutes, 30 minutes, hour or day. Click the widget to choose the source in Desktop settings.

Dress them all alike or one by one: frosted glass, liquid glass, acrylic, a solid color, the theme, or no background at all. Set the color, blur, opacity, text color, corners, border and shadow with a live preview on your own wallpaper. They tilt toward the mouse with a soft light.

| Group | Widgets |
|---|---|
| Code | Projects, AI usage, GitHub, Dev ports, Servers, Coding time, Tools, Color picker, Agents* |
| PC | PC, Network, Latency, Clean up PC, Drives, Recycle bin, Battery, Device batteries, Uptime, Screen time, Shortcuts, Touch keyboard |
| Time | Subscriptions, Clock, Calendar, World clock, Timer, Focus timer, Stopwatch, Countdown, Eye breaks, Time progress |
| Weather | Weather, Air quality, Sun, Moon |
| Work | Background sounds, Wallpaper, Apps, Workspaces, Habits, To-do, Teleprompter, Notes, Clipboard, File shelf, Sort files, Screenshots, Downloads, Unit converter, Daily quote, Lyrics, Now playing*, Notifications*, Layouts*, Photos* |
| Online | Exchange rates, News, Mail, Messages, Discord |

#### All 54 plugins

[Local plugins](docs/plugins.md#local-plugins-in-this-build)

- CalDAV syncs the calendars you choose.
- Steam shows download progress from local logs and manifests.
- Epic Games shows queue progress from launcher files and its window.
- CS2 shows scores and match alerts through Game State Integration.
- League of Legends shows scores and respawn countdowns from the local client.
- RustCord shows unread badges from notifications and window titles.

<img src="docs/media/plugins.webp" width="100%" alt="Every bundled plugin">

| Kind | Plugins |
|---|---|
| Home | Home Assistant, AdGuard Home |
| Sport | Football, Formula 1 |
| Entertainment | Airing for AniList, TV shows, Last.fm, Bluesky, Mastodon |
| Games | Chess, Game deals |
| Planning | Todoist, Toggl Track, Public holidays |
| Learning | Hacker News, Codeforces, On this day, Earthquakes |
| Payments and sales | Stripe, Paddle, Lemon Squeezy, Gumroad, Polar, Dodo Payments, Shopify |
| Websites and traffic | Google Analytics, Search Console, Plausible, DataFast, Dub |
| Building and running software | Vercel, Supabase, Sentry, Linear, Resend, Service status, WakaTime |
| Packages | npm, crates.io, PyPI |
| AI balance | OpenRouter, DeepSeek |
| Audience | YouTube, X, Instagram |
| Markets and practice | Stocks, Crypto, LeetCode |

Services that support it offer browser sign-in or reuse the official command-line tool you are already signed in to. Others take a key, which is checked before it is saved. [Setup for each plugin, and how to write your own](docs/plugins.md) with one TOML file.

### Shortcuts, privacy and recovery

#### Shortcuts

| Keys | Action |
|---|---|
| Win | Start |
| Win+S, Win+Q | Search |
| Alt+Space | Search, if you turn it on |
| Win+A | Control Center |
| Win+N | Notifications |
| Win+V | Clipboard |
| Win+B | System tray |
| Win+T | Focus app icons. Use the arrow keys to move, Enter to open, Shift+F10 for the menu and Esc to leave |
| Win+X | Quick menu, with sleep, hibernate, sign out, restart and shut down. Press the letter shown beside an item to choose it |
| Win+1…9 | Open or switch to an app. Add Shift for a new window |
| Win+Ctrl+1…9 | Switch to the last active window of an app or group |
| Win+Alt+1…9 | Open an app or group menu |
| Win+` | Terminal |
| Alt+Tab | Switch windows |
| Alt+C | Ask AI |
| Ctrl+Shift+Esc | Task manager |
| Win+Shift+S, Print Screen | Screenshot |
| Win+Shift+R | Record the screen |
| Volume keys | Volume on the pill |

Each one can be given back to Windows in Settings → Start, windows and keys → Keyboard shortcuts. The Windows key alone can be blocked in fullscreen games.

On the icons of the bar:

| Mouse | Action |
|---|---|
| Click | Open, minimize or restore |
| Shift+click | Open another window |
| Ctrl+click | Go through the windows of the app |
| Ctrl+Shift+click | Run as administrator |
| Middle-click | Open another window, or close the last used one if you choose that in Settings |
| Drop files on an icon | Open them with that app, if it accepts them |

**Touchpad gestures:** swipe or tap with three or four fingers to switch apps, change the volume or track, move between workspaces, or open Start, Control Center, notifications, the clipboard and more. They need a Precision Touchpad and are off by default: turn them on in Settings → Start, windows and keys → Keyboard shortcuts, and set the same gestures to Nothing in Windows.

#### Privacy and recovery

- No telemetry and no Pilune account. Settings → System → Privacy and data lists every address your current setup contacts. Details in [PRIVACY.md](PRIVACY.md).
- Keys and passwords live in Windows Credential Manager.
- Hide Pilune from screen shares, recordings and screenshots that respect Windows capture settings, under **Privacy and data**.
- Administrator rights are optional. One helper, approved once, handles shortcuts in elevated apps and deeper RAM cleanup. Details in [SECURITY.md](SECURITY.md).
- A second process watches the bar. If the bar stops unexpectedly, the Windows taskbar comes back and Pilune restarts.
- `pilune.exe --restore` brings the Windows taskbar back at any time.

### About these images

Pilune's own renderer drew every panel here, and a [test](crates/app/tests/readme/mod.rs) runs the real app code to reach them. A script then joined those frames into animations and added the desktop, the pointer, the key hints and the transitions, so these are not screen recordings. The film at the top is made the same way, and its music was written in code for this project. The songs in the film are invented, its covers and wallpapers are public-domain paintings, and its figures are samples. The pictures inside window previews are illustrations. Weather, air quality, sun times, exchange rates, news, npm, crates.io, PyPI, crypto and service status show real public data from late December 2026, with London as the location. Everything that would be personal is sample data: notifications, mail, projects, processes, networks and business figures.

The songs are real: *Blinding Lights* by The Weeknd and *Kill Bill* by SZA, with covers from the iTunes catalog. The covers belong to their owners and are shown only as an example of the player. Lyrics come from LRCLIB. They are under copyright, so every line except the current one is blurred here. The app shows them all. The moving cover is the one Apple Music provides for the album.

## Install

Pilune officially supports Windows 11 (x64). Get `Pilune-Setup.exe` from [Releases](https://github.com/JunnDung/pilune/releases), or [build it](#build-from-source). It installs for the current user without administrator rights, lets you choose the language and the folder, starts with Windows as soon as you sign in, and keeps itself up to date from GitHub Releases. The installer is not code-signed yet, so SmartScreen may warn about an unknown publisher. Compare the SHA-256 on the release page first. See the [code signing policy](docs/code-signing.md).

**Windows 10 22H2 (x64, build 19045) compatibility is experimental.** Pilune uses a solid background for frosted glass and opens Windows Settings for Focus assist and Night light. Search omits several Windows 11 settings pages. The installer, system tray and taskbar restoration still need testing on Windows 10.

**To get the Windows taskbar back**, run this in PowerShell, or uninstall Pilune in Windows Settings → Apps:

```powershell
& "$env:LOCALAPPDATA\Programs\Pilune\pilune.exe" --restore
```

Pilune sends no telemetry. [PRIVACY.md](PRIVACY.md) lists every connection a feature can make, and [SECURITY.md](SECURITY.md) explains the optional administrator helper.

## Build from source

Install stable Rust (MSVC), Visual Studio Build Tools with *Desktop development with C++*, and the Windows SDK. Then:

```powershell
git clone https://github.com/JunnDung/pilune
cd pilune
cargo build --locked --release -p pilune -p pilune-clean
.\target\release\pilune.exe            # start
.\target\release\pilune.exe --restore  # stop and bring the taskbar back
```

`.\tools\package.ps1` builds the installer.

## Contributing

Bug reports from other PCs help most right now, especially with unusual monitors, scaling, laptops or Windows builds. If you want to write code, pick a [good first issue](https://github.com/JunnDung/pilune/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22), read [CONTRIBUTING.md](CONTRIBUTING.md) and see [how Pilune fits together](docs/architecture.md). Issues and pull requests are welcome in English or Vietnamese.

### Roadmap

- Testing on more PCs, displays and Windows builds
- A code-signed installer
- Live wallpapers
- Lower memory and CPU use, release after release

Open work is in the [issues](https://github.com/JunnDung/pilune/issues). What has changed is in the [changelog](CHANGELOG.md).

## License and credits

Pilune is released under [GPL-3.0](LICENSE). Its own code is GPL-3.0-or-later, and files based on [GlazeWM](https://github.com/glzr-io/glazewm) and [Smooth](https://github.com/fursonek/Smooth) are GPL-3.0-only. See [third-party notices](THIRD-PARTY-NOTICES.md) and [artwork credits](docs/mockup/assets/LICENSES.md). The painting is Thomas Cole's *View of Schroon Mountain* (1838), Cleveland Museum of Art, CC0. Product names and logos belong to their owners. They identify integrations and imply no affiliation or endorsement.
