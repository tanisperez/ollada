# Architecture

Ollada is a Cargo workspace. Only `ollada-app` knows about windows: the other crates have no gpui
and are tested without one.

```
ollada-app      window, views and state
 ├─ ollada-cli      command line: --help, --version, what to open
 ├─ ollada-image    read, reduce, change and write images, EXIF, folders, trash, clipboard
 └─ ollada-core     the images of a folder, zoom, changes, crop (no IO)
```

`telaio-ui` gives the design system and the common components, and `telaio-app` the application shell
(language, logs, window).

## The window

`AppView` (`views/root.rs`) holds the state of the window. Every other module of `views/` adds one
part of it: the title bar, the image, the strip, the grid, each panel, each dialog. The state
without views lives in `state/` and is unit tested.

`Gallery` (`ollada-core`) keeps the images of the folder, the current one and the selection. The
selection keeps paths, not positions, so it survives sorting and a folder that changes.

## Reading an image

1. The user opens `beach.jpg`, a photo of 6000 × 4000, in a window of 1280 × 610.
2. The window says how many pixels it needs: `Want::Fit(1280, 610)`. Two threads at most read.
3. `ollada_image::load` reads the file, applies the changes and the color profile, and returns one
   reduced copy. The other pixels are thrown away.
4. The images before and after are read the same way, first the one the user goes to. The next key
   then shows its image at once.
5. At 100% the window asks for `Want::Zoom(1.0)`. That returns every pixel and several reduced
   copies, and each frame draws the nearest one, so a zoom never waits.
6. An image larger than the atlas of the graphics card is cut in pieces (`cut.rs`), which share one
   pixel at their edges so no line shows between them.

While an image is read, its thumbnail shows in its place. Without one yet, a ring turns there after
200 ms (`SLOW`), as in the cells of the strip and of the grid. The ring asks for frames, so it exists
only while something on screen is being read.

What stays in memory is the current image and its two neighbors. On Linux the rest goes back to the
system because `main` calls `telaio_app::memory::give_back_large_blocks`: the allocator would keep
the freed blocks of up to 32 MB.

The key of an image in memory is its path, its date, its changes and the color setting. A save or a
change makes another key, and the old picture stays on screen until the new one is ready.

## Thumbnails

`ollada_image::thumbnail` gives the small pictures of the strip and of the grid. On Linux it uses the
folder that the applications of the desktop share (`cache.rs`, the freedesktop specification):

1. The grid needs the thumbnail of `beach.jpg`. Its name on disk is the MD5 of `file:///.../beach.jpg`.
2. It is looked for in `x-large` (512 pixels) and then in `xx-large`. The date and the bytes written
   inside have to be the ones of the photo now.
3. When it is not there, the photo is read and its thumbnail is written in `x-large`, under another
   name first.

An image with changes that are not saved, a drawing, an image of 512 pixels or less, and every image
while the color profile is off are always read from their file. Nothing removes old thumbnails: the
folder belongs to the desktop. Windows has no such folder, so there they live only in memory.

## Changing an image

An `Edit` is a turn, a crop and a size, in that order. The window keeps one for each changed image,
and none of them touches a file.

1. The user rotates `beach.jpg`. Its `Edit` goes to `AppView::edits`, and the undo stack keeps the one
   before.
2. The image, its thumbnail and the size in the status bar are read again with the `Edit`.
3. Saving writes to another file next to it, which takes its place at the end. A power cut leaves
   either the old photo or the new one.
4. Closing the window with changes asks what to do with them.

A JPEG that is only turned is not compressed again: only its EXIF orientation changes. Any other
change writes the pixels again, with the EXIF data and the color profile of the original.

## Trash and undo

Deleting moves the files to the trash of the system. `Ctrl+Z` takes back the last thing: a change of an
image, a new name, or what went to the trash.

## Clipboard

gpui copies only text on Wayland, so pixels and files go through `arboard`. Over the image, `Ctrl+C`
copies its pixels with its changes. In the grid it copies the files.

## The updater

`state/update.rs` holds who Ollada is for `telaio-update`, and `views/update.rs` puts its button in the
title bar. It exists only in the builds of the releases (`OLLADA_UPDATER=github`). A restart with
changes that are not saved asks first.

## Files Ollada writes

| File | Where | What |
| --- | --- | --- |
| `settings.toml` | config folder (`~/.config/ollada`, `%APPDATA%\ollada`) | every setting |
| `recents.toml` | config folder | the last 20 folders |
| `window.toml` | config folder | the size of the window and whether it was maximized |
| `<MD5>.png` | `~/.cache/thumbnails/x-large`, only on Linux | the thumbnails, shared with the other applications |
| `ollada.log` | `~/.local/state/ollada`, `%LOCALAPPDATA%\Ollada\logs` | the log, rotated at 5 MB, 10 files |
