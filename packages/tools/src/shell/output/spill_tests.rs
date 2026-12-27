use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::testing::Scratch;

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[cfg(unix)]
#[test]
fn a_spill_is_a_private_file_of_every_line() {
    let root = Scratch::new();
    let mut spill = Spill::open(root.path()).unwrap();
    spill.write("first", Ends::Line);
    spill.write("second, é", Ends::Line);
    let path = spill.finish();
    assert_eq!(fs::read_to_string(&path).unwrap(), "first\nsecond, é\n");
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(path.parent().unwrap()), 0o700);
    assert!(path.starts_with(root.path()));
}

#[test]
fn two_spills_never_share_a_file() {
    let root = Scratch::new();
    let one = Spill::open(root.path()).unwrap().finish();
    let two = Spill::open(root.path()).unwrap().finish();
    assert_ne!(one, two);
}

#[test]
fn a_spill_past_its_size_says_how_much_it_did_not_keep() {
    let root = Scratch::new();
    let mut spill = Spill::open(root.path()).unwrap();
    spill.most = 11;
    for line in ["12345", "6789", "kept no more", "nor this"] {
        spill.write(line, Ends::Line);
    }
    let text = fs::read_to_string(spill.finish()).unwrap();
    assert_eq!(text, "12345\n6789\n... 2 more lines were not kept ...\n");
}

/// The file's lines are numbered as the output's: the cut is read from it by line numbers, so no
/// line comes after one it could not keep, and a line it kept only the start of is ended first.
#[test]
fn a_spill_past_its_size_keeps_nothing_after_the_first_line_it_cannot() {
    let root = Scratch::new();
    let mut spill = Spill::open(root.path()).unwrap();
    spill.most = 11;
    spill.write("12345", Ends::Line);
    spill.write("abcdefgh", Ends::Later);
    spill.write("x", Ends::Line);
    spill.write("y", Ends::Line);
    let text = fs::read_to_string(spill.finish()).unwrap();
    assert_eq!(text, "12345\n... 2 more lines were not kept ...\n");

    let mut spill = Spill::open(root.path()).unwrap();
    spill.most = 11;
    spill.write("12345", Ends::Line);
    spill.write("ab", Ends::Later);
    spill.write("cdefgh", Ends::Line);
    let text = fs::read_to_string(spill.finish()).unwrap();
    assert_eq!(text, "12345\nab\n... 1 more line was not kept ...\n");
}
