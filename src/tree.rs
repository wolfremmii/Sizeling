//! Folders and files with their sizes.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};

/// What a file is, judged by its name. For a folder, what takes most of its space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    Video,
    Picture,
    Sound,
    Document,
    Archive,
    Program,
    #[default]
    Other,
}

impl Kind {
    pub const ALL: [Self; 7] = [
        Self::Video,
        Self::Picture,
        Self::Sound,
        Self::Document,
        Self::Archive,
        Self::Program,
        Self::Other,
    ];

    pub fn of(name: &str) -> Self {
        let Some((_, end)) = name.rsplit_once('.') else {
            return Self::Other;
        };
        match end.to_ascii_lowercase().as_str() {
            "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "m4v" | "mpg" | "mpeg" | "ts"
            | "m2ts" | "flv" | "3gp" | "vob" => Self::Video,
            "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "heic" | "heif" | "avif" | "tif"
            | "tiff" | "psd" | "svg" | "ico" | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng"
            | "kra" | "xcf" | "blend" => Self::Picture,
            "mp3" | "flac" | "wav" | "ogg" | "opus" | "m4a" | "aac" | "wma" | "aiff" | "mid"
            | "flp" => Self::Sound,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
            | "txt" | "rtf" | "md" | "epub" | "fb2" | "djvu" | "csv" | "html" | "htm" => {
                Self::Document
            }
            "zip" | "rar" | "7z" | "gz" | "tgz" | "xz" | "bz2" | "zst" | "tar" | "cab" | "iso"
            | "img" | "vhd" | "vhdx" | "vmdk" | "vdi" | "wim" | "esd" | "jar" | "apk" => {
                Self::Archive
            }
            "exe" | "dll" | "sys" | "msi" | "msix" | "appx" | "msp" | "ocx" | "drv" | "pdb"
            | "lib" | "rlib" | "so" | "pyd" | "mui" | "bat" | "cmd" | "ps1" => Self::Program,
            _ => Self::Other,
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Normal,
    /// Windows did not let this program look inside.
    Locked,
    /// Space that is taken on the disk, but by nothing that was found.
    Rest,
}

/// A folder or a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub name: Box<str>,
    /// Bytes taken on the disk, with everything inside.
    pub size: u64,
    /// The number of files inside, or 1 for a file.
    pub files: u32,
    /// The number of Windows for the time of the last change.
    pub modified: i64,
    /// Two names of the same file have the same number. 0 if it is not known.
    pub id: u64,
    pub folder: bool,
    pub kind: Kind,
    pub state: State,
    pub children: Vec<Entry>,
}

/// Bytes of every kind, in the order of `Kind::ALL`.
pub type Kinds = [u64; Kind::ALL.len()];

impl Entry {
    /// Finishes a new tree: counts every file once, adds up the sizes and puts large things first.
    pub fn finish(&mut self) {
        self.count_once(&mut HashSet::new());
        self.add_up();
    }

    /// Windows keeps many of its files under two names, and they take the space once.
    fn count_once(&mut self, seen: &mut HashSet<u64>) {
        // The folder "WinSxS" holds the second names, so the first ones keep the size.
        self.children.sort_by_cached_key(|entry| {
            (
                entry.name.eq_ignore_ascii_case("winsxs"),
                entry.name.clone(),
            )
        });
        for entry in &mut self.children {
            if entry.folder {
                entry.count_once(seen);
            } else if entry.id != 0 && entry.size > 0 && !seen.insert(entry.id) {
                entry.size = 0;
            }
        }
    }

    fn add_up(&mut self) -> Kinds {
        let mut kinds = Kinds::default();
        if !self.folder {
            kinds[self.kind.index()] = self.size;
            return kinds;
        }
        for entry in &mut self.children {
            for (all, one) in kinds.iter_mut().zip(entry.add_up()) {
                *all += one;
            }
        }
        self.children
            .sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
        self.sum(&kinds);
        kinds
    }

    fn sum(&mut self, kinds: &Kinds) {
        self.size = self.children.iter().map(|entry| entry.size).sum();
        self.files = self.children.iter().map(|entry| entry.files).sum();
        self.kind = Kind::ALL
            .into_iter()
            .max_by_key(|kind| kinds[kind.index()])
            .filter(|kind| kinds[kind.index()] > 0)
            .unwrap_or_default();
    }

    pub fn kinds(&self) -> Kinds {
        let mut kinds = Kinds::default();
        self.each_file(&mut Vec::new(), &mut |file, _| {
            kinds[file.kind.index()] += file.size;
        });
        kinds
    }

    fn each_file<'a>(&'a self, path: &mut Vec<usize>, action: &mut impl FnMut(&'a Self, &[usize])) {
        if !self.folder {
            action(self, path);
            return;
        }
        for (index, entry) in self.children.iter().enumerate() {
            path.push(index);
            entry.each_file(path, action);
            path.pop();
        }
    }

    /// Places of the largest files inside, the largest first.
    pub fn largest(&self, kind: Option<Kind>, count: usize) -> Vec<Vec<usize>> {
        let mut best = BinaryHeap::new();
        self.each_file(&mut Vec::new(), &mut |file, path| {
            if file.state != State::Normal
                || file.size == 0
                || kind.is_some_and(|kind| kind != file.kind)
            {
                return;
            }
            let full = best.len() == count;
            // The top of the heap is the smallest of the best.
            if full
                && best
                    .peek()
                    .is_some_and(|Reverse((size, _))| file.size <= *size)
            {
                return;
            }
            best.push(Reverse((file.size, path.to_vec())));
            if full {
                best.pop();
            }
        });
        let mut best: Vec<_> = best.into_iter().map(|Reverse(file)| file).collect();
        best.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        best.into_iter().map(|(_, path)| path).collect()
    }

