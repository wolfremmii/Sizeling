//! An invented disk for pictures and tests.

use crate::scan::Outcome;
use crate::system::{Disk, Space};
use crate::tree::{Entry, Kind, State};

const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;

fn file(name: &str, size: u64) -> Entry {
    Entry {
        name: name.into(),
        size,
        files: 1,
        kind: Kind::of(name),
        modified: 134_300_000_000_000_000,
        ..Entry::default()
    }
}

fn folder(name: &str, children: Vec<Entry>) -> Entry {
    Entry {
        name: name.into(),
        folder: true,
        modified: 134_400_000_000_000_000,
        children,
        ..Entry::default()
    }
}

/// Files with different sizes that add up to about `size`.
fn many(start: &str, end: &str, count: u64, size: u64) -> Vec<Entry> {
    let weight = |number: u64| 20 + (number * 7919 + 31) % 83;
    let all: u64 = (1..=count).map(weight).sum();
    (1..=count)
        .map(|number| {
            let name = format!("{start}{number:04}.{end}");
            file(&name, size * weight(number) / all)
        })
        .collect()
}

pub fn disks() -> Vec<Disk> {
    let disk = |path: &str, label: &str, total: u64, free: u64, removable| Disk {
        path: path.to_owned(),
        label: label.to_owned(),
        removable,
        space: Space {
            total: total * GB,
            free: free * GB,
        },
    };
    vec![
        disk("C:\\", "", 476, 132, false),
        disk("D:\\", "Library", 931, 402, false),
        disk("E:\\", "Camera", 119, 88, true),
    ]
}

pub fn outcome() -> Outcome {
    let game = |name: &str, size: u64| {
        let mut files = many("data", "pak", 9, size * 9 / 10);
        files.push(file("game.exe", 180 * MB));
        files.push(folder("music", many("track", "ogg", 24, size / 14)));
        folder(name, files)
    };
    let year = |name: &str, size: u64| folder(name, many("IMG_", "jpg", 180, size));
    let mut tree = folder(
        "C:\\",
        vec![
            folder(
                "Users",
                vec![folder(
                    "Alex",
                    vec![
                        folder(
                            "Videos",
                            vec![
                                file("Mountain trip.mp4", 18 * GB),
                                file("Birthday.mov", 11 * GB),
                                file("Screen recording.mkv", 7 * GB),
                                folder("Drone", many("flight", "mp4", 14, 21 * GB)),
                            ],
                        ),
                        folder(
                            "Pictures",
                            vec![
                                year("2024", 9 * GB),
                                year("2025", 13 * GB),
                                year("2026", 17 * GB),
                                file("Panorama.psd", 2 * GB),
                            ],
                        ),
                        folder("Music", many("Album ", "flac", 60, 14 * GB)),
                        folder(
                            "Documents",
                            vec![
                                folder("Work", many("Report ", "docx", 70, 3 * GB)),
                                file("Scanned books.pdf", 2 * GB),
                            ],
                        ),
                        folder(
                            "Downloads",
                            vec![
                                file("old-backup.zip", 16 * GB),
                                file("system-image.iso", 6 * GB),
                                folder("Setup files", many("setup", "exe", 22, 5 * GB)),
                            ],
                        ),
                        folder("AppData", many("cache", "bin", 160, 15 * GB)),
                    ],
                )],
            ),
            folder(
                "Games",
                vec![
                    game("Star Harbor", 74 * GB),
                    game("Quiet Valley", 38 * GB),
                    game("Paper Racers", 12 * GB),
                ],
            ),
            folder(
                "Windows",
                vec![
                    folder("System32", many("library", "dll", 130, 12 * GB)),
                    folder("WinSxS", many("part", "dll", 90, 9 * GB)),
                    folder("Installer", many("package", "msi", 18, 4 * GB)),
                ],
            ),
            folder(
                "Program Files",
                vec![
                    folder("Studio", many("module", "dll", 60, 11 * GB)),
                    folder("Browser", many("part", "dll", 20, GB)),
                ],
            ),
            file("pagefile.sys", 12 * GB),
            file("hiberfil.sys", 6 * GB),
        ],
    );
    tree.finish();
    tree.children.push(Entry {
        size: 9 * GB,
        state: State::Rest,
        ..Entry::default()
    });
    tree.children
        .sort_by_key(|entry| std::cmp::Reverse(entry.size));
    tree.size += 9 * GB;
    let total = 476 * GB;
    Outcome {
        locked: 14,
        disk: Some(Space {
            total,
            free: total - tree.size,
        }),
        tree,
    }
}
