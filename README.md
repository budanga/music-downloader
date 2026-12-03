# Music Downloader

Music Downloader is a desktop application for downloading and managing audio content. Built with Tauri (Rust), Vite and React, it provides library organization and offline playback in a small, memory-light package.

## Technical Architecture

- **Core**: Tauri 2, with the backend in Rust (`src-tauri/`)
- **Frontend**: React with TypeScript, rendered by the system WebView2
- **Build Tool**: Vite
- **Database**: SQLite (`rusqlite`)
- **Downloads**: yt-dlp and FFmpeg (installed separately; paths are set in Settings)
- **Styling**: Vanilla CSS with a custom design system

## Key Features

- **Automated Downloads**: Retrieve audio from YouTube and YouTube Music links or searches, including whole playlists.
- **Library Management**: Automatic organization of songs, artists and albums.
- **Local Playback**: Integrated audio engine streaming local files, with a live spectrum.
- **Tray Mode**: Optionally keeps running in the system tray, releasing most of its memory while hidden.

## Getting Started

### Prerequisites

- Node.js and npm
- Rust (stable, MSVC toolchain on Windows) and the Tauri CLI: `cargo install tauri-cli`
- yt-dlp and FFmpeg, to download

### Installation

```bash
git clone https://github.com/budanga/music-downloader.git
cd music-downloader
npm install
```

### Development

Starts the app with hot reload for the frontend:

```bash
npm run dev
```

To try it against a copy of a library instead of the real one, set `MUSIC_DOWNLOADER_DB` to the copy's path.

### Checks

```bash
npm run typecheck
npm run lint
npm test
```

### Build and Distribution

Builds the Windows installer into `src-tauri/target/release/bundle/nsis/`:

```bash
npm run build
```

## Project Structure

- `src-tauri`: Rust backend — commands called by the UI, SQLite database, download queue and yt-dlp, the `music://` audio protocol, tray and window behavior.
- `src/renderer`: Frontend application, components and UI state. `src/renderer/src/api.ts` is its bridge to the backend.
- `src/shared`: Type definitions and utilities used by the frontend (the Rust models serialize to the same shapes).
- `resources`: Static assets and application icons.
- `docs/tauri-migration.md`: How the app moved from Electron to Tauri, with memory measurements.

The library lives in `%APPDATA%\music-downloader\music-library.db`.

## License

This project is for personal use and internal distribution.
