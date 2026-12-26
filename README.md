> **Kuntify 0.2.0-alpha.9 · Windows x64**  
> Энэ архив дахь локал хувилбарыг хөрвүүлэх болон мини тоглуулагчийг ашиглах зааврыг [BUILD.md](BUILD.md) файлаас үзээрэй. Доорх төслийн өмнөх тайлбар дахь татах холбоосууд энэ хувилбарт хамаарахгүй.

<p align="center">
  <img src="assets/kuntify_logo.png" width="104" alt="Kuntify logo">
</p>

<h1 align="center">Kuntify</h1>

<p align="center">
  <strong>English</strong>
  &nbsp;·&nbsp;
  <a href="README_RU.md">Русский</a>
</p>

<p align="center">
  <strong>A Windows desktop Spotify player based on Rustify, with its own Kuntify look, mini player, and Kazakh interface.</strong>
</p>

<p align="center">
  <a href="#download"><img src="https://img.shields.io/badge/release-0.2.0--alpha.6-5A67D8?style=flat-square" alt="Kuntify 0.2.0-alpha.6"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-5A67D8?style=flat-square" alt="Platforms: Windows, Linux, macOS">
  <img src="https://img.shields.io/badge/Rust-2021-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust 2021">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/Davidonchik/rustify?style=flat-square" alt="MIT license"></a>
  <a href="https://buymeacoffee.com/Davidonchik"><img src="https://img.shields.io/badge/Buy%20Me%20a%20Coffee-FFDD00?style=flat-square&amp;logo=buymeacoffee&amp;logoColor=black" alt="Buy Me a Coffee"></a>
  <a href="https://t.me/rustify_official"><img src="https://img.shields.io/badge/Telegram-@rustify__official-26A5E4?style=flat-square&amp;logo=telegram&amp;logoColor=white" alt="Telegram: @rustify_official"></a>
</p>

<p align="center">
  <a href="#download"><strong>Download</strong></a>
  &nbsp;·&nbsp;
  <a href="https://buymeacoffee.com/Davidonchik"><strong>Buy me a coffee</strong></a>
  &nbsp;·&nbsp;
  <a href="https://t.me/rustify_official">Telegram</a>
  &nbsp;·&nbsp;
  <a href="LINUX.md">Linux notes</a>
  &nbsp;·&nbsp;
  <a href="MACOS.md">macOS notes</a>
</p>

<p align="center">
  <img src="docs/screenshots/home.png" alt="Kuntify home screen" width="100%">
</p>

