//! Looks through folders with many threads at once.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread;

use rayon::prelude::*;

use crate::system::{self, Found};
use crate::tree::{Entry, Kind, State};

/// More threads do not help even fast disks, and slow ones only get slower.
const THREADS: usize = 8;

/// What the other threads have done so far.
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    /// Folders that Windows does not let this program into.
    pub locked: AtomicU64,
    stop: AtomicBool,
    /// One of the folders that are being read now.
    pub folder: Mutex<String>,
}

pub struct Outcome {
    pub tree: Entry,
    pub locked: u64,
    /// The disk was scanned as a whole.
    pub disk: Option<system::Space>,
}

pub struct Scan {
    pub progress: Arc<Progress>,
    result: Arc<Mutex<Option<Result<Outcome, String>>>>,
}

impl Scan {
    /// Starts in the background. `done` is called when the result is ready.
    pub fn start(path: PathBuf, done: impl FnOnce() + Send + 'static) -> Self {
        let scan = Self {
            progress: Arc::default(),
            result: Arc::default(),
        };
        let (progress, result) = (scan.progress.clone(), scan.result.clone());
        thread::spawn(move || {
            let outcome = run(&path, &progress);
            if !progress.stop.load(Relaxed) {
                *result.lock().unwrap() = Some(outcome);
                done();
            }
        });
        scan
    }

    pub fn take(&self) -> Option<Result<Outcome, String>> {
        self.result.lock().unwrap().take()
    }
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.progress.stop.store(true, Relaxed);
    }
}

pub fn run(path: &Path, progress: &Progress) -> Result<Outcome, String> {
    let path = system::real_path(path).map_err(|error| error.to_string())?;
    let shown = system::usual_path(&path);
    let found = system::list(&path).map_err(|error| error.message())?;
    let threads = thread::available_parallelism().map_or(4, usize::from);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads.min(THREADS))
        .build()
        .map_err(|error| error.to_string())?;
    let mut tree = Entry {
        name: shown.as_str().into(),
        folder: true,
        ..Entry::default()
    };
    tree.children = pool.install(|| look_inside(&path, found, progress));
    tree.finish();

    let disk = (shown.len() == 3 && shown.ends_with(":\\"))
        .then(|| system::space(&shown))
        .flatten();
    if let Some(disk) = &disk {
        let rest = (disk.total - disk.free).saturating_sub(tree.size);
        if rest > 0 {
            tree.children.push(Entry {
                size: rest,
                state: State::Rest,
                ..Entry::default()
            });
            tree.children
                .sort_by_key(|entry| std::cmp::Reverse(entry.size));
            tree.size += rest;
        }
    }
    Ok(Outcome {
        tree,
        locked: progress.locked.load(Relaxed),
        disk,
    })
}

fn look_inside(path: &str, found: Vec<Found>, progress: &Progress) -> Vec<Entry> {
    let (folders, files): (Vec<_>, Vec<_>) = found.into_iter().partition(|found| found.folder);
    let mut entries: Vec<_> = files.into_iter().map(entry).collect();
    let bytes = entries.iter().map(|entry| entry.size).sum();
    progress.files.fetch_add(entries.len() as u64, Relaxed);
    progress.bytes.fetch_add(bytes, Relaxed);
    // Skipped while another thread is writing: any of the folders will do.
    if let Ok(mut folder) = progress.folder.try_lock() {
        folder.clear();
        folder.push_str(path);
    }

    entries.par_extend(folders.into_par_iter().map(|found| {
        let path = system::join(path, &found.name);
        // Links lead to folders that are counted in their own place, and folders that are kept
        // online would be downloaded.
        let skipped = found.link || found.online;
        let mut entry = entry(found);
        if skipped || progress.stop.load(Relaxed) {
            return entry;
        }
        match system::list(&path) {
            Ok(found) => entry.children = look_inside(&path, found, progress),
            Err(_) => {
                entry.state = State::Locked;
                progress.locked.fetch_add(1, Relaxed);
            }
        }
        entry
    }));
    entries.shrink_to_fit();
    entries
}

fn entry(found: Found) -> Entry {
    Entry {
        kind: if found.folder {
            Kind::Other
        } else {
            Kind::of(&found.name)
        },
        files: u32::from(!found.folder),
        size: found.size,
        modified: found.modified,
        id: found.id,
        folder: found.folder,
        name: found.name.into(),
        ..Entry::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn scans_a_real_folder() {
        let folder = std::env::temp_dir().join(format!("sizeling-scan-{}", std::process::id()));
        // Longer than 260 letters, which is the usual limit.
        let long = "длинное имя ".repeat(8).trim().to_owned();
        let deep = folder.join("one").join(&long).join(&long).join(&long);
        let deep = PathBuf::from(system::real_path(folder.parent().unwrap()).unwrap())
            .join(deep.strip_prefix(folder.parent().unwrap()).unwrap());
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("film.mp4"), vec![1; 300_000]).unwrap();
        fs::write(folder.join("text.txt"), vec![1; 100_000]).unwrap();
        fs::hard_link(folder.join("text.txt"), folder.join("zz same.txt")).unwrap();
        for number in 0..500 {
            fs::write(folder.join("one").join(format!("{number}.dat")), "").unwrap();
        }

        let progress = Progress::default();
        let outcome = run(&folder, &progress).unwrap();
        let tree = &outcome.tree;
        assert_eq!(tree.files, 503);
        assert_eq!(progress.files.load(Relaxed), 503);
        // Whole blocks of the disk are counted, and the second name is not.
        assert!((400_000..420_000).contains(&tree.size), "{}", tree.size);
        assert_eq!((tree.kind, outcome.locked), (Kind::Video, 0));
        let film = &tree.largest(None, 1)[0];
        let path = tree.full_path(film);
        assert!(path.ends_with("film.mp4") && path.len() > 260 && !path.starts_with(r"\\?\"));
        assert!(outcome.disk.is_none());

        fs::remove_dir_all(system::real_path(&folder).unwrap()).unwrap();
        assert!(run(&folder, &progress).is_err());
    }
}
