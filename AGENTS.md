# AGENTS.md

Guidance for AI agents working on Ollada.

The rules shared by every Rust desktop app are imported below. This file only adds what is specific
to Ollada, and wins where the two differ.

@~/.claude/rust/RULES.md

## Project

Ollada is a light image viewer for **Linux and Windows** (not macOS), written in Rust with
`gpui-kit` and telaio. It takes the place of Gwenview, with the look of telaio.

The design is an Artifact: https://claude.ai/artifact/Qm3iKnj5DWJadbb9STJVpG. Its owner edits it:
read the live page before changing it or writing UI, never a local copy.

## Decisions taken (2026-12-28)

- Name **Ollada**, binary and package `ollada`, app id `codes.tanis.ollada`, prefix `OLLADA_`.
- **Graphite** is the default theme. The icon is a ring with mountains on a green tile.
- English, Spanish, Galician and Italian.
- Editing is only rotating, flipping, cropping and resizing. A drawing (SVG) and an animation are
  not edited. GIF and ICO are read but not written.
- `gpui-kit` stays at the version telaio pins. `cargo tree -d --depth 0 | grep gpui`
  prints nothing.

- Website: https://ollada.tanis.codes, from Latexo's: `site/`, in English, with the green of the icon
  as its accent. It serves `install.sh`.
- Only a tarball with the install script on Linux, and the installer and the portable zip on Windows,
  as Latexo: no deb, rpm, Arch package or AppImage.
- The installers list Ollada among the applications that open images. They never make it the default:
  the user chooses.

## Differences with the design

- The button that empties the thumbnails is not there: the folder is shared with other applications.
- The pointer does not hide in full screen: gpui cannot do it.
- "Open with", the default viewer and the wallpaper wait for their issues.

## Architecture

See `docs/architecture.md`. In short: `ollada-core` (no IO), `ollada-image` (reads and writes files,
no gpui), `ollada-cli`, and `ollada-app` with `state/` and `views/`.

## Rules

- **No photo is lost.** Nothing touches a file until it is saved. A save writes under another name
  and takes the place of the file at the end. Deleting is always moving to the trash.
- `render` does no work in proportion to the images of a folder, and never touches the disk.
- Nothing blocks the window: reading, saving, the trash and the clipboard go to a background thread.
- An idle window does no work. Only an animation or a slideshow draws on its own.
- An image comes from anywhere. Every reader has a limit of size and memory, and a broken file
  gives an error, never a panic.
- What is drawn over a photo takes its colors from `theme/over.rs`, not from the palette.
- A dialog as tall as its content uses `ModalPlacement::DEFAULT`, never `Centered`.

## Dependencies to watch

The ones that read files of other people: `image` with its decoders (`zune-jpeg`, `png`, `gif`,
`image-webp`, `tiff`), `png` for the shared thumbnails, `resvg` and `usvg`, `kamadak-exif` and `moxcms`.

## Testing

- `OLLADA_LOG=debug` raises the level of the log, which is in `~/.local/state/ollada/`. It tells how
  long each image takes to read.
- `OLLADA_OPEN` starts in a part of the app: `info`, `edit`, `grid`, `settings`, or
  `settings-appearance`, `-image`, `-slideshow`, `-files`, `-shortcuts` and `-about`.
- Tests never touch the real trash nor the clipboard. An app under test runs with its own
  `XDG_CONFIG_HOME`, `XDG_STATE_HOME`, `XDG_CACHE_HOME` and `XDG_DATA_HOME`.
- Tests run with `--workspace`. `cargo test -p <crate>` alone changes the features of gpui and builds
  it again.

- A change the user sees updates `site/docs-src/pages/` in the same commit, and `make docs` passes.
- `packaging/linux/test-install.sh` tests the install script without network.

## Commands

`make` lists them. Before a task is done: `make format`, `make lint` and `make test`.
