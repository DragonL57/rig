//! What finished since the last frame, and how each block is drawn at a width.

use std::sync::Arc;

use ratatui::text::Line;

/// What finished since the last frame, to be printed once.
#[derive(Default)]
pub(crate) struct History {
    pub blocks: Vec<Block>,
    /// A question is open: the chain printed last ends there, so the next call starts its own.
    pub asking: bool,
}

/// How a block is drawn at a width: kept, so that a new width draws it again.
pub(crate) type Draw = Arc<dyn Fn(usize) -> Vec<Line<'static>> + Send + Sync>;

/// A finished block: its rows, and the chain it is part of, said where it is made.
#[derive(Clone)]
pub(crate) struct Block {
    /// Its rows at the width it was drawn at; none in a transcript's block that `draw` draws again
    /// ([`Block::kept`]).
    pub lines: Vec<Line<'static>>,
    /// The verb of a call that succeeded: a block of the same verb printed right after it joins
    /// it, under one bullet.
    pub chain: Option<String>,
    /// How its rows are drawn at another width; `None` for rows that read the same at any.
    pub draw: Option<Draw>,
    /// Its rows are the first of a block that goes on in the next one printed (a long answer's
    /// block printed as its parts become final): no blank row between the two.
    pub goes_on: bool,
}

impl Block {
    /// The block `draw` makes, drawn at `width`.
    pub(crate) fn drawn(
        width: usize,
        draw: impl Fn(usize) -> Vec<Line<'static>> + Send + Sync + 'static,
    ) -> Self {
        Self {
            lines: draw(width),
            chain: None,
            draw: Some(Arc::new(draw)),
            goes_on: false,
        }
    }

    /// The block `draw` makes of `text`, drawn at `width`.
    pub(crate) fn text(
        width: usize,
        text: String,
        draw: fn(&str, usize) -> Vec<Line<'static>>,
    ) -> Self {
        Self::drawn(width, move |width| draw(&text, width))
    }

    /// The block as `width` draws it, where it knows how; else as it is.
    #[must_use]
    pub(crate) fn at(&self, width: usize) -> Self {
        let lines = self
            .draw
            .as_ref()
            .map_or_else(|| self.lines.clone(), |draw| draw(width));
        Self {
            lines,
            chain: self.chain.clone(),
            draw: self.draw.clone(),
            goes_on: self.goes_on,
        }
    }

    /// The block as a transcript keeps it: without its rows where it knows how to draw them, as a
    /// transcript is always drawn again ([`Block::at`]) and a long session would hold them twice.
    #[must_use]
    pub(crate) fn kept(&self) -> Self {
        let lines = match self.draw {
            Some(_) => vec![],
            None => self.lines.clone(),
        };
        Self {
            lines,
            chain: self.chain.clone(),
            draw: self.draw.clone(),
            goes_on: self.goes_on,
        }
    }

    /// The block, part of the chain of the verb `chain`.
    #[must_use]
    pub(crate) fn chained(self, chain: Option<String>) -> Self {
        Self { chain, ..self }
    }

    /// The block, the first rows of one that goes on in the next printed when `goes_on`.
    #[must_use]
    pub(crate) fn going_on(self, goes_on: bool) -> Self {
        Self { goes_on, ..self }
    }
}

impl From<Vec<Line<'static>>> for Block {
    fn from(lines: Vec<Line<'static>>) -> Self {
        Self {
            lines,
            chain: None,
            draw: None,
            goes_on: false,
        }
    }
}
