<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/banner-dark.svg">
  <img src=".github/assets/banner-light.svg" alt="Soundgnome" width="100%">
</picture>

<br />
<br />

**Your music from Spotify, SoundCloud, and YouTube, as files you keep.**<br />
A self-hosted music library that downloads, tags, sorts, and plays them.

[![CI](https://img.shields.io/github/actions/workflow/status/richyk1/soundgnome/ci.yaml?branch=main&style=flat-square&label=CI)](https://github.com/richyk1/soundgnome/actions/workflows/ci.yaml)
[![License: MIT](https://img.shields.io/badge/license-MIT-a86af4?style=flat-square)](LICENSE)
[![Fork of Soundome](https://img.shields.io/badge/fork_of-Soundome-f4644a?style=flat-square)](https://github.com/barthofu/soundome)

[Get started](#get-started) · [Features](#features) · [Documentation](docs/README.md) · [Changelog](CHANGELOG.md)

</div>

<br />

## What is Soundgnome?

Paste a link, or turn on a playlist. Soundgnome fetches the music, finds the right title, artist, album, and cover, and files it as `Artist/Album/Track` on your own disk. Then you can play it in the web app, on your phone, or in any other player that reads files.

It is picky for you. A song you already have is not stored twice, a better file replaces a worse one, and when it isn't sure about something, it asks.

It started as a fork of [Soundome](https://github.com/barthofu/soundome) by [@barthofu](https://github.com/barthofu). I built it for my own library, so you host it yourself: there is no public version to sign up for.

<br />

## Screenshots

<table>
  <tr>
    <td align="left" colspan="2"><b>Library:</b> everything you have, in one place</td>
  </tr>
  <tr>
    <td align="center"><img src=".github/assets/screenshots/library-light.webp" alt="Album grid with a player below it, light theme" width="420"></td>
    <td align="center"><img src=".github/assets/screenshots/library-dark.webp" alt="Album grid with a player below it, dark theme" width="420"></td>
  </tr>
  <tr>
    <td align="left" colspan="2"><b>Data quality:</b> one question at a time, answered with a swipe or an arrow key</td>
  </tr>
  <tr>
    <td align="center"><img src=".github/assets/screenshots/quality-light.webp" alt="A card that compares two files of the same song, light theme" width="420"></td>
    <td align="center"><img src=".github/assets/screenshots/quality-dark.webp" alt="A card that compares two files of the same song, dark theme" width="420"></td>
  </tr>
</table>

<div align="center">

**On your phone:** add it to your home screen and it opens like an app

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/screenshots/phone-dark.webp">
  <img src=".github/assets/screenshots/phone-light.webp" alt="The library, the player, and Data quality on a phone" width="720">
</picture>

<sub>The artists, songs, and covers in these pictures are made up.</sub>

</div>

<br />

## Features

| Area | Highlights |
| :--- | :--- |
| **Download** | Tracks, albums, artists, and playlists from Spotify, SoundCloud, and YouTube Music |
| **Sync** | Your likes and playlists stay up to date on a schedule, and are exported as M3U8 for other players |
| **Metadata** | Titles, artists, albums, and covers from MusicBrainz, Bandcamp, and Spotify, also recognized by sound with AcoustID |
| **Quality** | Measures how a file really sounds, so a FLAC made from an MP3 doesn't win. Merges identical copies and upgrades to better files |
| **Data quality** | Everything it isn't sure about becomes a card: listen, answer, undo |
| **Player** | Waveforms, queue, equalizer, even loudness, and Last.fm scrobbling |
| **Your own files** | Upload music you already have, and get it tagged and sorted the same way |
| **AI** | Optional: cleans up messy SoundCloud titles with OpenRouter or a local Ollama |
| **Automation** | REST API, [command line](docs/operations/cli.md), and an [MCP server](docs/operations/mcp.md) for AI assistants |

<br />

## Get started

You need [Docker](https://docs.docker.com/get-docker/) with Compose, on an x86-64 machine.

```bash
mkdir soundgnome && cd soundgnome
curl -O https://raw.githubusercontent.com/richyk1/soundgnome/main/docker-compose.yml
mkdir -p data library temp ingest
docker compose up -d
```

Then open <http://localhost:8777> and paste a SoundCloud or YouTube Music link.

Your music ends up in `library/`, and the database and your logins in `data/`. On Linux, those four folders have to belong to user id 1000, which the first user usually is. To update later: `docker compose pull`, then the last command again.

<details>
<summary><b>Build it yourself instead</b></summary>

<br />

The first build takes a while, because it compiles everything.

```bash
git clone --recurse-submodules https://github.com/richyk1/soundgnome.git
cd soundgnome
mkdir -p data library temp ingest
docker compose up -d --build
```

</details>

> [!IMPORTANT]
> Soundgnome has no login of its own. Keep it on your home network, or put it behind something that has one, like a VPN or Cloudflare Access.

- [First steps](docs/getting-started/quickstart.md): what happens after you paste a link
- [Configuration](docs/getting-started/configuration.md): every setting, as a file or environment variable
- [Connect Spotify](docs/guides/spotify.md): needs a Premium account. The Docker image can't download audio from Spotify itself, so it takes Spotify songs from YouTube Music
- [Connect SoundCloud](docs/guides/soundcloud.md): for your likes and original files

<br />

## Documentation

| | |
| :--- | :--- |
| **Use it** | [Playlists and sync](docs/guides/playlists.md) · [Data quality](docs/guides/validation.md) · [Your own files](docs/guides/local-ingest.md) · [AI cleanup](docs/guides/ai-metadata.md) · [Offline](docs/guides/offline.md) |
| **Run it** | [Proxies](docs/operations/proxy-configuration.md) · [Playlist export](docs/operations/playlist-m3u8-export.md) · [Command line](docs/operations/cli.md) · [MCP server](docs/operations/mcp.md) |
| **Understand it** | [Design](docs/architecture/design.md) · [Repository map](docs/architecture/repository-map.md) · [How a download works](docs/workflows/download.md) |

<br />

## Development

A Rust server ([Rocket](https://rocket.rs), [Diesel](https://diesel.rs), SQLite) and a [Svelte](https://svelte.dev) web app. [Development setup](docs/getting-started/development-setup.md) has the details.

```bash
pnpm dev            # server on :8777, web app on :5173
pnpm cargo:test
pnpm cargo:clippy
pnpm web:check
```

<br />

## Thanks to Soundome

Soundgnome builds on [Soundome](https://github.com/barthofu/soundome) by Bartholomé Gili ([@barthofu](https://github.com/barthofu)), who designed and wrote its foundation by hand. This fork includes Soundome's `develop` up to [`b35b249`](https://github.com/barthofu/soundome/commit/b35b249), and Soundome has picked up work from here too. The [changelog](CHANGELOG.md) lists what is different.

<details>
<summary><b>Notes for Soundome's maintainer</b></summary>

<br />

Thanks for bringing my work into Soundome! Take anything you find useful from here. These are the differences worth a look:

- **Names:** Soundome's internal names, `SOUNDOME__` settings prefix, and default port are kept. The Soundgnome name only covers the branding.
- **Data quality (Validations):** tracks flagged `audio_duration_mismatch` don't appear in any tab on `develop`. They do here.
- **Downloads:** a shortened file no longer replaces a complete one, and SoundCloud downloads keep their original metadata when no AI backend is available.
- **Speed:** track lists load their albums, artists, and references in bulk instead of one track at a time.
- **Web app:** it works behind a login proxy such as Cloudflare Access, and buttons no longer stay highlighted after a tap on iOS.
- **Migrations:** `rebucket_drm_validation`, `unflag_finalized_validation`, and `add_track_rating` keep their original `2026-08-16` versions here, because existing Soundgnome databases have already run them. On `develop` they are dated `2026-10-10`, so a database can't move between the two projects without fixing that first.

</details>

Much of this fork was written with the help of AI tools.

<br />

## License

[MIT](LICENSE), the same as Soundome. Use it, change it, share it.

Please only download music you have the right to.
