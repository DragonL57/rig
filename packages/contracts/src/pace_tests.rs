use super::*;
use crate::chat::{Spend, Usage};

fn rate(tokens: u64, millis: u64) -> Rate {
    Rate { tokens, millis }
}

#[test]
fn a_speed_is_said_once_there_is_enough_to_say_it() {
    assert_eq!(rate(2, 5_000).per_second(), None);
    assert_eq!(rate(100, 499).per_second(), None);
    assert_eq!(rate(3, 500).per_second(), Some(6.0));
}

#[test]
fn a_runs_speed_is_all_its_tokens_over_all_their_time() {
    let usage = |reading, writing| Usage {
        pace: Some(Pace {
            reading,
            writing,
            ..Pace::default()
        }),
        ..Usage::default()
    };
    let mut spend = Spend::default();
    spend.add(&usage(rate(1000, 1_000), rate(100, 1_000)));
    spend.add(&usage(rate(10, 1_000), rate(20, 9_000)));
    spend.add(&Usage::default());
    // Not the mean of 100 and 2.2.
    assert_eq!(spend.writing.per_second(), Some(12.0));
    let mut whole = Spend::default();
    whole.absorb(&spend);
    assert_eq!(whole.reading, rate(1010, 2_000));
}

#[test]
fn the_clock_says_what_the_host_does_not() {
    let mut usage = Usage {
        output_tokens: 300,
        ..Usage::default()
    };
    // Read whole: nothing was seen to arrive.
    usage.clocked(None, 0);
    assert_eq!(usage.pace, None);
    usage.clocked(Some((1_200, 4_000)), 100);
    let pace = usage.pace.unwrap();
    assert_eq!((pace.first_ms, pace.writing), (1_200, rate(200, 4_000)));
    // The host's own count of its writing stands beside the clock's first word.
    let own = rate(300, 3_000);
    usage.pace = Some(Pace {
        writing: own,
        ..Pace::default()
    });
    usage.clocked(Some((1_300, 5_000)), 0);
    let pace = usage.pace.unwrap();
    assert_eq!((pace.first_ms, pace.writing), (1_300, own));
}
