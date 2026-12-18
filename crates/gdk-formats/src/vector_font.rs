//! The label's letters and key-cap signs, drawn with a pen instead of asked of a
//! font.
//!
//! One stroke font, one style: every character a key cap prints is a list of
//! polylines in a unit box, drawn with a pen of [STROKE_EMS] and filled as one
//! contour per stroke. Flat ends, mitred corners, one weight throughout, so a
//! label of "A", "ESC" or a mouse button's glyph looks like it came off the same
//! stencil. Nothing here reads a font: the host's faces are not consulted for a
//! key cap's text, and a character this table does not name is still drawn as a
//! visible box rather than skipped, so no icon is left showing the console's own
//! art because a face lacked a glyph.
//!
//! The box, in ems: x from 0 to 1 and y from 0 (the baseline) to 1 (above the
//! cap), y up - the space a font provider answered in, and the one
//! [crate::gfx_write] flips when it places a contour. A glyph's strokes are
//! authored in a unit box that lands on x 0.08..0.08 + width and y 0.10..0.90, so
//! that a pen of [STROKE_EMS] never leaves the em box. Lowercase input is drawn
//! with the uppercase form: a key cap's text is upper case, and one stencil
//! spells it one way.
//!
//! Every contour of a glyph is wound the same way round, so that where two
//! strokes of one glyph overlap - a crossbar through a stem, the arm of a Q - the
//! fill stays filled; only a hole this module means to draw is wound the other
//! way.
//!
//! Provenance: drawing a key cap's text as strokes rather than taking a glyph
//! follows the reference launcher's own icon set, which draws its button prompts
//! as vector art in one weight. The letterforms here are drawn from the usual
//! stencil alphabet; no asset was copied.

use crate::font_gdi::{Contour, Edge, Glyph};

/// The pen the whole font is drawn with, in ems: a heavy stencil weight, an
/// eighth of the em either side of the centre line, which is what stays legible
/// at the twenty pixels of a key cap's glyph.
pub const STROKE_EMS: f64 = 0.16;

/// Where the unit box a glyph is authored in lands in the em: the left edge of the
/// glyph's own margin, the baseline the cap stands on, and the cap's height.
const LEFT_EMS: f64 = 0.08;
const BASELINE_EMS: f64 = 0.12;
const CAP_EMS: f64 = 0.74;

/// The advance of the space bar's sign, in ems: the one glyph drawn wider than a
/// key, because the key it names is.
pub const SPACE_ADVANCE_EMS: f64 = 1.25;

/// The advance of a mouse button's glyph, in ems.
const MOUSE_ADVANCE_EMS: f64 = 0.84;

/// The ink height every letter and digit is levelled to, in ems, and the baseline
/// that ink stands on: the pen keeps an eighth of an em clear below it.
const CAP_INK_EMS: f64 = 0.90;
const BASELINE_INK_EMS: f64 = 0.04;

/// How far a mitre may reach past the pen's half width. One is the widest a corner
/// can be cut and still be inside the eighth of an em the unit box keeps clear, so
/// a sharper corner than that - the point of an A, the peak of a W - is bevelled
/// rather than drawn as a spike. That is what keeps every glyph's ink in the em
/// box while a square corner keeps its mitre.
const MITRE_LIMIT: f64 = 1.0;

/// A character a key cap's mouse button is drawn with. The label table is a text
/// field, so a drawn button needs a character of its own: these two are in the
/// private use area, where no face can claim them.
pub const MOUSE_LEFT_CHAR: char = '\u{e001}';
/// The right mouse button's character, the other half filled.
pub const MOUSE_RIGHT_CHAR: char = '\u{e002}';

/// A point of the em space: across to the right, and up from the baseline.
type At = [f64; 2];

/// One point of a glyph's unit box, before it is placed in the em.
type Unit = (f64, f64);

/// How a character is drawn: with the pen, or as the mouse button it names.
enum Shape {
    /// Straight strokes: each becomes one contour.
    Strokes(&'static [&'static [Unit]]),
    /// The mouse seen from above, its right half filled when `right`.
    Mouse { right: bool },
}

/// A character this module draws: the width of its box in ems, the advance the pen
/// takes after it, and how it is drawn.
struct Design {
    /// The width the unit box's x range spans, in ems.
    width: f64,
    /// The advance the pen takes after it, in ems.
    advance: f64,
    /// How it is drawn.
    shape: Shape,
    /// Whether the glyph is levelled to the cap height every letter and digit is
    /// drawn at: a letter's ink ends where its stem or its bar does, which is two
    /// heights, and two labels of one icon are drawn at one size.
    cap: bool,
}

/// One glyph of the table: its width, its advance, and its strokes.
macro_rules! glyph {
    ($width:expr, $advance:expr, $($stroke:expr),+ $(,)?) => {
        Design {
            width: $width,
            advance: $advance,
            shape: Shape::Strokes(&[$(&$stroke),+]),
            cap: true,
        }
    };
}

/// One glyph that is not a letter or a digit - a sign, a punctuation mark, a mouse
/// button - drawn as it is, at its own height.
macro_rules! mark {
    ($($design:tt)*) => {
        Design { cap: false, ..glyph!($($design)*) }
    };
}

/// The letterforms: uppercase A to Z, drawn in a condensed stencil so that a
/// three-letter word still fits a square key.
const A: Design = glyph!(0.50, 0.72,
    [(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)],
    [(0.17, 0.32), (0.83, 0.32)]);
