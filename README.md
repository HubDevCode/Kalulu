<div align="center">

<img src="docs/immagini/icona.png" width="120" alt="The Kalulu bunny wearing headphones">

# Kalulu

**Spotify and YouTube Music, one player.**

Your Spotify library and YouTube Music's audio in one fast app, written in Rust,<br>
that takes its colours from whatever you're playing.

![Linux](https://img.shields.io/badge/Linux-x64-f28d6e?style=flat-square)
![Windows](https://img.shields.io/badge/Windows-10_and_11-6e8df2?style=flat-square)
![Android](https://img.shields.io/badge/Android-8%2B-7ac77a?style=flat-square)
![Rust](https://img.shields.io/badge/Rust-2024-b7410e?style=flat-square)
[![Sponsor](https://img.shields.io/badge/Sponsor-%E2%9D%A4-db61a2?style=flat-square&logo=github-sponsors&logoColor=white)](https://github.com/sponsors/HubDevCode)
[![GPL-3.0 licence](https://img.shields.io/badge/licence-GPL--3.0-a78bfa?style=flat-square)](LICENSE)

[Website](https://kalulu.vercel.app) · [Download](#download) · [What it does](#what-it-does) · [On your phone](#on-your-phone) · [Shortcuts](#shortcuts) · [Building](#building) · [Questions](#questions)

<img src="docs/immagini/home.webp" alt="Kalulu's home on a computer: quick access, spinning vinyl, lyrics and queue">

</div>

> The pictures use made-up songs, artists and covers.

## Download

Every file is in the [latest release](https://github.com/HubDevCode/Kalulu/releases/latest).

| System | File | Notes |
|---|---|---|
| **Linux** | `Kalulu-<version>-linux-x86_64.AppImage` | Ubuntu 24.04, Debian 13, Fedora 39 or newer, with PipeWire. [Gentoo](#gentoo) needs a few packages |
| **Windows** | `Kalulu-<version>-windows-x64-setup.exe` | 64-bit Windows 10 and 11, no administrator needed |
| **Android** | `Kalulu-<version>-android-universal.apk` | Android 8 or newer, works on all of them |
| Android, smaller | `…-android-arm64-v8a.apk` | Almost every phone |
| Android, x86 | `…-android-x86_64.apk` | Emulators and a few tablets |

<details>
<summary><b>How to install</b></summary>

**Linux.** Make the file executable and open it:

```sh
chmod +x Kalulu-*-linux-x86_64.AppImage
./Kalulu-*-linux-x86_64.AppImage
```

The first time you open it, choose **Install Kalulu**: it moves itself to `~/Applications/Kalulu.AppImage` and shows up in your list of applications, so you can empty your downloads. If you'd rather leave it where it is, it works all the same. To remove it: Settings → App update → Uninstall Kalulu; your settings and music stay.

Signing in to your accounts inside the app needs WebKitGTK (`webkit2gtk-4.1`), which many distributions already have.

<a id="gentoo"></a>**Gentoo.** The AppImage opens on an up-to-date glibc system (2.38 or newer, not musl). A desktop usually has most of what it needs; these are the packages most often missing:

```sh
emerge --ask media-video/pipewire sys-fs/fuse:3 net-libs/webkit-gtk:4.1
```

| Package | What for | Without it |
|---|---|---|
| `media-video/pipewire` | Sound | Doesn't start |
| `media-libs/fontconfig` | Fonts | Doesn't start |
| `media-libs/mesa` or the NVIDIA driver, `x11-libs/libxkbcommon` | The window | Doesn't start |
| `x11-libs/libXcursor`, `x11-libs/libXi` | The window on X11 | Doesn't start on X11 |
| `sys-fs/fuse:3` | Opening the AppImage | Starts only with the command below |
| `net-libs/webkit-gtk:4.1` | Signing in inside the app | Everything else works |

PipeWire also has to be running, or you won't hear anything: on OpenRC, `gentoo-pipewire-launcher` starts it. Without FUSE, open Kalulu like this:

```sh
APPIMAGE_EXTRACT_AND_RUN=1 ./Kalulu-*-linux-x86_64.AppImage
```

**Windows.** Open the installer. The program isn't signed, so SmartScreen may warn you: choose “More info”, then “Run anyway”. It needs WebView2, already there on Windows 11 and on almost every Windows 10.

**Android.** Open the APK and allow installing from that source when your phone asks.

`SHA256SUMS`, next to the files, lets you check they arrived intact.

</details>

## What it does

### A player that changes its look

Spinning vinyl, cover, full-background Canvas or music video: you choose. The whole app follows the song's colours. Stay still for three seconds and the controls fade away, leaving the music and the words; move the mouse and they come back.

| Vinyl and lyrics | Full-background Canvas |
|---|---|
| <img src="docs/immagini/player-vinile.webp" alt="Player with the vinyl on the left and lyrics on the right"> | <img src="docs/immagini/player-canvas.webp" alt="Full-background Canvas with centred lyrics"> |

### Lyrics, word by word

They light up as they are sung and come from ten sources. You can translate them, read their pronunciation, fix them, retime them, and turn them into a card to share, still or as a video.

<img src="docs/immagini/condividi.webp" alt="The window that makes a card out of a song's words">

### DJ Mixer

Kalulu listens to your songs, finds their tempo, key, verses and choruses, then joins them like a DJ would: on the beat, swapping the bass, with filters and echo. It can pick the next best match by itself. On computers it can also split vocals from the backing track. If you'd rather, there's a plain crossfade, or nothing at all.

<img src="docs/immagini/dj-mixer.webp" alt="DJ Mixer with the waveforms of both songs and the transition point">

More in [docs/DJ-MIXER.md](docs/DJ-MIXER.md).

### Visualizer

Six styles and six palettes, in the side panel or full screen.

<img src="docs/immagini/visualizer.webp" alt="Ring visualizer around the cover">

### All your music in one place

Playlists, albums, artists, podcasts, downloads and the files already on your device, in a single library.

| Library | Podcasts |
|---|---|
| <img src="docs/immagini/libreria.webp" alt="Library as a grid"> | <img src="docs/immagini/podcast.webp" alt="Podcasts page"> |

### Stats and Wrapped

How much you listen, to whom, when, and at the end of the year an animated story to watch and share.

| Your listening | Kalulu Wrapped |
|---|---|
| <img src="docs/immagini/ascolti.webp" alt="Listening stats day by day"> | <img src="docs/immagini/wrapped.webp" alt="The artists' race in the yearly recap"> |

### Your sound, and your friends

| Equalizer | Listen together |
|---|---|
| <img src="docs/immagini/equalizzatore.webp" alt="Equalizer with its curve and presets"> | <img src="docs/immagini/insieme.webp" alt="A room with its code, guests and suggestions"> |

<details>
<summary><b>Every feature</b></summary>

**Listening**
- Gapless playback, crossfade and DJ Mixer
- Equalizer with presets, speed and pitch, levelled volume, skipped silences
- Sleep timer, radio from any song, a queue that's still there when you come back
- Downloads for offline listening, and files already on your device
- SponsorBlock to skip the parts that aren't music

**Spotify and YouTube Music**
- Spotify library, playlists, likes and mixes, matched to YouTube Music songs: you can pick another version, and songs Spotify took down still play
- Paste a Spotify, Apple Music or YouTube link in the search to open it
- Search, home, charts, new releases, podcasts and music videos
- NetEase Cloud Music and QQ Music, if you turn them on: search, playlists, charts and lyrics, with songs matched to YouTube Music when your account can't play them in full
- Works without signing in to anything

**Import and export**
- Playlists from Spotify, Apple Music, Deezer, Tidal, Amazon Music, CSV, M3U or plain text, with a report of what came in and what to check
- Libraries and backups from Meld, InnerTune, ViMusic, Kreate, SimpMusic and other apps
- CSV and M3U export, automatic backups, and restoring one can merge it with what you have

**With others, and elsewhere**
- Rooms to listen together, with suggestions to approve
- Music on Google Cast, DLNA, Sonos, FCast and Sendspin (Music Assistant), or on another device running Kalulu
- Discord, Last.fm and ListenBrainz
- Recognises the song playing around you, or the one you hum
- Scans Spotify codes, the bars next to the logo, with the camera or from a picture: no Spotify account needed. The same camera reads the QR code of a Listen Together room

**On your computer**
- Tray icon with controls; choose whether closing the window quits or keeps playing
- Small window, media keys, shortcuts, `kalulu://` links
- Control from scripts and assistants, as JSON or MCP, off until you turn it on

**Looks**
- Material You from the cover's colours, or a colour of your own; light, dark and pure black
- **Minimal app**: one switch, in setup or in Appearance, turns off animations, effects, videos, visualizer and DJ Mixer to use as little processor and memory as possible
- Three mini players, a choice of icons, and a first-run setup that previews your choices, then a short video tour

<img src="docs/immagini/impostazioni.webp" alt="Appearance settings">

</details>

## On your phone

The same app, rethought for fingers: a mini player you can drag, a notification with controls, music with the screen off.

<img src="docs/immagini/telefono.webp" alt="Kalulu on a phone: home, player, lyrics and Canvas">

On small square phones, the ones with a keyboard below the screen, the layout changes by itself. Start typing on any page and the search begins.

<img src="docs/immagini/quadrato.webp" alt="Kalulu on a square screen: home, player and lyrics">

## Shortcuts

| Key | What it does | Key | What it does |
|---|---|---|---|
| `Space` | Play or pause | `T` | Large player |
| `N` · `Ctrl →` | Next song | `F` | Full screen |
| `P` · `Ctrl ←` | Previous song | `L` | Lyrics |
| `←` `→` | Back and forward a few seconds | `Q` | Queue |
| `0`–`9` | Jump to a tenth of the song | `V` | Video |
| `↑` `↓` · `M` | Volume, mute | `D` | Devices |
| `S` · `R` | Shuffle, repeat | `Ctrl K` | Search |
| `Ctrl ,` | Settings | `Ctrl /` | All shortcuts |

## Updates

Kalulu looks for a new version by itself, at most once an hour. When there's one it tells you what's new and, if you want, downloads it and checks it against GitHub's SHA-256. On Windows and Android it then opens the installer; on Linux the new AppImage takes the place of the old one, with the same name and in the same folder, and you only have to restart Kalulu. After an update, the first time you open Kalulu it shows what changed.

Everything is in **Settings → App update**, with the changelog of every version. You can turn the automatic check off.

## Languages

Kalulu starts in English. You can change language in **Settings → Content → App language**.

<!-- languages -->
| Language | Translated |
|---|---|
| English | ██████████ 100% |
| Italian | ██████████ 100% |
<!-- /languages -->

Want to add yours? Run `strumenti/lingue.py --nuova fr`, translate the file it makes in `lang/fr` and add the language to `crates/kalulu-lang/src/lib.rs`. This table is updated by the same script.

## Support

Kalulu is free. If you like it, you can [support it with GitHub Sponsors](https://github.com/sponsors/HubDevCode). The same button is in the app, in **Settings → About**.

## Where it stands

3.0 is a complete rewrite of Kalulu, which used to be written in Go. What has been tested, what hasn't and what's missing is listed item by item in [docs/PIANO.md](docs/PIANO.md) (in Italian). In short:

- **Linux** is the most tested version.
- **Windows** has only been tested in Wine so far, not on a real PC.
- **Android** runs on phones and in the emulator; widgets, Android Auto and vocal separation in the DJ are missing.
- The interface is in English and Italian: see [Languages](#languages).

Found a problem? [Open an issue](https://github.com/HubDevCode/Kalulu/issues) with your system, version and what you were doing.

## Building

```sh
git clone https://github.com/HubDevCode/Kalulu
cd Kalulu
cargo run --release -p kalulu-app
```

On Linux you need Rust, clang, pkg-config, FFmpeg 9 and the development files of PipeWire and fontconfig. The first build takes a while.

<details>
<summary><b>Tests</b></summary>

```sh
cargo test -p kalulu-app               # draws the screens in target/schermate and tries the gestures
cargo run --release -p kalulu-prova    # YouTube audio, analysis and mixing from the terminal
```

</details>

<details>
<summary><b>Packages for Linux, Windows and Android</b></summary>

**Linux.** You need gcc, make, perl and meson. The bundled FFmpeg is 9.1, like the one used to build: if its major version changes, change `linux/ffmpeg.sh` too.

```sh
cargo build --release --locked -p kalulu-app
linux/appimage.sh                      # target/linux/
```

**Windows, from Linux.** You need mingw-w64, Rust's `x86_64-pc-windows-gnu` target, meson, 7z, zip and wine, used only to make the installer.

```sh
windows/pacchetto.sh                   # target/windows/: folder, zip and installer
```

**Android.** You need the SDK with the NDK, and `cargo-ndk`.

```sh
android/apk.sh arm64-v8a x86_64 universale   # target/android/
```

On its own, the APK is signed with a throwaway test key. The real one is passed with `KALULU_KEYSTORE` and `KALULU_KEYSTORE_PASSWORD`, and its fingerprint must match `android/firma.txt`.

</details>

<details>
<summary><b>Publishing a release</b></summary>

GitHub does it all, with `.github/workflows/pacchetti.yml`:

1. update `version` in `Cargo.toml` and write what's new in `docs/versioni/<version>.md`: it's what the app shows after the update;
2. push a tag with the same number, such as `v3.3.0`;
3. GitHub builds and signs the packages and prepares a **draft** release;
4. try the files and publish it: the website turns its download buttons on by itself.

Signing the APK needs the secrets `FIRMA_KEYSTORE` (the key file in base64) and `FIRMA_PASSWORD`.

</details>

<details>
<summary><b>How it's organised</b></summary>

| Folder | What's inside |
|---|---|
| `crates/kalulu-app` | The app and its interface, in [Slint](https://slint.dev) |
| `crates/kalulu-core` | Queue, playlists, reports: ties everything together |
| `crates/kalulu-player`, `kalulu-dj`, `kalulu-stems` | Sound, mixing, vocal separation |
| `crates/kalulu-youtube`, `kalulu-token`, `kalulu-spotify`, `kalulu-cina` | The music services |
| `crates/kalulu-lyrics`, `kalulu-visuals`, `kalulu-wrapped` | Lyrics, animated covers and Canvas, yearly recap |
| `crates/kalulu-data`, `kalulu-files`, `kalulu-import` | Data, files and imports |
| `crates/kalulu-together`, `kalulu-connect`, `kalulu-cast`, `kalulu-remote` | Rooms, other devices, TVs and speakers, remote control |
| `crates/kalulu-desktop`, `kalulu-windows`, `kalulu-android`, `kalulu-phone` | What differs between systems |
| `linux`, `windows`, `android` | Packaging scripts |
| `vendor` | Slint with a few fixes |
| `sito` | The website |
| `docs` | [Plan and status](docs/PIANO.md), [design](docs/GRAFICA.md), [DJ](docs/DJ-MIXER.md) |

</details>

## Questions

<details>
<summary><b>Do I need an account?</b></summary>

No. Without one you can search, listen and save music. Connect Spotify to find your library, connect Google for your YouTube Music one. NetEase Cloud Music and QQ Music work without an account too: sign in to find your playlists.
</details>

<details>
<summary><b>Does the audio come from Spotify?</b></summary>

No. Your library, playlists and Canvas come from Spotify; the audio comes from YouTube Music.

NetEase Cloud Music and QQ Music are different: a song plays from there when it's free or your account can play it in full, and from YouTube Music otherwise.
</details>

<details>
<summary><b>What does it cost? Are there ads?</b></summary>

It's free, it's open source, and Kalulu adds no ads.
</details>

<details>
<summary><b>Could it stop working?</b></summary>

Yes: it relies on services we don't control. When they change something, a new version may be needed.
</details>

## Thanks to

- [Meld](https://github.com/FrancescoGrazioso/Meld), where the features and logic come from, and [InnerTubeX](https://github.com/MetrolistGroup/innertubex)
- [netease-qq-music-api](https://github.com/AstronW/netease-qq-music-api) and [QQMusicApi](https://github.com/L-1124/QQMusicApi), for how NetEase Cloud Music and QQ Music answer
- [Slint](https://slint.dev), [FFmpeg](https://ffmpeg.org), [PipeWire](https://pipewire.org) and [ONNX Runtime](https://onnxruntime.ai)

## Licence

[GPL-3.0](LICENSE). Kalulu is an independent project: it isn't made, approved or endorsed by Spotify, Google, YouTube, Apple, Discord, NetEase or Tencent. Trademarks belong to their owners.
