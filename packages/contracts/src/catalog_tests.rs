use super::*;

fn entry(efforts: &[Effort], default: Effort) -> ModelEntry {
    ModelEntry {
        context: 0,
        output: 0,
        marks: false,
        sight: None,
        id: "m".into(),
        name: "M".into(),
        efforts: efforts.to_vec(),
        default,
        price: Price::Even,
    }
}

#[test]
fn a_selection_starts_at_an_offered_level() {
    use Effort::*;
    // The levels a model takes, its default, the level a selection starts at, what it
    // offers, and a level it refuses.
    type Case = (&'static [Effort], Effort, Effort, &'static [Effort], Effort);
    let cases: [Case; 3] = [
        (
            &[Low, Medium, High],
            Medium,
            Medium,
            &[Low, Medium, High],
            Max,
        ),
        // A default the model does not offer becomes its lowest level.
        (&[Low, High], Ultra, Low, &[Low, High], Ultra),
        // A model with no levels runs with none.
        (&[], High, Off, &[Off], Low),
    ];
    for (efforts, default, starts, offered, refused) in cases {
        let selection = Selection::new(entry(efforts, default));
        assert_eq!(selection.effort(), starts, "{efforts:?}");
        assert_eq!(selection.model().offered(), offered, "{efforts:?}");
        assert!(selection.with_effort(refused).is_none(), "{efforts:?}");
    }
}

#[test]
fn only_an_offered_level_can_be_chosen() {
    let selection = Selection::new(entry(&[Effort::Low, Effort::High], Effort::Low));
    assert_eq!(
        selection.with_effort(Effort::High).map(|s| s.effort()),
        Some(Effort::High)
    );
    assert_eq!(selection.with_effort(Effort::Max), None);
    assert_eq!(selection.with_effort(Effort::Off), None);
}

#[test]
fn levels_read_by_name_and_none_is_off() {
    assert_eq!(Effort::named(" XHigh "), Some(Effort::XHigh));
    assert_eq!(Effort::named("none"), Some(Effort::Off));
    assert_eq!(Effort::named("turbo"), None);
    for effort in Effort::ALL {
        assert_eq!(Effort::named(effort.name()), Some(effort));
    }
}

#[test]
fn a_model_is_given_what_it_takes_and_told_of_the_rest() {
    let seen = [
        Seen {
            name: "Picture 1".into(),
            media: Media::Picture(crate::tool::Image {
                media_type: "image/png".into(),
                data: "AAAA".into(),
                width: 1,
                height: 1,
            }),
        },
        Seen {
            name: "PDF 2".into(),
            media: Media::Pdf("AAAA".into()),
        },
    ];
    let sight = |pdf| {
        let (side, area) = (1_000, 1_000_000);
        Some(Sight { side, area, pdf })
    };
    let given = |sight, wire| {
        let model = ModelEntry {
            sight,
            ..entry(&[], Effort::Off)
        };
        let (taken, rest) = model.sees(&seen, wire);
        let names: Vec<_> = taken.iter().map(|it| it.name.clone()).collect();
        (names.join(" and "), rest)
    };
    let all = ("Picture 1 and PDF 2".to_owned(), String::new());
    assert_eq!(given(sight(Pdf::Taken), Pdf::Taken), all);
    for (sight, wire) in [
        (sight(Pdf::Refused), Pdf::Taken),
        (sight(Pdf::Taken), Pdf::Refused),
    ] {
        let (taken, rest) = given(sight, wire);
        assert_eq!(taken, "Picture 1");
        assert!(
            rest.contains("PDF 2") && !rest.contains("Picture"),
            "{rest}"
        );
    }
    // One that only reads is told of each.
    let (taken, rest) = given(None, Pdf::Taken);
    assert_eq!(taken, "");
    assert!(rest.contains("Picture 1, PDF 2"), "{rest}");
}
