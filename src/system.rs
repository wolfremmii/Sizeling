//! Everything that only Windows can do. All direct system calls are in this file.

use std::fs;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, E_ABORT, ERROR_NO_MORE_FILES, HANDLE};
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
    FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_ID_BOTH_DIR_INFO, FILE_LIST_DIRECTORY, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FileIdBothDirectoryInfo, GetDiskFreeSpaceExW, GetDriveTypeW,
    GetFileInformationByHandleEx, GetLogicalDrives, GetVolumeInformationW, OPEN_EXISTING,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::UI::Shell::{
    FOF_ALLOWUNDO, FOF_NO_UI, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FOLDERID_Desktop,
    FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData, FOLDERID_LocalAppDataLow,
    FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_ProgramData,
    FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_Public, FOLDERID_RoamingAppData,
    FOLDERID_SkyDrive, FOLDERID_UserProfiles, FOLDERID_Videos, FOLDERID_Windows,
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, FileOperation, IFileOpenDialog,
    IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, ILCreateFromPathW,
    ILFree, IShellItem, KNOWN_FOLDER_FLAG, SHCreateItemFromParsingName, SHGetKnownFolderPath,
    SHOpenFolderAndSelectItems, SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, MB_ICONERROR, MB_SETFOREGROUND, MessageBoxW,
};
use windows::core::{GUID, HRESULT, HSTRING, PCWSTR, Ref, Result, implement};

/// A file or a folder in the list of its folder.
pub struct Found {
    pub name: String,
    pub size: u64,
    pub id: u64,
    pub modified: i64,
    pub folder: bool,
    /// Leads to another place.
    pub link: bool,
    /// Its contents are not on this computer.
    pub online: bool,
}

/// The path that has no limit of length: `\\?\C:\Folder`. Links in it are followed.
pub fn real_path(path: &Path) -> io::Result<String> {
    let path = fs::canonicalize(path)?;
    if !path.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    Ok(path.to_string_lossy().into_owned())
}

/// The path as people write it: `C:\Folder`.
pub fn usual_path(path: &str) -> String {
    if let Some(path) = path.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{path}");
    }
    path.strip_prefix(r"\\?\").unwrap_or(path).to_owned()
}

pub fn join(folder: &str, name: &str) -> String {
    let line = if folder.ends_with('\\') { "" } else { "\\" };
    format!("{folder}{line}{name}")
}

struct Opened(HANDLE);

impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by the owner of this value and is not used later.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Everything in a folder. Windows gives the sizes together with the names, so no file is opened.
pub fn list(path: &str) -> Result<Vec<Found>> {
    /// Windows writes numbers of 8 bytes, so the buffer consists of them too.
    const BUFFER: usize = 64 * 1024 / 8;
    // SAFETY: the text lives until the call returns.
    let folder = Opened(unsafe {
        CreateFileW(
            &HSTRING::from(path),
            FILE_LIST_DIRECTORY.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )?
    });
    let mut buffer = [0_u64; BUFFER];
    let mut found = Vec::new();
    loop {
        // SAFETY: the pointer and the size in bytes describe the same array.
        let result = unsafe {
            GetFileInformationByHandleEx(
                folder.0,
                FileIdBothDirectoryInfo,
                buffer.as_mut_ptr().cast(),
                size_of_val(&buffer) as u32,
            )
        };
        match result {
            Ok(()) => read_buffer(&buffer, &mut found),
            Err(error) if error.code() == ERROR_NO_MORE_FILES.to_hresult() => return Ok(found),
            // Some disks and network folders cannot answer this question.
            Err(_) if found.is_empty() => return list_slowly(path),
            Err(error) => return Err(error),
        }
    }
}

