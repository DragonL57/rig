use std::time::Duration;

use provider_kit::loopback::{self, Listen};

use super::*;

/// A sign-in at `stage`, waiting on a callback of its own.
fn sign_in(stage: Stage) -> (SignIn, loopback::Callback) {
    let listen = Listen {
        ports: &[0],
        path: "/back",
        state: None,
        provider: "test",
        app: "rig",
    };
    let callback = loopback::listen(listen).unwrap();
    let held = SignIn {
        number: number(),
        id: Some(Value::from(2)),
        stage: Arc::new(Mutex::new(stage)),
        held: Held::Browser {
            abandon: callback.abandon(),
            worker: None,
            linked: false,
        },
    };
    (held, callback)
}

#[test]
fn a_cancel_before_the_browser_comes_back_ends_the_wait_and_keeps_nothing() {
    let (held, callback) = sign_in(Stage::Waiting);
    assert!(held.cancel());
    let ended = callback.wait(Duration::from_secs(5));
    assert!(matches!(ended, Some(Err(_))), "{ended:?}");
    assert!(!keeping(&held.stage), "a cancelled sign-in keeps no key");
}

#[test]
fn a_cancel_once_the_key_is_being_kept_changes_nothing() {
    let (held, callback) = sign_in(Stage::Waiting);
    assert!(keeping(&held.stage));
    assert!(!held.cancel(), "the sign-in answers as it ends");
    assert!(callback.wait(Duration::from_millis(50)).is_none());
}

#[test]
fn each_sign_in_has_a_number_of_its_own() {
    assert_ne!(number(), number());
}

#[test]
fn a_sign_in_held_as_the_connection_goes_is_cancelled_and_its_thread_joined() {
    // R8: its thread waits for the browser; dropped, the hold cancels it, so the wait ends and the
    // thread is joined before the drop returns, having read that it was cancelled.
    let (mut held, callback) = sign_in(Stage::Waiting);
    let (told, heard) = std::sync::mpsc::sync_channel(1);
    let worker = std::thread::Builder::new()
        .name("test-sign-in".into())
        .spawn(move || {
            let _ = told.send(callback.wait(Duration::from_secs(30)));
        })
        .unwrap();
    if let Held::Browser { worker: slot, .. } = &mut held.held {
        *slot = Some(worker);
    }
    let stage = Arc::clone(&held.stage);
    drop(held);
    let ended = heard
        .try_recv()
        .expect("the thread ended before the drop returned");
    assert!(matches!(ended, Some(Err(_))), "{ended:?}");
    assert_eq!(*lock(&stage), Stage::Cancelled);
}

#[test]
fn a_key_form_cancelled_while_it_waits_is_cancelled_and_keeps_nothing() {
    let provider = Provider::named("openai").unwrap();
    let held = SignIn {
        number: number(),
        id: Some(Value::from(3)),
        stage: Arc::new(Mutex::new(Stage::Waiting)),
        held: Held::Key(provider),
    };
    assert!(held.cancel());
    assert!(!keeping(&held.stage), "a cancelled form keeps no key");
}
