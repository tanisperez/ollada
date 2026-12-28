# Ollada

A light, native image viewer for Linux and Windows. It opens a photo at once, passes to the next one
without waiting, and rotates, crops and resizes without touching the file until it is saved. No
accounts, no telemetry. *Ollada* is Galician for a look, a glance.

**In development.** There is no release yet.

## What it does

- Opens JPEG, PNG, GIF, WebP, SVG, TIFF, BMP and ICO, with their color profile.
- Shows the folder of the image as a strip of thumbnails or as a grid.
- Zooms to the pointer, with a small map of what is on screen.
- Shows the camera, the lens, the exposure and the date of a photo.
- Rotates, flips, crops and resizes. A JPEG that is only turned keeps all its quality.
- Full screen and slideshow.
- Renames, copies and moves to the trash, and undoes it.
- Light and dark, three color themes, in English, Spanish, Galician and Italian.

## Keys

`F1` shows all of them. The ones used most:

| Keys | Action |
| --- | --- |
| `Left`, `Right` | Previous and next image |
| `Enter` | From the image to the grid and back |
| `+`, `-`, `0`, `1` | Zoom in, zoom out, fit, actual size |
| `F11`, `Space` | Full screen, slideshow |
| `I`, `E`, `T` | Information, edit, strip of thumbnails |
| `R`, `Shift+R` | Rotate right and left |
| `Ctrl+S`, `Ctrl+Shift+S` | Save, save as |
| `F2`, `Delete`, `Ctrl+Z` | Rename, move to the trash, undo |

## Building from source

It needs the stable version of Rust and, on Linux, the development packages of
fontconfig, freetype, Wayland, xkbcommon, X11 and Vulkan (the list is in
`.github/workflows/build.yml`).

```
make run ARGS=~/Pictures
make release
```

`ollada --help` lists the command line.

## Documentation

- [Architecture](docs/architecture.md)
- [Design system](docs/design-system.md)
- [Translations](docs/i18n.md)

## License

[Apache 2.0](LICENSE). The licenses of what it includes are in [NOTICE](NOTICE).