fn read_buffer(buffer: &[u64], found: &mut Vec<Found>) {
    let start = buffer.as_ptr().cast::<u8>();
    let mut offset = 0;
    loop {
        // SAFETY: Windows has filled the buffer with a chain of these structures. Every one of them
        // starts at a multiple of 8 and is followed by its name.
        let (info, name) = unsafe {
            let info = start.add(offset).cast::<FILE_ID_BOTH_DIR_INFO>();
            let name = (&raw const (*info).FileName).cast::<u16>();
            let length = (*info).FileNameLength as usize / 2;
            (&*info, std::slice::from_raw_parts(name, length))
        };
        let name = String::from_utf16_lossy(name);
        if name != "." && name != ".." {
            let has = |attribute: u32| info.FileAttributes & attribute != 0;
            let folder = has(FILE_ATTRIBUTE_DIRECTORY.0);
            /// A file or a folder with this bit in its tag stands for another one.
            const SURROGATE: u32 = 0x2000_0000;
            found.push(Found {
                name,
                size: if folder {
                    0
                } else {
                    info.AllocationSize.max(0).cast_unsigned()
                },
                id: Some(info.FileId.cast_unsigned())
                    .filter(|id| *id != u64::MAX)
                    .unwrap_or(0),
                modified: info.LastWriteTime,
                folder,
                // For these files Windows gives the tag in the place of another number.
                link: has(FILE_ATTRIBUTE_REPARSE_POINT.0) && info.EaSize & SURROGATE != 0,
                online: has(FILE_ATTRIBUTE_RECALL_ON_OPEN.0)
                    || (!folder && has(FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0)),
            });
        }
        if info.NextEntryOffset == 0 {
            return;
        }
        offset += info.NextEntryOffset as usize;
    }
}

fn list_slowly(path: &str) -> Result<Vec<Found>> {
    let entries = fs::read_dir(path)?;
    Ok(entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let data = entry.metadata().ok()?;
            let folder = data.is_dir();
            Some(Found {
                name: entry.file_name().to_string_lossy().into_owned(),
                size: if folder { 0 } else { data.len() },
                id: 0,
                modified: data.last_write_time().cast_signed(),
                folder,
                link: data.file_type().is_symlink(),
                online: data.file_attributes() & FILE_ATTRIBUTE_RECALL_ON_OPEN.0 != 0,
            })
        })
        .collect())
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Space {
    pub total: u64,
    pub free: u64,
}

pub fn space(path: &str) -> Option<Space> {
    let mut space = Space::default();
    // SAFETY: the text and the numbers live until the call returns.
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(path),
            None,
            Some(&mut space.total),
            Some(&mut space.free),
        )
        .ok()?;
    }
    (space.total > 0).then_some(space)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    /// For example `C:\`.
    pub path: String,
    /// The name given by the user, or nothing.
    pub label: String,
    pub removable: bool,
    pub space: Space,
}

pub fn disks() -> Vec<Disk> {
    // SAFETY: the call has no conditions.
    let letters = unsafe { GetLogicalDrives() };
    (0..26_u8)
        .filter(|index| letters >> index & 1 == 1)
        .filter_map(|index| {
            let path = format!("{}:\\", char::from(b'A' + index));
            let wide = HSTRING::from(&path);
            // SAFETY: the text lives until the call returns.
            let kind = unsafe { GetDriveTypeW(&wide) };
            // Network disks are left out, because a lost one would stop the program for a while.
            // They can be opened as folders.
            const REMOVABLE: u32 = 2;
            const FIXED: u32 = 3;
            if kind != REMOVABLE && kind != FIXED {
                return None;
            }
            let mut label = [0; 64];
            // SAFETY: the text and the array live until the call returns.
            let named = unsafe {
                GetVolumeInformationW(&wide, Some(&mut label), None, None, None, None).is_ok()
            };
            let label = label.split(|unit| *unit == 0).next().unwrap_or_default();
            Some(Disk {
                space: space(&path)?,
                path,
                label: String::from_utf16_lossy(if named { label } else { &[] }),
                removable: kind == REMOVABLE,
            })
        })
        .collect()
}

/// Keeps the part of Windows that works with windows and folders ready in this thread.
struct Com;

impl Com {
    fn start() -> Result<Self> {
        // SAFETY: every successful call is paired with the one in `drop`.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()? };
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: see `start`.
        unsafe { CoUninitialize() };
    }
}