Kuntify is not affiliated with Spotify AB. It is a derivative of [Rustify](https://github.com/Davidonchik/rustify), used under the MIT license. The original copyright notice is in `LICENSE`. Playback, login, catalog, caching, and audio processing come from that project; the app does not require the official Spotify client to be installed. In-app updates do not download upstream Rustify builds.

## Screenshots

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/kuntify-home.png" alt="Kuntify home in Mongolian">
      <br>
      <sub><b>Home</b> — Kuntify theme, Mongolian navigation, purple accent</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/kuntify-appearance.png" alt="Appearance settings">
      <br>
      <sub><b>Appearance</b> — accent, background, corners, font size, density</sub>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/mini-over-notepad.png" alt="Compact mini player over Notepad">
      <br>
      <sub><b>Mini player</b> — separate always-on-top window</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/kuntify-game-mode.png" alt="Game mode settings in Mongolian">
      <br>
      <sub><b>Game mode</b> — Тоглоомын горим, with automatic detection</sub>
    </td>
  </tr>
</table>

## Download

Windows builds from this tree are written to `dist/windows/` by `scripts/package-windows.ps1`: a portable `Kuntify-*-windows-x86_64.exe` and a Setup exe. They are not published on the upstream Rustify release page. Spotify Premium is typically required for playback. Unsigned builds can trigger SmartScreen.

<!-- downloads:start -->
<table align="center">
  <tr>
    <td align="center" valign="top" width="30%">
      <br>
      <img src="docs/downloads/windows.svg" width="60" alt=""><br>
      <strong>Windows</strong><br>
      <sub>x64 · Setup</sub><br><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.1.8/Kuntify-0.1.8-windows-x86_64-Setup.exe"><img src="docs/downloads/download.svg" width="154" alt="Download Kuntify for Windows"></a>
      <br><br>
      <a href="#windows-installation">How to install</a>
    </td>
    <td align="center" valign="top" width="30%">
      <br>
      <img src="docs/downloads/macos.svg" width="60" alt=""><br>
      <strong>macOS</strong><br>
      <sub>Apple silicon &amp; Intel · 12+</sub><br><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.1.8/Kuntify-0.1.8-macos-universal.dmg"><img src="docs/downloads/download.svg" width="154" alt="Download Kuntify for macOS (DMG)"></a>
      <br><br>
      <a href="MACOS.md#running-on-a-mac">First launch</a>
    </td>
    <td align="center" valign="top" width="40%">
      <br>
      <img src="docs/downloads/linux.svg" width="60" alt=""><br>
      <strong>Linux</strong><br>
      <sub>x86_64 · glibc 2.39+</sub><br><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.1.8/rustify_0.1.8_amd64.deb"><b>Ubuntu / Debian</b> · DEB</a><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.1.8/rustify-0.1.8-1.x86_64.rpm"><b>Fedora</b> · RPM</a><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.1.8/rustify-0.1.8-1-x86_64.pkg.tar.zst"><b>Arch / Manjaro</b> · PKG</a><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.1.8/Kuntify-0.1.8-x86_64.AppImage"><b>Other distros</b> · AppImage</a>
    </td>
  </tr>
</table>

<p align="center">
  <a href="https://github.com/Davidonchik/rustify/releases/tag/v0.1.8">Kuntify 0.1.8</a>
  &nbsp;·&nbsp; <a href="https://github.com/Davidonchik/rustify/releases/download/v0.1.8/Kuntify-0.1.8-windows-x86_64.exe">Windows portable</a>
  &nbsp;·&nbsp; <a href="https://github.com/Davidonchik/rustify/releases/download/v0.1.8/Kuntify-0.1.8-macos-universal.zip">macOS ZIP</a>
  &nbsp;·&nbsp; <a href="https://github.com/Davidonchik/rustify/releases/download/v0.1.8/rustify-0.1.8-linux-x86_64.tar.gz">Linux tar.gz</a>
  &nbsp;·&nbsp; <a href="https://github.com/Davidonchik/rustify/releases/download/v0.1.8/SHA256SUMS.txt">SHA-256 checksums</a>
</p>

<details>
<summary><strong>Linux terminal commands</strong> · Download and install by distribution</summary>

Choose one block. The packages add Kuntify to your application menu. AppImage runs from the folder where you save it.

**Ubuntu 24.04+ / Debian 13+**

```sh
curl -fLO https://github.com/Davidonchik/rustify/releases/download/v0.1.8/rustify_0.1.8_amd64.deb &&
sudo apt install ./rustify_0.1.8_amd64.deb
```

**Fedora**

```sh
curl -fLO https://github.com/Davidonchik/rustify/releases/download/v0.1.8/rustify-0.1.8-1.x86_64.rpm &&
sudo dnf install ./rustify-0.1.8-1.x86_64.rpm
```

**Arch Linux / Manjaro**

```sh
curl -fLO https://github.com/Davidonchik/rustify/releases/download/v0.1.8/rustify-0.1.8-1-x86_64.pkg.tar.zst &&
sudo pacman -U ./rustify-0.1.8-1-x86_64.pkg.tar.zst
```

**AppImage** · No root access required

```sh
curl -fLo Kuntify.AppImage https://github.com/Davidonchik/rustify/releases/download/v0.1.8/Kuntify-0.1.8-x86_64.AppImage &&
chmod +x Kuntify.AppImage &&
./Kuntify.AppImage
```

For a per-user installation, extract the Linux tar.gz and run `./install.sh` inside the extracted folder. See the [Linux guide](LINUX.md) for runtime dependencies and build instructions.

</details>
<!-- downloads:end -->

### NixOS / Nix (flake)

NixOS and other Nix users can build or run Kuntify directly from `main` with flakes enabled:

```sh
nix run github:Davidonchik/rustify
```

Install it into your profile:

```sh
nix profile install github:Davidonchik/rustify
```

Or add it as a flake input:

```nix
inputs.rustify.url = "github:Davidonchik/rustify";
# ...
environment.systemPackages = [ inputs.rustify.packages.${pkgs.system}.default ];
```

The `.deb`, `.rpm`, Arch, AppImage, and `.tar.gz` downloads remain the standard Linux packages for other distributions.

### Linux package repositories

Kuntify also includes packaging and release automation for Linux repositories and desktop stores:

- **Arch Linux (AUR):** `rustify` source package from `packaging/aur/PKGBUILD` (AUR push runs on release when `AUR_SSH_PRIVATE_KEY` is configured)
- **Flatpak / Flathub:** `kuntify.player`, with a `.flatpak` bundle attached to each GitHub Release and a Flathub-ready manifest in `packaging/flatpak/`
- **Snap Store:** `rustify` from `snap/snapcraft.yaml`, with a `.snap` bundle attached to each release and stable upload when `SNAPCRAFT_STORE_CREDENTIALS` is configured
- **Nix / NixOS:** `nix run github:Davidonchik/rustify`

The packages share the desktop entry, icon, and AppStream metainfo for `kuntify.player`. See [LINUX.md](LINUX.md#package-repositories-and-stores) for package names, installation commands, required secrets, and the one-time Flathub/Snap/AUR setup steps.

## Features

- OAuth device-flow login;
- Home with filters, search, library, playlists, albums, artists, and podcasts;
- queue, shuffle, repeat, autoplay, and smooth track transitions;
- Incremental playback of Ogg Vorbis, FLAC, and local files with a small audio buffer and a disk cache;
- Basic/Pro equalizer (6/12 bands), presets, auto preamp, limiter, spectrum, and effects: Underwater, Underwater Wave, Lo-Fi, Telephone, Echo, Chorus, Reverb;
- Two versions of the interface, Spotify and Liquid Glass, chosen on the first start and in Settings;
- Mix: songs of a playlist blend into each other on the beat, with tempo, key and an editor for every transition;
- Lyrics from Spotify and LRCLIB, highlighted by word, by line, or as a fill;
- Furigana above kanji, and Japanese, Korean and Chinese lyrics in Latin letters, worked out offline;
- Canvas and Discord Rich Presence with a built-in application;
- system media keys and headphone controls: SMTC on Windows, MPRIS2 on Linux, Now Playing on macOS;
- Windows global hotkeys through RegisterHotKey, on by default: Ctrl+Alt+Space plays or pauses, Ctrl+Alt+Left and Ctrl+Alt+Right change the track, and Ctrl+Alt+Up and Ctrl+Alt+Down change the volume. They work while another window, including a fullscreen game, has focus. Change them in **Settings → Playback → Global hotkeys**;
- Spotify DJ for eligible Premium accounts: open DJ beside the volume slider, then type a request, pick a suggestion, or let DJ choose. DJ's spoken introductions bypass the music equalizer. Use **Skip speech** to skip one introduction or **Auto-skip voice** to skip all of them;
- [Spotify Connect (beta)](#spotify-connect-beta) for two-way playback control and device switching;
- GitHub Releases auto-updates in an iOS-style sheet: **Update Now / Not Now**, download progress/pause, and SHA-256 verification;
- one running copy: launching Kuntify again brings the open window forward, and reinstalling closes it automatically;
- Windows: per-user installer and portable `.exe`; Linux: `.deb`, `.rpm`, `.pkg.tar.zst`, AppImage, `.tar.gz`, Flatpak, Snap, AUR, and NixOS/Nix flake; macOS: universal `.dmg` and `.zip`.

## Discord Rich Presence

Open the Discord desktop app and enable **Settings → Discord Rich Presence → Share listening activity** in Kuntify. Kuntify uses its registered Discord application (`1583970475883626640`) through [Discord's desktop RPC](https://docs.discord.com/developers/discord-social-sdk/development-guides/setting-rich-presence#rich-presence-without-authentication). No bot token or separate launcher is needed.

The activity shows the title, artist, and playback progress. For public Spotify tracks and episodes, click the title or cover art to open Spotify. The **GitHub** button opens the [Kuntify repository](https://github.com/Davidonchik/rustify). Discord only shows this button to other viewers. Pausing or stopping playback clears the activity. Resuming restores it at the current track position. Discord's Activity Privacy settings control who can see it.

**Show in Discord as** chooses whose activity Discord shows:

- **Kuntify** (default): the activity described above. Spotify Connect uses a private session then, so Spotify's own card does not appear next to it.
- **Spotify**: the usual Spotify activity, which services like Lanyard read too. Kuntify sends nothing to Discord itself. Link Spotify in Discord under **Connections**, turn on showing it as your status there, and keep Spotify Connect (beta) on in Kuntify.

Completed plays can appear in Spotify listening history, Last.fm, and Wrapped with either choice.

## Spotify Connect (beta)

Sign in to the same Spotify account on both devices and enable **Settings → Playback → Spotify Connect (beta)** in Kuntify.

- To control Kuntify from your phone, select **Kuntify** in Spotify’s device picker.
- To control another device from Kuntify, start playback on that device and use Kuntify’s player bar.
- To move playback, open **Connect** in the player bar and choose a device.

Remote volume control depends on the device. If the slider is disabled, adjust the volume on the device playing the music.

## Proxy

Choose the proxy in **Settings → Proxy**, or with **Proxy settings** on the sign-in screen:

- **Auto** (default) uses the system proxy on Windows and macOS, and the `HTTPS_PROXY` and `ALL_PROXY` variables on every system. It does not read PAC scripts or a system proxy that is SOCKS only.
- **No proxy** always connects directly.
- **HTTP**, **SOCKS4**, and **SOCKS5** need a host and a port. HTTP and SOCKS5 also take a username and password. A SOCKS5 proxy looks up host names itself; with SOCKS4 your system does.

**Apply and reconnect** stops playback and running downloads, and connects to Spotify again. The choice covers everything Kuntify loads, including Spotify Connect and updates. The password is stored like your sign-in: encrypted on Windows and macOS, in a file only you can read on Linux.

## Windows installation

Run the portable `.exe` directly or use **Setup** to install Kuntify for your Windows account.

Open **Setup** or choose **Settings → Install Kuntify** in a portable copy. The default folder is `%LOCALAPPDATA%\Programs\Kuntify`. Click the free space indicator to switch drives, or use **Browse** to choose a folder. The bar shows how much space is in use. Setup adds a Start menu shortcut and, by default, a desktop shortcut. Kuntify opens automatically when installation finishes. You can delete the downloaded installer afterwards.

Updates replace `Kuntify.exe` in place and show a short list of changes once on Home. Reinstalling closes any open Kuntify window before replacing the app, and launching Kuntify while it is already open brings that window forward. To remove the app, use **Settings → Apps → Installed apps** in Windows. Uninstalling keeps your local data and sign-in. Sign out first if you want to remove the saved Kuntify session.

## Platforms

| OS | Build / run |
| --- | --- |
| Windows | `cargo build --locked --release --workspace`, then run `target\release\Kuntify.exe`. Run `.\scripts\package-windows.ps1` to create both downloads in `dist\windows`. |
| Linux | Build from source with `cargo build --release --workspace`; dependencies and run notes are in [LINUX.md](LINUX.md) |
| macOS | The GitHub Actions workflow `.github/workflows/release.yml` builds universal `.app`/`.dmg`/`.zip` bundles; see [MACOS.md](MACOS.md) |

## Building from source

You need Rust (edition 2021) and the system audio/graphics libraries:

- Linux: `libasound2-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`, `libvulkan-dev`, `libssl-dev`, `build-essential`, `pkg-config`;
- macOS: Xcode Command Line Tools (CI uses `macos-15-intel`);
- Windows: MSVC toolchain and Windows SDK.

```sh
cargo build --release --workspace
cargo test --offline --workspace
```

## Support

Kuntify is a free, independent project. If you find it useful, you can support development on [Buy Me a Coffee](https://buymeacoffee.com/Davidonchik).

## Community

Updates and discussion: [Telegram — @rustify_official](https://t.me/rustify_official).

## Data and privacy

Spotify Connect is enabled by default. It registers this installation with Spotify and shares playback state, including the current Spotify track, position, volume, and upcoming tracks. Local files are excluded. You can turn it off in **Settings → Playback**.

When Connect is enabled, Kuntify also reports completed plays to Spotify (recently played / play history, stream summaries, and listening-activity presence) so Recents, Last.fm and stats match the official client. It sends two playback events plus resume-point and presence updates per play, not the full desktop telemetry stream.

Kuntify keeps a local `connect.log` in its data directory for troubleshooting. It records timestamps, connection and playback events, status codes, and retry delays. It resets at 64 KiB and excludes tokens, device IDs, and track details.

Tokens and settings are stored locally:

- Windows: `%LOCALAPPDATA%\rustify`
- Linux: `~/.local/share/rustify` (`$XDG_DATA_HOME/rustify`)
- macOS: `~/Library/Application Support/rustify`

Tokens, keys, and `session.json` are never committed to the repository.

## Code signing

Windows release artifacts are built from this public repository by GitHub Actions. Kuntify has applied to SignPath Foundation for free code signing of Windows releases: *Free code signing provided by SignPath.io, certificate by SignPath Foundation.* Until the application is approved, Windows builds are published unsigned. See [CODE_SIGNING.md](CODE_SIGNING.md) for the signing policy.

## Limitations

- Widevine / MP4 video tracks (music videos, video podcasts) are not supported;
- audiobooks on a free account may require Premium (PlayPlay license 403);
- Connect is experimental. Remote queue reordering, local network pairing, and Jam are unavailable;
- Spotify DJ plays spoken introductions between tracks.

## License and third-party resources

The project code is licensed under [MIT](LICENSE). The binary embeds clean-room PlayPlay resources from [SpotiRip-Lossless](https://github.com/mcbabel/SpotiRip-Lossless), licensed under CC BY-NC-SA 4.0; see `crates/rustify-core/src/playplay/data/NOTICE.md` for details.

Readings of lyrics come from IPADIC (Nara Institute of Science and Technology) and the Unihan database (Unicode, Inc.); their terms are in `crates/rustify-core/src/readings/data/NOTICE.md`.
