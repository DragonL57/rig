use std::io::Write;

use super::*;

#[test]
fn one_writer_has_the_file_and_anyone_reads_it() {
    let path = std::env::temp_dir().join(format!("rig-held-{}", std::process::id()));
    let hold = || {
        open(
            OpenOptions::new().read(true).append(true).create(true),
            &path,
        )
    };
    let mut first = hold().unwrap().expect("free");
    first.write_all(b"one\n").unwrap();
    assert!(hold().unwrap().is_none(), "held");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\n");
    assert_eq!(last(&first).unwrap(), b'\n');
    first.write_all(b"two").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\ntwo");
    drop(first);
    assert!(hold().unwrap().is_some(), "let go");
    std::fs::remove_file(&path).unwrap();
}
