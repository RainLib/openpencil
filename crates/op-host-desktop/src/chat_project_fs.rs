//! Filesystem handles for the Desktop-only composer project grant.

use std::{fs::File, io};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Identity(u64, u64);

impl Identity {
    pub fn volume(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FileStamp {
    pub identity: Identity,
    pub len: u64,
    changed: (i64, i64),
    modified: (i64, i64),
}

pub(super) fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "project binding changed")
}

#[cfg(unix)]
mod platform {
    use super::*;
    use rustix::fs::{fstat, openat, statat, AtFlags, Dir, FileType, Mode, OFlags, Stat};
    use std::ffi::{OsStr, OsString};
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Component, Path};

    pub(in super::super) struct Directory(File);

    impl Directory {
        pub(in super::super) fn root(path: &Path) -> io::Result<Self> {
            let mut parts = path.components();
            if parts.next() != Some(Component::RootDir) {
                return Err(invalid());
            }
            let mut dir = Self(File::open("/")?);
            for part in parts {
                let Component::Normal(name) = part else {
                    return Err(invalid());
                };
                dir = dir.child(name)?;
            }
            Ok(dir)
        }

        pub(in super::super) fn child(&self, name: &OsStr) -> io::Result<Self> {
            self.open(name, OFlags::DIRECTORY).map(Self)
        }

        fn open(&self, name: &OsStr, extra: OFlags) -> io::Result<File> {
            let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
            Ok(File::from(openat(
                &self.0,
                name,
                flags | extra,
                Mode::empty(),
            )?))
        }

        pub(in super::super) fn read(&self, name: &OsStr) -> io::Result<File> {
            self.open(name, OFlags::empty())
        }

        pub(in super::super) fn stamp(&self, name: &OsStr) -> io::Result<FileStamp> {
            stamp(statat(&self.0, name, AtFlags::SYMLINK_NOFOLLOW)?)
        }

        pub(in super::super) fn identity(&self) -> io::Result<Identity> {
            Ok(identity(&fstat(&self.0)?))
        }

        pub(in super::super) fn names(
            &self,
        ) -> io::Result<impl Iterator<Item = io::Result<OsString>>> {
            Ok(Dir::read_from(&self.0)?.map(|entry| {
                let entry = entry?;
                let name = OsStr::from_bytes(entry.file_name().to_bytes());
                Ok(name.to_owned())
            }))
        }

        pub(in super::super) fn is_repo(&self) -> bool {
            // A worktree can use a `.git` file instead of a directory.
            statat(&self.0, ".git", AtFlags::SYMLINK_NOFOLLOW).is_ok()
        }
    }

    // The widths of `dev_t` and the stat timestamps vary across the
    // supported Unix hosts. Normalize the fields before comparing them.
    #[allow(clippy::unnecessary_cast)]
    fn identity(stat: &Stat) -> Identity {
        Identity(stat.st_dev as u64, stat.st_ino as u64)
    }

    #[allow(clippy::unnecessary_cast)]
    fn stamp(stat: Stat) -> io::Result<FileStamp> {
        if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
            return Err(invalid());
        }
        Ok(FileStamp {
            identity: identity(&stat),
            len: stat.st_size as u64,
            changed: (stat.st_ctime as i64, stat.st_ctime_nsec as i64),
            modified: (stat.st_mtime as i64, stat.st_mtime_nsec as i64),
        })
    }

    pub(in super::super) fn open_stamp(file: &File) -> io::Result<FileStamp> {
        stamp(fstat(file)?)
    }
}

#[cfg(windows)]
#[path = "chat_project_fs_windows.rs"]
mod platform;

pub(super) use platform::{open_stamp, Directory};
