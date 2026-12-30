use super::{Line, Point, Selection};
use std::time::{Duration, Instant};

fn line(text: &str, hard: bool, gutter: usize, html: Option<&str>) -> Line {
    Line {
        text: text.into(),
        hard,
        gutter,
        html: html.map(str::to_owned),
    }
}

fn pt(line: usize, col: usize) -> Point {
    Point { line, col }
}

fn drag(sel: &mut Selection, from: Point, to: Point) {
    sel.press(from, false);
    sel.drag(to);
    sel.release();
}

#[test]
fn soft_lines_join_and_hard_lines_break() {
    let lines = vec![
        line("The quick ", false, 0, None),
        line("brown fox ", false, 0, None),
        line("jumps over", true, 0, None),
        line("Next paragraph", true, 0, None),
    ];
    let mut sel = Selection::default();
    drag(&mut sel, pt(0, 4), pt(3, 4));
    assert_eq!(sel.plain(&lines), "quick brown fox jumps over\nNext");
}

#[test]
fn gutter_is_excluded_and_no_break_spaces_become_spaces() {
    let lines = vec![line("first\u{a0}line", true, 3, None)];
    let mut sel = Selection::default();
    drag(&mut sel, pt(0, 0), pt(0, 40));
    assert_eq!(sel.plain(&lines), "first line");
    assert!(sel.active(&lines));
}

#[test]
fn dragging_upward_mirrors_the_range() {
    let lines = vec![
        line("alpha", true, 0, None),
        line("bravo", true, 0, None),
        line("charlie", true, 0, None),
    ];
    let mut sel = Selection::default();
    drag(&mut sel, pt(2, 4), pt(0, 2));
    assert!(sel.active(&lines));
    assert_eq!(sel.plain(&lines), "pha\nbravo\nchar");
}

#[test]
fn double_click_selects_a_word_and_triple_click_a_line() {
    let lines = vec![line("hello world from rig", true, 0, None)];
    let mut sel = Selection::default();
    sel.press(pt(0, 8), false);
    sel.release();
    sel.press(pt(0, 8), false);
    sel.release();
    assert_eq!(sel.plain(&lines), "world");
    sel.press(pt(0, 8), false);
    sel.release();
    assert_eq!(sel.plain(&lines), "hello world from rig");
}

#[test]
fn spans_cover_first_middle_and_last_rows_over_the_viewport() {
    let lines = vec![
        line("aaaaa", true, 0, None),
        line("bbbbb", true, 0, None),
        line("cccccc", true, 0, None),
        line("dddd", true, 0, None),
    ];
    let rows = vec![
        vec!["a".into(); 5],
        vec!["b".into(); 5],
        vec!["c".into(); 6],
        vec!["d".into(); 4],
    ];
    let mut sel = Selection::default();
    assert!(sel.spans(&lines, &rows, 0).is_empty());
    drag(&mut sel, pt(1, 2), pt(3, 3));
    assert_eq!(
        sel.spans(&lines, &rows, 0),
        vec![(1, 2, 5), (2, 0, 6), (3, 0, 3)]
    );
    assert_eq!(
        sel.spans(&lines, &rows[1..], 1),
        vec![(0, 2, 5), (1, 0, 6), (2, 0, 3)]
    );
}

#[test]
fn rich_html_balances_tags_on_a_partial_selection() {
    let lines = vec![line(
        "Hello bold and italic tail",
        true,
        0,
        Some("<p>Hello <strong>bold and <em>italic</em></strong> tail</p>"),
    )];
    let mut sel = Selection::default();
    drag(&mut sel, pt(0, 6), pt(0, 15));
    assert_eq!(
        sel.rich(&lines).as_deref(),
        Some("<p><strong>bold and </strong></p>")
    );
    drag(&mut sel, pt(0, 15), pt(0, 26));
    assert_eq!(
        sel.rich(&lines).as_deref(),
        Some("<p><strong><em>italic</em></strong> tail</p>")
    );
}

#[test]
fn rich_is_none_without_markup() {
    let lines = vec![line("plain text", true, 0, None)];
    let mut sel = Selection::default();
    drag(&mut sel, pt(0, 0), pt(0, 5));
    assert_eq!(sel.rich(&lines), None);
    sel.clear();
    assert!(!sel.active(&lines));
    assert_eq!(sel.plain(&lines), "");
}

