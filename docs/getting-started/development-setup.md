# Development setup

This guide describes the local setup expected by the current repository.

## Requirements

- Rust stable toolchain
- [Forge](https://github.com/0xtlt/forge), which the `pnpm` scripts use in place of `cargo`. Plain `cargo` works too
- `pnpm`
- `ffmpeg`
- `yt-dlp` (used for YouTube/YouTube Music search and download — see [../operations/youtube-search-configuration.md](../operations/youtube-search-configuration.md))
- SQLite
- `diesel_cli` with SQLite support
- a local `.env` file for server and CLI boot

## Install dependencies

From the repository root:

```bash
pnpm install
cargo install diesel_cli --no-default-features --features sqlite
```

## Initialize the database

```bash
diesel setup
diesel migration run
```

Rocket uses `Rocket.toml` and points SQLite to `data/soundome.db` by default.

## Configure the runtime

1. Review `config.toml`.
2. Create the local `.env` file expected by `dotenvy` in the server and CLI entry points.
3. Ensure any provider credentials you want to use are available through config or environment overrides.

See [configuration.md](configuration.md) for the config shape.

## Start the development servers

```bash
pnpm dev
```

This starts:

- the Rocket server on `http://localhost:8777`
- the Vite frontend on `http://localhost:5173`

To work on the design with a real library, run the frontend against a server that is already up:

```bash
pnpm ux
```

Open `http://localhost:8101`. It uses the server on `http://localhost:8100` unless `SOUNDOME_URL` says otherwise. Saved changes show in the browser at once. Anything you click changes that server's library.

## Useful commands

```bash
pnpm cargo:test
pnpm cargo:clippy
pnpm cargo:fmt
pnpm web:check
pnpm web:build
```

## Deploy to this machine

```bash
pnpm ship
```

Builds this checkout and puts it live when Soundgnome runs from it as a systemd user service. It backs up first, checks the result, and restores the previous version, database included, if a check fails. The server restarts only when its code changed, and never while a task is running. The last five backups are kept.

The defaults are the `soundgnome-server` service, `http://localhost:8100`, and `~/backups`. Override them with `SOUNDOME_SERVICE`, `SOUNDOME_URL`, and `SOUNDOME_BACKUPS`.

## Working notes

- The CLI crate exists but is still minimal.
- The server is currently the main entry point for the end-to-end workflow.
- The frontend build is emitted into `data/web/` and served by Rocket outside Vite development mode.
