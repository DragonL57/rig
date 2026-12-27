use contracts::catalog::{Effort, Price};
use serde_json::json;

use super::*;

const UNSAID: Choice = Choice {
    size: Size::Best,
    way: Way::Trim,
};

fn choice(size: Size, way: Way) -> Choice {
    Choice { size, way }
}

#[test]
fn a_size_a_way_or_both_are_read_as_a_person_types_them() {
    for (typed, read) in [
        ("auto", UNSAID),
        ("AUTO", UNSAID),
        ("max", choice(Size::All, Way::Trim)),
        ("max summary", choice(Size::All, Way::Summary)),
        ("200k", choice(Size::Tokens(200_000), Way::Trim)),
        ("1M", choice(Size::Tokens(1_000_000), Way::Trim)),
        ("150000", choice(Size::Tokens(150_000), Way::Trim)),
        ("20k", choice(Size::Tokens(20_000), Way::Trim)),
        ("summary", choice(Size::Best, Way::Summary)),
        ("trim", UNSAID),
        ("200k summary", choice(Size::Tokens(200_000), Way::Summary)),
        ("Summary, 200k", choice(Size::Tokens(200_000), Way::Summary)),
        ("auto,summary", choice(Size::Best, Way::Summary)),
    ] {
        assert_eq!(
            typed.parse().map(|said: Said| said.over(UNSAID)),
            Ok(read),
            "{typed}"
        );
    }
    for typed in [
        "19k",
        "0",
        "200 k",
        "-5",
        "k",
        "lots",
        "99999999999999999m",
        "",
        ",",
        "200k 300k",
    ] {
        let why = typed.parse::<Said>().unwrap_err();
        assert!(
            why.contains("20k or more") && why.contains("summary"),
            "{typed}: {why}"
        );
    }
}

#[test]
fn what_is_not_said_stays_as_it_was() {
    let now = choice(Size::Tokens(200_000), Way::Summary);
    let said = |typed: &str| typed.parse::<Said>().unwrap().over(now);
    assert_eq!(said("trim"), choice(Size::Tokens(200_000), Way::Trim));
    assert_eq!(said("300k"), choice(Size::Tokens(300_000), Way::Summary));
    assert_eq!(said("auto"), choice(Size::Best, Way::Summary));
}

#[test]
fn what_the_settings_say_is_taken_and_anything_else_is_auto() {
    let kept = |value| kept(&Settings::from_iter([(SETTING.to_string(), value)]));
    assert_eq!(
        kept(json!(200_000)),
        choice(Size::Tokens(200_000), Way::Trim)
    );
    assert_eq!(
        kept(json!("200k summary")),
        choice(Size::Tokens(200_000), Way::Summary)
    );
    assert_eq!(kept(json!("auto")), UNSAID);
    assert_eq!(kept(json!("soon")), UNSAID);
    assert_eq!(kept(json!(1_000)), UNSAID);
    assert_eq!(kept(json!(null)), UNSAID);
    assert_eq!(super::kept(&Settings::new()), UNSAID);
}

#[test]
fn what_is_kept_is_read_back_the_same() {
    for held in [
        choice(Size::Tokens(200_000), Way::Trim),
        choice(Size::Tokens(262_144), Way::Summary),
        choice(Size::Best, Way::Summary),
        choice(Size::All, Way::Trim),
        choice(Size::Tokens(1_000_000), Way::Trim),
    ] {
        let said = written(held).unwrap();
        assert_eq!(
            said.parse::<Said>().map(|said| said.over(UNSAID)),
            Ok(held),
            "{said}"
        );
    }
    assert_eq!(
        written(UNSAID),
        None,
        "the settings say nothing of what they need not"
    );
}

#[test]
fn a_run_goes_by_its_command_line_until_the_person_chooses_again() {
    let run = Compacting::of(Some("50k summary".parse().unwrap()));
    assert_eq!(run.now(), choice(Size::Tokens(50_000), Way::Summary));
    run.forget();
    assert_eq!(run.now(), UNSAID, "the settings', which a test has none of");
}

#[test]
fn only_sizes_that_come_before_the_models_own_are_offered_and_the_one_chosen() {
    let sizes = |own, chosen| {
        let stops: Vec<String> = stops(own, chosen).into_iter().map(label).collect();
        stops.join(" ")
    };
    assert_eq!(sizes(180_000, Size::Best), "auto 50k 100k 150k max");
    assert_eq!(sizes(13_000, Size::All), "auto max");
    let chosen = Size::Tokens(120_000);
    assert_eq!(sizes(180_000, chosen), "auto 50k 100k 120k 150k max");
    // Chosen with a larger model: still there, as it is what holds for that one.
    let chosen = Size::Tokens(500_000);
    assert_eq!(sizes(180_000, chosen), "auto 50k 100k 150k 500k max");
}

#[test]
fn a_size_reads_as_what_it_comes_to_for_the_model() {
    let model = |context, price| ModelEntry {
        id: "m".into(),
        name: "M".into(),
        efforts: vec![],
        default: Effort::Off,
        context,
        output: 0,
        marks: false,
        sight: None,
        price,
    };
    let reads = |size, context, price| window(choice(size, Way::Trim), &model(context, price));
    // The best of a long window is a part of it, and says of what; of a small one it is all.
    let best = reads(Size::Best, 1_000_000, Price::Even);
    assert!(
        best.starts_with("auto (") && best.ends_with(" of 1m tokens)"),
        "{best}"
    );
    let dearer = reads(Size::Best, 1_000_000, Price::DearerPast(100_000));
    assert_eq!(dearer, "auto (100k of 1m tokens)");
    assert_eq!(reads(Size::Best, 64_000, Price::Even), "auto (64k tokens)");
    assert_eq!(reads(Size::Best, 1_000_000, Price::Own), "auto (1m tokens)");
    assert_eq!(reads(Size::All, 1_000_000, Price::Even), "max (1m tokens)");
    let chosen = Size::Tokens(200_000);
    assert_eq!(reads(chosen, 1_000_000, Price::Even), "200k tokens");
    let small = reads(chosen, 128_000, Price::Even);
    assert_eq!(small, "200k tokens (this model takes 128k)");
    assert!(reads(Size::Best, 0, Price::Even).contains("not known"));
}

#[test]
fn a_size_is_said_short() {
    for (tokens, words) in [
        (200_000, "200k"),
        (262_144, "262k"),
        (1_000_000, "1m"),
        (1_050_000, "1.05m"),
        (1_048_576, "1.05m"),
    ] {
        assert_eq!(said(tokens), words);
    }
}