/// Shows the dialog of Windows and waits for the choice. Must not be called in the main thread.
pub fn choose_folder() -> Option<PathBuf> {
    let _com = Com::start().ok()?;
    // SAFETY: the objects live until the end, and the text is freed after it was copied.
    unsafe {
        let owner = GetForegroundWindow();
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        dialog
            .SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .ok()?;
        // Fails when the user changes their mind.
        dialog.Show(Some(owner)).ok()?;
        let path = dialog
            .GetResult()
            .ok()?
            .GetDisplayName(SIGDN_FILESYSPATH)
            .ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.as_ptr().cast()));
        text.map(PathBuf::from)
    }
}

/// Opens the folder of a file in Explorer and marks the file. Must not be called in the main thread.
pub fn show_in_explorer(path: &str) -> Result<()> {
    let _com = Com::start()?;
    // SAFETY: the list is made by Windows, checked and freed after the use.
    unsafe {
        let item = ILCreateFromPathW(&HSTRING::from(path));
        if item.is_null() {
            return Err(io::Error::from(io::ErrorKind::NotFound).into());
        }
        let result = SHOpenFolderAndSelectItems(item, None, 0);
        ILFree(Some(item));
        result
    }
}

pub fn open_recycle_bin() {
    let _ = std::process::Command::new("explorer.exe")
        .arg("shell:RecycleBinFolder")
        .spawn();
}

/// Lets only those files go that Windows is going to keep in the Recycle Bin. Without this, files
/// that are too large for it and files on some disks would be deleted forever.
#[implement(IFileOperationProgressSink)]
struct OnlyRecycle;

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for OnlyRecycle_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Result<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0.cast_unsigned() == 0 {
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

/// Moves a file or a folder to the Recycle Bin, or leaves it where it is. Must not be called in the
/// main thread.
pub fn recycle(path: &str) -> Result<()> {
    if is_protected(path) {
        return Err(io::Error::from(io::ErrorKind::PermissionDenied).into());
    }
    let _com = Com::start()?;
    // SAFETY: the objects and the text live until the calls return.
    unsafe {
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        operation.SetOperationFlags(
            FOF_ALLOWUNDO | FOF_NO_UI | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE,
        )?;
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let sink: IFileOperationProgressSink = OnlyRecycle.into();
        operation.DeleteItem(&item, &sink)?;
        operation.PerformOperations()?;
        if operation.GetAnyOperationsAborted()?.as_bool() {
            return Err(E_ABORT.into());
        }
    }
    // Windows may also say that all is well when a part of a folder is in use.
    if fs::symlink_metadata(path).is_ok() {
        return Err(E_ABORT.into());
    }
    Ok(())
}

/// Folders that Windows and programs cannot work without.
struct Important {
    /// Neither the folder nor anything in it can be removed.
    whole: Vec<PathBuf>,
    /// The folder itself cannot be removed.
    only: Vec<PathBuf>,
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: the text is freed after it was copied.
    unsafe {
        let path = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.as_ptr().cast()));
        text.map(PathBuf::from)
    }
}

/// Without the settings of a program it starts anew, and without its files it does not start.
pub fn belongs_to_programs(path: &str) -> bool {
    [
        FOLDERID_ProgramFiles,
        FOLDERID_ProgramFilesX86,
        FOLDERID_ProgramData,
        FOLDERID_LocalAppData,
        FOLDERID_LocalAppDataLow,
        FOLDERID_RoamingAppData,
    ]
    .iter()
    .filter_map(known_folder)
    .any(|folder| is_inside(Path::new(path), &folder))
}

