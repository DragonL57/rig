use std::collections::HashSet;

use super::*;

fn met(text: &str) -> Vec<&str> {
    names(text).collect()
}

#[test]
fn paths_symbols_hashes_and_numbers_are_names_and_plain_words_are_not() {
    assert_eq!(
        met(
            "error[E0425]: cannot find `parse_all` in src/fs/patch.rs:42:7, see https://x.dev/a?b=1 \
             (commit 84947e1a); ParserError: the value was 48213 and not as expected."
        ),
        [
            "E0425",
            "parse_all",
            "src/fs/patch.rs",
            "https://x.dev/a?b=1",
            "84947e1a",
            "ParserError",
            "48213"
        ]
    );
    assert_eq!(
        met("The quick brown fox jumps over the lazy dog, twice. OK"),
        [""; 0]
    );
    assert_eq!(met("vérifié, tout marche : docs/été.md"), ["docs/été.md"]);
    assert_eq!(
        met("PORT=8417 at 10.0.0.7:7117, README.md"),
        ["PORT=8417", "10.0.0.7:7117", "README.md"]
    );
}

#[test]
fn what_every_program_holds_is_no_name() {
    for text in [
        "s=s.replace(a, b)",
        "out.push(x).filter(y)",
        "JSON.stringify(value)",
        "-rw-r--r--@ 1 me staff 2026-12-24 12:30:45",
        "cut -c1-260",
        "for x in xs.iter()",
    ] {
        assert_eq!(met(text), [""; 0], "{text}");
    }
    // A function of the project's is one, called or not.
    assert_eq!(
        met("parse_all(text) watchFinger(event)"),
        ["parse_all", "watchFinger"]
    );
}

#[test]
fn a_blob_or_a_rule_of_dashes_is_no_name() {
    assert_eq!(met(&"QUJD1".repeat(100)), [""; 0]);
    assert_eq!(met("---------- ======== ....... //////"), [""; 0]);
}

#[test]
fn what_was_used_most_and_last_is_told_first_and_only_what_fits() {
    let mut names = Names::default();
    names.meet("src/old.rs src/often.rs", 1, 1);
    names.meet("src/often.rs", 2, 3);
    names.meet("src/late.rs", 9, 1);
    let nothing = HashSet::new();
    assert_eq!(
        names.told(&nothing, 10, 100),
        "src/often.rs, src/late.rs, src/old.rs"
    );
    assert_eq!(names.told(&nothing, 10, 5), "src/often.rs");
}

#[test]
fn a_listing_of_thousands_does_not_crowd_out_the_rest() {
    let mut names = Names::default();
    names.meet("cat report-1.txt", 1, 3);
    let listing: Vec<String> = (900_000..905_000).map(|n| n.to_string()).collect();
    names.meet(&listing.join("\n"), 2, 1);
    let told = names.told(&HashSet::new(), 3, 50);
    assert!(told.starts_with("report-1.txt, 9"), "{told}");
}

#[test]
fn a_name_the_conversation_still_holds_is_not_told_again() {
    let mut names = Names::default();
    names.meet("src/a.rs src/b.rs", 1, 1);
    assert_eq!(names.told(&HashSet::from(["src/a.rs"]), 2, 100), "src/b.rs");
}

#[test]
fn a_path_met_whole_and_in_part_is_told_once() {
    let mut names = Names::default();
    names.meet("/work/app/src/a.rs", 1, 3);
    names.meet("src/a.rs", 1, 1);
    assert_eq!(names.told(&HashSet::new(), 2, 100), "/work/app/src/a.rs");
}
