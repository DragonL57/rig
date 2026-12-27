use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

#[test]
fn a_context_is_gathered_when_first_read_and_once() {
    static GATHERED: AtomicUsize = AtomicUsize::new(0);
    let late = Late::new(|| {
        GATHERED.fetch_add(1, Ordering::SeqCst);
        Gathered {
            lasting: "the rules".into(),
            plain: String::new(),
            now: "the place".into(),
            left_out: None,
        }
    });
    let shared = late.clone();
    assert_eq!(
        GATHERED.load(Ordering::SeqCst),
        0,
        "set up, and not gathered"
    );
    assert_eq!(
        (late.get().lasting, late.get().now),
        ("the rules", "the place")
    );
    assert_eq!(shared.get().now, "the place");
    assert_eq!(
        GATHERED.load(Ordering::SeqCst),
        1,
        "once for all that share it"
    );
}

#[test]
fn a_session_goes_on_after_the_same_context_with_what_it_did() {
    let fresh = Late::said("fresh".into());
    let root = std::env::temp_dir();
    let nothing = fresh.resumed(&Session::default(), &root);
    assert_eq!((nothing.get().lasting, nothing.get().now), ("", "fresh"));
    let turn = contracts::history::Turn {
        goal: "fix it".into(),
        answer: "Fixed.".into(),
        status: "done".into(),
        at: 1,
        steps: vec![],
    };
    let session = Session {
        turns: vec![turn],
        ..Session::default()
    };
    let said = fresh.resumed(&session, &root);
    assert!(said.get().now.starts_with("fresh\n\n<previous_session"));
}