/// The program refuses to remove this.
pub fn is_protected(path: &str) -> bool {
    let whole = [FOLDERID_Windows].iter().filter_map(known_folder).collect();
    let mut only: Vec<_> = [
        FOLDERID_ProgramFiles,
        FOLDERID_ProgramFilesX86,
        FOLDERID_ProgramData,
        FOLDERID_UserProfiles,
        FOLDERID_Public,
        FOLDERID_Profile,
        FOLDERID_LocalAppData,
        FOLDERID_LocalAppDataLow,
        FOLDERID_RoamingAppData,
        FOLDERID_Desktop,
        FOLDERID_Documents,
        FOLDERID_Downloads,
        FOLDERID_Pictures,
        FOLDERID_Music,
        FOLDERID_Videos,
        FOLDERID_SkyDrive,
    ]
    .iter()
    .filter_map(known_folder)
    .collect();
    only.extend(std::env::current_exe());
    let important = Important { whole, only };
    // The same folder can have another path, for example through a link.
    let real = fs::canonicalize(path)
        .map(|path| usual_path(&path.to_string_lossy()))
        .unwrap_or_default();
    important.includes(Path::new(path))
        || (!real.is_empty() && important.includes(Path::new(&real)))
}

fn is_inside(path: &Path, folder: &Path) -> bool {
    let mut path = path.components();
    folder.components().all(|part| {
        path.next()
            .is_some_and(|own| own.as_os_str().eq_ignore_ascii_case(part.as_os_str()))
    })
}

impl Important {
    fn includes(&self, path: &Path) -> bool {
        /// These belong to Windows on every disk.
        const ON_EVERY_DISK: [&str; 15] = [
            "$Recycle.Bin",
            "$WinREAgent",
            "$SysReset",
            "System Volume Information",
            "Recovery",
            "Boot",
            "EFI",
            "Config.Msi",
            "Documents and Settings",
            "bootmgr",
            "BOOTNXT",
            "pagefile.sys",
            "hiberfil.sys",
            "swapfile.sys",
            "DumpStack.log.tmp",
        ];
        // A path without a disk, a disk itself, and a path with ".." are never right.
        let strange = !path.is_absolute()
            || path.parent().is_none()
            || path
                .components()
                .any(|part| matches!(part, std::path::Component::ParentDir));
        // The prefix, the root and the first name.
        let first = path.components().nth(2);
        strange
            || first.is_some_and(|first| {
                ON_EVERY_DISK
                    .iter()
                    .any(|name| first.as_os_str().eq_ignore_ascii_case(name))
            })
            || self.whole.iter().any(|folder| is_inside(path, folder))
            // Folders above an important one are important too.
            || self
                .whole
                .iter()
                .chain(&self.only)
                .any(|folder| is_inside(folder, path))
    }
}

/// For example "en-US".
pub fn regional_format() -> Option<String> {
    let mut name = [0; 85]; // LOCALE_NAME_MAX_LENGTH
    // SAFETY: the array lives until the call returns.
    let length = unsafe { GetUserDefaultLocaleName(&mut name) };
    // The length includes the final zero, and 0 means an error.
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    String::from_utf16(name.get(0..length)?).ok()
}

