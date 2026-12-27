use std::fs;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;
use crate::testing::Scratch;

#[test]
fn what_is_put_comes_after_what_was_in_one_file_of_the_persons_alone() {
    let root = Scratch::new();
    let file = put_under(root.path(), None, "first\n").unwrap();
    assert_eq!(
        put_under(root.path(), Some(&file), "second\n"),
        Some(file.clone())
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "first\nsecond\n");
    assert_ne!(
        put_under(root.path(), None, "another's\n"),
        Some(file.clone())
    );
    #[cfg(unix)]
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn a_file_removed_meanwhile_is_not_begun_again() {
    // Its lines were named by their numbers: a new file's would be others.
    let root = Scratch::new();
    let file = put_under(root.path(), None, "first\n").unwrap();
    fs::remove_file(&file).unwrap();
    assert_eq!(put_under(root.path(), Some(&file), "second\n"), None);
}

#[cfg(unix)]
#[test]
fn a_directory_another_could_write_is_not_used() {
    // On a shared /tmp another user could make the directory first, or a link in its place.
    let root = Scratch::new();
    let dir = root.path().join(name());
    fs::create_dir_all(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o777)).unwrap();
    assert!(made(root.path()).is_none());
    fs::remove_dir(&dir).unwrap();
    symlink(root.path(), &dir).unwrap();
    assert!(made(root.path()).is_none());
}

#[test]
fn old_files_are_removed_when_a_new_one_is_made() {
    let root = Scratch::new();
    let old = made(root.path()).unwrap().0;
    let day_ago = SystemTime::now() - KEEP_FOR - Duration::from_secs(60);
    File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(day_ago)
        .unwrap();
    let recent = made(root.path()).unwrap().0;
    let _ = made(root.path()).unwrap().0;
    assert!(!old.exists());
    assert!(recent.exists());
}
