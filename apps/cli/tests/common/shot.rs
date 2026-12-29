//! A terminal's screen as a picture: the `vt100` screen of a flow (`term`) written as an SVG on
//! the lab's dark terminal, its colours, bold, dim and marked cells as a terminal draws them, and
//! the folder's pictures listed on one page. The gallery (`suite::gallery`) draws rig's screens
//! with it; nothing is captured from a person's terminal.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// A cell of the grid, in pixels: Menlo-like metrics at 14 px.
const CELL: (f64, f64) = (8.43, 20.0);
const PAD: f64 = 16.0;
const PAPER: &str = "#0b0b0b";
const INK: &str = "#f4f4f2";
const DIM: &str = "#8b8b87";
/// The ANSI colours 0..=15 on the dark paper.
const ANSI: [&str; 16] = [
    "#2e2e2c", "#ff7b72", "#3fb950", "#d29922", "#58a6ff", "#bc8cff", "#39c5cf", "#c9c9c5",
    "#6e6e6a", "#ffa198", "#56d364", "#e3b341", "#79c0ff", "#d2a8ff", "#56d4dd", "#f4f4f2",
];

/// How a run of cells is drawn.
#[derive(Clone, PartialEq)]
struct Pen {
    ink: String,
    paper: Option<String>,
    bold: bool,
    italic: bool,
    under: bool,
}

fn colour(colour: vt100::Color) -> Option<String> {
    match colour {
        vt100::Color::Default => None,
        vt100::Color::Idx(n @ 0..16) => Some(ANSI[n as usize].to_string()),
        vt100::Color::Idx(n @ 16..232) => {
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * u32::from(v) };
            let n = n - 16;
            let (r, g, b) = (level(n / 36), level(n / 6 % 6), level(n % 6));
            Some(format!("#{r:02x}{g:02x}{b:02x}"))
        }
        vt100::Color::Idx(n) => {
            let v = 8 + 10 * (u32::from(n) - 232);
            Some(format!("#{v:02x}{v:02x}{v:02x}"))
        }
        vt100::Color::Rgb(r, g, b) => Some(format!("#{r:02x}{g:02x}{b:02x}")),
    }
}

fn pen(cell: &vt100::Cell) -> Pen {
    let ink = match (colour(cell.fgcolor()), cell.dim()) {
        (None, true) => DIM.to_string(),
        (None, false) => INK.to_string(),
        (Some(ink), _) => ink,
    };
    let paper = colour(cell.bgcolor());
    let (ink, paper) = match cell.inverse() {
        true => (paper.unwrap_or_else(|| PAPER.into()), Some(ink)),
        false => (ink, paper),
    };
    Pen {
        ink,
        paper,
        bold: cell.bold(),
        italic: cell.italic(),
        under: cell.underline(),
    }
}

