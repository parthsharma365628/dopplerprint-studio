//! Moving and removing files where Windows gets in the way: a virus scanner or the search index may hold a file for a
//! moment after it was written, and until then it can be neither renamed nor removed.

use std::io;
use std::path::Path;
use std::time::Duration;

/// `std::fs::rename`, tried again for some 3 seconds while another program holds the file.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    patiently(|| std::fs::rename(from, to))
}

/// `std::fs::remove_dir_all`, tried again likewise.
pub fn remove_dir_all(dir: &Path) -> io::Result<()> {
    patiently(|| std::fs::remove_dir_all(dir))
}

fn patiently(mut f: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for wait in [10, 30, 100, 300, 800, 1800] {
        match f() {
            Err(e) if held(&e) => std::thread::sleep(Duration::from_millis(wait)),
            r => return r,
        }
    }
    f()
}

/// Access denied, used by another process, or a folder that isn't empty yet because of such a file.
fn held(e: &io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 145))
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
