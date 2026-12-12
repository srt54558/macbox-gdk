//! A 5x7 bitmap font, and the key names a prompt's label was once spelled with.
//!
//! [`crate::gfx_write`] drew a key label with it until the labels became real
//! font outlines fitted from the host's own fonts ([`crate::font_gdi`]): a glyph
//! here is five columns by seven rows of bits. The font and its label list are
//! kept, and nothing in the writer reads them now.
//!
//! [`GLYPHS`] holds the uppercase alphabet, the digits and the punctuation a
//! label is spelled with, and [`LABELS`] the key names a prompt is labelled
//! with. A character this font has no glyph for renders as [`UNSUPPORTED`], a
//! hollow box, so a mistyped label is visible rather than absent.
//!
//! Provenance: the movie the labels are drawn into is read by [`crate::gfx`],
//! whose layout follows the LarpCity "larp" project (`larp_formats::gfx`,
//! LarpCity, CNF, Darner; GPL-3.0-or-later). The font, the bitmap and the label
//! list are this crate's own.

/// The columns of one glyph.
pub const GLYPH_WIDTH: usize = 5;

/// The rows of one glyph.
pub const GLYPH_HEIGHT: usize = 7;

/// How many blank columns separate two glyphs of a label.
pub const GLYPH_GAP: usize = 1;

/// One glyph: seven rows of five columns. Each row is a bit pattern whose five
/// low bits are the columns, the leftmost column in bit 4.
pub type Glyph = [u8; GLYPH_HEIGHT];

/// The glyph an unsupported character renders as: a hollow box, one pixel of
/// border all round.
pub const UNSUPPORTED: Glyph = [
    0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111,
];

/// The blank glyph a space renders as.
pub const BLANK: Glyph = [0; GLYPH_HEIGHT];

/// Every glyph this font has: the uppercase alphabet, the digits, and the
/// punctuation a key label spells. One glyph a line, so the art reads as art.
#[rustfmt::skip]
pub const GLYPHS: &[(char, Glyph)] = &[
    ('A', [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001]),
    ('B', [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110]),
    ('C', [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110]),
    ('D', [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110]),
    ('E', [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111]),
    ('F', [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000]),
    ('G', [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111]),
    ('H', [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001]),
    ('I', [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b11111]),
    ('J', [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100]),
    ('K', [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001]),
    ('L', [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111]),
    ('M', [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001]),
    ('N', [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001]),
    ('O', [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]),
    ('P', [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000]),
    ('Q', [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101]),
    ('R', [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001]),
    ('S', [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110]),
    ('T', [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100]),
    ('U', [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]),
    ('V', [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100]),
    ('W', [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001]),
    ('X', [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001]),
    ('Y', [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100]),
    ('Z', [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111]),
    ('0', [0b01110, 0b10011, 0b10101, 0b10101, 0b10101, 0b11001, 0b01110]),
    ('1', [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110]),
    ('2', [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111]),
    ('3', [0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110]),
    ('4', [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010]),
    ('5', [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110]),
    ('6', [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110]),
    ('7', [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000]),
    ('8', [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110]),
    ('9', [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100]),
    (' ', BLANK),
    ('-', [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000]),
    ('+', [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000]),
    ('.', [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100]),
    (':', [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000]),
    ('/', [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000]),
    ('<', [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010]),
    ('>', [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000]),
    ('^', [0b00100, 0b01110, 0b10101, 0b00100, 0b00100, 0b00100, 0b00100]),
    ('!', [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100]),
    ('?', [0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0b00000, 0b00100]),
];

/// The key names a prompt is labelled with: the pad's buttons, the keyboard's
/// keys and the function keys, spelled the way a label spells them. Every
/// character in every one of them has a glyph in [`GLYPHS`].
pub const LABELS: &[&str] = &[
    "ENTER", "SPACE", "SHIFT", "TAB", "ESC", "CTRL", "ALT", "LMB", "RMB", "WHEEL", "UP", "DOWN",
    "LEFT", "RIGHT", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
];

/// The glyph for `c`: a lowercase letter reads as its capital, and a character
/// this font has none for reads as [`UNSUPPORTED`].
#[must_use]
pub fn glyph(c: char) -> Glyph {
    let upper = c.to_ascii_uppercase();
    GLYPHS
        .iter()
        .find(|(known, _)| *known == upper)
        .map_or(UNSUPPORTED, |(_, glyph)| *glyph)
}