    pub fn at(&self, path: &[usize]) -> Option<&Self> {
        path.iter()
            .try_fold(self, |entry, index| entry.children.get(*index))
    }

    /// The path in Windows. The name of the first folder is a whole path.
    pub fn full_path(&self, path: &[usize]) -> String {
        let mut text = self.name.to_string();
        let mut entry = self;
        for index in path {
            let Some(next) = entry.children.get(*index) else {
                break;
            };
            entry = next;
            if !text.ends_with('\\') {
                text.push('\\');
            }
            text.push_str(&entry.name);
        }
        text
    }

    /// Takes a file or a folder out, and corrects the sizes above it.
    pub fn remove(&mut self, path: &[usize]) -> Option<Self> {
        let (index, rest) = path.split_first()?;
        if *index >= self.children.len() {
            return None;
        }
        let removed = if rest.is_empty() {
            self.children.remove(*index)
        } else {
            let removed = self.children[*index].remove(rest)?;
            // It has become smaller, so its place in the order may have changed.
            self.children.sort_by_key(|entry| Reverse(entry.size));
            removed
        };
        let kinds = self.kinds();
        self.sum(&kinds);
        Some(removed)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn file(name: &str, size: u64) -> Entry {
        Entry {
            name: name.into(),
            size,
            files: 1,
            kind: Kind::of(name),
            ..Entry::default()
        }
    }

    pub fn folder(name: &str, children: Vec<Entry>) -> Entry {
        Entry {
            name: name.into(),
            folder: true,
            children,
            ..Entry::default()
        }
    }

    pub fn sample() -> Entry {
        let mut root = folder(
            "C:\\",
            vec![
                file("small.txt", 10),
                folder("Films", vec![file("a.mp4", 500), file("b.MKV", 700)]),
                folder(
                    "Photos",
                    vec![folder("Sea", vec![file("1.jpg", 90), file("2.jpg", 60)])],
                ),
                folder("Empty", vec![]),
            ],
        );
        root.finish();
        root
    }

    #[test]
    fn adds_up_and_sorts() {
        let root = sample();
        assert_eq!((root.size, root.files), (1360, 5));
        let names: Vec<_> = root.children.iter().map(|entry| &*entry.name).collect();
        assert_eq!(names, ["Films", "Photos", "small.txt", "Empty"]);
        assert_eq!(&*root.children[0].children[0].name, "b.MKV");
        assert_eq!(
            (root.kind, root.children[1].kind),
            (Kind::Video, Kind::Picture)
        );
        assert_eq!(root.kinds(), [1200, 150, 0, 10, 0, 0, 0]);
    }

    #[test]
    fn counts_a_file_with_two_names_once() {
        let twin = |id| Entry {
            id,
            ..file("twin.dll", 100)
        };
        let mut root = folder(
            "C:\\",
            vec![
                folder(
                    "A",
                    vec![
                        folder("WinSxS", vec![twin(7), twin(8)]),
                        folder("Zoo", vec![twin(7)]),
                    ],
                ),
                // Without a number it is not known whether they are the same.
                file("x", 1),
                file("y", 1),
            ],
        );
        root.finish();
        assert_eq!(root.size, 202);
        let zoo = root.children[0]
            .children
            .iter()
            .find(|entry| &*entry.name == "Zoo");
        assert_eq!(zoo.unwrap().size, 100);
    }

    #[test]
    fn finds_the_largest_files() {
        let root = sample();
        let names = |kind, count| -> Vec<_> {
            root.largest(kind, count)
                .iter()
                .map(|path| root.full_path(path))
                .collect()
        };
        assert_eq!(names(None, 2), [r"C:\Films\b.MKV", r"C:\Films\a.mp4"]);
        let pictures = [r"C:\Photos\Sea\1.jpg", r"C:\Photos\Sea\2.jpg"];
        assert_eq!(names(Some(Kind::Picture), 9), pictures);
    }

    #[test]
    fn removes_and_corrects_sizes() {
        let mut root = sample();
        assert_eq!(&*root.remove(&[0, 0]).unwrap().name, "b.MKV");
        assert_eq!((root.size, root.files), (660, 4));
        assert_eq!(&*root.remove(&[0]).unwrap().name, "Films");
        assert_eq!((root.size, root.kind), (160, Kind::Picture));
        assert!(root.remove(&[9]).is_none() && root.remove(&[]).is_none());
        assert!(root.at(&[0, 0, 1]).is_some() && root.at(&[0, 5]).is_none());
    }

    #[test]
    fn a_smaller_folder_moves_down() {
        let mut root = folder(
            "C:\\",
            vec![
                folder("A", vec![file("1", 50), file("2", 40)]),
                file("B", 60),
            ],
        );
        root.finish();
        root.remove(&[0, 0]);
        assert_eq!(&*root.children[0].name, "B");
    }

    #[test]
    fn knows_kinds_by_names() {
        assert_eq!(Kind::of("Song.FLAC"), Kind::Sound);
        assert_eq!(Kind::of("archive.tar.gz"), Kind::Archive);
        assert_eq!(Kind::of("no extension"), Kind::Other);
        assert_eq!(Kind::of("pagefile.sys"), Kind::Program);
    }
}