const B: Design = glyph!(0.50, 0.72,
    [(0.0, 0.0), (0.0, 1.0)],
    [(0.0, 1.0), (0.6, 1.0), (0.82, 0.86), (0.82, 0.64), (0.6, 0.5), (0.0, 0.5)],
    [(0.6, 0.5), (0.88, 0.35), (0.88, 0.14), (0.62, 0.0), (0.0, 0.0)]);
const C: Design = glyph!(0.50, 0.72,
    [(0.95, 0.85), (0.72, 1.0), (0.28, 1.0), (0.0, 0.74), (0.0, 0.26), (0.28, 0.0), (0.72, 0.0), (0.95, 0.15)]);
const D: Design = glyph!(0.50, 0.72,
    [(0.0, 0.0), (0.0, 1.0)],
    [(0.0, 1.0), (0.5, 1.0), (0.9, 0.72), (0.9, 0.28), (0.5, 0.0), (0.0, 0.0)]);
const E: Design = glyph!(0.50, 0.72,
    [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)],
    [(0.0, 0.5), (0.82, 0.5)]);
const F: Design = glyph!(0.50, 0.72,
    [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
    [(0.0, 0.5), (0.82, 0.5)]);
const G: Design = glyph!(0.50, 0.72,
    [(0.95, 0.85), (0.72, 1.0), (0.28, 1.0), (0.0, 0.74), (0.0, 0.26), (0.28, 0.0), (0.72, 0.0), (1.0, 0.26), (1.0, 0.46), (0.6, 0.46)]);
const H: Design = glyph!(0.50, 0.72,
    [(0.0, 0.0), (0.0, 1.0)],
    [(1.0, 0.0), (1.0, 1.0)],
    [(0.0, 0.5), (1.0, 0.5)]);
const I: Design = glyph!(0.34, 0.52,
    [(0.0, 1.0), (1.0, 1.0)],
    [(0.5, 1.0), (0.5, 0.0)],
    [(0.0, 0.0), (1.0, 0.0)]);
const J: Design = glyph!(0.50, 0.72,
    [(0.9, 1.0), (0.9, 0.22), (0.7, 0.0), (0.28, 0.0), (0.08, 0.2)]);
const K: Design = glyph!(0.50, 0.72,
    [(0.0, 0.0), (0.0, 1.0)],
    [(1.0, 1.0), (0.12, 0.45), (1.0, 0.0)]);
const L: Design = glyph!(0.50, 0.72,
    [(0.0, 1.0), (0.0, 0.0), (0.95, 0.0)]);
const M: Design = glyph!(0.62, 0.84,
    [(0.0, 0.0), (0.0, 1.0), (0.5, 0.42), (1.0, 1.0), (1.0, 0.0)]);
const N: Design = glyph!(0.56, 0.78,
    [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)]);
const O: Design = glyph!(0.54, 0.76,
    [(0.28, 1.0), (0.72, 1.0), (1.0, 0.78), (1.0, 0.22), (0.72, 0.0), (0.28, 0.0), (0.0, 0.22), (0.0, 0.78), (0.28, 1.0)]);
const P: Design = glyph!(0.50, 0.72,
    [(0.0, 0.0), (0.0, 1.0)],
    [(0.0, 1.0), (0.6, 1.0), (0.86, 0.82), (0.86, 0.56), (0.6, 0.4), (0.0, 0.4)]);
const Q: Design = glyph!(0.54, 0.76,
    [(0.28, 1.0), (0.72, 1.0), (1.0, 0.78), (1.0, 0.22), (0.72, 0.0), (0.28, 0.0), (0.0, 0.22), (0.0, 0.78), (0.28, 1.0)],
    [(0.62, 0.24), (0.98, -0.02)]);
const R: Design = glyph!(0.50, 0.72,
    [(0.0, 0.0), (0.0, 1.0)],
    [(0.0, 1.0), (0.6, 1.0), (0.86, 0.82), (0.86, 0.58), (0.6, 0.42), (0.0, 0.42)],
    [(0.48, 0.42), (1.0, 0.0)]);
const S: Design = glyph!(0.50, 0.72,
    [(0.95, 0.85), (0.7, 1.0), (0.25, 1.0), (0.03, 0.82), (0.1, 0.62), (0.3, 0.52), (0.7, 0.48), (0.92, 0.36), (0.95, 0.16), (0.72, 0.0), (0.25, 0.0), (0.05, 0.15)]);
const T: Design = glyph!(0.56, 0.78,
    [(0.0, 1.0), (1.0, 1.0)],
    [(0.5, 1.0), (0.5, 0.0)]);
const U: Design = glyph!(0.50, 0.72,
    [(0.0, 1.0), (0.0, 0.28), (0.26, 0.0), (0.74, 0.0), (1.0, 0.28), (1.0, 1.0)]);
const V: Design = glyph!(0.54, 0.76,
    [(0.0, 1.0), (0.5, 0.0), (1.0, 1.0)]);
const W: Design = glyph!(0.62, 0.84,
    [(0.0, 1.0), (0.22, 0.0), (0.5, 0.6), (0.78, 0.0), (1.0, 1.0)]);
const X: Design = glyph!(0.50, 0.72,
    [(0.0, 0.0), (1.0, 1.0)],
    [(0.0, 1.0), (1.0, 0.0)]);
const Y: Design = glyph!(0.54, 0.76,
    [(0.0, 1.0), (0.5, 0.48), (1.0, 1.0)],
    [(0.5, 0.48), (0.5, 0.0)]);