/// A one-bit-per-pixel image: `width` columns by `height` rows, the leftmost
/// column of a row in bit 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    width: usize,
    height: usize,
    /// One entry per row, one flag per column: a label is wider than a byte.
    rows: Vec<Vec<bool>>,
}

impl Bitmap {
    /// A bitmap of `width` by `height` pixels, every pixel unlit.
    #[must_use]
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            rows: vec![vec![false; width]; height],
        }
    }

    /// How many columns the bitmap has.
    #[must_use]
    pub fn width(&self) -> usize {
        self.width
    }

    /// How many rows the bitmap has.
    #[must_use]
    pub fn height(&self) -> usize {
        self.height
    }

    /// Whether the pixel at `(x, y)` is lit: a pixel outside the bitmap is not.
    #[must_use]
    pub fn lit(&self, x: usize, y: usize) -> bool {
        self.rows
            .get(y)
            .and_then(|row| row.get(x))
            .copied()
            .unwrap_or(false)
    }

    /// Lights the pixel at `(x, y)`, when it is inside the bitmap.
    pub fn set(&mut self, x: usize, y: usize) {
        if let Some(pixel) = self.rows.get_mut(y).and_then(|row| row.get_mut(x)) {
            *pixel = true;
        }
    }

    /// The runs of lit pixels in row `y`, as `(first column, how many)`.
    #[must_use]
    pub fn runs(&self, y: usize) -> Vec<(usize, usize)> {
        let mut runs = Vec::new();
        let mut x = 0;
        while x < self.width {
            if !self.lit(x, y) {
                x += 1;
                continue;
            }
            let first = x;
            while x < self.width && self.lit(x, y) {
                x += 1;
            }
            runs.push((first, x - first));
        }
        runs
    }
}

