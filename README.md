<div align="center">
  <img src="resources/pad-app-icon.png" width="104" alt="Pad app icon">

  <h1>Pad</h1>

  <p><strong>An open-source, lightweight, local-first notepad for macOS, written in Rust.</strong></p>

  <p>
    <img alt="Built with Rust" src="https://img.shields.io/badge/Rust-GPUI?style=for-the-badge&logo=rust&logoColor=white&color=6b4f3f">
    <img alt="macOS 12 and later" src="https://img.shields.io/badge/macOS-12%2B?style=for-the-badge&logo=apple&logoColor=white&color=262626">
    <img alt="Apache 2.0 license" src="https://img.shields.io/badge/license-Apache--2.0?style=for-the-badge&color=4a6fa5">
  </p>

  <p>
    <a href="https://github.com/MikeYates/pad/releases/latest">Download for Apple silicon</a>
    &nbsp;·&nbsp;
    <a href="#features">Features</a>
    &nbsp;·&nbsp;
    <a href="#build-from-source">Build from source</a>
  </p>
</div>

<p align="center">
  <img src="screenshots/pad-editor.png" alt="Pad's dark writing canvas with its compact formatting toolbar" width="850">
</p>

<p align="center"><sub>A focused writing canvas, with the formatting you need close at hand.</sub></p>

Pad keeps note taking simple: open the app, start with a blank note, and write. Notes stay on your Mac, with no account or cloud sync to set up.

## Features

- **Local-first notes.** Untitled notes and their open order are saved locally and restored when Pad starts again.
- **Plain files.** Open and save `.txt`, `.md`, and `.markdown` as plain text. Pad does not add Markdown markup or render a preview.
- **Rich text when you want it.** Use Body or Heading 1–6, bold, italic, underline, strikethrough, bullet or numbered lists, and paragraph alignment. Rich formatting is saved as `.rtf`.
- **A sensible home for new files.** New notes default to `~/Documents/Pads`; Save As opens there too. Choose another folder any time.
- **Careful saving.** Pad asks before replacing an existing file and avoids overwriting a file that changed outside the app.
- **Keyboard friendly.** `⌘N` new note · `⌘O` open · `⌘S` save · `⇧⌘S` save as · `⌘B` bold · `⌘I` italic · `⌘U` underline.

## Install

Pad 0.1.0 supports **macOS 12 or later on Apple silicon**.

1. [Open the latest release](https://github.com/MikeYates/pad/releases/latest) and download its `.dmg` file.
2. Open the downloaded `.dmg` file.
3. Drag **Pad** onto the **Applications** folder in the window.
4. Open Pad from Applications.

The first release is not signed or notarized. macOS may show an unidentified developer warning the first time: Control-click Pad in Applications, choose **Open**, then confirm.

## Formatting tools

<p align="center">
  <img src="screenshots/pad-toolbar.png" alt="Body, text emphasis, list, and alignment controls" width="700">
</p>

## Where notes live

- Untitled notes and the open-note order: `~/Library/Application Support/Pad/notes.json`
- New plain-text files by default: `~/Documents/Pads`
- Rich-text documents: `.rtf`
- Plain-text documents: `.txt`, `.md`, and `.markdown`

Pad does not use accounts, cloud sync, or analytics. Your note files remain under your control.

## License

Pad is available under the [Apache License 2.0](LICENSE). The bundled IBM Plex Mono fonts are separately licensed under the [SIL Open Font License 1.1](resources/IBMPlexMono-LICENSE.txt).

## Build from source

Pad's app logic is Rust. Its window uses GPUI, and its rich-text editor is an AppKit text view accessed from Rust.

With Rust and the Xcode Command Line Tools installed:

```sh
./build.sh run --release
```

To build the app bundle and a drag-to-Applications disk image:

```sh
./make-dmg.sh
```

The disk image is written to `dist/Pad-0.1.0.dmg`. The build wrapper enables the unstable Rust library features required by the current GPUI release.

