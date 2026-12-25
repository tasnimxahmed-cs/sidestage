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

## Installers without a local setup

`.github/workflows/build.yml` builds Windows and macOS installers on GitHub. Push the
project to a GitHub repository, open **Actions**, run **Build**, and download the results.

They are not code-signed. Windows shows a SmartScreen warning (**More info**, then
**Run anyway**). macOS blocks the first launch until you allow it under
**System Settings > Privacy & Security**.