/// Lets a program without its own console print into the one it was started from.
pub fn use_parent_console() {
    // SAFETY: the call has no conditions. It fails when there is no console, which is fine.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

pub fn show_error(message: &str) {
    // SAFETY: both texts live until the call returns.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            &HSTRING::from("Sizeling"),
            MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

/// The date in the local form of the order: year, month and day.
pub fn date(time: i64) -> Option<(u16, u16, u16)> {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let time = FILETIME {
        dwLowDateTime: time as u32,
        dwHighDateTime: (time >> 32) as u32,
    };
    let (mut world, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: all structures live until the calls return.
    unsafe {
        FileTimeToSystemTime(&time, &mut world).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &world, &mut local).ok()?;
    }
    // Files without a time have the first day that Windows knows.
    (local.wYear > 1601).then_some((local.wYear, local.wMonth, local.wDay))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_important_folders() {
        let important = Important {
            whole: vec![PathBuf::from(r"C:\Windows")],
            only: vec![
                PathBuf::from(r"C:\Users\Me\Documents"),
                PathBuf::from(r"D:\My Films"),
            ],
        };
        let includes = |path: &str| important.includes(Path::new(path));
        for path in [
            r"C:\",
            r"C:\windows",
            r"C:\Windows\Temp\file.tmp",
            r"C:\Users",
            r"C:\Users\Me",
            r"C:\Users\Me\Documents",
            r"D:\my films",
            r"D:\$RECYCLE.BIN\S-1\file",
            r"C:\pagefile.sys",
            r"C:\Users\Me\Games\..\Documents",
            r"Games",
            r"",
        ] {
            assert!(includes(path), "{path}");
        }
        for path in [
            r"C:\Windows.old",
            r"C:\Users\Me\Documents\report.docx",
            r"C:\Users\Me\Documents 2",
            r"D:\My Films\1.mkv",
            r"D:\Games\Boot",
            r"C:\Games",
        ] {
            assert!(!includes(path), "{path}");
        }
    }

    #[test]
    fn protects_this_computer() {
        let windows = std::env::var("windir").unwrap();
        let profile = std::env::var("USERPROFILE").unwrap();
        assert!(is_protected(&windows) && is_protected(&format!(r"{windows}\System32")));
        assert!(is_protected(&profile) && is_protected(&format!(r"{profile}\AppData")));
        assert!(!is_protected(&format!(r"{profile}\no such file")));
        assert!(recycle(&windows).is_err());
        assert!(belongs_to_programs(&format!(
            r"{profile}\AppData\Local\Some"
        )));
        assert!(!belongs_to_programs(&format!(r"{profile}\Some")));
    }

    #[test]
    fn writes_paths() {
        assert_eq!(usual_path(r"\\?\C:\One"), r"C:\One");
        assert_eq!(usual_path(r"\\?\UNC\server\share"), r"\\server\share");
        assert_eq!(join(r"\\?\C:\", "One"), r"\\?\C:\One");
        assert_eq!(join(r"\\?\C:\One", "Two"), r"\\?\C:\One\Two");
    }

    #[test]
    fn finds_disks() {
        let disks = disks();
        let system = std::env::var("SystemDrive").unwrap() + "\\";
        let disk = disks.iter().find(|disk| disk.path == system).unwrap();
        assert!(disk.space.total > disk.space.free && !disk.removable);
        // 2026-12-22 in the numbers of Windows, at noon.
        assert_eq!(date(134_424_144_000_000_000), Some((2026, 12, 22)));
        assert_eq!(date(0), None);
    }

    /// Puts a file into the real Recycle Bin, so it runs only when it is asked for:
    /// `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn recycles_a_file_and_a_folder() {
        let folder = std::env::temp_dir().join(format!("sizeling test {}", std::process::id()));
        fs::create_dir_all(folder.join("inside")).unwrap();
        fs::write(folder.join("inside").join("one.txt"), "one").unwrap();
        fs::write(folder.join("two.txt"), "two").unwrap();
        let file = folder.join("two.txt");
        recycle(&file.to_string_lossy()).unwrap();
        assert!(!file.exists() && folder.exists());

        // A file that is in use keeps the whole folder in its place.
        let path = folder.to_string_lossy().into_owned();
        {
            use std::os::windows::fs::OpenOptionsExt;
            let one = folder.join("inside").join("one.txt");
            let _open = fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&one)
                .unwrap();
            assert!(recycle(&path).is_err());
            assert!(one.exists());
        }
        recycle(&path).unwrap();
        assert!(!folder.exists());
        assert!(recycle(&path).is_err());
    }

    /// Network folders have no Recycle Bin, and Windows deletes files there forever.
    #[test]
    #[ignore]
    fn leaves_what_cannot_be_recycled() {
        let file = std::env::temp_dir().join(format!("sizeling network {}", std::process::id()));
        fs::write(&file, "keep").unwrap();
        let shared = file.to_string_lossy().replacen(':', "$", 1);
        let shared = format!(r"\\localhost\{shared}");
        if fs::exists(&shared).unwrap_or(false) {
            assert!(recycle(&shared).is_err());
            assert_eq!(fs::read_to_string(&file).unwrap(), "keep");
        } else {
            eprintln!("skipped: this computer does not share its disk");
        }
        fs::remove_file(&file).unwrap();
    }
}