const Z: Design = glyph!(0.50, 0.72,
    [(0.0, 1.0), (1.0, 1.0)],
    [(0.96, 0.96), (0.04, 0.04)],
    [(0.0, 0.0), (1.0, 0.0)]);

/// The digits.
const ZERO: Design = glyph!(0.50, 0.72,
    [(0.28, 1.0), (0.72, 1.0), (1.0, 0.8), (1.0, 0.2), (0.72, 0.0), (0.28, 0.0), (0.0, 0.2), (0.0, 0.8), (0.28, 1.0)]);
const ONE: Design = glyph!(0.34, 0.52,
    [(0.1, 0.78), (0.5, 1.0), (0.5, 0.0)]);
const TWO: Design = glyph!(0.50, 0.72,
    [(0.0, 0.84), (0.22, 1.0), (0.72, 1.0), (0.95, 0.8), (0.95, 0.62), (0.04, 0.04)],
    [(0.0, 0.0), (0.95, 0.0)]);
const THREE: Design = glyph!(0.50, 0.72,
    [(0.05, 1.0), (0.95, 1.0), (0.45, 0.6), (0.8, 0.58), (0.95, 0.4), (0.95, 0.16), (0.7, 0.0), (0.2, 0.0), (0.0, 0.16)]);
const FOUR: Design = glyph!(0.50, 0.72,
    [(0.72, 0.0), (0.72, 1.0), (0.0, 0.3), (1.0, 0.3)]);
const FIVE: Design = glyph!(0.50, 0.72,
    [(0.92, 1.0), (0.14, 1.0), (0.08, 0.56), (0.3, 0.64), (0.7, 0.64), (0.95, 0.42), (0.95, 0.16), (0.7, 0.0), (0.2, 0.0), (0.0, 0.16)]);
const SIX: Design = glyph!(0.50, 0.72,
    [(0.85, 0.9), (0.62, 1.0), (0.3, 1.0), (0.05, 0.74), (0.0, 0.34), (0.25, 0.0), (0.7, 0.0), (0.95, 0.2), (0.95, 0.36), (0.7, 0.56), (0.25, 0.56), (0.0, 0.4)]);
const SEVEN: Design = glyph!(0.50, 0.72,
    [(0.0, 1.0), (1.0, 1.0), (0.38, 0.0)]);
const EIGHT: Design = glyph!(0.50, 0.72,
    [(0.5, 0.52), (0.2, 0.64), (0.2, 0.86), (0.5, 1.0), (0.8, 0.86), (0.8, 0.64), (0.5, 0.52), (0.14, 0.36), (0.14, 0.12), (0.5, 0.0), (0.86, 0.12), (0.86, 0.36), (0.5, 0.52)]);
const NINE: Design = glyph!(0.50, 0.72,
    [(0.95, 0.6), (0.7, 0.44), (0.3, 0.44), (0.05, 0.64), (0.05, 0.8), (0.3, 1.0), (0.7, 1.0), (0.95, 0.8), (1.0, 0.6), (1.0, 0.26), (0.75, 0.0), (0.3, 0.0), (0.15, 0.1)]);

/// The punctuation and the signs a prompt prints.
const DOT: Design = mark!(0.10, 0.30, [(0.5, 0.08)]);
const COMMA: Design = mark!(0.16, 0.34,
    [(0.62, 0.2)],
    [(0.62, 0.2), (0.3, 0.0)]);
const COLON: Design = mark!(0.10, 0.30,
    [(0.5, 0.76)],
    [(0.5, 0.08)]);
const HYPHEN: Design = mark!(0.36, 0.60, [(0.0, 0.5), (1.0, 0.5)]);
const SLASH: Design = mark!(0.40, 0.62, [(0.0, 0.0), (1.0, 1.0)]);
const PLUS: Design = mark!(0.40, 0.62,
    [(0.0, 0.5), (1.0, 0.5)],
    [(0.5, 0.0), (0.5, 1.0)]);
const EQUALS: Design = mark!(0.40, 0.62,
    [(0.0, 0.34), (1.0, 0.34)],
    [(0.0, 0.66), (1.0, 0.66)]);
const BANG: Design = mark!(0.14, 0.34,
    [(0.5, 1.0), (0.5, 0.34)],
    [(0.5, 0.08)]);
const QUESTION: Design = mark!(0.46, 0.68,
    [(0.0, 0.84), (0.22, 1.0), (0.7, 1.0), (0.92, 0.8), (0.92, 0.64), (0.5, 0.42), (0.5, 0.32)],
    [(0.5, 0.08)]);
const OPEN_PAREN: Design = mark!(0.30, 0.48, [(0.85, 1.0), (0.4, 0.68), (0.4, 0.32), (0.85, 0.0)]);
const CLOSE_PAREN: Design = mark!(0.30, 0.48, [(0.15, 1.0), (0.6, 0.68), (0.6, 0.32), (0.15, 0.0)]);
const OPEN_BRACKET: Design = mark!(0.26, 0.44, [(0.85, 1.0), (0.3, 1.0), (0.3, 0.0), (0.85, 0.0)]);
const CLOSE_BRACKET: Design = mark!(0.26, 0.44, [(0.15, 1.0), (0.7, 1.0), (0.7, 0.0), (0.15, 0.0)]);

/// The key-cap signs: the four arrows, return, space, tab and escape.
const UP: Design = mark!(0.56, 0.78,
    [(0.5, 0.0), (0.5, 0.94)],
    [(0.12, 0.56), (0.5, 0.96), (0.88, 0.56)]);
