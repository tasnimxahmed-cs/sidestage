<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="112" alt="" />
</p>

<h1 align="center">Sidestage</h1>

<p align="center">
  Mix your XR18 from the side of the stage.<br />
  A desktop app for Windows and Mac that runs a Behringer XR18 over the network, with a remote for your phone.
</p>

<p align="center">
  <a href="https://tasnimxahmed-cs.github.io/sidestage/"><strong>Try It in Your Browser</strong></a>
  &nbsp;&nbsp;
  <a href="https://github.com/tasnimxahmed-cs/sidestage/releases/latest"><strong>Download</strong></a>
</p>

![The Mixer tab: 17 inputs and the main mix, with faders, levels, pan, solo and mute](site/images/mixer.webp)

Sidestage takes the place of X AIR Edit. It was made for an a cappella group whose mixing engineer is also on stage, so it has large
controls, reads well in the dark, and is careful with a live PA.

- [What it does](#what-it-does)
- [Download](#download)
- [How far it has been tested](#how-far-it-has-been-tested)
- [Careful with a live PA](#careful-with-a-live-pa)
- [Build it yourself](#build-it-yourself)
- [How it works](#how-it-works)

## What It Does

### Mix

Faders, pan, solo, mute, mute groups, DCAs, all six buses and four FX sends. Choose a send, and the faders set how much of each strip goes there.
The layout fits any window: when strips would get too narrow, some move to another page.

![The faders set the sends to a wedge](site/images/sends.webp)

### Channel

Input, low cut, gate, EQ, compressor, groups, inserts and sends of one strip, on one page.

![The Channel tab with the EQ curve](site/images/channel.webp)

### Effects

A panel for each of the XR18’s 61 effects, with real names and units. The sub octaver, hall, room and stereo delay are drawn as pictures to drag.

![The hall reverb as a picture of its tail and its size](site/images/fx-hall.webp)

### Lineup

Who sings what, into which mic. Each person has a channel strip for each role and a gain for each mic. One button loads them for everyone.

![The Lineup tab with thirteen singers](site/images/lineup.webp)

### Snapshots and the Phone Remote

Drag the mixer’s snapshots into the order of the show. Previous and Next follow it, on the laptop and on a phone. The phone opens a page from the
laptop by scanning a code, so there is nothing to install. It can load the song before or after, and it turns green only when the mixer has confirmed.

<p>
  <img src="site/images/snapshots.webp" width="76%" alt="The Snapshots tab with sixteen songs" />
  <img src="site/images/phone.webp" width="22%" alt="The phone remote with Previous and Next" />
</p>

### Files From X AIR Edit

Opens, edits and saves X AIR Edit’s scenes (`.scn`) and channel strips (`.chn`), with or without a mixer. Before anything is sent, it lists what
would change and warns about gain and 48 V. You choose which parts to send.

![A scene compared with the mixer, with a red box of warnings](site/images/file.webp)

### And the Rest

Routing of every input and output, undo and redo with 100 steps, Solo in PA, connection quality in numbers, a demo mixer, and a light theme.

![The Mixer tab in the light theme](site/images/mixer-light.webp)

## Download

Get the newest version from [Releases](https://github.com/tasnimxahmed-cs/sidestage/releases/latest).

| File | For |
|---|---|
| `Sidestage-Portable-Windows.exe` | Windows 10 and 11. One file, runs from anywhere without installing |
| `Sidestage-Setup-Windows.exe` | Windows 10 and 11, as a normal installed app |
| `Sidestage-Mac-Apple-Silicon.dmg` | Macs with M1 or later, macOS 13.3 or later |

The app is not signed by a developer that Windows or macOS knows, so both ask the first time:

- **Windows:** choose **More info**, then **Run anyway**
- **Mac:** try to open it, then choose **Open Anyway** under **System Settings > Privacy & Security**. Allow the local network when macOS asks, or
  it cannot find the mixer

Then connect the computer to the mixer’s network and choose the mixer from the list. No mixer nearby? Choose **Try It with a Demo Mixer**.

Strips, the order of the songs and settings stay on each computer, not in the app. To take the strips along, use
**Settings > Your Strips > Export** and **Import**.

## How Far It Has Been Tested

This is an early version. Do not use it for the first time at a show: try it with the amps off, or at a rehearsal.

| | |
|---|---|
| Real XR18 | Connecting, live inputs and levels, and changing snapshots from a phone |
| Simulated mixer | Everything else, including lost packets, slow networks and dropouts |
| X AIR Edit 1.8.1 | Files saved here open there with the same values, and the reverse |
| Windows | Used on Windows 11 |
| Mac | Every build is started on a Mac at GitHub. Nobody has mixed with it there yet |

Still missing compared with X AIR Edit: the graphic EQ on buses and the main mix, stereo linking and automix, side-chain filters, the spectrum behind the EQ, choosing what a snapshot
recalls, and the mixer’s own network settings. Both apps can be connected at the same time.

## Careful With a Live PA

- **Dragging is relative.** Touching a fader never makes it jump, and the scroll wheel does nothing
- **Changes are confirmed.** The app reads back what it sent and sends again what was lost
- **Nothing arrives late.** After a dropout, old moves are dropped and the mixer is read again before you can touch it
- **Files go out in stages:** mute, turn down, change, turn up, unmute. Each one waits for the mixer
- **Loading a snapshot is sent once.** Repeating it could undo what you changed in between
- **Some things are left out on purpose.** Sidestage cannot reset the mixer, change its network or delete a snapshot

## Build It Yourself

You need [Node 22 or later](https://nodejs.org), [Rust](https://rustup.rs) and one of these:

- **Windows:** “Desktop development with C++” from the
  [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
- **macOS 13.3 or later:** run `xcode-select --install`

```
npm install
npm run app          # opens the app and reloads it as you edit
npm run app:build    # makes the app and its installer in target/release
```

The first run compiles for a few minutes. Later ones take seconds. An app that was built on the same Mac opens without a warning.

| Command | What it does |
|---|---|
| `npm run app` | The desktop app in development mode |
| `npm run dev` | Only the interface, in a browser, with a pretend mixer |
| `npm run check` | Every test and lint |
| `npm run app:build` | The app and its installer, for the system you are on |
| `npm run site` | The [landing page](https://tasnimxahmed-cs.github.io/sidestage/), at localhost:1421 |
| `cargo run -p xr18-sim` | A pretend XR18 on the real port, for this or any X AIR app |
| `cargo run -p xr18-sim -- 60 60 30` | The same on bad Wi-Fi: 60 to 120 ms late, one packet in 30 lost |
| `npm run fixture` | Renews the browser demo’s data after a change to the simulator |

To make a release, change the version in `package.json`, `Cargo.toml` and `src-tauri/tauri.conf.json`, then push a tag such as `v0.1.2`. GitHub tests it,
builds both versions and publishes them.

## How It Works

The mixer speaks OSC over UDP, where packets can get lost. A Rust core keeps the connection, retries and confirms. The interface is React in a
[Tauri](https://tauri.app) window. It may only ask for a fixed list of things, and only addresses on an allow-list ever reach the mixer.

| Part | What is in it |
|---|---|
| `crates/xr18-core` | The protocol, every parameter with its range, and the connection |
| `crates/xr18-effects` | The 61 effects: names, ranges, units and starting values |
| `crates/xair-files` | X AIR Edit’s files, and what a file would change |
| `crates/roster` | People, roles, mics and gains |
| `crates/phone-remote` | The phone’s page and the small server behind it |
| `crates/xr18-sim` | The pretend XR18, for the demo mixer and the tests |
| `src-tauri` | The window, the file dialogs and saving |
| `src` | The interface |
| `site` | The landing page. It runs the real interface with a pretend mixer |

A fader move is shown at once, merged with others into one packet per 10 ms, and read back 200 ms after the last move. Levels skip React and are
all drawn in one loop.

## Credits

The typeface is [Atkinson Hyperlegible Next](https://www.brailleinstitute.org/freefont/) by the Braille Institute, made to be easy to read.

Not affiliated with or endorsed by Behringer or Music Tribe. XR18 and X AIR are their names.
