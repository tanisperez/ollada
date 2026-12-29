# Design system

The design lives in an [Artifact](https://claude.ai/artifact/Qm3iKnj5DWJadbb9STJVpG). Visual changes
start there, and the live page is read before writing code. This page holds what the code needs.

## Rules

- Colors only from `cx.palette()`. The themes come from telaio; **Graphite** is the default one.
- Sizes only from `telaio_ui::metrics` and `theme/metrics.rs`.
- Every control has a hover and an active state, and every region that can overflow scrolls.
- The image has no frame, no shadow and no margin. The controls stay out of it.

## Colors over a photo

The arrows, the map, the frame of a crop and the bar of the full screen are drawn over a picture,
where the colors of a theme may not be seen. They are always dark with white, in the light themes
too, and live in `theme/over.rs`. It is the only place with colors of its own.

The full screen is black. The window uses the background of the theme, or the black or white of the
settings.

## Sizes

| Part | Size |
| --- | --- |
| Title bar | 40 |
| Status bar | 30 |
| Strip of thumbnails | 80 |
| Panels at the right | 272 |
| Notice of unsaved changes | 42 |
| Bar of the full screen | 46, at 26 from the bottom |
| Folder in the grid | 46 |
| Ring of an image being read | 32, 24 in the grid, 16 in the strip |

In a narrow window the name of the image leaves the title bar, the details leave the status bar, and
the path of the folder becomes its name.

## Icon

A white ring with mountains on a green tile (`packaging/icons/ollada.svg`). The PNG files and
`ollada.ico` come from it.

## Dialogs

A dialog as tall as its content uses `ModalPlacement::DEFAULT`, a tenth from the top: centered, it
would start in the middle of the window.