const DOWN: Design = mark!(0.56, 0.78,
    [(0.5, 1.0), (0.5, 0.06)],
    [(0.12, 0.44), (0.5, 0.04), (0.88, 0.44)]);
const RIGHT: Design = mark!(0.62, 0.84,
    [(0.0, 0.5), (0.92, 0.5)],
    [(0.56, 0.14), (0.94, 0.5), (0.56, 0.86)]);
const LEFT: Design = mark!(0.62, 0.84,
    [(1.0, 0.5), (0.08, 0.5)],
    [(0.44, 0.14), (0.06, 0.5), (0.44, 0.86)]);
const ENTER: Design = mark!(0.60, 0.82,
    [(0.92, 1.0), (0.92, 0.44), (0.32, 0.44)],
    [(0.6, 0.74), (0.2, 0.44), (0.6, 0.14)]);
const SPACE: Design = Design {
    width: 0.90,
    advance: SPACE_ADVANCE_EMS,
    shape: Shape::Strokes(&[&[(0.0, 0.92), (0.0, 0.0), (1.0, 0.0), (1.0, 0.92)]]),
    cap: false,
};
const TAB: Design = mark!(0.56, 0.78,
    [(0.0, 0.5), (0.84, 0.5)],
    [(0.5, 0.14), (0.86, 0.5), (0.5, 0.86)],
    [(1.0, 0.06), (1.0, 0.94)]);
const ESCAPE: Design = mark!(0.56, 0.78,
    [(0.9, 0.76), (0.72, 1.0), (0.36, 1.0), (0.05, 0.7), (0.05, 0.3), (0.36, 0.0), (0.72, 0.0), (0.9, 0.24)],
    [(0.2, 0.5), (0.95, 0.5)],
    [(0.64, 0.2), (0.98, 0.5), (0.64, 0.8)]);

/// The two mouse buttons: a mouse seen from above, with its left half filled
/// ([MOUSE_LEFT_CHAR]) or its right ([MOUSE_RIGHT_CHAR]), a scroll wheel's notch
/// cut out of the filled half, and the other half drawn as an outline.
const MOUSE_LEFT: Design = Design {
    width: 0.62,
    advance: MOUSE_ADVANCE_EMS,
    shape: Shape::Mouse { right: false },
    cap: false,
};
const MOUSE_RIGHT: Design = Design {
    width: 0.62,
    advance: MOUSE_ADVANCE_EMS,
    shape: Shape::Mouse { right: true },
    cap: false,
};

/// The glyphs this module draws, by the character a label spells them with.
static TABLE: &[(char, &Design)] = &[
    ('A', &A), ('B', &B), ('C', &C), ('D', &D), ('E', &E), ('F', &F), ('G', &G),
    ('H', &H), ('I', &I), ('J', &J), ('K', &K), ('L', &L), ('M', &M), ('N', &N),
    ('O', &O), ('P', &P), ('Q', &Q), ('R', &R), ('S', &S), ('T', &T), ('U', &U),
    ('V', &V), ('W', &W), ('X', &X), ('Y', &Y), ('Z', &Z),
    ('0', &ZERO), ('1', &ONE), ('2', &TWO), ('3', &THREE), ('4', &FOUR),
    ('5', &FIVE), ('6', &SIX), ('7', &SEVEN), ('8', &EIGHT), ('9', &NINE),
    ('.', &DOT), (',', &COMMA), (':', &COLON), ('-', &HYPHEN), ('/', &SLASH),
    ('+', &PLUS), ('=', &EQUALS), ('!', &BANG), ('?', &QUESTION),
    ('(', &OPEN_PAREN), (')', &CLOSE_PAREN), ('[', &OPEN_BRACKET), (']', &CLOSE_BRACKET),
    ('\u{2191}', &UP), ('\u{2193}', &DOWN), ('\u{2190}', &LEFT), ('\u{2192}', &RIGHT),
    ('\u{21b5}', &ENTER), ('\u{2423}', &SPACE), ('\u{23b5}', &SPACE),
    ('\u{21e5}', &TAB), ('\u{238b}', &ESCAPE),
    (MOUSE_LEFT_CHAR, &MOUSE_LEFT), (MOUSE_RIGHT_CHAR, &MOUSE_RIGHT),
];

/// The box a character no glyph of this table names is drawn in: a square with a
/// cross through it, so that such a character still shows on the cap rather than
/// leaving the icon as the console drew it.
const FALLBACK: Design = mark!(0.50, 0.72,
    [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
    [(0.3, 0.3), (0.7, 0.7)],
    [(0.7, 0.3), (0.3, 0.7)]);

/// The design a character is drawn with: its own, the uppercase form of a
/// lowercase letter, or the fallback box.
fn design(character: char) -> &'static Design {
    let upper = character.to_ascii_uppercase();
    TABLE
        .iter()
        .find(|(known, _)| *known == upper)
        .map_or(&FALLBACK, |(_, design)| *design)
}

/// Whether the character is backed by this table rather than by the fallback box.
#[must_use]
pub fn covers(character: char) -> bool {
    let upper = character.to_ascii_uppercase();
    TABLE.iter().any(|(known, _)| *known == upper)
}

/// How far the pen moves after the character, in ems.
#[must_use]
pub fn advance(character: char) -> f64 {
    design(character).advance
}

/// Whether the glyph is drawn wider than one key - the space bar, and only it - so
/// that a label of that one character is a cap wider than a square key's.
#[must_use]
pub fn wider_than_a_key(character: char) -> bool {
    matches!(character, '\u{2423}' | '\u{23b5}')
}

