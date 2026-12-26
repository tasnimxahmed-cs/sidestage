# Sidestage

A fast, modern desktop app for controlling a Behringer XR18 from Windows or macOS.
"Sidestage" is a working title.

Not affiliated with or endorsed by Behringer or Music Tribe.

## Run it

You need [Node 22+](https://nodejs.org), [Rust](https://rustup.rs) and one platform kit:

- **Windows:** "Desktop development with C++" from the
  [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
- **macOS 13.3 or later:** run `xcode-select --install`

Then, in this folder:

```
npm install
npm run app          # opens the app and reloads it as you edit
npm run app:build    # makes an installer in target/release/bundle
```

The first run compiles for a few minutes. Later ones take seconds.

No mixer nearby? Choose **Try It with a Demo Mixer** on the first screen, or load a scene or
channel strip from X AIR Edit there and edit it.

## Commands

| Command | What it does |
|---|---|
| `npm run app` | Desktop app in development mode |
| `npm run dev` | Interface only, in a browser at localhost:1420, with fake data |
| `npm run check` | Every test and lint. Run it before calling anything finished |
| `npm run app:build` | Installers for the system you are on |
| `cargo run -p xr18-sim` | A pretend XR18 on the real port, for this or any X AIR app |
| `npm run fixture` | Regenerates the browser demo's data after changing the simulator |

## Packages

| | Windows | Mac with Apple silicon (M1 and later) |
|---|---|---|
| Portable | `npm run app:build -- --no-bundle` makes `target/release/sidestage.exe`. Copy that one file anywhere | The app itself, `Sidestage.app` in `target/release/bundle/macos` |
| Installer | `npm run app:build` | The same command makes a `.dmg` |
| Has to be built on | Windows | A Mac |
| Needs | WebView2, which is part of Windows 11 and of nearly every Windows 10 | macOS 13.3 |

The strips, the order of the songs and the settings stay on each computer, not in the app. Take the strips along with
**Settings > Your Strips > Export**, and **Import** on the other one.

`.github/workflows/build.yml` builds all of them on GitHub, without a Mac of your own: push the project to a GitHub
repository, open **Actions**, run **Build**, and download the results. In a private repository this uses up the free
allowance, a Mac's minutes about ten times as fast as Linux's.

Nothing is signed by a known developer. Windows shows a SmartScreen warning the first time (**More info**, then
**Run anyway**). A Mac blocks a **downloaded** app the first time: try to open it, then choose **Open Anyway** under
**System Settings > Privacy & Security**. An app that was built on the same Mac opens at once. The first time it looks
for a mixer, macOS asks about the local network: it has to be allowed.
