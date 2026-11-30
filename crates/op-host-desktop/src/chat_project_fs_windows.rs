use super::*;
use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use windows_sys::Win32::Storage::FileSystem::{
    GetFileInformationByHandle, GetFinalPathNameByHandleW, BY_HANDLE_FILE_INFORMATION,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
};

pub(in super::super) struct Directory(Arc<DirHandle>);

struct DirHandle {
    path: PathBuf,
    identity: Identity,
    // No share-delete: a junction or renamed parent cannot redirect a subsequent
    // read_dir while these handles are held. They are dropped after each job.
    _file: File,
    _parent: Option<Arc<DirHandle>>,
}

impl Directory {
    pub(in super::super) fn root(path: &Path) -> io::Result<Self> {
        let mut chain: Vec<_> = path.ancestors().collect();
        let base = chain.pop().ok_or_else(invalid)?;
        let mut dir = Self::open(base.to_owned(), None)?;
        for component in chain.into_iter().rev() {
            dir = Self::open(component.to_owned(), Some(dir.0))?;
        }
        Ok(dir)
    }

    fn open(path: PathBuf, parent: Option<Arc<DirHandle>>) -> io::Result<Self> {
        let file = open_attributes(&path, FILE_FLAG_BACKUP_SEMANTICS)?;
        let info = info(&file)?;
        if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0
            || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || final_path(&file)? != path
        {
            return Err(invalid());
        }
        Ok(Self(Arc::new(DirHandle {
            path,
            identity: identity(&info),
            _file: file,
            _parent: parent,
        })))
    }

    pub(in super::super) fn child(&self, name: &OsStr) -> io::Result<Self> {
        Self::open(self.0.path.join(name), Some(Arc::clone(&self.0)))
    }

    pub(in super::super) fn read(&self, name: &OsStr) -> io::Result<File> {
        OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(self.0.path.join(name))
    }

    pub(in super::super) fn stamp(&self, name: &OsStr) -> io::Result<FileStamp> {
        open_stamp(&open_attributes(&self.0.path.join(name), 0)?)
    }

    pub(in super::super) fn identity(&self) -> io::Result<Identity> {
        Ok(self.0.identity)
    }

    pub(in super::super) fn names(&self) -> io::Result<impl Iterator<Item = io::Result<OsString>>> {
        let held = Arc::clone(&self.0);
        Ok(fs::read_dir(&held.path)?.map(move |entry| {
            let _keep_ancestors_open = &held;
            Ok(entry?.file_name())
        }))
    }

    pub(in super::super) fn is_repo(&self) -> bool {
        fs::symlink_metadata(self.0.path.join(".git")).is_ok()
    }
}

fn open_attributes(path: &Path, flags: u32) -> io::Result<File> {
    OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | flags)
        .open(path)
}

fn info(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: The file handle is live and the output points to a writable structure.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info)
}

fn final_path(file: &File) -> io::Result<PathBuf> {
    let mut name = vec![0u16; 32_768];
    // SAFETY: The file handle is live and the buffer has the passed length.
    let len = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle(),
            name.as_mut_ptr(),
            name.len() as u32,
            0,
        )
    } as usize;
    if len == 0 || len >= name.len() {
        return Err(io::Error::last_os_error());
    }
    Ok(PathBuf::from(OsString::from_wide(&name[..len])))
}

fn combine(high: u32, low: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

fn identity(info: &BY_HANDLE_FILE_INFORMATION) -> Identity {
    Identity(
        u64::from(info.dwVolumeSerialNumber),
        combine(info.nFileIndexHigh, info.nFileIndexLow),
    )
}

pub(in super::super) fn open_stamp(file: &File) -> io::Result<FileStamp> {
    let info = info(file)?;
    if info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
        return Err(invalid());
    }
    let time = |t: windows_sys::Win32::Foundation::FILETIME| {
        (i64::from(t.dwHighDateTime), i64::from(t.dwLowDateTime))
    };
    Ok(FileStamp {
        identity: identity(&info),
        len: combine(info.nFileSizeHigh, info.nFileSizeLow),
        changed: time(info.ftCreationTime),
        modified: time(info.ftLastWriteTime),
    })
}
