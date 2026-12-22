# Sizeling

Shows what takes the space on your disk: a list of folders and a map where a larger file is a larger
rectangle.

![Rust 2024](https://img.shields.io/badge/rust-2024-b7410e)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

![A list of folders on the left and a map of colored rectangles on the right](assets/map.png)

| | |
|---|---|
| ![Three disks, and how full they are](assets/start.png) | ![The largest files of the disk](assets/files.png) |

## Features

- **A map of the disk.** Every file is a rectangle, and folders hold what is in them. Large things are
  seen at once, however deep they are.
- **A list of folders,** the largest first, with sizes, shares and bars.
- **Large files.** The 200 largest files of a disk or a folder in one list.
- **Colors by kind.** Video, pictures, sound, documents, archives and programs. Click a kind to see
  only its files.
- **Fast.** Folders are read by several threads, and no file is opened. A disk with 590,000 files takes
  6 to 14 seconds on an ordinary computer.
- **Honest sizes.** Counted is the space that is really taken: files with two names count once,
  compressed files and files that are only in the cloud take as much as they take.
- **Careful.** Files go only to the Recycle Bin, and only after a question. What Windows cannot keep
  there stays in its place. Windows itself, your main folders and system files are protected.
- **Private.** Nothing is sent anywhere, and nothing is written to the disk.
- **English and Russian.** The language is chosen by the regional format of Windows.

## Installation

There is nothing to install. Download `sizeling-<version>-win64.zip` from the
[Releases](../../releases) page, extract it and run `sizeling.exe`. Windows 10 or 11 and a graphics
card with OpenGL are required.

The program is not signed, so Windows may warn about an unknown publisher the first time. Choose
*More info*, then *Run anyway*, or [build it yourself](#building).

## Usage

Choose a disk, or drop a folder on the window. When the search is over, click any rectangle or row to
see its size and path. Double-click a folder to open it; the path at the top leads back.

| Key | Action |
|---|---|
| ↑, ↓ | Previous or next row |
| Enter, double click | Open the folder |
| Backspace, the back button of the mouse | Leave the folder |
| Delete | Move to the Recycle Bin, after a question |
| F5 | Scan again |
| Esc | Cancel the choice, then the filter |

The space becomes free after the Recycle Bin is emptied.

**What is "Hidden by Windows"?** Some folders, such as restore points, are closed for ordinary
programs. Sizeling shows the space that is taken but was not found as one rectangle. It becomes
smaller if you run Sizeling as administrator.

**The sizes differ from Explorer?** Explorer counts files with two names twice, and the `Windows`
folder has many of them.

| Option | Meaning |
|---|---|
| `<PATH>` | Look into this folder or disk right away |
| `--lang <en\|ru>` | Language of the program |

## Building

Install [Rust](https://rust-lang.org/tools/install), then:

```
cargo build --release
```

The program appears in `target/release`. `.\build.ps1` also packs the archive for a release into
`dist`.

Run the checks with `cargo test` and `cargo clippy --all-targets`. One more test puts its own files
into the real Recycle Bin: `cargo test -- --ignored`.

| Path | Contents |
|---|---|
| `src/scan.rs` | Looking through folders with many threads |
| `src/tree.rs` | Folders and files with their sizes |
| `src/treemap.rs` | Placing the rectangles of the map |
| `src/app.rs` | The window: disks and the search |
| `src/browser.rs` | The list, the map and what can be done with a file |
| `src/look.rs` | Colors, fonts and small drawings |
| `src/system.rs` | System calls of Windows, the Recycle Bin and protected folders |
| `src/locale.rs` | Texts in English and Russian |
| `src/demo.rs`, `src/snapshot.rs` | An invented disk and pictures of it for this page |
| `licenses` | Licenses of libraries that do not carry them along |

## License

[MIT](LICENSE)
