# Third-party notices

Everything that ships inside `pilune.exe` and `pilune-clean.exe`. Mockup artwork has its own list in [docs/mockup/assets/LICENSES.md](docs/mockup/assets/LICENSES.md).

- **Product logos** (Claude, ChatGPT, Codex, GitHub, Antigravity, OpenCode, Windows) belong to their owners and only identify the service. Artwork comes from LobeHub Icons (MIT), Devicon (MIT), [Simple Icons](https://github.com/simple-icons/simple-icons/blob/develop/LICENSE.md) (CC0) and [SVG Logos](https://github.com/gilbarbara/logos/blob/main/LICENSE.txt) (CC0). Icon set licenses do not grant trademark rights.
- **Icons of other apps** are not part of the program. Pilune reads them from the apps or from Windows while running.
- **Fonts and interface icons**: full license texts are at the end of this file.

## Local integrations

- [Smooth](https://github.com/fursonek/Smooth) (GPL-3.0, Copyright (C) its contributors). The uninstaller in `crates/platform/src/catalog/uninstall.rs`, the CalDAV reader in `crates/platform/src/plugins/caldav.rs` and the launcher and match integrations in `crates/platform/src/plugins/games.rs` and `games/{cs2,egl,league}.rs` were adapted for Pilune in 2027. They remain GPL-3.0-only.
- [GlazeWM](https://github.com/glzr-io/glazewm) (GPL-3.0, Copyright (C) its contributors). Four files are rewrites based on GlazeWM or a fork of it: the tiling algorithms in `crates/core/src/tiling.rs`, workspace layout rules and default shortcuts in `crates/core/src/desks.rs`, the command vocabulary in `crates/core/src/binds.rs` and window hiding in `crates/platform/src/cloak.rs`. They were adapted for Pilune in 2026, with its own window exclusions and recovery logic. GlazeWM grants no later version, so these files are GPL-3.0-only and Pilune as a whole is distributed under GPL-3.0. Its sample window rules are not included.

- The optional Workspaces widget reads the local WebSocket protocol of [GlazeWM](https://github.com/glzr-io/glazewm). Pilune ships its own client. It does not bundle GlazeWM, its sample configuration or its window rules.

## Device protocols

- VAXEE and Pulsar eS battery commands and ASUS ROG Pelta status reports were checked against [BatteryHub](https://github.com/ferloom/Wireless-Device-Battery-Monitor/tree/0b52cbf77a3dcf62255b8d557134c2c61e344070/src/drivers) by ferloom and contributors (vaxee.rs and rog_pelta.rs, GPL-3.0-or-later), [OpenMouse protocol documentation](https://github.com/OpenMouse-Project/mouse-protocol/blob/main/docs/vaxee-testing.md) (AGPL-3.0) and [pelta-control](https://github.com/jimm0thy/pelta-control#protocol) by jimm0thy (MIT).

- Mouse battery reports were implemented from protocol facts in [BatteryHub](https://github.com/ferloom/Wireless-Device-Battery-Monitor/tree/0b52cbf77a3dcf62255b8d557134c2c61e344070/src/drivers) by ferloom and contributors (steelseries.rs, razer.rs and aw610m.rs, GPL-3.0-or-later). Additional references include [rivalcfg device profiles](https://github.com/flozz/rivalcfg/tree/189ff05f4022d58b9bac5cf388ad4a4b4892fc7f/rivalcfg/devices) (WTFPL), [Rival 650 usage page](https://github.com/flozz/rivalcfg/pull/202), [HaloBattery](https://github.com/Waturus/HaloBattery/blob/11c28fb50ecdddf07d646bce4fb009d967541837/providers/steelseries.py) (MIT) and [AW610M captures by zhanghaotian98](https://github.com/ferloom/Wireless-Device-Battery-Monitor/issues/1069).
- OpenMouse mouse-protocol (AGPL-3.0) documents the [Aerox 3 collection and replies](https://github.com/OpenMouse-Project/mouse-protocol/blob/986b85a995d1b72f50f78fc4b6bbe9bd40186f81/docs/steelseries-testing.md), [Razer interfaces and transaction IDs](https://github.com/OpenMouse-Project/mouse-protocol/blob/986b85a995d1b72f50f78fc4b6bbe9bd40186f81/docs/razer-testing.md) and [captured feature reports](https://github.com/OpenMouse-Project/mouse-protocol/tree/986b85a995d1b72f50f78fc4b6bbe9bd40186f81/captures). No OpenMouse code is included.

- Bluetooth battery reads use the Windows GATT UUID constants for [Bluetooth SIG Battery Service 1.1](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/BAS_v1.1/out/en/index-en.html), section 3.1.

- HyperX Cloud II Wireless device IDs and battery query formats were checked against [HeadsetControl, hyperx_cloud_2_wireless.hpp](https://github.com/Sapd/HeadsetControl/blob/9e52de8b3864ab6f0f662a83d5fc4256bd2b2065/lib/devices/hyperx_cloud_2_wireless.hpp) by the HeadsetControl contributors ([GPL-3.0](https://github.com/Sapd/HeadsetControl/blob/9e52de8b3864ab6f0f662a83d5fc4256bd2b2065/license)).

- SteelSeries Arctis Nova 5 and 7 device IDs and battery replies follow HeadsetControl's [steelseries_arctis_nova_5.hpp](https://github.com/Sapd/HeadsetControl/blob/9e52de8b3864ab6f0f662a83d5fc4256bd2b2065/lib/devices/steelseries_arctis_nova_5.hpp), [steelseries_arctis_nova_7.hpp](https://github.com/Sapd/HeadsetControl/blob/9e52de8b3864ab6f0f662a83d5fc4256bd2b2065/lib/devices/steelseries_arctis_nova_7.hpp) and [steelseries_arctis_nova_7p.hpp](https://github.com/Sapd/HeadsetControl/blob/9e52de8b3864ab6f0f662a83d5fc4256bd2b2065/lib/devices/steelseries_arctis_nova_7p.hpp) by the HeadsetControl contributors ([GPL-3.0](https://github.com/Sapd/HeadsetControl/blob/9e52de8b3864ab6f0f662a83d5fc4256bd2b2065/license)).

- Standard HID usage identifiers follow the [USB-IF HID Usage Tables 1.5](https://www.usb.org/sites/default/files/hut1_5.pdf), Generic Device Controls and Battery System pages. Windows HID parser bindings come from the windows crate listed below.

- Logitech product IDs, HID++ addressing, version query, battery registers, charge states and approximate levels follow [Solaar](https://github.com/pwr-Solaar/Solaar/tree/master/lib/logitech_receiver) (descriptors.py, device.py, base.py, hidpp10.py, hidpp10_constants.py, hidpp20.py and common.py). Copyright 2012–2013 Daniel Pavel and 2014–2024 Solaar Contributors. GPL-2.0-or-later, used under GPL-3.0-or-later.

## Rust libraries

Generated from `cargo metadata --format-version 1 --locked` for the whole workspace, including build dependencies and other platforms. Versions with the same name and license are listed once. SQLite inside `libsqlite3-sys` is in the public domain.

| SPDX license | Libraries |
|---|---|
| (MIT OR Apache-2.0) AND ISC | rqrr |
| (MIT OR Apache-2.0) AND Unicode-3.0 | unicode-ident |
| Apache-2.0 | alacritty_terminal |
| Apache-2.0 OR MIT | atomic-waker, concurrent-queue, equivalent, fastrand, indexmap, pin-project-lite, polling, vte |
| Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | linux-raw-sys, rustix, rustix-openpty |
| MIT | libsqlite3-sys, lru, qrcodegen, redox_syscall, rsqlite-vfs, rusqlite, sqlite-wasm-rs, winnow, zmij |
| MIT OR Apache-2.0 | arrayvec, base64, bitflags, cc, cfg-if, crossbeam-utils, errno, find-msvc-tools, futures-io, hashbrown, hashlink, hermit-abi, home, itoa, libc, lock_api, log, miow, parking_lot, parking_lot_core, piper, pkg-config, proc-macro2, quote, regex-automata, regex-syntax, roxmltree, scopeguard, serde, serde_core, serde_derive, serde_json, serde_spanned, shlex, signal-hook, signal-hook-registry, smallvec, syn, thiserror, thiserror-impl, toml_datetime, toml_edit, toml_parser, toml_writer, unicode-width, windows, windows-collections, windows-core, windows-future, windows-implement, windows-interface, windows-link, windows-numerics, windows-reference, windows-result, windows-strings, windows-sys, windows-targets, windows-threading, windows-time, windows_aarch64_gnullvm, windows_aarch64_msvc, windows_i686_gnu, windows_i686_gnullvm, windows_i686_msvc, windows_x86_64_gnu, windows_x86_64_gnullvm, windows_x86_64_msvc |
| MIT OR Apache-2.0 OR Zlib | cursor-icon |
| MIT/Apache-2.0 | fallible-iterator, fallible-streaming-iterator, g2gen, g2p, g2poly, vcpkg |
| Unlicense OR MIT | aho-corasick, memchr |
| Zlib | foldhash |

## quirc (via rqrr)

```
quirc -- QR-code recognition library
Copyright (C) 2010-2012 Daniel Beer <dlbeer@gmail.com>

ISC License
===========

Permission to use, copy, modify, and/or distribute this software for
any purpose with or without fee is hereby granted, provided that the
above copyright notice and this permission notice appear in all
copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL
WARRANTIES WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE
AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL
DAMAGES OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR
PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER
TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR
PERFORMANCE OF THIS SOFTWARE.
```

## Hanken Grotesk

```
Copyright 2021 The Hanken Grotesk Project Authors (https://github.com/marcologous/hanken-grotesk) HankenGrotesk-Italic[wght].ttf: Copyright 2021 The Hanken Grotesk Project Authors (https://github.com/marcologous/hanken-grotesk)

This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
http://scripts.sil.org/OFL


-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.

```

## Fluent UI System Icons

```
MIT License

Copyright (c) 2020 Microsoft Corporation

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

```

## Phosphor Icons

```
MIT License

Copyright (c) 2023 Phosphor Icons

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

```

## Meteocons (weather icons)

```
MIT License

Copyright (c) 2020-2024 Bas Milius

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## RustyFiles (theme palettes and community theme catalog)

The 14 built-in dark themes (Deep Tide, Glacier, Charcoal, Ink, Vampire, Fjord, Sage, Graphite, Onyx, Smoke, Espresso, Obsidian, Carbon, Storm) and the 1,276 dark themes in the theme store come from the rustyfiles project (`themes/*/theme.toml` and `themes.json`, MIT license). Each theme in the store shows its author.

```
MIT License

Copyright (c) 2026 Özer Güzel (gelenmedya)

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

Authors of the community themes in the theme store (496 authors):

2u841r, Aatricks, Abara, Abdur-Rahman A. Bilal, Abhinav Sarkar, Adam Sharif, adorabilis, Adrius, AdventureX, aefly, Aejkatappaja, aejkatappaja, agrippa, Ahmed Ash, Aidan Lavis, Akiyama Kohane, Al-Pharaday, Alan, Albert Skonieczny, Alex Zappa @ FreshJuice.dev, Ali, Ali Nayreez, Aliaksei, Alison Oliveira, Alistair Smith, Almela, Alok Meshram, Amirali Beigi, Anatoly Tsyplenkov, Andreas Kull, Andrej Aratov, Andres, Andrew Carter, Andrew Sen, Andrew Zhuk, Andrii Stavskyi, Anthony, Anton Zavalniuk, Anubis, Aqua, Argus Mono contributors, arifzeeshan, Aris Ripandi, Armin Chanchian, Arnold Rodriguez, Artem Krinitsyn, L1NC5, Arthur Brussee, Arti Villa, Arturo Negrete, Arun, Aryan Bhardwaj, Aryan Kathawale, Athan Xiao, Atlas Kaisar, Auguste Bercovici, axatbhardwaj, Ayu Theme contributors, shamsghi, Ayush Bhat, Bas Wind, bashln, Leo, beastdestroyer, chpxu https://github.com/chpxu, devinaxo, Ben Hamment, Berkant Ay, Bhavya Dang (bhavyadang.in), Bilal, BinaryMoura, Bipin Thapa, BitsByD, bkataru, Blankeos, blaqat, boycsuk, Bret Comnes, Brian J. Gamble, Brian Ortega, Brooks Swinnerton, Tim Chmielecki, Kevin Gyori, Bruno Zalcberg, brunoocrv, Brunowilliang, Bryan Buchanan, Bushenzie, c0mpiler, Caio Landgraf, cange, Carlos López, Catppuccin, Catthode, Celio Reyes, Chadderbox, Monokai Vibrant Amped, chenmijiang, ChocolateNao, Chris Lockard, ciathefed, Clay Loveless, Codigrate, ColasssNotMe, Colin Lienard, Cooper Maruyama, CraftQuill, cringoleg, Cristiano Almeida, Daksh Sharma, Dalpat Singh, Dalton Menezes, Damir Karashev, Daniel Fry, Daniel Hillmann, Daniel Schmidt, Daniel Zarifpour, Danielle Maywood, Daniil Shilo [tokiory], Danilo Campos, Dar Zaccaro, David C Cavalcante, Takk™ Innovate Studio, David Pait, David Worms, Davide Luzi, DCCXXV, Definitely Not A Titan, dekunocode, Denis Trotsenko, devalexandre, devidb, Dhanush S Gowda, Dharam Dhurandhar, Diogo Pereira, distributed-intelligence, Dogxi, Dominik Berger, Douglas Muratore, Drew Chase, DROO, Duc Nguyen, Dustin Turner, Dylan Fontaine, Ed Heltzel, Edney Osf, Eduardo, Egor Kuznetsov, Eh, eivs, Emmanuel Vernet, envoidia, Enzo Suares, Eric Buess, Erik Praznovský, Etan Heyman, Ethan Gilmore, Yair Chan, Eugene Bokhan, Evan Simpson, everdrone, Evgenii Gorodilov, Evgenii Kislichenko, Evgenii Sergeev, ewan, ewwwdp, fabrialberio, fajriyan, Fan4_Metal, FedaykinDev, Felipe Lima, felipetesc, fermeridamagni, FernaandoJr, Filip, Finorion, fleetingecho, Flynt Theme, Foorack, Foreglow, Foxoman, Francisco Bach, franqong, Franz Gollhammer, Fred Marques, Freethinkel, Fyelne, EliverLara, cange, Gabriel Aderaldo, Galib, gebeto, Gentrit Halili, George Aidonidis, Georgy, Gerson Dantas, Ghostvox, Giossue, Graham Rounds, guba, Gurvir Randhawa, Gustavo Dias, gxanshu, Hai Nguyen, hakimi, Hampus Sjöberg, HarryC919, HarshNarayanJha, Micheal Andreuzza, Hassan Zaidi, hazicy, HearthCode, heliosgraphics, Heritage Themes, hexqnt, Hichem Fantar, Hilrein (github.com/hilrein), Hima Aramona, Hleb Bury, Hoang, huangkairan, hyperdevstuff, iamanuclearwarhead, Iftekhar, Ignasius, Igor Alexey, Ihor Horun, Ihor Manzii, Ilya Ashchepkov, imkarmona, Inderjeet Singh, injirez, Ioseb Koplatadze, isaiah hamilton, Isheunopa Ralph Mhonde, Islam Bekbuzarov, isunjn, Ivan Zuzak, Ivanopulo124, Jackson Makinda, Jacob Coffee, Jad Madi, Jade Fisher, Jakub Karp, jansol, Jayvic San Antonio, Jean Tinland, Jeff Schuil, Jens Lystad, JenuelDev, Jigyansu Nanda, jjsalinas, Jokwa, Jonah Möller, Josef Bisits, Neal Mckee, Josh Huntley, Jovanni Lo, Juan Vásquez, Jules Sorensen, Julian Graf, justKevv, jxshwa, Kaem Viotto, Kainoa Kanter, Kasparas Bilkis, Kasper Henningsen, kcamcam, kde-community, jovi-j, keith, Kenny Heard, Kevin Beltrão, kim, Kim Nørgaard, kirqe, Konstantin Tereschenkov, kr-aman-sharma, kreek, Kunal Arora, kurokirasama, Kusuma, BoyeDarat, Kyle McDonald, Kyoka-Suigetsu, lancewilhelm, Laura Thiel, Laurence L, Leandro Pinheiro Rosa, leisure462, leolorenzato, Lewin Probst, Liffindra Angga Zaaldian, Lilyyy411, Living Code, Llewellyn Adonteng Paintsil, LooSheng, Cursor Editor Team, Lucas Souza, Luciano Ratamero, Luis Markmann, Luke Dunwoody, LukianovII, Léo Fernandes, Madhanmaaz, Madi Zhanbyrtayev, Magnus Pladsen, maikel, malleroid, Manikandan, Manikandan B, Manoj Joshi, Markos Narinian, Karl Oskar Joosep Nurm, martellev, Martin Ryberg Laude, Marvellinus Vincent, Mathieu Souflis, Matt McKenna, Matthew Goodman, Mauricio Coelho, MaxGB23, Maël Colomé, mcdays94, memiux, menduz, Mert Deveci, Mete Sirin, Michael Andreuzza, Mike Hamrah, mikemcbride, mkhamat, Morteza Jamshidi, MrCoolBay, MSH-01, Muddyblack, Namito Kawane, narcilee7, Nathan Brodin, nauvalazhar, Navin Peiris, NeroWolfe75, Ngonidzashe Mangudya, Nguyen Dang Vinh, Micheal Andreuzza, Nicholas Myrick, NickTriez, Nidal Bakir, Niels Segers, Nikita Pashinsky, Nikita Prokopov, ningfangbin, Nobin Khan, nstlgy, Okan KARAMAN, Ollayor M, Oneptica, Onurcan Sever, Oryan, Oxidescheme, oxnan, RegEx The Cat, Ozzy (ddoemonn), p3rception, p404, Panxiaoan 🍃, Paulo-Camacho, Pavel Lozinsky, Pavle Sokic, Pedro Nhamirre, Per Ragnar Edin, Philipp Schaffrath, Phillip Bronzel, Pierre Nel, pierrecomputer, Piyush Kacha, Pjort Kat, Prakash Kumar Jha, Priyanshu, Pustur, gabors0, Pyae Sone Aung, Clay Tercek, pyncz, qinains, qnbhd, Rafał Hirsch, Raj Joshi, RajaSunrise, Rajzik, Rakshit, randoneering, rangaNP, Ratul Maharaj, regnull, Reza Tavasoli, Ricardo Araújo, Richard Linssen (adapted from Microsoft's theme), Rick-VA, rm_reins, Robert Patterson, Roman Hnatiuk, Rosen Kanev, Roter-S, Ruslan Kurchenko, rvdeguzman, Ryan Brue, Ryan Furrer, Ryan Leckey, Sachin Jangir, Sai Nimmagadda, Salvador Hernández Galindo, Samet Aylak, Samuel Onoja, Fabian Bergström, samurmaykrr, Santiago Molina, seizure16, Semen Loktionov, Sequel, Sergei Metlenkin, Sergio García Mondaray, Sergio Jovanotti, Serhii Boreiko, shoenot, Sina Mombeiny, SkyLissh, slaps-keyboard, Slipstream Max, small-frappuccino, Smit Patil, Smyrnis Giannis, Snehasish Dawn, Soheil Fouladvandi, Sonja, sonodima, Specy, spences10, Sreetam Das, srijonp4, ssaunderss, Stamen Georgiev, Stas Syritsyn, Stefan Cosma, Michael Kühnel, Stefano, Stelath, Steve Simkins, stpn48, subframe7536, sunaipa, SuperGregM, Superset Theme Contributors, SwiftlyDaniel, Szymon Kabelis, Tad Scritchfield, Taha YVR, Takeshi Yu, talison-cardoso, taotao7, Taras Woronjanski, TCeason, TensorFoundry, tensorfoundrylabs, teziovsky, thekodeking, Thijs Lander, Thom Morais, Thomas Simmer, Tim Dang, Timothy Cole, TizTech, TMS Outsource, tokiory, Tomas Hurrell, tomopumipumi, Trace Panic, ugi-dev, UNO Leo, Valery Murashko, Valery Sergeeva, Vatsal Sanjay, Viktor Persson, Vitali Tsimoshka, VitMach Converted from VS Code Pace Dark by Fabian Hilleh, Vivy Technologies Co., Limited, Vlad Gerasimov, WangWindow, WaveCo, Webhooked, webhooked, WeitingChen, Wlad Paiva, x, Xander, xeind, Xero, xproklyatx, Yamura, Yannick Boog, Yathin K, Yefimov Valentyn, Youpele, Your Name, Yuri Nezdemkovski, Yusef Karim, yuukiLike, yuzu, Zacess, zaitsev-av, zangetsu, Zeke John, Zephiris Evergreen, Zeraphim, Zev Ross, Ziani Taha, Zied Yousfi, ZZZ Nano Theme Contributors, Zé Poças, フランソワ, 👤 codebabel

## [LobeHub Icons](https://raw.githubusercontent.com/lobehub/lobe-icons/master/LICENSE)

MIT License

Copyright (c) 2023 LobeHub

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## [Devicon](https://raw.githubusercontent.com/devicons/devicon/master/LICENSE)

The MIT License (MIT)

Copyright (c) 2015 konpa

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS
FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

## [Skill Icons (mockup)](https://raw.githubusercontent.com/tandpfun/skill-icons/main/LICENSE)

MIT License

Copyright (c) 2022 tandpfun

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

Plugin logos (Home Assistant, Codeforces, Bluesky, Last.fm, Hacker News, Todoist, Toggl Track, Cờ vua~Chess, AniList, Formula 1, Epic Games, On this day / Wikipedia, Mastodon, WakaTime, AdGuard Home): Simple Icons 15.0.0 (CC0-1.0, https://github.com/simple-icons/simple-icons/tree/15.0.0). Steam and Polar: SVGL (MIT, https://github.com/pheralb/svgl). League of Legends, Counter-Strike 2 and Dub: Dashboard Icons (Apache-2.0, https://github.com/homarr-labs/dashboard-icons). Names and logos belong to their owners, only identify the app or service, and do not imply sponsorship.

Subscription logos: Simple Icons 15.0.0 (CC0-1.0, https://github.com/simple-icons/simple-icons/tree/15.0.0) and LobeHub Icons (MIT, https://github.com/lobehub/lobe-icons, compared with Simple Icons 16.41.0, with Pilune's own GitHub Copilot and Cursor shapes reused). Names and logos belong to their owners, only identify the service, and do not imply sponsorship.

## Unicode emoji data and annotations

The emoji picker uses [emoji-test.txt](https://www.unicode.org/Public/emoji/latest/emoji-test.txt) and names and keywords from [Unicode CLDR](https://cldr.unicode.org/). The following [Unicode License v3](https://www.unicode.org/license.txt) covers both datasets.

```text
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 1991-2027 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.
```
