//! Moving and removing files where Windows gets in the way: a virus scanner or the search index may hold a file for a
//! moment after it was written, and until then it can be neither renamed nor removed.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// `std::fs::rename`, tried again for some 3 seconds while another program holds the file.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    patiently(to, || std::fs::rename(from, to))
}

/// `std::fs::remove_dir_all`, tried again likewise.
pub fn remove_dir_all(dir: &Path) -> io::Result<()> {
    patiently(dir, || std::fs::remove_dir_all(dir))
}

/// Write through a temporary name, so that neither an interrupted run nor a power cut leaves half a file.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write(path, bytes, true)
}

/// Like `write_whole`, but a power cut soon after may leave a blank file, unless `sync_all` follows. For many small files.
pub fn write_soon(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write(path, bytes, false)
}

fn write(path: &Path, bytes: &[u8], now: bool) -> io::Result<()> {
    let tmp = path.with_extension(format!("{}.part", std::process::id()));
    let written = || {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        if now { f.sync_all() } else { Ok(()) }
    };
    written().and_then(|()| rename(&tmp, path)).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Has the system put every file under `dir` on the disk now, not when it gets round to it.
pub fn sync_all(dir: &Path) -> io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let p = e?.path();
        // Windows flushes only a file that is open for writing.
        if p.is_dir() { sync_all(&p)? } else { File::options().append(true).open(&p)?.sync_all()? }
    }
    Ok(())
}

/// A folder for work in progress, removed when this is dropped, however the work ended. One left by a program that was
/// closed in the middle is removed by the next `claim` beside it.
pub struct WorkDir {
    path: PathBuf,
    /// Held as long as the folder is in use. Freed by the system even after a crash.
    lock: Option<File>,
}

/// A folder without a lock may be from a version that made none, and still in use.
const UNLOCKED_FOR: Duration = Duration::from_secs(86_400);

impl WorkDir {
    /// `parent/<prefix><process id>-<number>`, empty.
    pub fn claim(parent: &Path, prefix: &str) -> io::Result<WorkDir> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        std::fs::create_dir_all(parent)?;
        // One at a time, or a folder just made could look abandoned to another before it is locked.
        let turn = File::options().create(true).append(true).read(true).open(parent.join(format!("{prefix}turn")))?;
        let _ = turn.lock();
        for e in std::fs::read_dir(parent).into_iter().flatten().flatten() {
            if e.file_name().to_str().is_some_and(|n| n.starts_with(prefix)) && e.path().is_dir() && abandoned(&e.path()) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
        let path = parent.join(format!("{prefix}{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&path)?;
        let lock = File::create(path.join("lock"))?;
        // Some network drives have no locks. Then the folder is only cleared up after a day.
        let lock = if lock.try_lock().is_ok() { Some(lock) } else { None };
        Ok(WorkDir { path, lock })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        // Windows removes no file that is open.
        self.lock = None;
        let _ = remove_dir_all(&self.path);
    }
}

fn abandoned(dir: &Path) -> bool {
    match File::options().read(true).write(true).open(dir.join("lock")) {
        Ok(f) => f.try_lock().is_ok(),
        Err(_) => std::fs::metadata(dir).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|a| a > UNLOCKED_FOR)),
    }
}

fn patiently(target: &Path, mut f: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for wait in [10, 30, 100, 300, 800, 1800] {
        match f() {
            Err(e) if held(&e) && !(e.kind() == io::ErrorKind::PermissionDenied && forbidden(target)) => std::thread::sleep(Duration::from_millis(wait)),
            r => return r,
        }
    }
    f()
}

/// Access denied, used by another process, or a folder that isn't empty yet because of such a file.
fn held(e: &io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 145))
}

/// Windows says "access denied" for a file in use and for one the user may not change. It is the second when nothing can be
/// written beside it either, or when it is marked read-only, and then waiting is no use.
fn forbidden(target: &Path) -> bool {
    if std::fs::metadata(target).is_ok_and(|m| m.is_file() && m.permissions().readonly()) {
        return true;
    }
    let Some(dir) = target.parent() else { return false };
    let probe = dir.join(format!(".dopplerprint-{}", std::process::id()));
    match std::fs::File::options().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            false
        }
        Err(e) => e.kind() == io::ErrorKind::PermissionDenied,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_that_waiting_cannot_mend_is_told_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let t = std::time::Instant::now();
        assert!(rename(&dir.path().join("none"), &dir.path().join("b")).is_err());
        assert!(remove_dir_all(&dir.path().join("none")).is_err());
        assert!(t.elapsed().as_secs() < 1);
    }

    #[test]
    fn work_left_behind_is_cleared_up_and_work_in_progress_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let old = |name: &str| {
            let d = dir.path().join(name);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("big"), "x").unwrap();
            d
        };
        let (crashed, busy, unknown) = (old(".work-1"), old(".work-2"), old(".work-3"));
        std::fs::write(crashed.join("lock"), "").unwrap();
        let held = File::create(busy.join("lock")).unwrap();
        held.lock().unwrap();
        let w = WorkDir::claim(dir.path(), ".work-").unwrap();
        assert!(!crashed.exists() && busy.exists() && unknown.exists());
        let mine = w.path().to_path_buf();
        std::fs::write(mine.join("a"), "x").unwrap();
        // Another one in the same program, and many at once.
        let other = WorkDir::claim(dir.path(), ".work-").unwrap();
        assert!(other.path() != mine && mine.exists());
        drop(w);
        assert!(!mine.exists() && other.path().exists());
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for _ in 0..20 {
                        let w = WorkDir::claim(dir.path(), ".work-").unwrap();
                        std::fs::write(w.path().join("a"), "x").unwrap();
                        assert!(w.path().join("a").exists() && w.path().join("lock").exists());
                    }
                });
            }
        });
    }

    #[cfg(windows)]
    #[test]
    fn what_the_user_may_not_change_is_told_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let (a, closed) = (dir.path().join("a"), dir.path().join("closed"));
        std::fs::write(&a, "a").unwrap();
        std::fs::create_dir_all(closed.join("in")).unwrap();
        std::fs::write(closed.join("in/x"), "x").unwrap();
        let access = |args: &[&str]| assert!(std::process::Command::new("icacls").arg(&closed).args(args).status().unwrap().success());
        access(&["/deny", "*S-1-1-0:(OI)(CI)(WD,AD,DE,DC)"]);
        let t = std::time::Instant::now();
        let failed = [rename(&a, &closed.join("a")), remove_dir_all(&closed.join("in"))];
        let took = t.elapsed();
        access(&["/remove:d", "*S-1-1-0", "/T"]);
        for r in failed {
            assert_eq!(r.unwrap_err().raw_os_error(), Some(5));
        }
        assert!(took.as_secs() < 1, "{took:?}");
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_for_a_moment_is_moved_and_removed_once_it_is_free() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        for removed in [false, true] {
            std::fs::create_dir_all(&a).unwrap();
            std::fs::write(a.join("x"), "x").unwrap();
            let held = std::fs::File::options().read(true).share_mode(0).open(a.join("x")).unwrap();
            std::thread::scope(|s| {
                s.spawn(move || {
                    std::thread::sleep(Duration::from_millis(300));
                    drop(held);
                });
                if removed { remove_dir_all(&a) } else { rename(&a, &b) }.unwrap();
            });
            assert!(!a.exists());
        }
    }
}