/// `text` for an SVG: its blanks as no-break spaces, which no renderer folds or trims.
fn escaped(text: &str) -> String {
    (text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;"))
    .replace(' ', "\u{a0}")
}

/// One run of a row, from column `at`, `cells` wide.
fn run(out: &mut String, row: u16, at: u16, cells: u16, text: &str, pen: &Pen, faint: bool) {
    let (x, y) = (PAD + f64::from(at) * CELL.0, PAD + f64::from(row) * CELL.1);
    let wide = f64::from(cells) * CELL.0;
    if let Some(paper) = &pen.paper {
        let _ = write!(
            out,
            r#"<rect x="{x:.2}" y="{y:.2}" width="{wide:.2}" height="{}" fill="{paper}"/>"#,
            CELL.1
        );
    }
    if text.trim().is_empty() {
        return;
    }
    let mut style = String::new();
    if pen.bold {
        style.push_str(r#" font-weight="700""#);
    }
    if pen.italic {
        style.push_str(r#" font-style="italic""#);
    }
    if pen.under {
        style.push_str(r#" text-decoration="underline""#);
    }
    if faint {
        style.push_str(r#" opacity="0.6""#);
    }
    let _ = write!(
        out,
        r#"<text x="{x:.2}" y="{:.2}" fill="{}" textLength="{wide:.2}" lengthAdjust="spacingAndGlyphs"{style}>{}</text>"#,
        y + CELL.1 * 0.72,
        pen.ink,
        escaped(text),
    );
}

/// The screen as an SVG, the cursor a bar where it stands.
pub(crate) fn svg(screen: &vt100::Screen) -> String {
    let (rows, cols) = screen.size();
    let (rows, cols) = (rows.get(), cols.get());
    let (wide, high) = (
        PAD * 2.0 + f64::from(cols) * CELL.0,
        PAD * 2.0 + f64::from(rows) * CELL.1,
    );
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{wide:.0}" height="{high:.0}" viewBox="0 0 {wide:.0} {high:.0}" font-family="Menlo, 'SF Mono', Consolas, monospace" font-size="14"><rect width="100%" height="100%" rx="8" fill="{PAPER}"/>"#
    );
    for row in 0..rows {
        // A run: where it starts, how many cells, its text, its pen, whether a colour is dimmed.
        let mut open: Option<(u16, u16, String, Pen, bool)> = None;
        for col in 0..cols {
            let Some(cell) = screen.cell(row, col) else {
                continue;
            };
            if cell.is_wide_continuation() {
                if let Some(run) = &mut open {
                    run.1 += 1;
                }
                continue;
            }
            let (now, faint) = (pen(cell), cell.dim() && colour(cell.fgcolor()).is_some());
            let text = match cell.contents() {
                "" => " ",
                text => text,
            };
            match &mut open {
                Some((_, cells, said, pen, was)) if *pen == now && *was == faint => {
                    *cells += 1;
                    said.push_str(text);
                }
                _ => {
                    if let Some((at, cells, said, pen, faint)) = open.take() {
                        run(&mut out, row, at, cells, &said, &pen, faint);
                    }
                    open = Some((col, 1, text.to_string(), now, faint));
                }
            }
        }
        if let Some((at, cells, said, pen, faint)) = open {
            // A row's blank end is not text to stretch (a wide character counts as one here:
            // only rows of plain blanks end so).
            let kept = said.trim_end();
            let cells = match (kept.len() == said.len(), &pen.paper) {
                (false, None) => u16::try_from(kept.chars().count()).unwrap_or(cells),
                _ => cells,
            };
            let said = if pen.paper.is_some() {
                said.as_str()
            } else {
                kept
            };
            run(&mut out, row, at, cells, said, &pen, faint);
        }
    }
    if !screen.hide_cursor() {
        let (row, col) = screen.cursor_position();
        let (x, y) = (PAD + f64::from(col) * CELL.0, PAD + f64::from(row) * CELL.1);
        let _ = write!(
            out,
            r#"<rect x="{x:.2}" y="{:.2}" width="2" height="{}" fill="{INK}"/>"#,
            y + 2.0,
            CELL.1 - 4.0
        );
    }
    out.push_str("</svg>\n");
    out
}

/// Where the gallery's pictures go: `target/rig-gallery`, or `RIG_GALLERY`.
pub(crate) fn folder() -> PathBuf {
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/rig-gallery");
    std::env::var_os("RIG_GALLERY").map_or(own, PathBuf::from)
}

const PAGE: &str = "<!doctype html><meta charset=\"utf-8\"><title>rig screens</title>\
    <style>body{background:#000;color:#c9c9c5;font:13px Menlo,monospace;margin:24px}\
    h2{margin:32px 0 8px;font-size:15px;color:#f4f4f2}a{color:inherit}\
    .row{display:flex;flex-wrap:wrap;gap:16px;align-items:flex-start}\
    figure{margin:0}figcaption{margin:0 0 6px;color:#8b8b87}\
    a{text-decoration:none}svg{display:block;border:1px solid #2e2e2c;border-radius:8px;\
    width:560px;height:auto}figure:target svg{width:auto}</style>\n";

/// The folders or the pictures of `folder`, in order.
fn listed(folder: &Path, picture: bool) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = (std::fs::read_dir(folder).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .filter(|path| match picture {
            true => path.extension().is_some_and(|e| e == "svg"),
            false => path.is_dir(),
        })
        .collect();
    found.sort();
    found
}

/// A page written whole: scenes end side by side, and each writes the pages again.
fn page(at: &Path, text: &str) {
    let draft = at.with_extension(format!("{}.draft", std::process::id()));
    std::fs::write(&draft, text).unwrap();
    std::fs::rename(draft, at).unwrap();
}

/// Write `folder/index.html`: every picture there by scene, small, on one dark page; one pressed
/// shows at its size. The pictures are in the page itself: a browser macOS has not let into
/// `~/Documents` may read the one file it was given to open, and none beside it.
pub(crate) fn index(folder: &Path) {
    let name = |path: &Path| {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    };
    let mut all = PAGE.to_string();
    for scene in listed(folder, false) {
        let title = name(&scene);
        let _ = write!(all, "<h2>{title}</h2><div class=\"row\">");
        for picture in listed(&scene, true) {
            // Another scene, drawn again beside this one, may have just emptied its folder.
            let Ok(drawn) = std::fs::read_to_string(&picture) else {
                continue;
            };
            let shot = name(&picture);
            let _ = write!(
                all,
                "<figure id=\"{title}-{shot}\"><a href=\"#{title}-{shot}\">\
                 <figcaption>{shot}</figcaption>{drawn}</a></figure>"
            );
        }
        all.push_str("</div>\n");
    }
    page(&folder.join("index.html"), &all);
}