#[test]
fn a_zero_width_press_selects_nothing_even_inside_a_wide_character() {
    let lines = vec![line("中a", true, 0, None)];
    let cells = vec!["中".into(), String::new(), "a".into()];
    let mut sel = Selection::default();
    sel.press(pt(0, 1), false);
    sel.release();
    assert!(
        !sel.active(&lines),
        "a click with no drag is not a selection"
    );
    assert_eq!(sel.plain(&lines), "");
    assert!(sel.spans(&lines, &[cells], 0).is_empty());
}

#[test]
fn a_zero_width_press_on_ascii_selects_nothing() {
    let lines = vec![line("hello", true, 0, None)];
    let mut sel = Selection::default();
    sel.press(pt(0, 2), false);
    sel.release();
    assert!(
        !sel.active(&lines),
        "a click with no drag is not a selection"
    );
    assert_eq!(sel.plain(&lines), "");
    assert_eq!(sel.rich(&lines), None);
}

#[test]
fn a_word_click_on_an_empty_line_selects_nothing() {
    let lines = vec![line("", true, 0, None)];
    let mut sel = Selection::default();
    sel.press(pt(0, 0), false);
    sel.release();
    sel.press(pt(0, 0), false);
    sel.release();
    assert!(!sel.active(&lines), "there is no word to select");
    assert_eq!(sel.plain(&lines), "");
}

#[test]
fn a_line_click_on_an_empty_line_selects_nothing() {
    let lines = vec![line("", true, 0, None)];
    let mut sel = Selection::default();
    sel.press(pt(0, 0), false);
    sel.release();
    sel.press(pt(0, 0), false);
    sel.release();
    sel.press(pt(0, 0), false);
    sel.release();
    assert!(!sel.active(&lines), "there is no line text to select");
    assert_eq!(sel.plain(&lines), "");
}

#[test]
fn a_drag_over_blank_cells_selects_nothing() {
    let lines = vec![line("", true, 0, None), line("hi", true, 0, None)];
    let mut sel = Selection::default();
    drag(&mut sel, pt(0, 0), pt(0, 8));
    assert!(!sel.active(&lines));
    assert_eq!(sel.plain(&lines), "");
    assert!(sel.spans(&lines, &[vec![]], 0).is_empty());
}

#[test]
fn a_drag_entirely_past_a_short_line_selects_nothing() {
    let lines = vec![line("hi", true, 0, None)];
    let mut sel = Selection::default();
    drag(&mut sel, pt(0, 5), pt(0, 20));
    assert!(!sel.active(&lines));
    assert_eq!(sel.plain(&lines), "");
}

#[test]
fn a_range_whose_lines_disappeared_selects_nothing() {
    let lines = vec![line("a", true, 0, None)];
    let mut sel = Selection::default();
    drag(&mut sel, pt(3, 0), pt(3, 5));
    assert!(!sel.active(&lines));
    assert_eq!(sel.plain(&lines), "");
    assert_eq!(sel.rich(&lines), None);
}

#[test]
fn selecting_spaces_inside_a_line_is_still_valid() {
    let lines = vec![line("a   b", true, 0, None)];
    let mut sel = Selection::default();
    drag(&mut sel, pt(0, 1), pt(0, 4));
    assert!(sel.active(&lines));
    assert_eq!(sel.plain(&lines), "   ");
}

#[test]
fn clicks_outside_the_double_click_window_do_not_select_a_word() {
    let lines = vec![line("hello world", true, 0, None)];
    let mut sel = Selection::default();
    sel.press(pt(0, 1), false);
    sel.release();
    sel.last_at = Some(
        Instant::now()
            .checked_sub(Duration::from_secs(2))
            .unwrap_or_else(Instant::now),
    );
    sel.press(pt(0, 1), false);
    sel.release();
    assert!(!sel.active(&lines));
    assert_eq!(sel.plain(&lines), "");
}