/// The character's outline as a glyph the fit can place. Every character has one:
/// the table's own, or the fallback box.
#[must_use]
pub fn glyph(character: char) -> Option<Glyph> {
    Some(Glyph {
        contours: contours(character)?,
        advance_ems: advance(character),
    })
}

/// The character's contours in ems: one for each stroke it is drawn with, closed,
/// wound the same way round, and a hole only where a hole is meant.
#[must_use]
pub fn contours(character: char) -> Option<Vec<Contour>> {
    let design = design(character);
    Some(match &design.shape {
        Shape::Strokes(strokes) => {
            let mut drawn: Vec<Contour> = strokes
                .iter()
                .map(|stroke| pen(stroke, design.width))
                .collect();
            if design.cap {
                level(&mut drawn);
            }
            drawn
        }
        Shape::Mouse { right } => mouse(*right),
    })
}

/// The contours of a letter or a digit, stretched so that its ink is the cap height
/// every letter is drawn at, on one baseline: a stem that ends flat and a bar drawn
/// across it leave the ink at two heights, and two labels of one icon are drawn at
/// one size.
fn level(contours: &mut [Contour]) {
    let mut box_ = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
    for [x, y] in contours.iter().flat_map(Contour::points) {
        box_ = [
            box_[0].min(x),
            box_[1].max(x),
            box_[2].min(y),
            box_[3].max(y),
        ];
    }
    let height = box_[3] - box_[2];
    if height <= 0.0 || !height.is_finite() {
        return;
    }
    let scale = CAP_INK_EMS / height;
    for contour in contours.iter_mut() {
        *contour = contour.map(|[x, y]| [x, BASELINE_INK_EMS + (y - box_[2]) * scale]);
    }
}

/// One stroke of a glyph, as a closed contour: a pen of [STROKE_EMS] walked along
/// the polyline, flat at its ends and mitred where its segments meet.
fn pen(points: &[Unit], width: f64) -> Contour {
    let centre: Vec<At> = points
        .iter()
        .map(|&(x, y)| [LEFT_EMS + x * width, BASELINE_EMS + y * CAP_EMS])
        .collect();
    stroke(&centre, STROKE_EMS, false)
}

/// The mouse button's glyph: the body seen from above, one half filled and the
/// other drawn as an outline of its own edge, with a scroll wheel's notch cut out
/// of the filled half.
fn mouse(right: bool) -> Vec<Contour> {
    /// The body's own edge, from the centre line round one side: a rounded
    /// rectangle, a little narrower at the top than at its middle.
    const LEFT_HALF: [At; 7] = [
        [0.5, -0.1],
        [0.02, -0.1],
        [0.0, 0.15],
        [0.0, 0.70],
        [0.10, 1.06],
        [0.22, 1.10],
        [0.5, 1.10],
    ];
    const RIGHT_HALF: [At; 7] = [
        [0.5, -0.1],
        [0.98, -0.1],
        [1.0, 0.15],
        [1.0, 0.70],
        [0.90, 1.06],
        [0.78, 1.10],
        [0.5, 1.10],
    ];
    /// The scroll wheel's notch, in the half that is filled.
    const NOTCH_LEFT: [At; 4] = [[0.42, 0.72], [0.42, 1.02], [0.5, 1.02], [0.5, 0.72]];
    const NOTCH_RIGHT: [At; 4] = [[0.58, 0.72], [0.58, 1.02], [0.5, 1.02], [0.5, 0.72]];
    /// The mouse's own width in ems, and how far in the outline's edge is drawn.
    const WIDTH: f64 = 0.62;
    const INSET: f64 = 0.80;
    fn place(points: &[At], width: f64, hole: bool) -> Contour {
        let placed: Vec<At> = points
            .iter()
            .map(|&[x, y]| [LEFT_EMS + x * width, BASELINE_EMS + y * CAP_EMS])
            .collect();
        orient(&placed, hole)
    }
    let (filled, hollow, notch) = if right {
        (RIGHT_HALF, LEFT_HALF, NOTCH_RIGHT)
    } else {
        (LEFT_HALF, RIGHT_HALF, NOTCH_LEFT)
    };
    let inset: Vec<At> = hollow
        .iter()
        .map(|&[x, y]| [0.5 + (x - 0.5) * INSET, 0.5 + (y - 0.5) * INSET])
        .collect();
    vec![
        place(&filled, WIDTH, false),
        place(&hollow, WIDTH, false),
        place(&inset, WIDTH, true),
        place(&notch, WIDTH, true),
    ]
}

/// The contour through the points, wound one way round: counterclockwise unless it
/// is a hole, which is wound the other way so that a fill rule reads it as one.
fn orient(points: &[At], hole: bool) -> Contour {
    let mut points = points.to_vec();
    if (signed_area(&points) > 0.0) == hole {
        points.reverse();
    }
    contour(&points)
}

/// The area the points enclose, positive when they run counterclockwise.
fn signed_area(points: &[At]) -> f64 {
    let mut area = 0.0;
    for pair in points.windows(2) {
        area += pair[0][0] * pair[1][1] - pair[1][0] * pair[0][1];
    }
    if let (Some(first), Some(last)) = (points.first(), points.last()) {
        area += last[0] * first[1] - first[0] * last[1];
    }
    0.5 * area
}