/// `text` rendered in this font: the glyphs in a row, separated by
/// [`GLYPH_GAP`] blank columns.
#[must_use]
pub fn text(text: &str) -> Bitmap {
    let count = text.chars().count();
    let width = match count {
        0 => 0,
        count => count * GLYPH_WIDTH + (count - 1) * GLYPH_GAP,
    };
    let mut bitmap = Bitmap::new(width, GLYPH_HEIGHT);
    for (at, c) in text.chars().enumerate() {
        let glyph = glyph(c);
        let left = at * (GLYPH_WIDTH + GLYPH_GAP);
        for (y, bits) in glyph.iter().enumerate() {
            for x in 0..GLYPH_WIDTH {
                if bits & (1 << (GLYPH_WIDTH - 1 - x)) != 0 {
                    bitmap.set(left + x, y);
                }
            }
        }
    }
    bitmap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_is_seven_rows_of_five_columns() {
        assert_eq!(UNSUPPORTED.len(), GLYPH_HEIGHT);
        assert_eq!(BLANK.len(), GLYPH_HEIGHT);
        // A table entry is a glyph, and its rows are five columns wide: the
        // sixth bit and up are never set.
        assert!(!GLYPHS.is_empty());
        for (c, glyph) in GLYPHS {
            assert_eq!(glyph.len(), GLYPH_HEIGHT, "the glyph for {c:?}");
            for row in glyph {
                assert_eq!(
                    row & !0b11111,
                    0,
                    "the glyph for {c:?} has a column past the fifth: {row:#07b}"
                );
            }
            // A glyph that draws nothing is the space's alone.
            if glyph.iter().all(|row| *row == 0) {
                assert_eq!(*c, ' ', "the blank glyph is the space's");
            } else {
                assert_ne!(*c, ' ', "the space is blank");
            }
        }
    }

    #[test]
    fn every_label_is_spelled_with_glyphs_the_font_has() {
        for label in LABELS {
            assert!(!label.is_empty(), "{label}");
            for c in label.chars() {
                assert_ne!(
                    glyph(c),
                    UNSUPPORTED,
                    "{label}: {c:?} has no glyph and would render as a box"
                );
                assert_eq!(
                    c,
                    c.to_ascii_uppercase(),
                    "{label}: a label is spelled in capitals"
                );
            }
        }
        // The alphabet, the digits and the labels a prompt needs are all there.
        for label in [
            "ENTER", "SPACE", "SHIFT", "TAB", "ESC", "CTRL", "ALT", "LMB", "RMB", "WHEEL", "UP",
            "DOWN", "LEFT", "RIGHT", "F1", "F12",
        ] {
            assert!(LABELS.contains(&label), "{label} is not in the label list");
        }
        for c in ('A'..='Z').chain('0'..='9') {
            assert_ne!(glyph(c), UNSUPPORTED, "{c} has no glyph");
        }
        // A lowercase letter renders as its capital.
        assert_eq!(glyph('a'), glyph('A'));
    }

    #[test]
    fn an_unsupported_character_renders_a_hollow_box() {
        // The box is a border and nothing else: no character this font has
        // draws the same shape.
        for (c, glyph) in GLYPHS {
            assert_ne!(*glyph, UNSUPPORTED, "{c:?} draws the unsupported box");
        }
        for c in ['#', '@', '\u{00e9}', '\u{2192}', '\u{4e00}'] {
            assert_eq!(glyph(c), UNSUPPORTED, "{c:?}");
            // A label with one of them in it draws the box where it sits.
            let bitmap = text(&format!("A{c}B"));
            let left = GLYPH_WIDTH + GLYPH_GAP;
            assert!(bitmap.lit(left, 0), "{c:?} box's top row");
            assert!(!bitmap.lit(left + 2, 3), "{c:?} box is hollow");
        }
        // A lowercase letter is not one: it reads as its capital.
        assert_eq!(glyph('q'), glyph('Q'));
    }

    #[test]
    fn text_is_a_row_of_glyphs_one_gap_apart() {
        assert_eq!(text("").width(), 0);
        assert_eq!(text("").height(), GLYPH_HEIGHT);
        // Two glyphs and the column between them.
        assert_eq!(text("AB").width(), 2 * GLYPH_WIDTH + GLYPH_GAP);
        assert_eq!(text("AB").height(), GLYPH_HEIGHT);
        assert_eq!(text("ENTER").width(), 5 * GLYPH_WIDTH + 4 * GLYPH_GAP);
        // The gap columns are blank, and the second glyph starts after them.
        let bitmap = text("AB");
        for y in 0..GLYPH_HEIGHT {
            assert!(!bitmap.lit(GLYPH_WIDTH, y), "the gap is blank");
        }
        let a = glyph('A');
        let b = glyph('B');
        for y in 0..GLYPH_HEIGHT {
            for x in 0..GLYPH_WIDTH {
                let lit = a[y] & (1 << (GLYPH_WIDTH - 1 - x)) != 0;
                assert_eq!(bitmap.lit(x, y), lit, "A at ({x}, {y})");
                let lit = b[y] & (1 << (GLYPH_WIDTH - 1 - x)) != 0;
                assert_eq!(
                    bitmap.lit(GLYPH_WIDTH + GLYPH_GAP + x, y),
                    lit,
                    "B at ({x}, {y})"
                );
            }
        }
        // A pixel outside the bitmap is unlit, and setting one is a no-op.
        assert!(!bitmap.lit(bitmap.width(), 0));
        assert!(!bitmap.lit(0, bitmap.height()));
        let mut small = text("I");
        small.set(small.width(), 0);
        small.set(0, small.height());
        assert_eq!(small, text("I"));
    }

    #[test]
    fn a_rows_runs_of_lit_pixels_are_the_rectangles_a_label_draws() {
        // The top row of "I" is its bar: one run, the width of the glyph.
        let bitmap = text("I");
        assert_eq!(bitmap.runs(0), vec![(0, GLYPH_WIDTH)]);
        // The top row of "H" is broken by the letter's two stems.
        let h = text("H");
        assert_eq!(h.runs(0), vec![(0, 1), (4, 1)]);
        assert_eq!(h.runs(3), vec![(0, GLYPH_WIDTH)]);
        // The space is blank all the way down.
        let space = text(" ");
        assert_eq!(space.width(), GLYPH_WIDTH);
        for y in 0..GLYPH_HEIGHT {
            assert!(space.runs(y).is_empty(), "row {y}");
        }
        // Every run a row reports is lit, and the gaps between them are not.
        let bitmap = text("SHIFT");
        let mut runs = 0;
        for y in 0..bitmap.height() {
            for (first, len) in bitmap.runs(y) {
                assert!(len > 0);
                assert!((first..first + len).all(|x| bitmap.lit(x, y)));
                assert!(!bitmap.lit(first + len, y) || first + len == bitmap.width());
                runs += 1;
            }
        }
        assert!(runs > 0, "SHIFT draws something");
    }
}