#[test]
fn a_click_at_a_drag_anchor_starts_fresh() {
    let lines = vec![line("hello world", true, 0, None)];
    let mut sel = Selection::default();
    drag(&mut sel, pt(0, 0), pt(0, 5));
    assert_eq!(sel.plain(&lines), "hello");
    sel.press(pt(0, 0), false);
    sel.release();
    assert!(!sel.active(&lines));
    assert_eq!(sel.plain(&lines), "");
}

#[test]
fn wide_characters_agree_between_highlight_and_copy() {
    let lines = vec![line("a中b", true, 0, Some("<p>a中b</p>"))];
    let cells = vec!["a".into(), "中".into(), String::new(), "b".into()];
    let mut sel = Selection::default();
    drag(&mut sel, pt(0, 0), pt(0, 3));
    assert_eq!(sel.plain(&lines), "a中");
    assert_eq!(sel.rich(&lines).as_deref(), Some("<p>a中</p>"));
    assert_eq!(sel.spans(&lines, &[cells], 0), vec![(0, 0, 3)]);
}

#[test]
fn double_click_after_a_wide_character_selects_the_same_word_as_highlight() {
    let lines = vec![line("中 alpha beta", true, 0, None)];
    let cells = vec![
        "中".into(),
        String::new(),
        " ".into(),
        "a".into(),
        "l".into(),
        "p".into(),
        "h".into(),
        "a".into(),
        " ".into(),
        "b".into(),
        "e".into(),
        "t".into(),
        "a".into(),
    ];
    let mut sel = Selection::default();
    sel.press(pt(0, 4), false);
    sel.release();
    sel.press(pt(0, 4), false);
    sel.release();
    assert_eq!(sel.plain(&lines), "alpha");
    assert_eq!(sel.spans(&lines, &[cells], 0), vec![(0, 3, 8)]);
}

#[test]
fn tabs_keep_their_character_in_the_copy() {
    let lines = vec![line("a\tb", true, 0, None)];
    let mut sel = Selection::default();
    drag(&mut sel, pt(0, 0), pt(0, 3));
    assert_eq!(sel.plain(&lines), "a\tb");
}

#[test]
fn rich_does_not_leave_a_trailing_break_on_an_unstyled_line() {
    let lines = vec![
        line("bold", true, 0, Some("<p><strong>bold</strong></p>")),
        line("plain", true, 0, None),
    ];
    let mut sel = Selection::default();
    drag(&mut sel, pt(0, 0), pt(1, 2));
    assert_eq!(sel.plain(&lines), "bold\npl");
    assert_eq!(
        sel.rich(&lines).as_deref(),
        Some("<p><strong>bold</strong></p>")
    );
    drag(&mut sel, pt(0, 0), pt(1, 5));
    assert_eq!(
        sel.rich(&lines).as_deref(),
        Some("<p><strong>bold</strong></p>")
    );
}

#[test]
fn rich_keeps_a_break_between_two_styled_lines() {
    let lines = vec![
        line("one", true, 0, Some("<p>one</p>")),
        line("two", true, 0, Some("<p>two</p>")),
    ];
    let mut sel = Selection::default();
    drag(&mut sel, pt(0, 0), pt(1, 3));
    assert_eq!(
        sel.rich(&lines).as_deref(),
        Some("<p>one</p><br><p>two</p>")
    );
}

#[test]
fn closing_tags_pop_only_the_innermost_matching_tag() {
    let got = super::html::slice("<p>one <p>inner</p> two three</p>", 9, 19);
    assert_eq!(got.as_deref(), Some("<p> two three</p>"));
}

#[test]
fn html_escapes_markup_characters_as_single_visible_entities() {
    let text = "if a < b & c > d";
    let mut escaped = String::new();
    super::html::escape(&mut escaped, text);
    assert_eq!(escaped, "if a &lt; b &amp; c &gt; d");
    let mut quoted = String::new();
    super::html::escape(&mut quoted, "\"x\"");
    assert_eq!(quoted, "&quot;x&quot;");
    let fragment = format!("<p>{escaped}</p>");
    let lines = vec![line(text, true, 0, Some(&fragment))];
    let mut sel = Selection::default();
    drag(&mut sel, pt(0, 0), pt(0, 8));
    assert_eq!(sel.plain(&lines), "if a < b");
    assert_eq!(sel.rich(&lines).as_deref(), Some("<p>if a &lt; b</p>"));
}