/// The pen walked along the polyline: the outline of a stroke of the given width,
/// flat at its ends, mitred at every corner, and never wider than the mitre's
/// limit. A single point is a dot, drawn as a square of the pen's own width.
fn stroke(centre: &[At], width: f64, hole: bool) -> Contour {
    let half = 0.5 * width;
    // The same point twice is not a segment, and a player is better off without
    // one: a stroke of no length draws nothing.
    let mut path: Vec<At> = Vec::with_capacity(centre.len());
    for &point in centre {
        let same = path.last().is_some_and(|last| {
            (last[0] - point[0]).abs() < 1e-9 && (last[1] - point[1]).abs() < 1e-9
        });
        if !same {
            path.push(point);
        }
    }
    if path.len() == 1 {
        let [x, y] = path[0];
        return orient(
            &[
                [x - half, y - half],
                [x + half, y - half],
                [x + half, y + half],
                [x - half, y + half],
            ],
            hole,
        );
    }
    // The normal of each segment, to the left of the way it runs.
    let normals: Vec<At> = path
        .windows(2)
        .map(|pair| {
            let (dx, dy) = (pair[1][0] - pair[0][0], pair[1][1] - pair[0][1]);
            let length = (dx * dx + dy * dy).sqrt().max(1e-12);
            [-dy / length, dx / length]
        })
        .collect();
    let last = path.len() - 1;
    let mut left: Vec<At> = Vec::with_capacity(path.len());
    for (at, point) in path.iter().enumerate() {
        let offset = if at == 0 {
            [normals[0][0] * half, normals[0][1] * half]
        } else if at == last {
            let normal = normals[normals.len() - 1];
            [normal[0] * half, normal[1] * half]
        } else {
            let (a, b) = (normals[at - 1], normals[at]);
            let sum = [a[0] + b[0], a[1] + b[1]];
            let length = (sum[0] * sum[0] + sum[1] * sum[1]).sqrt();
            if length < 1e-9 {
                [b[0] * half, b[1] * half]
            } else {
                let unit = [sum[0] / length, sum[1] / length];
                // The mitre's own length: the half width over the cosine of half
                // the corner's turn, cut off at the limit so that no corner turns
                // into a spike.
                let cosine = unit[0] * a[0] + unit[1] * a[1];
                let reach = if cosine.abs() < 1e-6 {
                    half * MITRE_LIMIT
                } else {
                    (half / cosine).min(half * MITRE_LIMIT)
                };
                [unit[0] * reach, unit[1] * reach]
            }
        };
        left.push([point[0] + offset[0], point[1] + offset[1]]);
    }
    // The same walk back along the other side of the pen.
    let mut points = left.clone();
    for at in (0..=last).rev() {
        let point = path[at];
        points.push([2.0 * point[0] - left[at][0], 2.0 * point[1] - left[at][1]]);
    }
    orient(&points, hole)
}

