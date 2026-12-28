# Ollada

[![Latest release](https://img.shields.io/github/v/release/tanisperez/ollada)](https://github.com/tanisperez/ollada/releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/tanisperez/ollada/build.yml?branch=main)](https://github.com/tanisperez/ollada/actions/workflows/build.yml)
[![License](https://img.shields.io/github/license/tanisperez/ollada)](LICENSE)
![Platforms](https://img.shields.io/badge/platforms-Linux%20%C2%B7%20Windows-blue)

Ollada ("a look, a glance" in Galician) is a light, native image viewer for Linux and Windows, written
in Rust. It opens a photo at once, passes to the next one without waiting, and rotates, crops and
resizes without touching the file until it is saved. No accounts, no telemetry.

[Website](https://ollada.tanis.codes) · [Documentation](https://ollada.tanis.codes/docs/) ·
[Download](https://ollada.tanis.codes/install.html)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/img/hero-dark.webp">
  <img alt="The Ollada window with a sunset over the sea, the other photos of the folder as a strip below, and the zoom in the status bar." src="site/img/hero-light.webp">
</picture>

- **View**: the zoom goes to the pointer, with a small map of what is on screen, and the color profile
  of the photo is applied. Full screen and slideshow.
- **Browse**: the folder as a strip of thumbnails or as a grid, by name, by date or by size.
- **Edit**: rotate, flip, crop and resize. A JPEG that is only turned keeps all its quality.
- **Information**: the camera, the lens, the exposure and the date of a photo.
- **Files**: copy, rename and move to the trash. A new name and the trash can be undone.
- JPEG, PNG, GIF, WebP, SVG, TIFF, BMP and ICO.
- Graphite, Blue Moon and Indigo, light and dark. English, Spanish, Galician and Italian.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/img/browse-dark.webp">
  <img alt="The folder as a grid of photos, with its two folders above them" src="site/img/browse-light.webp">
</picture>

## Install

**Linux** (x86_64), on any distribution, for the current user:

```sh
curl -fsSL https://ollada.tanis.codes/install.sh | bash
```

**Windows** 10 and 11: the installer or the portable zip of the
[latest release](https://github.com/tanisperez/ollada/releases/latest). The installer needs no
administrator.

It is listed among the applications that open images, and does not make itself the default one.

## Building from source

It needs the stable version of Rust and, on Linux, the development packages of
fontconfig, freetype, Wayland, xkbcommon, X11 and Vulkan (the list is in
`.github/workflows/build.yml`).

```
make run ARGS=~/Pictures
make install   # optimized build, installed under ~/.local
```

`ollada --help` lists the command line.

## Documentation

- [User documentation](https://ollada.tanis.codes/docs/)
- [Architecture](docs/architecture.md)
- [Design system](docs/design-system.md)
- [Translations](docs/i18n.md)
- [Releasing](docs/releasing.md)

## Built with

[Rust](https://www.rust-lang.org), [gpui-kit](https://crates.io/crates/gpui-kit) and
[telaio](https://github.com/tanisperez/telaio), the design system shared with its sibling apps.

## License

[Apache 2.0](LICENSE). The licenses of what it includes are in [NOTICE](NOTICE).