/// A closed contour through the points, the last edge walking back to the first.
fn contour(points: &[At]) -> Contour {
    let mut edges: Vec<Edge> = points.windows(2).map(|pair| Edge::Line(pair[1])).collect();
    edges.push(Edge::Line(points[0]));
    Contour {
        start: points[0],
        edges,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character the table holds, in the order it holds them.
    fn covered() -> Vec<char> {
        TABLE.iter().map(|(character, _)| *character).collect()
    }

    /// A point of a glyph's unit box, placed in the em the way the pen places it.
    fn unit(x: f64, y: f64, width: f64) -> At {
        [LEFT_EMS + x * width, BASELINE_EMS + y * CAP_EMS]
    }

    /// The points a contour walks through, a curve sampled into straight pieces.
    fn walk(contour: &Contour) -> Vec<At> {
        let mut points = vec![contour.start];
        let mut at = contour.start;
        for edge in &contour.edges {
            match *edge {
                Edge::Line(to) => points.push(to),
                Edge::Curve { control, to } => {
                    for step in 1..=8 {
                        let t = f64::from(step) / 8.0;
                        let u = 1.0 - t;
                        points.push([
                            u * u * at[0] + 2.0 * u * t * control[0] + t * t * to[0],
                            u * u * at[1] + 2.0 * u * t * control[1] + t * t * to[1],
                        ]);
                    }
                }
            }
            at = edge.to();
        }
        points
    }

    /// Whether a point of the em is inked, by the even-odd rule a fill reads.
    fn inked(contours: &[Contour], [x, y]: At) -> bool {
        let mut crossings = 0;
        for contour in contours {
            for pair in walk(contour).windows(2) {
                let ([x0, y0], [x1, y1]) = (pair[0], pair[1]);
                if (y0 > y) != (y1 > y) {
                    let at = (y - y0) / (y1 - y0);
                    if x0 + at * (x1 - x0) > x {
                        crossings += 1;
                    }
                }
            }
        }
        crossings % 2 == 1
    }

    /// The box the contours occupy: the x range, then the y range.
    fn box_of(contours: &[Contour]) -> [f64; 4] {
        let mut box_ = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
        for [x, y] in contours.iter().flat_map(Contour::points) {
            box_ = [
                box_[0].min(x),
                box_[1].max(x),
                box_[2].min(y),
                box_[3].max(y),
            ];
        }
        box_
    }

    /// How many of ten thousand samples of the glyph's own box are inked: a shape
    /// that is all there is somewhere between a sliver and a blob.
    fn area(contours: &[Contour]) -> usize {
        let [min_x, max_x, min_y, max_y] = box_of(contours);
        let (wide, tall) = ((max_x - min_x) / 100.0, (max_y - min_y) / 100.0);
        let mut count = 0;
        for row in 0..=100 {
            for column in 0..=100 {
                let at = [
                    min_x + f64::from(column) * wide + wide / 2.0,
                    min_y + f64::from(row) * tall + tall / 2.0,
                ];
                if inked(contours, at) {
                    count += 1;
                }
            }
        }
        count
    }

    /// The x range the ink covers along the row at y, at a thousandth of an em a
    /// step, or None when the row is blank.
    fn across(contours: &[Contour], y: f64) -> Option<(f64, f64)> {
        let mut span = None::<(f64, f64)>;
        for step in 0..=1100 {
            let x = f64::from(step) / 1000.0;
            if inked(contours, [x, y]) {
                span = Some(match span {
                    None => (x, x),
                    Some((low, high)) => (low.min(x), high.max(x)),
                });
            }
        }
        span
    }

    /// The y range the ink covers down the column at x, or None when it is blank.
    fn column(contours: &[Contour], x: f64) -> Option<(f64, f64)> {
        let mut span = None::<(f64, f64)>;
        for step in 0..=1100 {
            let y = f64::from(step) / 1000.0;
            if inked(contours, [x, y]) {
                span = Some(match span {
                    None => (y, y),
                    Some((low, high)) => (low.min(y), high.max(y)),
                });
            }
        }
        span
    }

    #[test]
    fn every_glyph_is_a_letter_a_key_can_hold() {
        for character in covered() {
            let contours = contours(character).expect("a glyph");
            assert!(
                (1..=8).contains(&contours.len()),
                "{character:?} is {} contours",
                contours.len()
            );
            // Every contour is closed, and every point of it is inside the em box:
            // the space bar is the one glyph drawn wider than one em.
            let widest = if wider_than_a_key(character) { 1.10 } else { 1.0 };
            for contour in &contours {
                assert!(contour.closed(), "{character:?} has an open contour");
                for [x, y] in contour.points() {
                    assert!(
                        (-0.001..=widest).contains(&x) && (-0.001..=1.001).contains(&y),
                        "{character:?} reaches outside the em box at {x},{y}"
                    );
                }
            }
            let glyph = glyph(character).expect("a glyph");
            assert_eq!(glyph.advance_ems, advance(character));
            // The writer refuses an outline that is not a letter, and needs room
            // for the next glyph's own ink past this one.
            assert!(glyph.is_letter(), "{character:?} is not a key's outline");
            let [min_x, max_x, _, _] = glyph.box_ems().expect("a box");
            let width = max_x - min_x;
            assert!(
                advance(character) >= width + 0.02,
                "{character:?} draws {width} ems wide and moves only {}",
                advance(character)
            );
            assert!(area(&contours) > 40, "{character:?} inks almost nothing");
        }
    }

    #[test]
    fn lowercase_is_drawn_with_the_uppercase_form() {
        for character in 'a'..='z' {
            let upper = character.to_ascii_uppercase();
            assert!(covers(character), "{character:?} is not covered");
            assert_eq!(
                contours(character),
                contours(upper),
                "{character:?} is not drawn as {upper:?}"
            );
            assert_eq!(advance(character), advance(upper));
        }
    }

    #[test]
    fn a_character_the_table_lacks_is_still_drawn() {
        for character in ['\u{3a9}', '\u{00e6}', '\u{4e00}'] {
            assert!(!covers(character), "{character:?} should not be covered");
            let shape = contours(character).expect("the fallback box");
            assert_eq!(shape.len(), 3, "a box and its cross");
            let glyph = glyph(character).expect("a glyph");
            assert!(glyph.is_letter(), "{character:?} is not a key's outline");
            let [min_x, max_x, min_y, max_y] = glyph.box_ems().expect("a box");
            assert!(max_x - min_x > 0.5 && max_y - min_y > 0.5);
            assert!(area(&shape) > 100, "{character:?} is not drawn");
            assert_ne!(shape, contours('A').expect("a letter"), "{character:?} is a letter");
        }
    }

    #[test]
    fn the_mouse_buttons_fill_the_half_they_name() {
        const WIDTH: f64 = 0.62;
        let left = contours(MOUSE_LEFT_CHAR).expect("a mouse");
        let right = contours(MOUSE_RIGHT_CHAR).expect("a mouse");
        assert_eq!(left.len(), 4, "a fill, an outline and two holes");
        assert_eq!(right.len(), 4);
        // The left button: its own half filled, the right half hollow with its
        // edge drawn, and the scroll wheel's notch cut out beside the middle.
        assert!(inked(&left, unit(0.20, 0.45, WIDTH)), "the left half is not filled");
        assert!(!inked(&left, unit(0.85, 0.45, WIDTH)), "the right half is filled");
        assert!(inked(&left, unit(0.95, 0.45, WIDTH)), "the right half has no edge");
        assert!(!inked(&left, unit(0.46, 0.86, WIDTH)), "the notch is filled");
        assert!(inked(&left, unit(0.46, 0.60, WIDTH)), "the notch is the whole half");
        // And the right button is the same mouse turned over.
        assert!(inked(&right, unit(0.80, 0.45, WIDTH)), "the right half is not filled");
        assert!(!inked(&right, unit(0.15, 0.45, WIDTH)), "the left half is filled");
        assert!(inked(&right, unit(0.05, 0.45, WIDTH)), "the left half has no edge");
        assert!(!inked(&right, unit(0.54, 0.86, WIDTH)), "the notch is filled");
        for contours in [&left, &right] {
            let [min_x, max_x, min_y, max_y] = box_of(contours);
            assert!(
                max_y - min_y > max_x - min_x,
                "the mouse is not taller than it is wide"
            );
        }
    }

    #[test]
    fn the_arrows_point_where_they_say() {
        const WIDTH_UP: f64 = 0.56;
        let up = contours('\u{2191}').expect("up");
        let (low, high) = across(&up, unit(0.5, 0.70, WIDTH_UP)[1]).expect("the head of up");
        let (stem_low, stem_high) =
            across(&up, unit(0.5, 0.20, WIDTH_UP)[1]).expect("the stem of up");
        assert!(
            high - low > 2.0 * (stem_high - stem_low),
            "up does not widen at its head"
        );
        let down = contours('\u{2193}').expect("down");
        let (low, high) = across(&down, unit(0.5, 0.30, WIDTH_UP)[1]).expect("the head of down");
        let (stem_low, stem_high) =
            across(&down, unit(0.5, 0.80, WIDTH_UP)[1]).expect("the stem of down");
        assert!(
            high - low > 2.0 * (stem_high - stem_low),
            "down does not widen at its head"
        );
        const WIDTH_SIDE: f64 = 0.62;
        let right = contours('\u{2192}').expect("right");
        let (low, high) = column(&right, unit(0.72, 0.5, WIDTH_SIDE)[0]).expect("the head of right");
        let (stem_low, stem_high) =
            column(&right, unit(0.20, 0.5, WIDTH_SIDE)[0]).expect("the stem of right");
        assert!(
            high - low > 2.0 * (stem_high - stem_low),
            "right does not widen at its head"
        );
        let left = contours('\u{2190}').expect("left");
        let (low, high) = column(&left, unit(0.28, 0.5, WIDTH_SIDE)[0]).expect("the head of left");
        let (stem_low, stem_high) =
            column(&left, unit(0.80, 0.5, WIDTH_SIDE)[0]).expect("the stem of left");
        assert!(
            high - low > 2.0 * (stem_high - stem_low),
            "left does not widen at its head"
        );
    }

    #[test]
    fn the_space_bar_is_drawn_wider_than_it_is_tall() {
        for character in ['\u{2423}', '\u{23b5}'] {
            assert!(wider_than_a_key(character));
            assert_eq!(advance(character), SPACE_ADVANCE_EMS);
            let contours = contours(character).expect("a space bar");
            let [min_x, max_x, min_y, max_y] = box_of(&contours);
            assert!(
                max_x - min_x > max_y - min_y,
                "the space bar is not wider than it is tall"
            );
            // The ink sits about the middle of the advance it asks for, so that a
            // label mixing it with a letter spaces them like two letters.
            let middle = 0.5 * (min_x + max_x);
            assert!((middle - 0.5 * SPACE_ADVANCE_EMS).abs() < 0.12);
        }
    }

    #[test]
    fn the_return_and_tab_keys_show_a_bar_and_a_head() {
        const WIDTH: f64 = 0.60;
        let enter = contours('\u{21b5}').expect("return");
        assert!(inked(&enter, unit(0.6, 0.44, WIDTH)), "return has no bar");
        assert!(inked(&enter, unit(0.92, 0.8, WIDTH)), "return's stem does not rise");
        assert!(!inked(&enter, unit(0.6, 0.9, WIDTH)), "return's bar is a block");
        const TAB_WIDTH: f64 = 0.56;
        let tab = contours('\u{21e5}').expect("tab");
        assert!(inked(&tab, unit(0.4, 0.5, TAB_WIDTH)), "tab has no shaft");
        assert!(inked(&tab, unit(1.0, 0.8, TAB_WIDTH)), "tab has no bar at its point");
        assert!(!inked(&tab, unit(1.0, 0.995, TAB_WIDTH)), "tab's bar is too tall");
    }

    #[test]
    fn the_wide_letters_are_wider_than_the_narrow_ones() {
        let width_of = |character: char| {
            let contours = contours(character).expect("a glyph");
            let [min_x, max_x, _, _] = box_of(&contours);
            max_x - min_x
        };
        let (wide, narrow) = (width_of('W'), width_of('I'));
        assert!(
            wide > narrow + 0.2,
            "W is {wide} ems wide and I {narrow}: the stencil is not condensed"
        );
        assert!(width_of('M') > narrow + 0.2);
        // And every one of them is a letter the fit takes: as tall as the cap and
        // no taller than the em.
        for character in ['W', 'M', 'I', 'A'] {
            let glyph = glyph(character).expect("a glyph");
            let [_, _, min_y, max_y] = glyph.box_ems().expect("a box");
            assert!((0.0..=0.14).contains(&min_y), "{character:?} baseline is {min_y}");
            assert!(
                (0.78..=0.98).contains(&(max_y - min_y)),
                "{character:?} is {max_y} tall"
            );
        }
    }

    #[test]
    fn the_pen_is_one_weight_and_never_a_spike() {
        // Every stroke of every glyph is as wide as the pen, and a mitre is cut off
        // at the limit rather than run out to a point: two strokes of one glyph
        // neither vanish nor reach past the em.
        for character in covered() {
            let contours = contours(character).expect("a glyph");
            let [min_x, max_x, min_y, max_y] = box_of(&contours);
            assert!(min_x >= -0.02 && max_x <= 1.08, "{character:?}");
            assert!(min_y >= -0.02 && max_y <= 1.02, "{character:?}");
        }
        // A straight stroke is exactly one pen wide.
        let stem = stroke(&[[0.2, 0.1], [0.2, 0.9]], STROKE_EMS, false);
        let [min_x, max_x, _, _] = box_of(std::slice::from_ref(&stem));
        assert!((max_x - min_x - STROKE_EMS).abs() < 1e-9, "the pen is another width");
    }
}
