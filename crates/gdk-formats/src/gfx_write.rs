//! Writing a movie back out: its tags, its length field, and the key caps that
//! replace a button prompt's icon.
//!
//! [gfx] reads a movie; this module takes one apart ([parse_tags]) and puts it
//! back together ([reserialise]) with the same tags in the same order, so the
//! only bytes that change are the ones a caller changed: the file length in the
//! header, and the bodies of the tags it replaced. A tag this module does not
//! know is copied byte for byte.
//!
//! The caps are the point. A labelled icon is drawn as a white key cap
//! ([cap_shape]) that hides the console's own glyph, with the label's outlines in
//! black over it, drawn with this crate's own stroke font ([crate::vector_font],
//! so that no face has to have the character; the host's faces
//! [crate::font_gdi] are only asked for one the font has no glyph for, which by
//! its coverage is none) and fitted in the
//! icon's own box the way the LarpCity "larp" project pads its key caps
//! (label_in_box in crates/larp-game/src/prompts.rs: pads of 14% of the width or
//! 18% of the height across, whichever is less, and 16% of the height down, every
//! point rounded to a twip and every contour closed back to its start). Every key
//! an icon draws is drawn at the one size a single character takes - the size its
//! height alone allows - so a word's key is a wider rectangle of the same height
//! and side padding rather than a smaller one, and it may reach past the icon's
//! box; only `MACBOX_PROMPTS_CAP_CLAMP` squeezes it back in. The character the
//! class names keeps its frame, its sprite keeps its placements, and the art the
//! console drew under the glyph - its disc and its ring - is blanked, so that the
//! cap stands on its own.
//!
//! Provenance: the tag stream's layout is the SWF file format's, read here by
//! [crate::gfx] after the LarpCity "larp" project (larp_formats::gfx, LarpCity,
//! CNF, Darner; GPL-3.0-or-later). The fitting, the cap contour and the shape
//! records that carry them are that project's prompts.rs and prompts/font.rs,
//! ported to this crate's types. GPL-3.0-or-later.

use std::collections::{BTreeSet, HashMap};

use crate::font_gdi::{self, Edge as GlyphEdge, EmPoint, Glyph, GlyphProvider};
use crate::gfx;

/// Why a movie could not be written: the errors [gfx] reads a movie with, and
/// the compressed movie it reads but does not rewrite.
pub use crate::gfx::Error as GfxError;

/// The colour the key cap is drawn in: opaque white.
pub const CAP_COLOUR: [u8; 4] = [255, 255, 255, 255];

/// The colour a label's outlines are drawn in: opaque black.
pub const GLYPH_COLOUR: [u8; 4] = [0, 0, 0, 255];

/// The most characters a label is drawn with: longer text is cut, so one
/// environment variable cannot ask for a shape of any size.
pub const MAX_LABEL_CHARS: usize = 12;

/// The depth the cap is placed at inside an icon: the icons draw their ring and
/// their background at depths 1 and 2, and their glyph on top, from this depth
/// on.
///
/// Public because the coverage log prints which character an icon places here:
/// an icon with nothing at this depth is one the writer leaves as it was, and a
/// run that says so by id is what a missing prompt is traced with.
pub const LABEL_DEPTH: u16 = 3;

/// One icon cell: 64 pixels of 20 twips, the size of the title's own icon
/// pictures (Series 1.0.2.1). The cap is drawn in this space and fitted from it.
pub const CELL_TWIPS: i32 = 1280;

/// The cap's distance from the cell's edge, and its corner radius.
const CAP_MARGIN_TWIPS: i32 = 50;
const CAP_RADIUS_TWIPS: i32 = 220;

/// Whether the cap's corners are drawn round. A square cap is four straight edges
/// where a round one is four edges and four curves, and a movie has a page to fit
/// in: the square is what fits.
const CAP_ROUNDED: bool = true;

/// The grid a fitted label's points are snapped to, in twips: a coordinate that is
/// a multiple of it takes fewer bits in an edge record, and a movie has a page to
/// fit in. Eight twips is four tenths of a percent of an icon, which is nothing to
/// see.
const LABEL_QUANTUM_TWIPS: i32 = 32;

/// The most and the least an em of a label is drawn at, as a multiplier of the
/// fit: a switch may shrink or grow a label, not make a shape of any size.
const LARGEST_EM_SCALE: f64 = 8.0;
const SMALLEST_EM_SCALE: f64 = 0.02;

/// The bits a fill style index takes: two, which is what the sheet's own shapes
/// declare for a single fill.
const NUM_FILL_BITS: u32 = 2;

/// The bits a line style index takes: none, a label having no outline, which is
/// also what the sheet's own shapes declare.
const NUM_LINE_BITS: u32 = 0;

/// One tag of a movie: the code that says what it is, and its body as it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    /// The tag's code.
    pub code: u16,
    /// The tag's body, without its two- or six-byte header.
    pub body: Vec<u8>,
}

impl Tag {
    /// A tag of `code` with `body`.
    #[must_use]
    pub fn new(code: u16, body: Vec<u8>) -> Self {
        Self { code, body }
    }

    /// The character this tag defines, when it introduces one.
    #[must_use]
    pub fn character(&self) -> Option<u16> {
        gfx::defined_id(self.code, &self.body)
    }
}

/// A movie taken apart: its header, the fields between it and its first tag, its
/// tags, and whatever followed its last one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Movie {
    /// The first eight bytes: the signature, the version and the length, which
    /// [`reserialise`] recomputes.
    pub header: [u8; gfx::HEADER_BYTES],
    /// The frame rectangle, the frame rate and the frame count, as they were.
    pub preamble: Vec<u8>,
    /// The movie's tags, in the order it holds them.
    pub tags: Vec<Tag>,
    /// The bytes after the last tag, which a whole movie does not have.
    pub trailer: Vec<u8>,
}

/// `bytes` taken apart: its header, its frames' fields and its tags.
///
/// `Err` when the bytes are not a movie this module reads (the errors of
/// [`gfx::summary`], tag for tag), and `GfxError::Compressed` for a deflated
/// movie: its tags are the inflated ones, so writing them back would not be the
/// file it came from.
pub fn parse_tags(bytes: &[u8]) -> Result<Movie, GfxError> {
    let stream = gfx::tag_stream(bytes)?;
    let header: [u8; gfx::HEADER_BYTES] = bytes
        .get(..gfx::HEADER_BYTES)
        .and_then(|header| header.try_into().ok())
        .ok_or(GfxError::ShortHeader(bytes.len()))?;
    Ok(Movie {
        header,
        preamble: bytes
            .get(gfx::HEADER_BYTES..stream.first)
            .unwrap_or_default()
            .to_vec(),
        tags: stream
            .tags
            .iter()
            .map(|span| Tag {
                code: span.code,
                body: bytes.get(span.body.clone()).unwrap_or_default().to_vec(),
            })
            .collect(),
        trailer: bytes.get(stream.walked..).unwrap_or_default().to_vec(),
    })
}

/// One tag appended to `out`: the code and the length in the short form when the
/// body fits in it, else the long form, whose length follows as a `u32`.
pub fn push_tag(out: &mut Vec<u8>, code: u16, body: &[u8]) {
    match u16::try_from(body.len()) {
        Ok(len) if len < gfx::LONG_TAG => {
            out.extend_from_slice(&((code << 6) | len).to_le_bytes());
        }
        _ => {
            out.extend_from_slice(&((code << 6) | gfx::LONG_TAG).to_le_bytes());
            let len = u32::try_from(body.len()).unwrap_or(u32::MAX);
            out.extend_from_slice(&len.to_le_bytes());
        }
    }
    out.extend_from_slice(body);
}

/// `movie` written out again: its header with the length recomputed, its frames'
/// fields as they were, every tag with the header the format gives it, and the
/// bytes that followed the last tag.
#[must_use]
pub fn reserialise(movie: &Movie) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&movie.header);
    out.extend_from_slice(&movie.preamble);
    for tag in &movie.tags {
        push_tag(&mut out, tag.code, &tag.body);
    }
    out.extend_from_slice(&movie.trailer);
    let len = u32::try_from(out.len()).unwrap_or(u32::MAX);
    if let Some(field) = out.get_mut(4..gfx::HEADER_BYTES) {
        field.copy_from_slice(&len.to_le_bytes());
    }
    out
}

/// Puts `body` in place of the character `character`, as a `DefineShape3`, and
/// stamps the character's id into the body's first two bytes.
///
/// Whether the movie defines that character at all: a character it does not
/// define is left alone, and so is a body too short to hold an id.
pub fn replace_character_shape(movie: &mut Movie, character: u16, body: Vec<u8>) -> bool {
    if body.len() < 2 {
        return false;
    }
    let Some(tag) = movie
        .tags
        .iter_mut()
        .find(|tag| tag.character() == Some(character))
    else {
        return false;
    };
    let mut body = body;
    body[..2].copy_from_slice(&character.to_le_bytes());
    tag.code = gfx::DEFINE_SHAPE_3;
    tag.body = body;
    true
}

/// A bit writer for the shape records: fields packed MSB first with no alignment
/// between them, as the format's records are, the last byte zero-padded.
struct RecordBits {
    bytes: Vec<u8>,
    /// How many bits of the last byte are written.
    filled: u32,
}

impl RecordBits {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            filled: 0,
        }
    }

    /// The low `bits` bits of `value`, most significant first.
    fn push(&mut self, value: u32, bits: u32) {
        for shift in (0..bits.min(32)).rev() {
            if self.filled == 0 {
                self.bytes.push(0);
            }
            if (value >> shift) & 1 == 1
                && let Some(last) = self.bytes.last_mut()
            {
                *last |= 0x80 >> self.filled;
            }
            self.filled = (self.filled + 1) % 8;
        }
    }

    /// `value` in two's complement, `bits` wide.
    fn push_signed(&mut self, value: i32, bits: u32) {
        let bits = bits.clamp(1, 31);
        let mask = (1u32 << bits) - 1;
        self.push(value as u32 & mask, bits);
    }

    fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

/// How wide a signed field has to be to hold `value`: the bits its magnitude
/// needs, one more for the sign, and never fewer than two, which is the narrowest a
/// shape record's field may be.
fn signed_width(value: i32) -> u32 {
    let magnitude = 32 - value.unsigned_abs().leading_zeros();
    (magnitude + 1).max(2)
}

/// A RECT as a movie stores one: the width of its four fields in five bits, then
/// the fields themselves, the x range and then the y range, MSB first.
fn rect_fields(bounds: [i32; 4]) -> Vec<u8> {
    let width = bounds
        .iter()
        .map(|&field| signed_width(field))
        .max()
        .unwrap_or(1)
        .clamp(1, 31);
    let mut bits = RecordBits::new();
    bits.push(width, 5);
    for field in bounds {
        bits.push_signed(field, width);
    }
    bits.finish()
}

/// A point of a shape's geometry, in twips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    /// Across, to the right.
    pub x: i32,
    /// Down, from the top of the icon.
    pub y: i32,
}

/// One edge of a filled path: a straight line, or a quadratic curve that a
/// player draws as a curve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Segment {
    /// A straight line to the point.
    Line(Point),
    /// A quadratic curve: the control point it bends towards, and its end.
    Curve {
        /// Where the curve bends.
        control: Point,
        /// Where it ends.
        to: Point,
    },
}

/// One closed path of a shape: where it starts, and the edges that walk it back
/// to its start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path {
    /// The point the path starts at.
    pub start: Point,
    /// The edges, in drawing order.
    pub segments: Vec<Segment>,
}

impl Path {
    /// Every point the path passes through, its start first, and a curve's
    /// control point with it: the box a fill covers is the box its points make.
    pub fn points(&self) -> impl Iterator<Item = Point> + '_ {
        std::iter::once(self.start).chain(self.segments.iter().flat_map(|segment| match *segment {
            Segment::Line(to) => [to, to],
            Segment::Curve { control, to } => [control, to],
        }))
    }
}

/// One fill style of a shape, and the paths drawn with it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Fill {
    /// The solid colour.
    colour: [u8; 4],
    /// The sub-paths the fill covers.
    paths: Vec<Path>,
}

/// The share of a label's ink height the key cap pads it by, above and below and,
/// on both sides of a letter or a symbol, left and right.
const CAP_PAD_RATIO: f64 = 0.22;

/// The share of a word's ink height its letters keep from the sides of the square
/// they are squeezed into.
const WORD_SIDE_RATIO: f64 = 0.03;

/// The most a word is squeezed across before its cap is allowed to grow: a fifth
/// narrower than the letters were drawn, which keeps a three-letter key - ESC, TAB
/// - inside a single key's square, the way the reference draws them.
const SMALLEST_SQUEEZE: f64 = 0.55;

/// The key cap's corner radius, as a share of the box's shorter side.
const CAP_CORNER_RATIO: f64 = 0.18;

/// The side of a single key's square: its ink's height, padded by `CAP_PAD_RATIO`
/// of that height above and below.
fn cap_side(height: i32) -> i32 {
    height + 2 * (f64::from(height) * CAP_PAD_RATIO).round() as i32
}

/// The room a word's letters keep from the sides of the square they are squeezed
/// into: a share of their height, small enough that a three-letter key still fills
/// its square.
fn word_side(height: i32) -> i32 {
    (f64::from(height) * WORD_SIDE_RATIO).round() as i32
}

/// The box a key cap occupies, as left, top, right and bottom: a square whose side
/// is a single key's - the label's ink height padded by `CAP_PAD_RATIO` of it -
/// centred on the ink, grown across only when the ink needs more room than the
/// square has.
///
/// A letter's or a symbol's ink is padded by that share on every side, which is
/// what makes the space bar's cap a little wider than it is tall. A word's letters
/// have already been squeezed into the square, so its cap keeps the square itself
/// rather than adding the padding again; only a word too wide to be squeezed that
/// far takes a cap wider than the square.
fn cap_box([min_x, max_x, min_y, max_y]: [i32; 4], single: bool) -> [i32; 4] {
    let height = (max_y - min_y).max(1);
    let side = cap_side(height);
    let pad = (side - height) / 2;
    let across = max_x - min_x + 2 * if single { pad } else { word_side(height) };
    let width = side.max(across);
    let (cx, cy) = ((min_x + max_x) / 2, (min_y + max_y) / 2);
    let (left, top) = (cx - width / 2, cy - side / 2);
    [left, top, left + width, top + side]
}

/// How far `box_` - left, top, right and bottom - reaches past `limit`, given as a
/// shape's bounds are stored, in twips: zero when it is inside it.
fn overhang([left, top, right, bottom]: [i32; 4], [min_x, max_x, min_y, max_y]: [i32; 4]) -> i32 {
    (min_x - left)
        .max(right - max_x)
        .max(min_y - top)
        .max(bottom - max_y)
        .max(0)
}

/// `box` with its edges pulled inside `limit`, given as a shape's bounds are stored:
/// the icon's own box, which is what a run that squeezes its caps keeps them in.
fn clamped_to(box_: [i32; 4], [min_x, max_x, min_y, max_y]: [i32; 4]) -> [i32; 4] {
    [
        box_[0].clamp(min_x, max_x),
        box_[1].clamp(min_y, max_y),
        box_[2].clamp(min_x, max_x),
        box_[3].clamp(min_y, max_y),
    ]
}

/// The four segments of a rectangle, clockwise from its top left corner.
/// A rounded rectangle whose corner radius is a fraction of its SHORTER side:
/// the reference's cell-relative radius becomes a circle once it is mapped onto
/// a label's narrow box, which is why this keys off the box itself.
fn rounded_rect_path([left, top, right, bottom]: [i32; 4], ratio: f64) -> Path {
    let width = f64::from(right - left).max(1.0);
    let height = f64::from(bottom - top).max(1.0);
    let shortest = width.min(height);
    let radius = (shortest * ratio).round().clamp(1.0, shortest * 0.49);
    let (lf, rf, tf, bf) = (
        f64::from(left),
        f64::from(right),
        f64::from(top),
        f64::from(bottom),
    );
    let point = |x: f64, y: f64| Point {
        x: x.round() as i32,
        y: y.round() as i32,
    };
    let near = lf + radius;
    let far = rf - radius;
    let topn = tf + radius;
    let botn = bf - radius;
    Path {
        start: point(near, tf),
        segments: vec![
            Segment::Line(point(far, tf)),
            Segment::Curve {
                control: point(rf, tf),
                to: point(rf, topn),
            },
            Segment::Line(point(rf, botn)),
            Segment::Curve {
                control: point(rf, bf),
                to: point(far, bf),
            },
            Segment::Line(point(near, bf)),
            Segment::Curve {
                control: point(lf, bf),
                to: point(lf, botn),
            },
            Segment::Line(point(lf, topn)),
            Segment::Curve {
                control: point(lf, tf),
                to: point(near, tf),
            },
        ],
    }
}

fn rect_path([left, top, right, bottom]: [i32; 4]) -> Path {
    Path {
        start: Point { x: left, y: top },
        segments: vec![
            Segment::Line(Point { x: right, y: top }),
            Segment::Line(Point {
                x: right,
                y: bottom,
            }),
            Segment::Line(Point { x: left, y: bottom }),
            Segment::Line(Point { x: left, y: top }),
        ],
    }
}

/// The box every path's points occupy, as a shape's bounds are stored: the x
/// range, then the y range. None when there is nothing to draw.
fn paths_box(paths: &[Path]) -> Option<[i32; 4]> {
    let mut box_ = None::<[i32; 4]>;
    for point in paths.iter().flat_map(Path::points) {
        box_ = Some(match box_ {
            None => [point.x, point.x, point.y, point.y],
            Some(box_) => [
                box_[0].min(point.x),
                box_[1].max(point.x),
                box_[2].min(point.y),
                box_[3].max(point.y),
            ],
        });
    }
    box_
}

/// One straight edge of a filled path: the record's two flags, the width of the
/// deltas, the general-line flag, then the deltas themselves.
fn edge(bits: &mut RecordBits, dx: i32, dy: i32) {
    let width = signed_width(dx).max(signed_width(dy)).max(2);
    bits.push(1, 1);
    bits.push(1, 1);
    bits.push(width - 2, 4);
    bits.push(1, 1);
    bits.push_signed(dx, width);
    bits.push_signed(dy, width);
}

/// One curved edge of a filled path: the type flag, the straight flag clear, the
/// width of the deltas, the control point's deltas and then the end point's. A
/// curved edge carries both of its points and no general-line flag.
fn curve_edge(bits: &mut RecordBits, [cx, cy]: [i32; 2], [ax, ay]: [i32; 2]) {
    let width = signed_width(cx)
        .max(signed_width(cy))
        .max(signed_width(ax))
        .max(signed_width(ay))
        .max(2);
    bits.push(1, 1);
    bits.push(0, 1);
    bits.push(width - 2, 4);
    for delta in [cx, cy, ax, ay] {
        bits.push_signed(delta, width);
    }
}

/// The shape records that draw each fill's paths as sub-paths of one filled path,
/// the way the sheet's own shapes say it: a style change moves to the path's start
/// and sets fill style 0 (the interior fill) whenever the fill changes, one that
/// moves alone keeps the style and starts the next sub-path, and the end-of-shape
/// record comes last.
///
/// Fill style 1 is the *outside* fill: setting it instead of style 0 draws the
/// region around the path rather than the path, which is why it is not used and
/// why the flag stays clear.
fn records(fills: &[Fill]) -> Vec<u8> {
    let mut bits = RecordBits::new();
    // The fill the records have set, as the record stores it: one-based, zero for
    // none yet.
    let mut style = 0u16;
    for (index, fill) in fills.iter().enumerate() {
        let wanted = u16::try_from(index + 1).unwrap_or(u16::MAX);
        for path in &fill.paths {
            // A style change record, which the format's type flag marks with a zero.
            bits.push(0, 1);
            // No new style array, no line style and no outside fill.
            bits.push(0, 1);
            bits.push(0, 1);
            bits.push(0, 1);
            bits.push(u32::from(wanted != style), 1);
            // And it moves to the path's start, which every sub-path needs.
            bits.push(1, 1);
            let width = signed_width(path.start.x).max(signed_width(path.start.y));
            bits.push(width, 5);
            bits.push_signed(path.start.x, width);
            bits.push_signed(path.start.y, width);
            if wanted != style {
                bits.push(u32::from(wanted), NUM_FILL_BITS);
                style = wanted;
            }
            let mut at = path.start;
            for segment in &path.segments {
                match *segment {
                    Segment::Line(to) => {
                        let (dx, dy) = (to.x.saturating_sub(at.x), to.y.saturating_sub(at.y));
                        // A record of no movement draws nothing, and a player
                        // mistakes it for a style change.
                        if dx != 0 || dy != 0 {
                            edge(&mut bits, dx, dy);
                        }
                        at = to;
                    }
                    Segment::Curve { control, to } => {
                        let cx = control.x.saturating_sub(at.x);
                        let cy = control.y.saturating_sub(at.y);
                        let ax = to.x.saturating_sub(control.x);
                        let ay = to.y.saturating_sub(control.y);
                        curve_edge(&mut bits, [cx, cy], [ax, ay]);
                        at = to;
                    }
                }
            }
        }
    }
    // The end-of-shape record: the type flag and the five end bits, all zero.
    bits.push(0, 6);
    bits.finish()
}

/// A DefineShape3 body: the character's id, its bounds, one solid fill style per
/// fill, no line styles, and the shape records that draw them.
fn shape_body_of(id: u16, bounds: [i32; 4], fills: &[Fill]) -> Vec<u8> {
    let mut body = id.to_le_bytes().to_vec();
    body.extend_from_slice(&rect_fields(bounds));
    body.push(u8::try_from(fills.len()).unwrap_or(0));
    for fill in fills {
        body.push(gfx::FILL_SOLID);
        body.extend_from_slice(&fill.colour);
    }
    body.push(0);
    // The field widths: two bits hold a fill style index, and no line style index
    // is stored at all.
    let widths = u8::try_from((NUM_FILL_BITS << 4) | NUM_LINE_BITS).unwrap_or(0x20);
    body.push(widths);
    body.extend_from_slice(&records(fills));
    body
}

/// A DefineShape3 body that draws each of rects filled with colour: what a movie of
/// the tests is built from.
#[cfg(test)]
fn shape_body(id: u16, bounds: [i32; 4], colour: [u8; 4], rects: &[[i32; 4]]) -> Vec<u8> {
    shape_body_of(
        id,
        bounds,
        &[Fill {
            colour,
            paths: rects.iter().copied().map(rect_path).collect(),
        }],
    )
}

/// The body of a `DefineShape3` that draws nothing: one path of no area, filled
/// with a colour no player can see. It is what the console's own background under
/// a glyph becomes when that icon is labelled. Its character id is zero: the tag
/// that carries it stamps the id itself, as every shape this writer builds does.
fn blank_shape() -> Vec<u8> {
    shape_body_of(
        0,
        [0, 1, 0, 1],
        &[Fill {
            colour: [0, 0, 0, 0],
            paths: vec![rect_path([0, 1, 0, 1])],
        }],
    )
}

/// The key cap in the cell's own coordinates: a rounded square, clockwise, its
/// four corners quadratic curves, as the reference's cap() draws it.
#[must_use]
pub fn cap() -> Path {
    let (low, high) = (CAP_MARGIN_TWIPS, CELL_TWIPS - CAP_MARGIN_TWIPS);
    let (near, far) = (low + CAP_RADIUS_TWIPS, high - CAP_RADIUS_TWIPS);
    let point = |x, y| Point { x, y };
    let corner = |cx, cy, x, y| Segment::Curve {
        control: point(cx, cy),
        to: point(x, y),
    };
    Path {
        start: point(near, low),
        segments: vec![
            Segment::Line(point(far, low)),
            corner(high, low, high, near),
            Segment::Line(point(high, far)),
            corner(high, high, far, high),
            Segment::Line(point(near, high)),
            corner(low, high, low, far),
            Segment::Line(point(low, near)),
            corner(low, low, near, low),
        ],
    }
}

/// The path with the points that lie in the middle of a straight run dropped: a
/// snapped outline has many, and a point that draws nothing costs bytes a movie's
/// page does not have.
fn simplify(path: Path) -> Path {
    let mut segments: Vec<Segment> = Vec::with_capacity(path.segments.len());
    let mut at = path.start;
    let mut from = path.start;
    for (index, segment) in path.segments.iter().enumerate() {
        let to = match *segment {
            Segment::Line(to) => to,
            Segment::Curve { control, to } => {
                segments.push(Segment::Curve { control, to });
                from = at;
                at = to;
                continue;
            }
        };
        // The next point, or the start when this is the last segment: a point that
        // lies on the line from where the run began to there is not needed.
        let next = match path.segments.get(index + 1) {
            Some(Segment::Line(next)) => Some(*next),
            _ => Some(path.start),
        };
        let on_the_way = next.is_some_and(|next| {
            let (ax, ay) = (to.x - from.x, to.y - from.y);
            let (bx, by) = (next.x - to.x, next.y - to.y);
            ax.saturating_mul(by) == ay.saturating_mul(bx)
                && i64::from(ax) * i64::from(bx) + i64::from(ay) * i64::from(by) > 0
        });
        if !on_the_way {
            segments.push(Segment::Line(to));
            from = at;
        }
        at = to;
    }
    Path {
        start: path.start,
        segments,
    }
}

/// The path with every point placed by place.
fn map_path(path: &Path, place: impl Fn(Point) -> Point) -> Path {
    Path {
        start: place(path.start),
        segments: path
            .segments
            .iter()
            .map(|segment| match *segment {
                Segment::Line(to) => Segment::Line(place(to)),
                Segment::Curve { control, to } => Segment::Curve {
                    control: place(control),
                    to: place(to),
                },
            })
            .collect(),
    }
}

/// The cap fitted into an icon's own box, given as a shape's bounds are stored:
/// the cell it is drawn for, moved and scaled onto the box, so that it keeps the
/// reference's margins and corner radius.
fn cap_in(bounds: [i32; 4]) -> Path {
    let [left, right, top, bottom] = ordered(bounds);
    if !CAP_ROUNDED {
        return rect_path([left, top, right, bottom]);
    }
    let width = f64::from(right.saturating_sub(left)).max(1.0);
    let height = f64::from(bottom.saturating_sub(top)).max(1.0);
    let cell = f64::from(CELL_TWIPS);
    map_path(&cap(), |point| Point {
        x: round_twips(f64::from(left) + f64::from(point.x) * width / cell),
        y: round_twips(f64::from(top) + f64::from(point.y) * height / cell),
    })
}

/// A box as a shape's bounds are stored, both ranges the right way round.
fn ordered([low_x, high_x, low_y, high_y]: [i32; 4]) -> [i32; 4] {
    [
        low_x.min(high_x),
        low_x.max(high_x),
        low_y.min(high_y),
        low_y.max(high_y),
    ]
}

/// value rounded to the label's grid, the halves away from zero: the same point a
/// player draws, in fewer bits.
fn quantised(value: f64) -> i32 {
    let quantum = f64::from(LABEL_QUANTUM_TWIPS.max(1));
    round_twips((value / quantum).round() * quantum)
}

/// value rounded to the nearest twip, the halves away from zero. A value no field
/// can hold saturates, which a player then refuses, rather than wrapping.
fn round_twips(value: f64) -> i32 {
    value.round() as i32
}

/// The white key cap that fills bounds, as a DefineShape3 body whose first two
/// bytes are the character id zero: the tag that carries it stamps the id itself.
///
/// Its bounds are the box its own geometry occupies, which is what the sheet's own
/// shapes declare.
#[must_use]
pub fn cap_shape(bounds: [i32; 4]) -> Vec<u8> {
    let path = cap_in(bounds);
    let drawn = paths_box(std::slice::from_ref(&path)).unwrap_or(ordered(bounds));
    shape_body_of(
        0,
        drawn,
        &[Fill {
            colour: CAP_COLOUR,
            paths: vec![path],
        }],
    )
}

/// Which of the box's two axes a label's em scale is fitted to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fit {
    /// Whichever the text runs out of room on first: the reference's own fit, which
    /// is what a label that had to stay inside a box however long it is would take.
    /// Only the tests ask for it now: the caps are drawn at the height fit.
    #[cfg(test)]
    Both,
    /// The box's height alone, so that a longer label is a wider key rather than a
    /// smaller one: what a key cap's text is drawn at.
    Height,
}

/// One key's text fitted and centred inside box_twips, which is
/// left, top, right, bottom as the reference's label_in_box takes it: pads of
/// 14% of the width or 18% of the height across, whichever is less, and 16% of the
/// height down, the smaller of the two fits, every point rounded to a twip and
/// every contour closed back to its start.
///
/// The axis the fit takes is `fit_kind`'s: the reference's own is the smaller of
/// the room the box leaves across and down, and a key cap's text takes the height
/// alone, so that a word is wider than a letter instead of smaller.
///
/// The fitted em scale is multiplied by em_scale: one is the reference's own size,
/// less or more when a switch asks for it. The scale is returned with the paths, so
/// that a log line can say what a label was drawn at. `squeeze` condenses the text
/// across only, about the centre of its ink: what a word is drawn with when the
/// text is wider than the square cap it belongs in.
fn label_fitted(
    text: &str,
    glyphs: &HashMap<char, Glyph>,
    [left, top, right, bottom]: [f64; 4],
    em_scale: f64,
    fit_kind: Fit,
    squeeze: f64,
) -> Option<(Vec<Path>, f64)> {
    // Each character placed after the pen, its y down from the first baseline.
    let mut contours: Vec<font_gdi::Contour> = Vec::new();
    let mut pen = 0.0;
    for character in text.chars() {
        let glyph = glyphs.get(&character)?;
        let place = |[x, y]: EmPoint| [x + pen, -y];
        contours.extend(glyph.contours.iter().map(|contour| contour.map(place)));
        // The pen moves by what the host says, but never back onto the glyph it
        // just drew: an advance that says otherwise (a host reporting a pen in
        // other units, or none at all) is replaced by the glyph's own width and a
        // hair of tracking, so that the letters of a word stay apart.
        let width = glyph
            .box_ems()
            .map_or(0.0, |[min_x, max_x, _, _]| (max_x - min_x).max(0.0));
        let advance = glyph.advance_ems;
        pen += if advance.is_finite() && advance >= width + 0.02 && advance <= 3.0 {
            advance
        } else {
            width + 0.06
        };
    }
    let mut extent = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for [x, y] in contours.iter().flat_map(font_gdi::Contour::points) {
        extent = (
            extent.0.min(x),
            extent.1.max(x),
            extent.2.min(y),
            extent.3.max(y),
        );
    }
    let (min_x, max_x, min_y, max_y) = extent;
    let (width, height) = (max_x - min_x, max_y - min_y);
    let (bw, bh) = (right - left, bottom - top);
    if !(width > 0.0 && height > 0.0 && bw > 0.0 && bh > 0.0) {
        return None;
    }
    let pad_y = bh * 0.16;
    let room_h = (bh - 2.0 * pad_y).max(1.0);
    let fit = match fit_kind {
        // The reference's own fit: the box's pads across and down, whichever leaves
        // the text less room.
        #[cfg(test)]
        Fit::Both => {
            let pad_x = (bw * 0.14).min(bh * 0.18);
            let room_w = (bw - 2.0 * pad_x).max(1.0);
            (room_w / width).min(room_h / height)
        }
        // A key cap's text: the height alone, so that a word is wider than a letter
        // and not smaller.
        Fit::Height => room_h / height,
    };
    let scale = fit * em_scale.clamp(SMALLEST_EM_SCALE, LARGEST_EM_SCALE);
    let (cx, cy) = (0.5 * (left + right), 0.5 * (top + bottom));
    let (mx, my) = (0.5 * (min_x + max_x), 0.5 * (min_y + max_y));
    // A word's letters are condensed across and not down: the squeeze is about the
    // ink's own centre, so the text stays where it was centred.
    let twips = |[x, y]: EmPoint| Point {
        x: quantised(cx + (x - mx) * scale * squeeze),
        y: quantised(cy + (y - my) * scale),
    };
    let paths: Vec<Path> = contours
        .iter()
        .map(|contour| simplify(close_contour(contour, &twips)))
        .collect();
    Some((paths, scale))
}

/// The contour as a path in twips, its last edge closed back to its start: a
/// recorded outline's last edge can stop short of it, and a fill closes the path
/// with a straight line.
fn close_contour(contour: &font_gdi::Contour, twips: &impl Fn(EmPoint) -> Point) -> Path {
    let start = twips(contour.start);
    let mut segments: Vec<Segment> = contour
        .edges
        .iter()
        .map(|edge| match *edge {
            GlyphEdge::Line(to) => Segment::Line(twips(to)),
            GlyphEdge::Curve { control, to } => Segment::Curve {
                control: twips(control),
                to: twips(to),
            },
        })
        .collect();
    if let Some(last) = segments.last_mut() {
        *last = match *last {
            Segment::Line(_) => Segment::Line(start),
            Segment::Curve { control, .. } => Segment::Curve {
                control,
                to: start,
            },
        };
    }
    Path { start, segments }
}

/// The icon number a class name spells: the last of its dot-separated names, after a
/// `Button_` prefix, so `sheet.input_icons.Main_Button_30` is icon 30.
#[must_use]
pub fn icon_of(class: &str) -> Option<u32> {
    let last = class.rsplit('.').next()?;
    let (_, digits) = last.split_once("Button_")?;
    digits.parse().ok()
}

/// The error a shape or movie check reports, with what it found.
fn invalid(reason: &'static str) -> GfxError {
    GfxError::Invalid { reason }
}

/// A bit reader for a shape's records: fields MSB first with no alignment between
/// them, which is how a player reads them.
struct RecordReader<'a> {
    bytes: &'a [u8],
    /// The bit the next field starts at.
    bit: usize,
}

impl<'a> RecordReader<'a> {
    fn new(bytes: &'a [u8], at: usize) -> Self {
        Self {
            bytes,
            bit: at.saturating_mul(8),
        }
    }

    fn unsigned(&mut self, bits: u32) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..bits.min(32) {
            let byte = *self.bytes.get(self.bit / 8)?;
            value = (value << 1) | u32::from((byte >> (7 - self.bit % 8)) & 1);
            self.bit += 1;
        }
        Some(value)
    }

    fn signed(&mut self, bits: u32) -> Option<i32> {
        if bits == 0 {
            return Some(0);
        }
        let bits = bits.min(31);
        let value = self.unsigned(bits)?;
        let shift = 32 - bits;
        Some(((value << shift) as i32) >> shift)
    }

    /// The byte the bits read so far reach, rounded up.
    fn byte(&self) -> usize {
        self.bit.div_ceil(8)
    }
}

/// What a shape body is, read the way a player reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShapeCheck {
    /// The character the shape defines.
    pub id: u16,
    /// Its bounds, the x range and then the y range, in twips.
    pub bounds: [i32; 4],
    /// How many fill styles it declares.
    pub fills: usize,
    /// How many sub-paths it draws.
    pub paths: usize,
    /// How many edges it draws, straight and curved together.
    pub edges: usize,
    /// How many of those edges are curves.
    pub curves: usize,
    /// The bytes its records use, which is the body's length when the body ends
    /// where its records do.
    pub bytes: usize,
}

/// Reads a DefineShape3 body the way a player reads one, strictly: a rectangle of
/// four signed fields of the width it gives, a style array that starts on the byte
/// boundary after it, solid fill styles, no line styles, one byte of field widths,
/// the style and edge records, and the end-of-shape record exactly where the body
/// ends.
///
/// The checks are the ones a player makes and a few it makes silently: a fill or
/// line index wider than the styles the shape declares, a place record with no
/// fill style, an edge record whose flag and deltas disagree, a new style array
/// inside the records, and any byte after the end record are all refused, so a
/// body that cannot be read is never put in a movie.
pub fn check_shape(body: &[u8]) -> Result<ShapeCheck, GfxError> {
    if body.len() < 4 {
        return Err(invalid("a body too short to hold an id and a rectangle"));
    }
    let id = u16::from_le_bytes([body[0], body[1]]);
    let mut head = RecordReader::new(body, 2);
    let width = head
        .unsigned(5)
        .ok_or_else(|| invalid("a rectangle past the end of the body"))?;
    if !(1..=31).contains(&width) {
        return Err(invalid("a rectangle field width no shape uses"));
    }
    let mut bounds = [0i32; 4];
    for field in &mut bounds {
        *field = head
            .signed(width)
            .ok_or_else(|| invalid("a rectangle field past the end of the body"))?;
    }
    // The style arrays start on the byte boundary after the rectangle.
    let mut at = head.byte();
    // The fills: a count, then the styles. A cap has one solid style and a shape
    // that carries a cap and a label has two; a gradient or a bitmap fill is not
    // one this writer built.
    let fills = style_count(body, &mut at, "fill")?;
    if fills == 0 {
        return Err(invalid("a shape that declares no fill style"));
    }
    for _ in 0..fills {
        let style = *body
            .get(at)
            .ok_or_else(|| invalid("a fill style past the end of the body"))?;
        at += 1;
        if style != gfx::FILL_SOLID {
            return Err(invalid("a fill style that is not a solid colour"));
        }
        at = at
            .checked_add(4)
            .filter(|&end| end <= body.len())
            .ok_or_else(|| invalid("a fill colour past the end of the body"))?;
    }
    // The lines: a count, then the styles, which a label has none of.
    let lines = style_count(body, &mut at, "line")?;
    at = at
        .checked_add(lines.saturating_mul(6))
        .filter(|&end| end <= body.len())
        .ok_or_else(|| invalid("a line style past the end of the body"))?;
    let widths = *body
        .get(at)
        .ok_or_else(|| invalid("no field widths after the styles"))?;
    at += 1;
    let fill_bits = u32::from(widths >> 4);
    let line_bits = u32::from(widths & 0x0f);
    if fill_bits == 0 || fill_bits > 31 || line_bits > 31 {
        return Err(invalid("field widths no shape uses"));
    }
    let mut bits = RecordReader::new(body, at);
    let mut paths = 0usize;
    let mut edges = 0usize;
    let mut curves = 0usize;
    loop {
        let kind = bits
            .unsigned(1)
            .ok_or_else(|| invalid("a record past the end of the body"))?;
        if kind == 0 {
            // A non-edge record: five flags, and all five clear for the end.
            let mut flags = [0u32; 5];
            for flag in &mut flags {
                *flag = bits
                    .unsigned(1)
                    .ok_or_else(|| invalid("a record flag past the end of the body"))?;
            }
            if flags.iter().all(|&flag| flag == 0) {
                break;
            }
            let [new_styles, line_style, fill1, fill0, move_to] = flags;
            if new_styles == 1 {
                return Err(invalid("a new style array inside the records"));
            }
            if move_to == 1 {
                let move_bits = bits
                    .unsigned(5)
                    .ok_or_else(|| invalid("a move past the end of the body"))?;
                if !(1..=31).contains(&move_bits) {
                    return Err(invalid("a move width no shape uses"));
                }
                for _ in 0..2 {
                    bits.signed(move_bits)
                        .ok_or_else(|| invalid("a move past the end of the body"))?;
                }
                paths += 1;
            }
            for (flag, name) in [(fill0, "fill 0"), (fill1, "fill 1")] {
                if flag == 1 {
                    let index = bits
                        .unsigned(fill_bits)
                        .ok_or_else(|| invalid("a fill index past the end of the body"))?;
                    if index == 0 || usize::try_from(index).map_or(true, |index| index > fills) {
                        return Err(invalid(
                            "a place record naming a fill style it does not declare",
                        ));
                    }
                    let _ = name;
                }
            }
            if line_style == 1 {
                if line_bits == 0 {
                    return Err(invalid("a place record with no line style fields"));
                }
                let index = bits
                    .unsigned(line_bits)
                    .ok_or_else(|| invalid("a line index past the end of the body"))?;
                if usize::try_from(index).map_or(true, |index| index > lines) {
                    return Err(invalid(
                        "a place record naming a line style it does not declare",
                    ));
                }
            }
        } else {
            let straight = bits
                .unsigned(1)
                .ok_or_else(|| invalid("an edge past the end of the body"))?;
            let edge_bits = bits
                .unsigned(4)
                .ok_or_else(|| invalid("an edge width past the end of the body"))?
                + 2;
            if straight == 1 {
                if bits
                    .unsigned(1)
                    .ok_or_else(|| invalid("an edge flag past the end of the body"))?
                    == 1
                {
                    for _ in 0..2 {
                        bits.signed(edge_bits)
                            .ok_or_else(|| invalid("an edge delta past the end of the body"))?;
                    }
                } else {
                    bits.unsigned(1)
                        .ok_or_else(|| invalid("an edge flag past the end of the body"))?;
                    bits.signed(edge_bits)
                        .ok_or_else(|| invalid("an edge delta past the end of the body"))?;
                }
            } else {
                // A curve: the control point's two deltas, then the end's.
                for _ in 0..4 {
                    bits.signed(edge_bits)
                        .ok_or_else(|| invalid("a curve delta past the end of the body"))?;
                }
                curves += 1;
            }
            edges += 1;
        }
    }
    let bytes = bits.byte();
    if bytes != body.len() {
        return Err(invalid("bytes after the end of the shape records"));
    }
    Ok(ShapeCheck {
        id,
        bounds,
        fills,
        paths,
        edges,
        curves,
        bytes,
    })
}

/// The style count at `at`, in the byte form or the extended one, and where the
/// styles after it start. `kind` names the array in the error a short body gives.
fn style_count(body: &[u8], at: &mut usize, kind: &'static str) -> Result<usize, GfxError> {
    let count = *body.get(*at).ok_or_else(|| {
        invalid(match kind {
            "fill" => "no fill style count",
            _ => "no line style count",
        })
    })?;
    *at += 1;
    if count == u8::MAX {
        let field = body
            .get(*at..*at + 2)
            .ok_or_else(|| invalid("an extended style count past the end of the body"))?;
        *at += 2;
        return Ok(usize::from(u16::from_le_bytes([field[0], field[1]])));
    }
    Ok(usize::from(count))
}

/// The body of the sprite `id` with the console's own art taken out of the
/// cap's way: every placement deeper than the label's depth dropped, so that
/// nothing is drawn over the cap, and every placement at the label's depth or
/// nearer that clips the deeper depths made to stop clipping, so that the cap is
/// not masked to the console glyph's shape - a disc, on the sheet this was
/// written for.
///
/// Only the clip fields of a placement that masks the label's depth are touched:
/// a mask that stops short of it is left alone, since it masks nothing the label
/// draws. Every other tag is pushed as it came, so a sprite that neither places
/// deeper nor masks the label is returned byte for byte, and the only bytes a
/// labelling changes are the shapes it redraws.
fn trim_deeper(body: &[u8], id: u16, label: u16) -> Result<Vec<u8>, GfxError> {
    let frames = body
        .get(2..4)
        .map(|field| u16::from_le_bytes([field[0], field[1]]))
        .ok_or_else(|| invalid("a sprite too short to hold its frame count"))?;
    let timeline = gfx::sprite_timeline(body)?;
    let mut out = id.to_le_bytes().to_vec();
    out.extend_from_slice(&frames.to_le_bytes());
    let mut rewritten = false;
    for span in &timeline {
        let Some(tag_body) = body.get(span.body.clone()) else {
            continue;
        };
        let Some((_, depth, _)) = gfx::placement_of(span.code, tag_body) else {
            push_tag(&mut out, span.code, tag_body);
            continue;
        };
        if depth > LABEL_DEPTH {
            rewritten = true;
            continue;
        }
        // A placement that clips the label's depth masks whatever the label draws
        // there, which is the cap: its clip fields are dropped and everything else
        // kept. A clip that stops above the label's depth is not the cap's mask.
        let masks = depth < label
            && gfx::clip_depth_of(span.code, tag_body).is_some_and(|clip| clip >= label);
        // A record this writer cannot walk is a record it does not rewrite.
        if masks && let Some(unmasked) = gfx::without_clip_depth(span.code, tag_body) {
            rewritten = true;
            push_tag(&mut out, span.code, &unmasked);
            continue;
        }
        push_tag(&mut out, span.code, tag_body);
    }
    if !rewritten {
        return Ok(body.to_vec());
    }
    check_sprite(&out, body, id, label)?;
    Ok(out)
}

/// Whether the sprite `body` masks the label's depth: a placement at that depth
/// or nearer whose clip depth reaches it.
fn masks_label(body: &[u8], label: u16) -> bool {
    gfx::sprite_timeline(body).is_ok_and(|timeline| {
        timeline.iter().any(|span| {
            let tag_body = &body[span.body.clone()];
            gfx::placement_of(span.code, tag_body).is_some_and(|(_, depth, _)| {
                depth < label
                    && gfx::clip_depth_of(span.code, tag_body).is_some_and(|clip| clip >= label)
            })
        })
    })
}

/// The sprite `rewritten` read back the way a player reads it, against the one it
/// was made from: the same id, the same frame count, the same number of
/// placements, and no placement that clips the label's depth. `Err` - so nothing
/// is written - when any of them does not hold.
fn check_sprite(rewritten: &[u8], was: &[u8], id: u16, label: u16) -> Result<(), GfxError> {
    if rewritten.get(..2) != Some(&id.to_le_bytes()[..]) {
        return Err(invalid("a rewritten sprite under another id"));
    }
    if rewritten.get(2..4) != was.get(2..4) {
        return Err(invalid("a rewritten sprite with another frame count"));
    }
    let before = gfx::sprite_timeline(was)?;
    let after = gfx::sprite_timeline(rewritten)?;
    // The depths every placement of a timeline sits at, frame by frame.
    let depths = |timeline: &[gfx::TagSpan], body: &[u8]| -> Vec<u16> {
        timeline
            .iter()
            .filter_map(|span| {
                gfx::placement_of(span.code, &body[span.body.clone()]).map(|(_, depth, _)| depth)
            })
            .collect()
    };
    let had = depths(&before, was);
    let mut has = depths(&after, rewritten);
    // The rewrite drops the placements deeper than the label - they are drawn
    // over the cap - and it may drop nothing else: a sprite whose deeper art is
    // still there would draw it over the cap, and one whose placements at the
    // label's depth or nearer went missing would draw less than the console did.
    // That is the strict reading of "the same placements": the same ones at every
    // depth the label is fitted into, and none deeper.
    if has.iter().any(|depth| *depth > label) {
        return Err(invalid("a rewritten sprite that still places deeper than the label"));
    }
    let mut kept: Vec<u16> = had
        .iter()
        .copied()
        .filter(|depth| *depth <= label)
        .collect();
    kept.sort_unstable();
    has.sort_unstable();
    if kept != has {
        return Err(invalid("a rewritten sprite with placements missing"));
    }
    if masks_label(rewritten, label) {
        return Err(invalid("a rewritten sprite that still masks the label"));
    }
    Ok(())
}

/// written read the way a player reads it, with every cap and label shape checked:
/// the length field is the file's length, the tag walk reaches the end tag inside
/// it, and each shape the writer added or replaced reads back as one shape with a
/// fill and at least one path.
///
/// Err - so nothing is written - when any of them does not hold.
fn verify(written: &[u8], replacements: &[Replacement]) -> Result<(), GfxError> {
    let len =
        u32::try_from(written.len()).map_err(|_| invalid("a movie longer than a length field"))?;
    let declared = written
        .get(4..gfx::HEADER_BYTES)
        .map(|field| u32::from_le_bytes([field[0], field[1], field[2], field[3]]));
    if declared != Some(len) {
        return Err(invalid("the length field is not the file's length"));
    }
    let movie = parse_tags(written)?;
    for done in replacements {
        let mut wanted = vec![done.label];
        if done.cap != done.label {
            wanted.push(done.cap);
        }
        for character in wanted {
            let tag = movie
                .tags
                .iter()
                .find(|tag| tag.character() == Some(character))
                .ok_or_else(|| invalid("a label shape the movie does not hold"))?;
            if tag.code != gfx::DEFINE_SHAPE_3 {
                return Err(invalid("a label that is not a DefineShape3"));
            }
            let check = check_shape(&tag.body)?;
            if check.fills == 0 || check.paths == 0 || check.edges == 0 {
                return Err(invalid("a label shape with no fill, no path or no edge"));
            }
        }
    }
    let summary = gfx::summary(written)?;
    if !summary.complete || summary.walked != written.len() {
        return Err(invalid(
            "a tag that runs past the movie's end, or no end tag",
        ));
    }
    Ok(())
}

/// One icon a label was drawn for: what it replaced, and what it draws now.
#[derive(Clone, Debug, PartialEq)]
pub struct Replacement {
    /// The icon's number, as its class name spells it.
    pub icon: u32,
    /// The class the movie exports it under.
    pub class: String,
    /// The character the class names.
    pub character: u16,
    /// The tag that defined that character before the cap replaced it.
    pub was: u16,
    /// The character that draws the white cap.
    pub cap: u16,
    /// The character that draws the black outlines of the label.
    pub label: u16,
    /// Whether the cap and the label are characters added to the movie rather
    /// than the icon's own character drawn anew.
    pub added: bool,
    /// The box the label was fitted into, when the icon declared one.
    pub bounds: Option<[i32; 4]>,
    /// The box the label's own geometry occupies: what a debug line prints beside
    /// the box it was fitted to.
    pub drawn: [i32; 4],
    /// The label's text, as the switch gave it.
    pub text: String,
    /// The twips an em of the label was drawn at.
    pub scale: f64,
    /// How far the label was condensed across: one when it was drawn at the width
    /// its glyphs have, less when a word was squeezed into a single key's square.
    pub squeeze: f64,
    /// How many contours the label draws.
    pub contours: usize,
    /// How many points those contours are drawn through, their starts included.
    pub points: usize,
}

/// The box an icon occupies: a shape's own bounds, or, for a sprite, the union of the
/// bounds of the shapes it places. None when the movie gives none.
fn icon_bounds(glyph: &gfx::Glyph, characters: &[gfx::Character]) -> Option<[i32; 4]> {
    let own = characters
        .iter()
        .find(|character| character.id == glyph.character)?;
    if gfx::defines_shape(own.tag) {
        return own.bounds;
    }
    let mut union: Option<[i32; 4]> = None;
    for placed in &glyph.characters {
        let Some(child) = placed
            .character
            .and_then(|id| characters.iter().find(|character| character.id == id))
        else {
            continue;
        };
        let Some(bounds) = child.bounds else {
            continue;
        };
        union = Some(match union {
            None => bounds,
            Some(union) => [
                union[0].min(bounds[0]),
                union[1].max(bounds[1]),
                union[2].min(bounds[2]),
                union[3].max(bounds[3]),
            ],
        });
    }
    union
}

/// How labels are drawn: the outlines to fit, the size multiplier of the fit, and
/// whether a cap too wide for its icon is squeezed back into it.
pub struct LabelStyle<'a> {
    /// Where the outlines come from: the host's fonts, or a table of outlines.
    pub glyphs: &'a dyn GlyphProvider,
    /// The fitted em scale's multiplier: one for the reference's own fit, which
    /// fills the icon's box less its pads.
    pub em_scale: f64,
    /// Whether a cap wider than the icon's box shrinks, text and all, until it fits.
    /// Off by default: every key is drawn at one font size, so a word's key is wider
    /// than a letter's rather than smaller, and it may reach past the box
    /// (`MACBOX_PROMPTS_CAP_CLAMP` is what turns this on).
    pub clamp: bool,
}

impl<'a> LabelStyle<'a> {
    /// The reference's own fit.
    #[must_use]
    pub fn new(glyphs: &'a dyn GlyphProvider) -> Self {
        Self {
            glyphs,
            em_scale: 1.0,
            clamp: false,
        }
    }

    /// The same, with the fitted scale multiplied by em_scale.
    #[must_use]
    pub fn with_em_scale(glyphs: &'a dyn GlyphProvider, em_scale: f64) -> Self {
        Self {
            glyphs,
            em_scale,
            clamp: false,
        }
    }

    /// The same, squeezing a cap that is wider than its icon's box back into it -
    /// text, cap and all - instead of letting it reach past the box.
    #[must_use]
    pub fn with_clamp(self, clamp: bool) -> Self {
        Self { clamp, ..self }
    }
}

/// What a labelling would draw, and what it could not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// The icons it labels, in the order the labels give them.
    pub replacements: Vec<Replacement>,
    /// The characters a font had no glyph for, with the icon that asked for it.
    /// An icon with one of these is left exactly as it was.
    pub missing: Vec<(u32, char)>,
    /// Every character the fit used, with the box its outline occupies in ems and
    /// the advance its font gave: what a debug line prints, because an outline in
    /// other units shows up here first.
    pub glyphs: Vec<(char, [f64; 4], f64)>,
    /// The icons left exactly as they were, and why: a character no font has, an
    /// outline that is not a letter, or a fit this writer cannot place. A debug
    /// line prints it, so that a host whose fonts answer badly says so.
    pub skipped: Vec<(u32, &'static str)>,
    /// The characters this labelling blanked: the console's own background under
    /// each glyph, emptied so that the cap is not drawn inside a disc. A character
    /// more than one icon places appears once, and a character an icon does not
    /// place at all never does.
    pub blanked: BTreeSet<u16>,
    /// The icons whose cap reaches past the icon's box, with how many twips it
    /// reaches past on its wider side: a key is drawn at one font size for every
    /// label, so a word's key is wider than the box rather than smaller.
    pub over: Vec<(u32, i32)>,
}

/// The movie bytes with the icons labels names drawn as key caps and labels, and
/// what each replacement was.
///
/// An icon's class names a character; the cap and the label go where that character
/// is placed, in the box the icon declared, the label fitted into it the way the
/// reference fits it. An icon the movie does not export, one whose character it does
/// not define, one whose text has a character the font lacks, and a label that
/// draws nothing are skipped, and an icon named twice keeps its first label.
fn labelled(
    bytes: &[u8],
    labels: &[(u32, &str)],
    style: &LabelStyle<'_>,
) -> Result<(Movie, Plan), GfxError> {
    let mut movie = parse_tags(bytes)?;
    let glyphs = gfx::glyphs(bytes)?;
    let characters = gfx::characters(bytes)?;
    let mut plan = Plan::default();
    let mut outlines: HashMap<char, Glyph> = HashMap::new();
    for (icon, label) in labels {
        if plan.replacements.iter().any(|done| done.icon == *icon) {
            continue;
        }
        let Some(glyph) = glyphs
            .iter()
            .find(|glyph| icon_of(&glyph.name) == Some(*icon))
        else {
            continue;
        };
        let text: String = label.trim().chars().take(MAX_LABEL_CHARS).collect();
        if text.is_empty() {
            continue;
        }
        // Every character is asked for once, and an icon with one the font lacks,
        // or one it answers with something that is not a letter, is left exactly
        // as it was.
        //
        // Every character is drawn with this crate's own stroke font first: one
        // pen, one weight, so that every key cap's text looks like it came off the
        // same stencil, and no face has to have the character at all. The font is
        // only asked for a character that font has no glyph for, which by its
        // coverage is none in practice - the path is kept so that a host that
        // supplies its own outlines can still be used, and is dead for labels.
        let mut absent = None::<&'static str>;
        for character in text.chars() {
            if outlines.contains_key(&character) {
                continue;
            }
            let found =
                crate::vector_font::glyph(character).or_else(|| style.glyphs.glyph(character));
            match found {
                Some(found) if found.is_letter() => {
                    plan.glyphs.push((
                        character,
                        found.box_ems().unwrap_or_default(),
                        found.advance_ems,
                    ));
                    outlines.insert(character, found);
                }
                Some(_) => {
                    absent.get_or_insert("an outline that is not a letter");
                }
                None => {
                    absent.get_or_insert("a character the font lacks");
                    if !plan.missing.iter().any(|&(_, known)| known == character) {
                        plan.missing.push((*icon, character));
                    }
                }
            }
        }
        if let Some(reason) = absent {
            plan.skipped.push((*icon, reason));
            continue;
        }
        let bounds = icon_bounds(glyph, &characters).unwrap_or([0, CELL_TWIPS, 0, CELL_TWIPS]);
        let box_ = ordered(bounds);
        let box_twips = [
            f64::from(box_[0]),
            f64::from(box_[2]),
            f64::from(box_[1]),
            f64::from(box_[3]),
        ];
        // One factor for every label: a key prints a little under the slot's full
        // size.
        let fit_scale = 0.85;
        // A single key is a square and a word a wider one of the same height, so the
        // text is drawn at the size a single character takes - the size its height
        // alone allows - and every label of this icon is drawn at that same size: a
        // longer one is a wider key, never a smaller one.
        let single = text.chars().count() == 1;
        let mut em = style.em_scale * fit_scale;
        let Some(mut fitted) = label_fitted(&text, &outlines, box_twips, em, Fit::Height, 1.0)
        else {
            plan.skipped.push((*icon, "no fit in the icon's box"));
            continue;
        };
        // A word is condensed rather than allowed to grow its cap: the reference
        // keeps a single key's square and squeezes the letters into it, across and
        // not down, so that a word and a letter stand on one line. The squeeze
        // stops at SMALLEST_SQUEEZE, and only a word that is still too wide there
        // takes a cap wider than the square.
        let mut squeeze = 1.0;
        if !single
            && let Some(drawn) = paths_box(&fitted.0)
        {
            let height = (drawn[3] - drawn[2]).max(1);
            let room = f64::from((cap_side(height) - 2 * word_side(height)).max(1));
            let width = f64::from((drawn[1] - drawn[0]).max(1));
            let wanted = (room / width).clamp(SMALLEST_SQUEEZE, 1.0);
            if wanted < 1.0 {
                squeeze = wanted;
                if let Some(next) =
                    label_fitted(&text, &outlines, box_twips, em, Fit::Height, squeeze)
                {
                    fitted = next;
                }
            }
        }
        // The one thing that shrinks a cap: a run that asks for it, when its key is
        // too wide for the icon's box. Off by default, so every key keeps one size.
        if style.clamp {
            let room = f64::from(box_[1] - box_[0]).max(1.0);
            for _ in 0..4 {
                let Some(drawn) = paths_box(&fitted.0) else {
                    break;
                };
                let [left, _, right, _] = cap_box(drawn, single);
                let width = f64::from(right - left).max(1.0);
                if width <= room {
                    break;
                }
                em *= room / width;
                let Some(next) =
                    label_fitted(&text, &outlines, box_twips, em, Fit::Height, squeeze)
                else {
                    break;
                };
                fitted = next;
            }
        }
        let (outline, scale) = fitted;
        let Some(drawn) = paths_box(&outline) else {
            plan.skipped.push((*icon, "no geometry to draw"));
            continue;
        };
        // A label the fit cannot keep inside the box it was fitted to is one this
        // writer does not understand, and an icon is better left alone than drawn
        // as a sliver: two twips of slack is the rounding of the fit itself. Only a
        // run that squeezes its caps asks for that: every other one draws a word's key
        // past the box on purpose, at the one size a single key is drawn at.
        const FIT_SLACK: i32 = 2;
        if !scale.is_finite()
            || (style.clamp
                && (drawn[0] < box_[0] - FIT_SLACK
                    || drawn[1] > box_[1] + FIT_SLACK
                    || drawn[2] < box_[2] - FIT_SLACK
                    || drawn[3] > box_[3] + FIT_SLACK))
        {
            plan.skipped.push((*icon, "a fit outside the icon's box"));
            continue;
        }
        let was = characters
            .iter()
            .find(|character| character.id == glyph.character)
            .map_or(0, |character| character.tag);
        // The character to redraw, and the depth it is drawn at: the shape the sprite
        // places where the console drew its glyph - the label's depth - or the
        // shape the class names itself. Redrawing it rather than adding one keeps
        // the movie the size it was.
        //
        // An icon that places nothing at the label's depth - two placements and no
        // third, which the sheet this was written for has (icons 8 and 9) - names
        // its glyph at its deepest placement instead: that is the one drawn last,
        // and so the one the console aimed at the player. The cap goes there, and
        // everything shallower is blanked like any other icon's background. Without
        // this such an icon was left as it was, which is a prompt no label could
        // reach.
        let (shape_character, label_depth) = if gfx::defines_sprite(was) {
            match glyph
                .characters
                .iter()
                .filter(|placement| placement.depth == LABEL_DEPTH)
                .find_map(|placement| placement.character)
            {
                Some(character) => (character, LABEL_DEPTH),
                None => {
                    let deepest = glyph
                        .characters
                        .iter()
                        .filter(|placement| placement.change != gfx::Change::Remove)
                        .filter_map(|placement| {
                            placement.character.map(|character| (placement.depth, character))
                        })
                        .max_by_key(|(depth, _)| *depth);
                    match deepest {
                        Some((depth, character)) => (character, depth),
                        None => {
                            plan.skipped.push((*icon, "a sprite that places nothing"));
                            continue;
                        }
                    }
                }
            }
        } else {
            (glyph.character, LABEL_DEPTH)
        };
        // A shape a sprite places is one this writer redraws in place: it has to be
        // this icon's own, or another icon would be redrawn with it.
        if gfx::defines_sprite(was) {
            // The classes of the sheet name the same sprites more than once, so it
            // is the sprites that place the shape that are counted, not the classes.
            let mut owners: Vec<u16> = Vec::new();
            for owner in &glyphs {
                let places = owner.characters.iter().any(|placement| {
                    placement.change == gfx::Change::Place
                        && placement.character == Some(shape_character)
                });
                if places && !owners.contains(&owner.character) {
                    owners.push(owner.character);
                }
            }
            if owners != [glyph.character] {
                plan.skipped.push((*icon, "a shape another icon places"));
                continue;
            }
        }
        // One shape holds both: the white cap first, the black outlines over it.
        // The cap can be dropped (the icon's own background then shows through),
        // which is far cheaper in the archive: the page's slot is only 9,644 B.
        let no_cap = std::env::var("MACBOX_PROMPTS_MOVIE_NO_CAP").is_ok_and(|v| v == "1");
        // One key: a square for a single character, a wider one of the same height for
        // a word - the text's own ink box padded by a share of its height on every
        // side - with its corners rounded off by a share of the shorter side. A key
        // wider than its icon's box is reported, and only a run that asks for it is
        // squeezed back inside.
        let key = cap_box(drawn, single);
        let key = if style.clamp {
            clamped_to(key, box_)
        } else {
            key
        };
        // What a key that nothing squeezed reaches past its icon's box: a run that
        // squeezes its caps reports none, and one that does not says how many twips
        // each of its keys needs.
        let past = overhang(key, box_);
        if past > 0 {
            plan.over.push((*icon, past));
        }
        let cap = rounded_rect_path(key, CAP_CORNER_RATIO);
        let mut everything = Vec::with_capacity(outline.len() + 1);
        if !no_cap {
            everything.push(cap.clone());
        }
        everything.extend(outline.iter().cloned());
        let Some(all) = paths_box(&everything) else {
            plan.skipped.push((*icon, "no geometry to draw"));
            continue;
        };
        let contours = outline.len();
        let points = outline
            .iter()
            .map(|path| path.segments.len() + 1)
            .sum::<usize>();
        let body = shape_body_of(
            0,
            all,
            &if no_cap {
                vec![Fill {
                    colour: GLYPH_COLOUR,
                    paths: outline,
                }]
            } else {
                vec![
                    Fill {
                        colour: CAP_COLOUR,
                        paths: vec![cap],
                    },
                    Fill {
                        colour: GLYPH_COLOUR,
                        paths: outline,
                    },
                ]
            },
        );
        // Read the way a player reads it before it goes near the movie, and a body
        // that does not read back is not written. A body this writer built and
        // cannot read is this icon's fault and no other's, so it leaves the icon
        // as it was rather than abandoning the movie: the reason is recorded and
        // the rest of the table is drawn.
        let check = match check_shape(&body) {
            Ok(check) => check,
            Err(_) => {
                plan.skipped.push((*icon, "a cap this writer cannot read back"));
                continue;
            }
        };
        if check.fills != 2 || check.paths == 0 || check.edges == 0 {
            plan.skipped.push((*icon, "a shape with no ink"));
            continue;
        }
        // The sprite's own timeline is rewritten before anything is written: an
        // icon whose sprite this writer cannot take the deeper art out of is left
        // exactly as it was - one icon, never the whole movie. The rewrite only
        // reads, so an icon it refuses is untouched here.
        let trimmed = if gfx::defines_sprite(was) {
            let Some(tag) = movie
                .tags
                .iter()
                .find(|tag| tag.character() == Some(glyph.character))
            else {
                plan.skipped.push((*icon, "no sprite to trim"));
                continue;
            };
            match trim_deeper(&tag.body, glyph.character, label_depth) {
                Ok(body) => Some(body),
                Err(_) => {
                    plan.skipped.push((*icon, "a sprite this writer cannot trim"));
                    continue;
                }
            }
        } else {
            None
        };
        if !replace_character_shape(&mut movie, shape_character, body) {
            plan.skipped.push((*icon, "no shape to redraw"));
            continue;
        }
        // Only the cap and its text are to be drawn: the console's own art under the
        // glyph - the white disc the glyph sat on and the ring around it, at the
        // depths below the label's - is blanked, a DefineShape3 with one transparent
        // fill and a path of no area, while the placements that draw them stay, so
        // the sprite keeps its tag list and its frame count. A character several
        // icons place is blanked once, and the set of them is what the plan reports.
        if gfx::defines_sprite(was) {
            let mut backgrounds: Vec<u16> = Vec::new();
            for placement in &glyph.characters {
                let Some(character) = placement.character else {
                    continue;
                };
                if placement.depth < label_depth
                    && character != shape_character
                    && !backgrounds.contains(&character)
                {
                    backgrounds.push(character);
                }
            }
            for character in backgrounds {
                if plan.blanked.contains(&character) {
                    continue;
                }
                if replace_character_shape(&mut movie, character, blank_shape()) {
                    plan.blanked.insert(character);
                }
            }
        }
        // Nothing deeper may be drawn over the cap: the timeline the icon was
        // checked against above is the one its sprite gets, and every placement at
        // the label's depth or nearer stays as it was.
        if let Some(body) = trimmed
            && let Some(tag) = movie
                .tags
                .iter_mut()
                .find(|tag| tag.character() == Some(glyph.character))
        {
            tag.body = body;
        }
        plan.replacements.push(Replacement {
            icon: *icon,
            class: glyph.name.clone(),
            character: glyph.character,
            was,
            cap: shape_character,
            label: shape_character,
            added: false,
            bounds: Some(bounds),
            drawn,
            text,
            scale,
            squeeze,
            contours,
            points,
        });
    }
    Ok((movie, plan))
}

/// bytes with the icons labels names drawn as key caps and labels instead of
/// whatever glyph the movie had: (icon, text) pairs, the icon the number its class
/// name spells, and the outlines to fit.
///
/// The result is the movie reserialised: its header's length field rewritten, every
/// other tag byte for byte as it was. An icon the movie does not export is not an
/// error; it is simply not labelled.
pub fn label_movie(
    bytes: &[u8],
    labels: &[(u32, &str)],
    style: &LabelStyle<'_>,
) -> Result<Vec<u8>, GfxError> {
    let (movie, plan) = labelled(bytes, labels, style)?;
    let written = reserialise(&movie);
    // Nothing leaves here that a player would not read: every shape this writer
    // built is checked, and so is the movie around them.
    verify(&written, &plan.replacements)?;
    Ok(written)
}

/// What [label_movie] would replace, without writing anything: one entry per icon
/// it labels, in the order labels gives them, and the characters it had no glyph
/// for.
pub fn label_plan(
    bytes: &[u8],
    labels: &[(u32, &str)],
    style: &LabelStyle<'_>,
) -> Result<Plan, GfxError> {
    Ok(labelled(bytes, labels, style)?.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font_gdi::{Contour, Edge as GlyphEdge, Glyphs};

    /// The bytes of a frame rectangle whose four fields are 15 bits each and zero:
    /// the width most of the tests' movies use.
    const RECT: [u8; 9] = [0x78, 0, 0, 0, 0, 0, 0, 0, 0];

    /// A movie whose tags are tags under the signature signature, one frame at
    /// 24 fps over a zeroed frame rectangle, its header giving its own length.
    fn movie_with(signature: &[u8; 3], version: u8, tags: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut out = signature.to_vec();
        out.push(version);
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&RECT);
        out.extend_from_slice(&0x1800u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        for (code, body) in tags {
            push_tag(&mut out, *code, body);
        }
        let len = u32::try_from(out.len()).unwrap();
        out[4..8].copy_from_slice(&len.to_le_bytes());
        out
    }

    /// The same movie under a GFx signature: the sheet's own.
    fn movie(tags: &[(u16, Vec<u8>)]) -> Vec<u8> {
        movie_with(b"GFX", 0x2a, tags)
    }

    /// A DefineSprite body: one placement per child at depths from one, then a
    /// frame and the end tag.
    fn sprite(id: u16, children: &[u16]) -> Vec<u8> {
        let mut body = id.to_le_bytes().to_vec();
        body.extend_from_slice(&1u16.to_le_bytes());
        for (at, child) in children.iter().enumerate() {
            let depth = u16::try_from(at + 1).unwrap();
            let mut place = vec![gfx::PLACE_NAMES_CHARACTER];
            place.extend_from_slice(&depth.to_le_bytes());
            place.extend_from_slice(&child.to_le_bytes());
            push_tag(&mut body, gfx::PLACE_OBJECT_2, &place);
        }
        push_tag(&mut body, gfx::SHOW_FRAME, &[]);
        push_tag(&mut body, gfx::END, &[]);
        body
    }

    /// A name table of the classes entries give: a count, then a character id and
    /// a NUL-terminated name each.
    fn class_table(entries: &[(u16, &str)]) -> Vec<u8> {
        let mut table = u16::try_from(entries.len()).unwrap().to_le_bytes().to_vec();
        for (id, name) in entries {
            table.extend_from_slice(&id.to_le_bytes());
            table.extend_from_slice(name.as_bytes());
            table.push(0);
        }
        table
    }

    /// A sheet of button prompts the way a title exports them: icon 30 a shape, icon
    /// 31 a sprite over a ring, a background and a glyph (depths 1, 2 and 3), icon 32
    /// a shape nothing asks for, and a tag this module does not know at all.
    fn sheet() -> Vec<u8> {
        let mut glyph = 3u16.to_le_bytes().to_vec();
        glyph.extend_from_slice(&1u16.to_le_bytes());
        for (depth, child) in [(1u16, 7u16), (2, 8), (3, 9)] {
            let mut place = vec![gfx::PLACE_NAMES_CHARACTER];
            place.extend_from_slice(&depth.to_le_bytes());
            place.extend_from_slice(&child.to_le_bytes());
            push_tag(&mut glyph, gfx::PLACE_OBJECT_2, &place);
        }
        push_tag(&mut glyph, gfx::SHOW_FRAME, &[]);
        push_tag(&mut glyph, gfx::END, &[]);
        movie(&[
            (
                gfx::DEFINE_SHAPE_3,
                shape_body(5, [0, 1280, 0, 1280], [255, 0, 0, 255], &[]),
            ),
            (
                gfx::DEFINE_SHAPE_3,
                shape_body(7, [30, 1250, 30, 1250], [255, 0, 0, 255], &[]),
            ),
            (
                gfx::DEFINE_SHAPE_3,
                shape_body(8, [0, 1280, 0, 1280], [255, 0, 0, 255], &[]),
            ),
            (
                gfx::DEFINE_SHAPE_3,
                shape_body(9, [394, 885, 384, 897], [0, 0, 0, 255], &[]),
            ),
            (gfx::DEFINE_SPRITE, glyph),
            (
                gfx::DEFINE_SHAPE_3,
                shape_body(11, [100, 400, 100, 400], [255, 0, 0, 255], &[]),
            ),
            (
                76,
                class_table(&[
                    (5, "sheet.input_icons.Main_Button_30"),
                    (3, "sheet.input_icons.Main_Button_31"),
                    (11, "sheet.input_icons.Main_Button_32"),
                ]),
            ),
            (1000, vec![0x4d, 0x45, 0x54, 0x41, 1, 2, 3, 4, 5, 6, 7, 8]),
            (gfx::END, Vec::new()),
        ])
    }

    /// How many tags of each code a movie holds: the sheet's own count of what it
    /// contains, at its top level.
    fn histogram(movie: &Movie) -> std::collections::BTreeMap<u16, usize> {
        let mut counts = std::collections::BTreeMap::new();
        for tag in &movie.tags {
            *counts.entry(tag.code).or_insert(0) += 1;
        }
        counts
    }

    /// One outline, a square of width by height ems on the baseline, with the
    /// advance the pen moves by.
    fn square(width: f64, height: f64, advance: f64) -> Glyph {
        Glyph {
            contours: vec![Contour {
                start: [0.0, 0.0],
                edges: vec![
                    GlyphEdge::Line([width, 0.0]),
                    GlyphEdge::Line([width, height]),
                    GlyphEdge::Line([0.0, height]),
                    GlyphEdge::Line([0.0, 0.0]),
                ],
            }],
            advance_ems: advance,
        }
    }

    /// Two square outlines, one taller than the other: the fake provider the fit is
    /// measured against, so that no host font is needed to test it.
    fn two_squares() -> Glyphs {
        let mut glyphs = Glyphs::new();
        glyphs.insert('A', square(0.6, 0.7, 0.7));
        glyphs.insert('B', square(0.4, 0.5, 0.55));
        glyphs
    }

    /// A square outline for every letter and digit, upper and lower case, so a
    /// label of any word reads back: the fake provider the movie tests are labelled
    /// with.
    fn letters() -> Glyphs {
        let mut glyphs = Glyphs::new();
        for character in ('A'..='Z')
            .chain('a'..='z')
            .chain('0'..='9')
            .chain(['?', ' '])
        {
            glyphs.insert(character, square(0.55, 0.7, 0.62));
        }
        glyphs
    }

    /// The style the tests label with: the fake font's outlines at the reference's
    /// own size.
    fn style(glyphs: &Glyphs) -> LabelStyle<'_> {
        LabelStyle::new(glyphs)
    }

    /// The outlines of every character of text, as the fit itself reads them.
    fn outlines(text: &str, glyphs: &Glyphs) -> HashMap<char, Glyph> {
        let mut map = HashMap::new();
        for character in text.chars() {
            if let Some(glyph) = glyphs.glyph(character) {
                map.insert(character, glyph);
            }
        }
        map
    }

    /// A bit reader for a shape's records: fields MSB first, with no alignment
    /// between them.
    struct BitReader<'a> {
        bytes: &'a [u8],
        bit: usize,
    }

    impl<'a> BitReader<'a> {
        fn new(bytes: &'a [u8]) -> Self {
            Self { bytes, bit: 0 }
        }

        fn unsigned(&mut self, bits: u32) -> u32 {
            let mut value = 0;
            for _ in 0..bits {
                let byte = *self.bytes.get(self.bit / 8).expect("a bit inside the body");
                let bit = (byte >> (7 - self.bit % 8)) & 1;
                value = (value << 1) | u32::from(bit);
                self.bit += 1;
            }
            value
        }

        fn signed(&mut self, bits: u32) -> i32 {
            if bits == 0 {
                return 0;
            }
            let value = self.unsigned(bits);
            let shift = 32 - bits;
            ((value << shift) as i32) >> shift
        }

        /// How many bytes the bits read so far occupy, the last one rounded up.
        fn byte(&self) -> usize {
            self.bit.div_ceil(8)
        }
    }

    /// A DefineShape3 body read back the way a player reads one.
    struct Decoded {
        id: u16,
        bounds: [i32; 4],
        fills: Vec<[u8; 4]>,
        fill_bits: u32,
        line_bits: u32,
        paths: Vec<Path>,
        curves: usize,
    }

    /// A DefineShape3 body read back the way a player reads one: the character's
    /// id, its bounds, its solid fill colours, the widths the record fields take,
    /// and the paths its records draw, curves and all. The records have to end
    /// exactly where the body does, the outside fill (style 1) has to stay clear,
    /// and every fill index has to name a style the shape declares.
    fn decode(body: &[u8]) -> Decoded {
        let id = u16::from_le_bytes([body[0], body[1]]);
        let mut head = BitReader::new(&body[2..]);
        let width = head.unsigned(5);
        let bounds = [
            head.signed(width),
            head.signed(width),
            head.signed(width),
            head.signed(width),
        ];
        let mut at = 2 + head.byte();
        let count = usize::from(body[at]);
        at += 1;
        let mut fills = Vec::new();
        for _ in 0..count {
            assert_eq!(body[at], gfx::FILL_SOLID, "a solid fill");
            at += 1;
            fills.push([body[at], body[at + 1], body[at + 2], body[at + 3]]);
            at += 4;
        }
        assert_eq!(body[at], 0, "no line styles");
        at += 1;
        let fill_bits = u32::from(body[at] >> 4);
        let line_bits = u32::from(body[at] & 0x0f);
        at += 1;
        assert!(fill_bits > 0, "a fill index has to have a width");
        let mut bits = BitReader::new(&body[at..]);
        let mut paths: Vec<Path> = Vec::new();
        let mut open: Option<Path> = None;
        let mut cursor = Point { x: 0, y: 0 };
        let mut curves = 0;
        loop {
            if bits.unsigned(1) == 0 {
                // A non-edge record: five flags, all zero for the end of the shape.
                let mut flags = [0u32; 5];
                for flag in &mut flags {
                    *flag = bits.unsigned(1);
                }
                if flags.iter().all(|flag| *flag == 0) {
                    break;
                }
                let [new_styles, line_style, fill1, fill0, move_to] = flags;
                assert_eq!(new_styles, 0, "no new styles");
                assert_eq!(fill1, 0, "the outside fill is not used");
                // A record's fields come in the order a player reads them: the move,
                // then the fill styles, then the line style.
                if move_to == 1 {
                    let width = bits.unsigned(5);
                    cursor = Point {
                        x: bits.signed(width),
                        y: bits.signed(width),
                    };
                    if let Some(path) = open.take() {
                        paths.push(path);
                    }
                    open = Some(Path {
                        start: cursor,
                        segments: Vec::new(),
                    });
                }
                if fill0 == 1 {
                    let index = bits.unsigned(fill_bits);
                    assert!(index >= 1, "a place record sets a fill style");
                    assert!(
                        usize::try_from(index).unwrap() <= fills.len(),
                        "a fill index the shape declares"
                    );
                }
                if line_style == 1 {
                    assert_eq!(line_bits, 0, "no line styles are declared");
                }
            } else {
                let straight = bits.unsigned(1);
                let width = bits.unsigned(4) + 2;
                let path = open.as_mut().expect("an edge inside a path");
                if straight == 1 {
                    if bits.unsigned(1) == 1 {
                        let dx = bits.signed(width);
                        let dy = bits.signed(width);
                        cursor = Point {
                            x: cursor.x + dx,
                            y: cursor.y + dy,
                        };
                    } else {
                        let vertical = bits.unsigned(1);
                        let delta = bits.signed(width);
                        if vertical == 1 {
                            cursor.y += delta;
                        } else {
                            cursor.x += delta;
                        }
                    }
                    path.segments.push(Segment::Line(cursor));
                } else {
                    let control = Point {
                        x: cursor.x + bits.signed(width),
                        y: cursor.y + bits.signed(width),
                    };
                    let to = Point {
                        x: control.x + bits.signed(width),
                        y: control.y + bits.signed(width),
                    };
                    cursor = to;
                    path.segments.push(Segment::Curve { control, to });
                    curves += 1;
                }
            }
        }
        if let Some(path) = open.take() {
            paths.push(path);
        }
        assert_eq!(
            at + bits.byte(),
            body.len(),
            "the records end with the body"
        );
        Decoded {
            id,
            bounds,
            fills,
            fill_bits,
            line_bits,
            paths,
            curves,
        }
    }

    /// Every path of a body ends where it starts, and its points stay inside the
    /// box it declares.
    fn assert_closed_inside(paths: &[Path], bounds: [i32; 4]) {
        for path in paths {
            let last = path.segments.last().expect("a path with an edge");
            let end = match *last {
                Segment::Line(to) => to,
                Segment::Curve { to, .. } => to,
            };
            assert_eq!(end, path.start, "a contour closed back to its start");
            for point in path.points() {
                assert!(
                    point.x >= bounds[0]
                        && point.x <= bounds[1]
                        && point.y >= bounds[2]
                        && point.y <= bounds[3],
                    "{point:?} outside {bounds:?}"
                );
            }
        }
    }

    #[test]
    fn a_movie_round_trips_tag_for_tag() {
        for sheet in [sheet(), movie(&[(gfx::END, Vec::new())])] {
            let parsed = parse_tags(&sheet).unwrap();
            assert_eq!(&parsed.header[..3], &b"GFX"[..]);
            assert_eq!(parsed.header[3], 0x2a);
            assert_eq!(parsed.preamble.len(), RECT.len() + 4);
            assert!(parsed.trailer.is_empty());
            // The same bytes come back: every tag's header, every body, and the
            // length the header gives.
            assert_eq!(reserialise(&parsed), sheet, "byte for byte");
            let again = parse_tags(&reserialise(&parsed)).unwrap();
            assert_eq!(again, parsed);
            assert_eq!(histogram(&again), histogram(&parsed));
        }
        // A tag this module does not know is kept as it is, body and all, and its
        // value is not interpreted.
        let parsed = parse_tags(&sheet()).unwrap();
        let unknown = parsed
            .tags
            .iter()
            .find(|tag| tag.code == 1000)
            .expect("the unknown tag");
        assert_eq!(unknown.body.len(), 12);
        assert_eq!(unknown.character(), None);
        // Both lengths of tag header round-trip: a body of 62 bytes fits the short
        // form, one of 63 needs the long form.
        for len in [0usize, 1, 62, 63, 64, 1000] {
            let tags = vec![(61, vec![0xa5; len]), (gfx::END, Vec::new())];
            let sheet = movie(&tags);
            let parsed = parse_tags(&sheet).unwrap();
            assert_eq!(parsed.tags[0].body.len(), len);
            assert_eq!(reserialise(&parsed), sheet, "a body of {len} bytes");
        }
        // The signature and the version are the movie's own: a GFx sheet stays one.
        let sheet = movie_with(b"FWS", 9, &[(gfx::END, Vec::new())]);
        assert_eq!(reserialise(&parse_tags(&sheet).unwrap()), sheet);
    }

    #[test]
    fn bytes_after_the_end_tag_are_kept_and_counted() {
        let mut trailed = sheet();
        let movie_len = trailed.len();
        trailed.extend_from_slice(&[0xaa, 0xbb]);
        let parsed = parse_tags(&trailed).unwrap();
        assert_eq!(parsed.trailer, vec![0xaa, 0xbb]);
        let written = reserialise(&parsed);
        assert_eq!(&written[8..], &trailed[8..], "the tags and the tail");
        assert_eq!(
            u32::from_le_bytes([written[4], written[5], written[6], written[7]]) as usize,
            trailed.len(),
            "the length field counts the tail"
        );
        assert_eq!(written.len(), movie_len + 2);
        // And the round trip of the written movie is itself.
        assert_eq!(reserialise(&parse_tags(&written).unwrap()), written);
    }

    #[test]
    fn a_replaced_character_rewrites_the_length_field_and_nothing_else() {
        let sheet = sheet();
        let before = parse_tags(&sheet).unwrap();
        let mut after = before.clone();
        let body = cap_shape([0, 1280, 0, 1280]);
        assert!(replace_character_shape(&mut after, 3, body.clone()));
        // A character the movie does not define is not replaced, and a body too
        // short to hold an id is not one.
        assert!(!replace_character_shape(&mut after, 4242, body.clone()));
        assert!(!replace_character_shape(&mut after, 3, Vec::new()));
        assert!(!replace_character_shape(&mut after, 3, vec![0]));
        assert_eq!(after.tags.len(), before.tags.len());

        let written = reserialise(&after);
        let len = u32::try_from(written.len()).unwrap();
        assert_eq!(&written[4..8], &len.to_le_bytes());
        assert_eq!(&written[..4], &sheet[..4], "the signature and the version");
        let head = gfx::HEADER_BYTES + before.preamble.len();
        assert_eq!(&written[8..head], &sheet[8..head], "the frames' fields");
        let reread = parse_tags(&written).unwrap();
        assert_eq!(reread.tags.len(), before.tags.len());
        // Exactly one tag changed, and it is the sprite one of the classes names:
        // the tag is a shape now, with the id stamped into its body.
        let changed: Vec<usize> = before
            .tags
            .iter()
            .zip(&reread.tags)
            .enumerate()
            .filter(|(_, (was, is))| was != is)
            .map(|(at, _)| at)
            .collect();
        assert_eq!(changed.len(), 1, "{changed:?}");
        let tag = &reread.tags[changed[0]];
        assert_eq!(before.tags[changed[0]].code, gfx::DEFINE_SPRITE);
        assert_eq!(tag.code, gfx::DEFINE_SHAPE_3);
        assert_eq!(tag.character(), Some(3));
        let summary = gfx::summary(&written).unwrap();
        assert!(summary.complete);
        assert_eq!(summary.walked, written.len());
        assert_eq!(summary.declared_length, Some(len));
    }

    #[test]
    fn a_cap_shape_is_the_shape_the_sheet_itself_writes() {
        // The idiom the sheet's own shapes use: solid fill styles, fill style 0 set,
        // the outside fill clear, two bits for a fill index and none for a line
        // index, and the bounds the geometry occupies.
        let body = cap_shape([0, 1280, 0, 1280]);
        let Decoded {
            id,
            bounds,
            fills,
            fill_bits,
            line_bits,
            paths,
            curves,
        } = decode(&body);
        assert_eq!(id, 0, "the id is the caller's to stamp");
        assert_eq!(fill_bits, 2, "the width the sheet's own shapes declare");
        assert_eq!(line_bits, 0);
        assert_eq!(fills, vec![[255, 255, 255, 255]], "one white fill");
        assert_eq!(paths.len(), 1, "one key");
        assert_eq!(curves, 4, "four rounded corners");
        assert_eq!(
            paths[0].segments.len(),
            8,
            "four sides and the four corners between them"
        );
        assert_eq!(
            bounds,
            paths_box(&paths).expect("the geometry's box"),
            "the bounds are the geometry, not the space around it"
        );
        // The cap keeps the reference's margins, so the geometry is the cell's box
        // less fifty twips on every side.
        assert_eq!(bounds, [50, 1230, 50, 1230]);
        assert_closed_inside(&paths, bounds);
        // The same body read by the strict check a player's reader makes.
        let check = check_shape(&body).unwrap();
        assert_eq!(check.id, 0);
        assert_eq!(check.fills, 1);
        assert_eq!(check.paths, 1);
        assert_eq!(check.edges, 8, "four sides and four corners");
        assert_eq!(check.curves, 4);
        assert_eq!(check.bytes, body.len());
        assert_eq!(check.bounds, bounds);

        // The parser reads it as a DefineShape3 with that box and one fill, and the
        // recolour walks the fill array and rewrites those four bytes alone.
        let mut stamped = body.clone();
        stamped[..2].copy_from_slice(&77u16.to_le_bytes());
        let written = movie(&[(gfx::DEFINE_SHAPE_3, stamped), (gfx::END, Vec::new())]);
        let summary = gfx::summary(&written).unwrap();
        assert!(summary.complete);
        assert_eq!(summary.tags.get(&gfx::DEFINE_SHAPE_3), Some(&1));
        let characters = gfx::characters(&written).unwrap();
        assert_eq!(characters.len(), 1);
        assert_eq!(characters[0].id, 77);
        assert_eq!(characters[0].bounds, Some(bounds));
        let mut recoloured = written.clone();
        assert_eq!(
            gfx::recolor_fills(&mut recoloured, [1, 2, 3], 4),
            Ok(1),
            "one fill colour"
        );
        assert!(gfx::summary(&recoloured).unwrap().complete);
    }

    #[test]
    fn a_cap_fitted_to_a_smaller_icon_stays_inside_it() {
        for icon in [[0, 200, 0, 200], [-1, 1280, -1, 1280], [100, 400, 100, 400]] {
            let body = cap_shape(icon);
            let Decoded {
                bounds, paths, ..
            } = decode(&body);
            let ordered = ordered(icon);
            assert!(
                bounds[0] >= ordered[0]
                    && bounds[1] <= ordered[1]
                    && bounds[2] >= ordered[2]
                    && bounds[3] <= ordered[3],
                "{icon:?}: {bounds:?}"
            );
            assert_closed_inside(&paths, bounds);
            assert_eq!(check_shape(&body).unwrap().paths, 1, "{icon:?}");
        }
        // The cap's own contour is closed, and its corners are curves that stay
        // inside the cell.
        let cell = cap();
        let last = cell.segments.last().expect("an edge");
        assert_eq!(
            match *last {
                Segment::Line(to) => to,
                Segment::Curve { to, .. } => to,
            },
            cell.start,
            "the cap closes on its start"
        );
        assert_closed_inside(std::slice::from_ref(&cell), [0, CELL_TWIPS, 0, CELL_TWIPS]);
    }

    #[test]
    fn the_fit_places_contours_inside_the_padded_box_and_centres_them() {
        let fonts = two_squares();
        let glyphs = outlines("AB", &fonts);
        // A thousand-twip box: the pads are 140 across (14% of the width, less than
        // 18% of the height) and 160 down, so the room is 720 by 680.
        let box_ = [0.0, 0.0, 1000.0, 1000.0];
        let (paths, scale) = label_fitted("AB", &glyphs, box_, 1.0, Fit::Both, 1.0).expect("a fit");
        assert_eq!(paths.len(), 2, "one contour per character");
        assert_closed_inside(&paths, ordered([0, 1000, 0, 1000]));
        let drawn = paths_box(&paths).expect("the label's box");
        // The two glyphs together are 1.1 ems wide (0.6, the advance of 0.7 and
        // another 0.4) against 0.7 tall, so it is the width that holds the fit: 720
        // twips of room is 1.1 ems, and an em is 720 / 1.1 twips.
        assert!((scale - 720.0 / 1.1).abs() < 0.001, "{scale}");
        // A point is snapped to the grid, so the room is filled to within one.
        assert!(
            (drawn[1] - drawn[0] - 720).abs() <= LABEL_QUANTUM_TWIPS,
            "the room's width, filled: {}",
            drawn[1] - drawn[0]
        );
        // A point may be snapped a grid's worth.
        const GRID: i32 = LABEL_QUANTUM_TWIPS;
        assert!(
            (drawn[3] - drawn[2] - 458).abs() <= GRID,
            "0.7 em of the same scale: {}",
            drawn[3] - drawn[2]
        );
        // Inside the padded box: no point nearer an edge than the pads.
        assert!(drawn[0] >= 140 - GRID, "{drawn:?}");
        assert!(drawn[1] <= 860 + GRID, "{drawn:?}");
        assert!(drawn[2] >= 160 - GRID, "{drawn:?}");
        assert!(drawn[3] <= 840 + GRID, "{drawn:?}");
        // Centred: the label's own middles are the box's middles, to a twip.
        let (cx, cy) = ((drawn[0] + drawn[1]) / 2, (drawn[2] + drawn[3]) / 2);
        // A point is snapped to the label's grid of eight twips, so the middle of a
        // contour can sit half a grid off the box's middle.
        assert!((cx - 500).abs() <= 8, "{cx}");
        assert!((cy - 500).abs() <= 8, "{cy}");
        // The pen advances the glyphs in order: the second starts right of the
        // first, and no further than the first's advance.
        let first = paths_box(&paths[..1]).expect("the first glyph");
        let second = paths_box(&paths[1..]).expect("the second glyph");
        assert!(second[0] > first[1], "{first:?} {second:?}");
        assert!(
            f64::from(second[0] - first[1]) <= 0.7 * scale + 1.0,
            "the advance is what separates them"
        );
        // An em scale of a half draws the same label at half the size.
        let (small, half) = label_fitted("AB", &glyphs, box_, 0.5, Fit::Both, 1.0).expect("a fit");
        assert!((half - scale / 2.0).abs() < 0.001);
        let small = paths_box(&small).expect("the smaller label's box");
        assert!((small[1] - small[0] - 360).abs() <= 16, "half the room's width");
        assert!(
            (small[3] - small[2] - 229).abs() <= 8,
            "half the label's height: {:?}",
            small[3] - small[2]
        );
        // A box with no room, and a text whose glyphs are not there, are no fit.
        assert!(label_fitted("AB", &glyphs, [0.0, 0.0, 0.0, 0.0], 1.0, Fit::Both, 1.0).is_none());
        assert!(label_fitted("C", &glyphs, box_, 1.0, Fit::Both, 1.0).is_none());
        assert!(label_fitted("", &glyphs, box_, 1.0, Fit::Both, 1.0).is_none());
    }

    #[test]
    fn a_body_no_player_could_read_is_refused() {
        let good = cap_shape([0, 1280, 0, 1280]);
        assert!(check_shape(&good).is_ok());
        // A byte after the end of the shape records.
        let mut slack = good.clone();
        slack.push(0);
        assert!(matches!(check_shape(&slack), Err(GfxError::Invalid { .. })));
        // A body that stops inside its records.
        let cut = &good[..good.len() - 2];
        assert!(check_shape(cut).is_err());
        // An empty body, and one too short to hold an id.
        assert!(check_shape(&[]).is_err());
        assert!(check_shape(&good[..1]).is_err());
        // No fill style at all: the count byte is zero.
        let mut no_fill = good.clone();
        let at = 2 + rect_fields(check_shape(&good).unwrap().bounds).len();
        no_fill[at] = 0;
        assert!(check_shape(&no_fill).is_err());
        // A fill style that is not a solid colour.
        let mut gradient = good.clone();
        gradient[at + 1] = 0x10;
        assert!(check_shape(&gradient).is_err());
        // A fill index the shape does not declare, and a curve that stops inside its
        // own deltas: both written by hand, which is easier to read than bit surgery
        // on the cap.
        let records_at = at + 1 + 1 + 4 + 1 + 1;
        let head = |bits: &mut RecordBits| {
            bits.push(0, 1);
            bits.push(0, 1);
            bits.push(0, 1);
            bits.push(0, 1);
            bits.push(1, 1);
            bits.push(1, 1);
            let width = signed_width(0).max(signed_width(0));
            bits.push(width, 5);
            bits.push_signed(0, width);
            bits.push_signed(0, width);
        };
        let mut bad_index = good.clone();
        let mut bits = RecordBits::new();
        head(&mut bits);
        bits.push(3, NUM_FILL_BITS);
        edge(&mut bits, 40, 0);
        bits.push(0, 6);
        bad_index.truncate(records_at);
        bad_index.extend_from_slice(&bits.finish());
        assert!(matches!(
            check_shape(&bad_index),
            Err(GfxError::Invalid { .. })
        ));
        let mut short_curve = good.clone();
        let mut bits = RecordBits::new();
        head(&mut bits);
        bits.push(1, NUM_FILL_BITS);
        // A curved edge that claims deltas the body does not hold: a width of
        // thirty-one bits and not one of them there.
        bits.push(1, 1);
        bits.push(0, 1);
        bits.push(31 - 2, 4);
        bits.push(0, 6);
        short_curve.truncate(records_at);
        short_curve.extend_from_slice(&bits.finish());
        assert!(matches!(
            check_shape(&short_curve),
            Err(GfxError::Invalid { .. })
        ));
        // A body with a curve reads, which is what a label's outlines are.
        assert!(check_shape(&good).unwrap().paths > 0);
    }

#[test]
    fn the_icons_a_sheet_exports_are_the_ones_labelled() {
        let sheet = sheet();
        let glyphs = letters();
        let asked: &[(u32, &str)] = &[(30, "Enter"), (31, "Esc")];
        let plan = label_plan(&sheet, asked, &style(&glyphs)).unwrap();
        assert_eq!(plan.replacements.len(), 2);
        assert!(plan.missing.is_empty());
        // Icon 30 is a shape: it is redrawn in place, and the one shape carries the
        // cap and the label with two fills.
        assert_eq!(plan.replacements[0].icon, 30);
        assert_eq!(plan.replacements[0].class, "sheet.input_icons.Main_Button_30");
        assert_eq!(plan.replacements[0].character, 5);
        assert_eq!(plan.replacements[0].was, gfx::DEFINE_SHAPE_3);
        assert_eq!(plan.replacements[0].cap, 5);
        assert_eq!(plan.replacements[0].label, 5);
        assert!(!plan.replacements[0].added);
        assert_eq!(plan.replacements[0].text, "Enter");
        assert_eq!(plan.replacements[0].bounds, Some([0, 1280, 0, 1280]));
        assert!(plan.replacements[0].contours >= 5, "one contour or more per letter");
        assert!(plan.replacements[0].points >= 5);
        // Icon 31 is a sprite: the sprite stays exactly as it was, and the shape it
        // places where the console drew its glyph is redrawn as the cap and label.
        assert_eq!(plan.replacements[1].icon, 31);
        assert_eq!(plan.replacements[1].character, 3, "the class names the sprite");
        assert_eq!(plan.replacements[1].cap, 9, "the shape at depth three");
        assert_eq!(plan.replacements[1].was, gfx::DEFINE_SPRITE);
        assert!(!plan.replacements[1].added, "no shape is added");
        assert_eq!(plan.replacements[1].cap, 9);
        assert_eq!(plan.replacements[1].label, 9);
        assert_eq!(plan.replacements[1].text, "Esc");
        assert_eq!(plan.replacements[1].bounds, Some([0, 1280, 0, 1280]));
        assert!(plan.replacements[1].scale > 0.0 && plan.replacements[1].scale < 1280.0);
        // The console's own art under the sprite's glyph is blanked - the ring at
        // depth one and the disc at depth two - and the plan names each once.
        assert_eq!(
            plan.blanked.iter().copied().collect::<Vec<u16>>(),
            vec![7, 8],
            "the shapes below the label's depth"
        );

        let labelled = label_movie(&sheet, asked, &style(&glyphs)).unwrap();
        let summary = gfx::summary(&labelled).unwrap();
        assert!(summary.complete);
        assert!(!summary.truncated);
        assert_eq!(summary.walked, labelled.len());
        assert_eq!(
            summary.declared_length,
            Some(u32::try_from(labelled.len()).unwrap())
        );
        assert_eq!(summary.classes, gfx::summary(&sheet).unwrap().classes);
        // Nothing is added to the movie: two bodies are redrawn and no tag moves.
        let before = parse_tags(&sheet).unwrap();
        let after = parse_tags(&labelled).unwrap();
        assert_eq!(after.tags.len(), before.tags.len());
        let changed: Vec<u16> = before
            .tags
            .iter()
            .zip(&after.tags)
            .filter(|(was, is)| was != is)
            .map(|(was, _)| was.character().unwrap_or(0))
            .collect();
        // The two redrawn shapes, and the icon's own backgrounds: the ring and the
        // disc the console glyph sat on are blanked so that the cap's own outline is
        // what a player sees.
        let mut wanted = vec![5u16, 7, 8, 9];
        wanted.sort_unstable();
        let mut changed_sorted = changed.clone();
        changed_sorted.sort_unstable();
        assert_eq!(changed_sorted, wanted, "the shapes, and nothing else");
        // The sprite keeps its frame, its end tag and its placements.
        let sprite = after
            .tags
            .iter()
            .find(|tag| tag.character() == Some(3))
            .expect("the sprite");
        assert_eq!(sprite.code, gfx::DEFINE_SPRITE);
        let timeline = gfx::sprite_timeline(&sprite.body).unwrap();
        let depths: Vec<u16> = timeline
            .iter()
            .filter_map(|span| {
                let body = sprite.body.get(span.body.clone())?;
                gfx::placement_of(span.code, body).map(|(_, depth, _)| depth)
            })
            .collect();
        assert_eq!(depths, vec![1, 2, 3], "the ring, the background and the label");
        assert_eq!(timeline.last().map(|span| span.code), Some(gfx::END));
        // Each redrawn shape is one white cap under the black outlines.
        for id in [5u16, 9] {
            let tag = after
                .tags
                .iter()
                .find(|tag| tag.character() == Some(id))
                .expect("the redrawn shape");
            assert_eq!(tag.code, gfx::DEFINE_SHAPE_3);
            let Decoded { fills, paths, .. } = decode(&tag.body);
            assert_eq!(fills, vec![CAP_COLOUR, GLYPH_COLOUR], "{id}");
            assert!(paths.len() > 1, "{id}: the cap and the letters");
            assert_eq!(check_shape(&tag.body).unwrap().fills, 2);
        }
        // Labelling nothing is the movie itself, and an icon the sheet does not
        // export, a blank label or a repeated icon is not labelled twice.
        assert_eq!(label_movie(&sheet, &[], &style(&glyphs)).unwrap(), sheet);
        assert!(
            label_plan(&sheet, &[(99, "Esc")], &style(&glyphs))
                .unwrap()
                .replacements
                .is_empty()
        );
        assert!(
            label_plan(&sheet, &[(30, "  ")], &style(&glyphs))
                .unwrap()
                .replacements
                .is_empty()
        );
        let twice = label_plan(&sheet, &[(30, "Enter"), (30, "Esc")], &style(&glyphs)).unwrap();
        assert_eq!(twice.replacements.len(), 1);
        assert_eq!(twice.replacements[0].text, "Enter", "the first label wins");
        let long = label_plan(&sheet, &[(30, "ENTERSPACESHIFT")], &style(&glyphs)).unwrap();
        assert_eq!(long.replacements[0].text, "ENTERSPACESH");
        assert_eq!(
            long.replacements[0].text.chars().count(),
            MAX_LABEL_CHARS
        );
    }
    #[test]
    fn a_character_no_font_has_is_still_drawn() {
        let sheet = sheet();
        let glyphs = letters();
        // A character the host's font has never heard of is drawn with this crate's
        // own pen, so nothing is reported missing and no icon is left behind.
        let plan = label_plan(&sheet, &[(30, "Enter\u{3a9}")], &style(&glyphs)).unwrap();
        assert_eq!(plan.replacements.len(), 1, "{:?}", plan.skipped);
        assert!(plan.missing.is_empty(), "{:?}", plan.missing);
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        assert_eq!(plan.glyphs.len(), 6, "every character is drawn");
        let labelled = label_movie(&sheet, &[(30, "Enter\u{3a9}")], &style(&glyphs)).unwrap();
        assert_ne!(labelled, sheet);
        assert!(gfx::summary(&labelled).unwrap().complete);
        // A host with no font at all draws the very same label: the font is not
        // asked for it at all.
        let none = crate::font_gdi::NoGlyphs;
        assert_eq!(
            label_movie(&sheet, &[(30, "Enter\u{3a9}")], &LabelStyle::new(&none)).unwrap(),
            labelled,
            "the drawn font is the same with no host font"
        );
        // And a character the drawn font does not name gets its visible box rather
        // than an icon left as the console drew it.
        let plan = label_plan(&sheet, &[(30, "\u{4e00}")], &LabelStyle::new(&none)).unwrap();
        assert_eq!(plan.replacements.len(), 1);
        assert!(plan.replacements[0].contours >= 3, "the fallback box");
    }

    /// The characters drawn as paths rather than asked of a font: the key caps a
    /// console's faces have no glyph for.
    const KEY_CAP_SYMBOLS: [char; 8] = [
        '\u{2191}', '\u{2193}', '\u{2190}', '\u{2192}', '\u{21b5}', '\u{2423}', '\u{21e5}',
        '\u{238b}',
    ];

    #[test]
    fn a_key_cap_symbol_is_drawn_when_no_font_has_a_glyph_for_it() {
        let sheet = sheet();
        // A host with no font at all: the case the symbols are drawn for, and the
        // one that used to leave every one of these icons as it was.
        let none = crate::font_gdi::NoGlyphs;
        for character in KEY_CAP_SYMBOLS {
            let text = character.to_string();
            let asked: &[(u32, &str)] = &[(30, &text)];
            let plan = label_plan(&sheet, asked, &LabelStyle::new(&none)).unwrap();
            assert_eq!(
                plan.replacements.len(),
                1,
                "{character}: {:?}",
                plan.skipped
            );
            assert!(
                plan.skipped.is_empty(),
                "{character} was skipped: {:?}",
                plan.skipped
            );
            // A character the font lacks is not even asked of it: nothing is
            // reported missing, because nothing was missing.
            assert!(plan.missing.is_empty(), "{character} was reported missing");
            assert_eq!(plan.glyphs.len(), 1, "{character}: one outline is fitted");
            assert_eq!(plan.glyphs[0].0, character);
            // The shape the writer built is one a player reads: label_movie checks
            // every shape it puts in the movie with the strict reader.
            let labelled = label_movie(&sheet, asked, &LabelStyle::new(&none)).unwrap();
            assert_ne!(labelled, sheet, "{character} was not drawn");
            assert!(gfx::summary(&labelled).unwrap().complete, "{character}");
            // The ink it drew is a box with area, not a line or a point.
            let drawn = plan.replacements[0].drawn;
            assert!(
                drawn[0] < drawn[1] && drawn[2] < drawn[3],
                "{character}: {drawn:?}"
            );
            assert!(plan.replacements[0].contours >= 1, "{character}");
            assert!(plan.replacements[0].points >= 3, "{character}");
        }
    }

    #[test]
    fn a_label_that_mixes_a_symbol_with_a_letter_is_drawn() {
        let sheet = sheet();
        // A font that has the letter and none of the symbols, which is the host's
        // own case: the letter comes from the font and the symbol from its path.
        let glyphs = letters();
        let asked: &[(u32, &str)] = &[(30, "A\u{21b5}")];
        let plan = label_plan(&sheet, asked, &style(&glyphs)).unwrap();
        assert_eq!(plan.replacements.len(), 1, "{:?}", plan.skipped);
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        assert!(plan.missing.is_empty(), "{:?}", plan.missing);
        assert_eq!(plan.glyphs.len(), 2, "the letter and the symbol");
        assert_eq!(plan.glyphs[0].0, 'A');
        assert_eq!(plan.glyphs[1].0, '\u{21b5}');
        let labelled = label_movie(&sheet, asked, &style(&glyphs)).unwrap();
        assert!(gfx::summary(&labelled).unwrap().complete);
        // Two characters set on one line: wider than the letter alone, and no
        // taller, because a symbol is drawn at the size its height allows.
        let alone = label_plan(&sheet, &[(30, "A")], &style(&glyphs)).unwrap();
        let (two, one) = (plan.replacements[0].drawn, alone.replacements[0].drawn);
        assert!(two[1] - two[0] > one[1] - one[0], "{two:?} is not wider");
        assert!(
            (two[3] - two[2] - (one[3] - one[2])).abs() <= 2,
            "{two:?} is not the same height as {one:?}"
        );
    }

    #[test]
    fn the_space_key_is_the_one_cap_drawn_wider_than_a_single_key() {
        // A box wide enough to hold the cap it asks for, so that what is measured
        // is the cap's own rule rather than the icon's box.
        let sheet = shape_icon([0, 4000, 0, 1280]);
        let none = crate::font_gdi::NoGlyphs;
        let asked: &[(u32, &str)] = &[(4, "\u{2423}")];
        let plan = label_plan(&sheet, asked, &LabelStyle::new(&none)).unwrap();
        assert_eq!(plan.replacements.len(), 1, "{:?}", plan.skipped);
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        assert!(plan.missing.is_empty(), "the space sign is not the font's to miss");
        assert!(plan.over.is_empty(), "{:?}", plan.over);
        let labelled = label_movie(&sheet, asked, &LabelStyle::new(&none)).unwrap();
        let movie = parse_tags(&labelled).unwrap();
        let (cap, drawn) = cap_and_text(&movie, 5);
        // A cap wider than it is tall: a single key's cap is a square, and this one
        // is the space bar's.
        assert!(
            cap[1] - cap[0] > cap[3] - cap[2],
            "the space cap is not wider than it is tall: {cap:?}"
        );
        // Its height is still a single key's, and its ink is centred in it.
        assert_eq!(
            cap[3] - cap[2],
            drawn[3] - drawn[2] + 2 * cap_pad(drawn),
            "the space cap is not its ink's height plus its padding"
        );
        let (ink, centre) = (
            0.5 * f64::from(drawn[0] + drawn[1]),
            0.5 * f64::from(cap[0] + cap[1]),
        );
        assert!(
            (ink - centre).abs() <= 1.0,
            "the space ink is not centred: {ink} in {centre}"
        );
        // A letter's key is still a square of that same height, so the two sit on
        // one line: only the space bar's cap is wider.
        let letter: &[(u32, &str)] = &[(4, "R")];
        let squared = label_movie(&sheet, letter, &style(&letters())).unwrap();
        let (key, _) = cap_and_text(&parse_tags(&squared).unwrap(), 5);
        assert_eq!(key[1] - key[0], key[3] - key[2], "a letter's key is not a square");
        assert_eq!(key[3] - key[2], cap[3] - cap[2], "the space key is another height");
        assert!(cap[1] - cap[0] > key[1] - key[0], "the space key is no wider");
    }

    #[test]
    fn nothing_is_written_that_a_player_would_not_read() {
        let sheet = sheet();
        let glyphs = letters();
        let plan = label_plan(&sheet, &[(30, "Enter")], &style(&glyphs)).unwrap();
        assert_eq!(plan.replacements.len(), 1);
        let labelled = label_movie(&sheet, &[(30, "Enter")], &style(&glyphs)).unwrap();
        // The check the writer runs on its own output passes for a good movie.
        assert!(verify(&labelled, &plan.replacements).is_ok());
        // A length field that is not the file's length is refused.
        let mut wrong_len = labelled.clone();
        wrong_len[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            verify(&wrong_len, &plan.replacements),
            Err(GfxError::Invalid { .. })
        ));
        // A label body with slack after its records is refused.
        let mut movie = parse_tags(&labelled).unwrap();
        let at = movie
            .tags
            .iter()
            .position(|tag| tag.character() == Some(plan.replacements[0].label))
            .expect("the label");
        movie.tags[at].body.push(0);
        let slacked = reserialise(&movie);
        assert!(matches!(
            verify(&slacked, &plan.replacements),
            Err(GfxError::Invalid { .. })
        ));
        // A label that is not a shape is refused.
        let mut movie = parse_tags(&labelled).unwrap();
        movie.tags[at].code = gfx::DEFINE_SPRITE;
        let wrong_kind = reserialise(&movie);
        assert!(matches!(
            verify(&wrong_kind, &plan.replacements),
            Err(GfxError::Invalid { .. })
        ));
        // A replacement the movie does not hold is refused.
        let absent = vec![Replacement {
            icon: 30,
            class: "sheet.input_icons.Main_Button_30".to_owned(),
            character: 5,
            was: gfx::DEFINE_SHAPE_3,
            cap: 4242,
            label: 4242,
            added: false,
            bounds: None,
            drawn: [0, 1, 0, 1],
            text: "Enter".to_owned(),
            scale: 40.0,
            squeeze: 1.0,
            contours: 1,
            points: 5,
        }];
        assert!(matches!(
            verify(&labelled, &absent),
            Err(GfxError::Invalid { .. })
        ));
        // And a movie whose walk does not reach its end tag is refused.
        let mut no_end = labelled.clone();
        no_end.truncate(labelled.len() - 1);
        let len = u32::try_from(no_end.len()).unwrap();
        no_end[4..8].copy_from_slice(&len.to_le_bytes());
        assert!(verify(&no_end, &plan.replacements).is_err());
    }

#[test]
    fn a_key_wider_than_the_icon_it_belongs_to_is_drawn_anyway() {
        // An icon whose box is small: every key is drawn at the size its height allows,
        // so a word's key reaches past the box - which the plan reports - while a single
        // key is a square that fits it.
        let sheet = movie(&[
            (
                gfx::DEFINE_SHAPE_3,
                shape_body(5, [0, 240, 0, 240], [255, 0, 0, 255], &[]),
            ),
            (76, class_table(&[(5, "sheet.input_icons.Main_Button_4")])),
            (gfx::END, Vec::new()),
        ]);
        let glyphs = letters();
        let plan = label_plan(&sheet, &[(4, "Enter")], &style(&glyphs)).unwrap();
        assert_eq!(plan.replacements.len(), 1);
        assert_eq!(plan.replacements[0].bounds, Some([0, 240, 0, 240]));
        assert_eq!(plan.over.len(), 1, "the label is wider than its box");
        assert_eq!(plan.over[0].0, 4, "the icon it belongs to");
        let labelled = label_movie(&sheet, &[(4, "Enter")], &style(&glyphs)).unwrap();
        let characters = gfx::characters(&labelled).unwrap();
        assert_eq!(characters[0].tag, gfx::DEFINE_SHAPE_3);
        let bounds = characters[0].bounds.expect("the label's box");
        assert!(bounds[1] > 240, "the key is drawn past the box: {bounds:?}");
        // The same icon's single key is a square that fits, and nothing is reported.
        let plan = label_plan(&sheet, &[(4, "F")], &style(&glyphs)).unwrap();
        assert!(plan.over.is_empty(), "a single key fits: {:?}", plan.over);
        // An icon whose sprite places nothing at all is left alone: there is no shape
        // to redraw at any depth. (One that places something, but nothing at the
        // label's depth, is drawn at its deepest placement instead - see
        // an_icon_that_places_only_below_the_label_is_labelled_at_its_deepest.)
        let bare = movie(&[
            (gfx::DEFINE_SPRITE, sprite(6, &[])),
            (76, class_table(&[(6, "sheet.input_icons.Main_Button_5")])),
            (gfx::END, Vec::new()),
        ]);
        let plan = label_plan(&bare, &[(5, "F1")], &style(&glyphs)).unwrap();
        assert!(plan.replacements.is_empty());
        assert_eq!(plan.skipped, vec![(5, "a sprite that places nothing")]);
        // A sprite whose glyph is a shape of its own is redrawn in place, and the
        // sprite itself is not touched.
        let mut with_glyph = 7u16.to_le_bytes().to_vec();
        with_glyph.extend_from_slice(&1u16.to_le_bytes());
        for (depth, child) in [(1u16, 8u16), (2, 9), (3, 10)] {
            let mut place = vec![gfx::PLACE_NAMES_CHARACTER];
            place.extend_from_slice(&depth.to_le_bytes());
            place.extend_from_slice(&child.to_le_bytes());
            push_tag(&mut with_glyph, gfx::PLACE_OBJECT_2, &place);
        }
        push_tag(&mut with_glyph, gfx::SHOW_FRAME, &[]);
        push_tag(&mut with_glyph, gfx::END, &[]);
        let sheet = movie(&[
            (
                gfx::DEFINE_SHAPE_3,
                shape_body(8, [0, 1280, 0, 1280], [255, 0, 0, 255], &[]),
            ),
            (
                gfx::DEFINE_SHAPE_3,
                shape_body(9, [30, 1250, 30, 1250], [255, 0, 0, 255], &[]),
            ),
            (
                gfx::DEFINE_SHAPE_3,
                shape_body(10, [400, 900, 400, 900], [0, 0, 0, 255], &[]),
            ),
            (gfx::DEFINE_SPRITE, with_glyph),
            (76, class_table(&[(7, "sheet.input_icons.Main_Button_5")])),
            (gfx::END, Vec::new()),
        ]);
        let plan = label_plan(&sheet, &[(5, "F1")], &style(&glyphs)).unwrap();
        assert_eq!(plan.replacements.len(), 1);
        assert_eq!(plan.replacements[0].character, 7, "the class names the sprite");
        assert_eq!(plan.replacements[0].cap, 10, "the shape at depth three");
        assert_eq!(plan.replacements[0].bounds, Some([0, 1280, 0, 1280]));
        assert!(!plan.replacements[0].added);
        let labelled = label_movie(&sheet, &[(5, "F1")], &style(&glyphs)).unwrap();
        let before = parse_tags(&sheet).unwrap();
        let after = parse_tags(&labelled).unwrap();
        assert_eq!(after.tags.len(), before.tags.len(), "no shape is added");
        let sprite = after
            .tags
            .iter()
            .find(|tag| tag.character() == Some(7))
            .expect("the sprite");
        assert_eq!(sprite.body, before.tags[3].body, "the sprite is untouched");
    }

    /// A sheet whose icon draws one more shape over its glyph, at a depth deeper
    /// than the label's: the art the writer has to take out so that the cap is
    /// what a player sees. Icon 30 names sprite 3; the sprite places 7, 8 and 9 at
    /// depths 1, 2 and 3 and 10 at depth 4.
    fn deep_sheet() -> Vec<u8> {
        let mut sprite = 3u16.to_le_bytes().to_vec();
        sprite.extend_from_slice(&1u16.to_le_bytes());
        for (depth, child) in [(1u16, 7u16), (2, 8), (3, 9), (4, 10)] {
            let mut place = vec![gfx::PLACE_NAMES_CHARACTER];
            place.extend_from_slice(&depth.to_le_bytes());
            place.extend_from_slice(&child.to_le_bytes());
            push_tag(&mut sprite, gfx::PLACE_OBJECT_2, &place);
        }
        push_tag(&mut sprite, gfx::SHOW_FRAME, &[]);
        push_tag(&mut sprite, gfx::END, &[]);
        movie(&[
            (gfx::DEFINE_SHAPE_3, shape_body(7, [0, 1280, 0, 1280], [255, 0, 0, 255], &[])),
            (gfx::DEFINE_SHAPE_3, shape_body(8, [40, 1240, 40, 1240], [9, 9, 9, 255], &[])),
            (gfx::DEFINE_SHAPE_3, shape_body(9, [394, 885, 384, 897], [0, 0, 0, 255], &[])),
            (gfx::DEFINE_SHAPE_3, shape_body(10, [600, 700, 600, 700], [0, 0, 255, 255], &[])),
            (gfx::DEFINE_SPRITE, sprite),
            (76, class_table(&[(3, "sheet.input_icons.Main_Button_30")])),
            (gfx::END, Vec::new()),
        ])
    }

    /// The depths a sprite places at, in timeline order.
    fn placed_depths(sprite: &[u8]) -> Vec<u16> {
        gfx::sprite_timeline(sprite)
            .expect("the sprite's timeline")
            .iter()
            .filter_map(|span| {
                gfx::placement_of(span.code, &sprite[span.body.clone()]).map(|(_, depth, _)| depth)
            })
            .collect()
    }

    #[test]
    fn an_icon_that_places_deeper_than_the_label_is_labelled_without_that_art() {
        // The sprite places a fourth shape at depth 4. A label table that names
        // this icon used to abandon the whole movie with "a rewritten sprite with
        // placements missing"; it now draws the cap and drops that one placement.
        let sheet = deep_sheet();
        let glyphs = letters();
        let plan = label_plan(&sheet, &[(30, "F")], &style(&glyphs)).expect("the movie reads");
        assert_eq!(plan.replacements.len(), 1, "{:?}", plan.skipped);
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        let labelled = label_movie(&sheet, &[(30, "F")], &style(&glyphs)).expect("labelled");
        let after = parse_tags(&labelled).unwrap();
        let sprite = after
            .tags
            .iter()
            .find(|tag| tag.character() == Some(3))
            .expect("the sprite");
        assert_eq!(
            placed_depths(&sprite.body),
            vec![1, 2, 3],
            "the art deeper than the label is gone and every placement at its depth stays"
        );
    }

        #[test]
    fn an_icon_that_places_only_below_the_label_is_labelled_at_its_deepest() {
        // Two placements and no third: the ring under, the glyph on top. The sheet
        // this writer serves has exactly two such icons, and they used to be left
        // as they were - a prompt no label could reach.
        let mut sprite = 3u16.to_le_bytes().to_vec();
        sprite.extend_from_slice(&1u16.to_le_bytes());
        for (depth, child) in [(1u16, 7u16), (2, 8)] {
            let mut place = vec![gfx::PLACE_NAMES_CHARACTER];
            place.extend_from_slice(&depth.to_le_bytes());
            place.extend_from_slice(&child.to_le_bytes());
            push_tag(&mut sprite, gfx::PLACE_OBJECT_2, &place);
        }
        push_tag(&mut sprite, gfx::SHOW_FRAME, &[]);
        push_tag(&mut sprite, gfx::END, &[]);
        let sheet = movie(&[
            (gfx::DEFINE_SHAPE_3, shape_body(7, [0, 1280, 0, 1280], [255, 255, 255, 255], &[])),
            (gfx::DEFINE_SHAPE_3, shape_body(8, [394, 885, 384, 897], [0, 0, 0, 255], &[])),
            (gfx::DEFINE_SPRITE, sprite),
            (76, class_table(&[(3, "sheet.input_icons.Main_Button_30")])),
            (gfx::END, Vec::new()),
        ]);
        let glyphs = letters();
        let plan = label_plan(&sheet, &[(30, "F")], &style(&glyphs)).expect("the movie reads");
        assert_eq!(plan.replacements.len(), 1, "{:?}", plan.skipped);
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        assert_eq!(
            plan.replacements[0].cap, 8,
            "the shape the sprite places deepest, which is the glyph"
        );
        assert_eq!(
            plan.blanked.iter().copied().collect::<Vec<u16>>(),
            vec![7],
            "the ring under the glyph is blanked"
        );
    }

#[test]
    fn an_icon_whose_sprite_cannot_be_read_leaves_the_others_labelled() {
        // Two icons in one sheet: the second's sprite is cut short, so its
        // timeline cannot be walked. The first is still labelled, the second is
        // left as it was with its reason, and the movie is not abandoned.
        let mut sprite = 3u16.to_le_bytes().to_vec();
        sprite.extend_from_slice(&1u16.to_le_bytes());
        for (depth, child) in [(1u16, 7u16), (2, 8), (3, 9)] {
            let mut place = vec![gfx::PLACE_NAMES_CHARACTER];
            place.extend_from_slice(&depth.to_le_bytes());
            place.extend_from_slice(&child.to_le_bytes());
            push_tag(&mut sprite, gfx::PLACE_OBJECT_2, &place);
        }
        push_tag(&mut sprite, gfx::SHOW_FRAME, &[]);
        push_tag(&mut sprite, gfx::END, &[]);
        // A sprite of its own under the id the second class names - its own shapes,
        // so that neither icon's ownership of them is in question - cut short, so
        // that its timeline cannot be walked.
        let mut broken = 13u16.to_le_bytes().to_vec();
        broken.extend_from_slice(&1u16.to_le_bytes());
        for (depth, child) in [(1u16, 17u16), (2, 18), (3, 19)] {
            let mut place = vec![gfx::PLACE_NAMES_CHARACTER];
            place.extend_from_slice(&depth.to_le_bytes());
            place.extend_from_slice(&child.to_le_bytes());
            push_tag(&mut broken, gfx::PLACE_OBJECT_2, &place);
        }
        push_tag(&mut broken, gfx::SHOW_FRAME, &[]);
        push_tag(&mut broken, gfx::END, &[]);
        // One byte short of the end tag's header: the walk cannot finish the last
        // record, so the sprite has no timeline this writer can read.
        broken.truncate(broken.len() - 1);
        let sheet = movie(&[
            (gfx::DEFINE_SHAPE_3, shape_body(7, [0, 1280, 0, 1280], [255, 0, 0, 255], &[])),
            (gfx::DEFINE_SHAPE_3, shape_body(8, [40, 1240, 40, 1240], [9, 9, 9, 255], &[])),
            (gfx::DEFINE_SHAPE_3, shape_body(9, [394, 885, 384, 897], [0, 0, 0, 255], &[])),
            (gfx::DEFINE_SHAPE_3, shape_body(17, [0, 1280, 0, 1280], [255, 0, 0, 255], &[])),
            (gfx::DEFINE_SHAPE_3, shape_body(18, [40, 1240, 40, 1240], [9, 9, 9, 255], &[])),
            (gfx::DEFINE_SHAPE_3, shape_body(19, [394, 885, 384, 897], [0, 0, 0, 255], &[])),
            (gfx::DEFINE_SPRITE, sprite),
            (gfx::DEFINE_SPRITE, broken),
            (
                76,
                class_table(&[
                    (3, "sheet.input_icons.Main_Button_30"),
                    (13, "sheet.input_icons.Main_Button_31"),
                ]),
            ),
            (gfx::END, Vec::new()),
        ]);
        let glyphs = letters();
        let asked: &[(u32, &str)] = &[(30, "F"), (31, "Esc")];
        let plan = label_plan(&sheet, asked, &style(&glyphs)).expect("the movie reads");
        let icons: Vec<u32> = plan.replacements.iter().map(|done| done.icon).collect();
        assert_eq!(icons, vec![30], "the readable icon is labelled: {:?}", plan.skipped);
        assert_eq!(
            plan.skipped,
            vec![(31, "a sprite this writer cannot trim")],
            "the broken one says why it was left alone"
        );
        let labelled = label_movie(&sheet, asked, &style(&glyphs)).expect("the rest is labelled");
        assert_eq!(parse_tags(&labelled).unwrap().tags.len(), parse_tags(&sheet).unwrap().tags.len());
    }

    #[test]
    fn the_real_sheet_is_labelled_with_the_whole_table() {
        // The live failure this test exists for: with every id of the sheet in the
        // table, one icon whose sprite places deeper than the label used to abort
        // the movie, so no icon was labelled and every prompt stayed console art.
        let path = std::env::var("MACBOX_INPUT_ICONS")
            .unwrap_or_else(|_| "/tmp/mwz/gfx-extract/input_icons.gfx".to_owned());
        let Ok(sheet) = std::fs::read(&path) else {
            eprintln!("skipped: no icon movie at {path}");
            return;
        };
        let glyphs = letters();
        let ids: Vec<u32> = (4..=39).chain([58, 59]).collect();
        let asked: Vec<(u32, &str)> = ids.iter().map(|&icon| (icon, "F")).collect();
        let plan = label_plan(&sheet, &asked, &style(&glyphs)).expect("the movie reads");
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        assert_eq!(
            plan.replacements.len(),
            ids.len(),
            "every id of the sheet is labelled"
        );
        let labelled = label_movie(&sheet, &asked, &style(&glyphs)).expect("the movie is labelled");
        let before = parse_tags(&sheet).unwrap();
        let after = parse_tags(&labelled).unwrap();
        // No tag is added or removed, and every sprite that placed deeper than the
        // label no longer does: the art that used to sit over the cap is gone.
        assert_eq!(after.tags.len(), before.tags.len(), "no tag is added");
        let mut trimmed = 0usize;
        for done in &plan.replacements {
            let find = |tags: &[Tag]| {
                tags.iter()
                    .find(|tag| tag.character() == Some(done.character))
                    .expect("the sprite the class names")
                    .body
                    .clone()
            };
            let was = placed_depths(&find(&before.tags));
            let now = placed_depths(&find(&after.tags));
            assert!(
                now.iter().all(|depth| *depth <= LABEL_DEPTH),
                "icon {}: still places at {now:?}",
                done.icon
            );
            let kept: Vec<u16> = was.iter().copied().filter(|depth| *depth <= LABEL_DEPTH).collect();
            assert_eq!(now, kept, "icon {}: the placements it keeps", done.icon);
            if was.len() != now.len() {
                trimmed += 1;
            }
        }
        assert!(trimmed > 0, "the sheet has icons that place deeper than the label");
    }
#[test]
    fn the_real_sheet_is_labelled_without_touching_another_icon() {
        // The title's own icon movie, when the extraction is there: the test runs
        // against the real sheet and skips itself when it is not.
        let path = std::env::var("MACBOX_INPUT_ICONS")
            .unwrap_or_else(|_| "/tmp/mwz/gfx-extract/input_icons.gfx".to_owned());
        let Ok(sheet) = std::fs::read(&path) else {
            eprintln!("skipped: no icon movie at {path}");
            return;
        };
        let glyphs = letters();
        let asked: &[(u32, &str)] = &[(30, "Enter"), (31, "Esc"), (32, "Space"), (33, "F")];
        let plan = label_plan(&sheet, asked, &style(&glyphs)).unwrap();
        assert_eq!(plan.replacements.len(), asked.len(), "every icon asked for");
        assert!(plan.missing.is_empty());
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        let labelled = label_movie(&sheet, asked, &style(&glyphs)).unwrap();
        // A whole movie of its own length, exporting the classes it exported.
        // One glyph scale for every key of the sheet, however long the label: the
        // single-character square's. That is what the numbers below say on this sheet.
        let scale = plan.replacements[0].scale;
        for done in &plan.replacements {
            assert!(
                (done.scale - scale).abs() < 1.0,
                "icon {}: {} where icon {} is {scale}",
                done.icon,
                done.scale,
                plan.replacements[0].icon
            );
            assert_eq!(
                done.drawn[3] - done.drawn[2],
                plan.replacements[0].drawn[3] - plan.replacements[0].drawn[2],
                "icon {}: the same text height as the first",
                done.icon
            );
        }
        // The keys that do not fit their icon's box are the words, and the plan says by
        // how many twips on the wider side: F alone is a square that fits.
        let over: Vec<u32> = plan.over.iter().map(|&(icon, _)| icon).collect();
        assert!(!over.contains(&33), "a single key fits: {over:?}");
        for &(icon, past) in &plan.over {
            assert!(past > 0, "icon {icon}");
            let done = plan
                .replacements
                .iter()
                .find(|done| done.icon == icon)
                .expect("a labelled icon");
            let text = done.drawn[1] - done.drawn[0];
            let pad = (f64::from(done.drawn[3] - done.drawn[2]) * 0.22).round() as i32;
            assert!(
                past * 2 <= text + 2 * pad - 1280 + 2,
                "icon {icon}: {past} twips past a 1280-twip box for a {text}-twip label"
            );
        }
        let summary = gfx::summary(&labelled).unwrap();
        assert!(summary.complete, "the walk reaches the end tag");
        assert!(!summary.truncated);
        assert_eq!(summary.walked, labelled.len());
        assert_eq!(
            summary.declared_length,
            Some(u32::try_from(labelled.len()).unwrap())
        );
        assert_eq!(summary.classes, gfx::summary(&sheet).unwrap().classes);
        // Nothing is added: the shapes the icons place are redrawn, and every other
        // tag is byte for byte the tag it was.
        let before = parse_tags(&sheet).unwrap();
        let after = parse_tags(&labelled).unwrap();
        assert_eq!(after.tags.len(), before.tags.len(), "no tag is added");
        let changed: Vec<u16> = before
            .tags
            .iter()
            .zip(&after.tags)
            .filter(|(was, is)| was != is)
            .map(|(was, _)| was.character().unwrap_or(0))
            .collect();
        // The shapes redrawn, the console's own background under each glyph - which
        // is emptied so that the cap's outline is what a player sees - and the
        // sprite of an icon whose mask has to stop clipping.
        let mut wanted: Vec<u16> = Vec::new();
        for done in &plan.replacements {
            wanted.push(done.cap);
            let sprite = before
                .tags
                .iter()
                .find(|tag| tag.character() == Some(done.character))
                .expect("the sprite the class names");
            for span in gfx::sprite_timeline(&sprite.body).unwrap_or_default() {
                let body = &sprite.body[span.body.clone()];
                if let Some((Some(character), depth, _)) = gfx::placement_of(span.code, body)
                    && depth < LABEL_DEPTH
                    && !wanted.contains(&character)
                {
                    wanted.push(character);
                }
            }
            if masks_label(&sprite.body, LABEL_DEPTH) {
                wanted.push(done.character);
            }
        }
        wanted.sort_unstable();
        let mut changed_sorted = changed.clone();
        changed_sorted.sort_unstable();
        assert_eq!(changed_sorted, wanted, "exactly the requested icons");
        // Each icon's own art under its glyph - the white disc and the ring around it -
        // is blanked, and the plan names each of them once.
        let mut discs: Vec<u16> = Vec::new();
        for done in &plan.replacements {
            let sprite = before
                .tags
                .iter()
                .find(|tag| tag.character() == Some(done.character))
                .expect("the sprite");
            for span in gfx::sprite_timeline(&sprite.body).unwrap_or_default() {
                let body = &sprite.body[span.body.clone()];
                if let Some((Some(character), depth, _)) = gfx::placement_of(span.code, body)
                    && depth < LABEL_DEPTH
                    && !discs.contains(&character)
                {
                    discs.push(character);
                }
            }
        }
        discs.sort_unstable();
        assert_eq!(
            plan.blanked.iter().copied().collect::<Vec<u16>>(),
            discs,
            "each icon's own background, named once"
        );
        assert_eq!(
            discs.len(),
            asked.len() * 2,
            "each icon's own ring and disc, on this sheet"
        );
        // And each of them reads back as a shape with no ink.
        for &character in &discs {
            let tag = after
                .tags
                .iter()
                .find(|tag| tag.character() == Some(character))
                .expect("a blanked disc");
            assert_blank(&tag.body, character);
        }
        // Each icon's sprite keeps its frames, its placements and its depths, and
        // masks nothing at the depth the cap is drawn at.
        for done in &plan.replacements {
            let find = |tags: &[Tag]| {
                tags.iter()
                    .find(|tag| tag.character() == Some(done.character))
                    .expect("the sprite the class names")
                    .clone()
            };
            let was = find(&before.tags);
            let now = find(&after.tags);
            assert_eq!(now.code, gfx::DEFINE_SPRITE);
            assert_eq!(now.body.get(..4), was.body.get(..4), "the same id and frames");
            let had = gfx::sprite_timeline(&was.body).expect("the sprite as it was");
            let has = gfx::sprite_timeline(&now.body).expect("the sprite as it is");
            assert_eq!(has.len(), had.len(), "the same placements");
            for span in &has {
                let body = &now.body[span.body.clone()];
                if let Some((_, depth, _)) = gfx::placement_of(span.code, body) {
                    assert!(
                        depth > LABEL_DEPTH || gfx::clip_depth_of(span.code, body).is_none(),
                        "icon {}: depth {depth} still clips",
                        done.icon
                    );
                }
            }
            // Each redrawn shape is the cap and the label in one.
            let shape = after
                .tags
                .iter()
                .find(|tag| tag.character() == Some(done.cap))
                .expect("the redrawn shape");
            let Decoded {
                bounds, fills, paths, ..
            } = decode(&shape.body);
            assert_eq!(fills, vec![CAP_COLOUR, GLYPH_COLOUR]);
            assert!(paths.len() > 1, "the label's contours");
            assert_closed_inside(&paths, bounds);
        }
    }
    /// The movie `movie` with the placement at `depth` of every sprite made to clip
    /// the deeper depths to `clip`: the console's own masking, as a sheet that masks
    /// its glyph would have it.
    fn masked(movie: &[u8], depth: u16, clip: u16) -> Vec<u8> {
        let mut taken = parse_tags(movie).unwrap();
        for tag in &mut taken.tags {
            if !gfx::defines_sprite(tag.code) {
                continue;
            }
            let timeline = gfx::sprite_timeline(&tag.body).unwrap();
            let mut sprite = tag.body.get(..4).unwrap_or_default().to_vec();
            for span in &timeline {
                let mut body = tag.body[span.body.clone()].to_vec();
                let places_at_depth = gfx::placement_of(span.code, &body)
                    .is_some_and(|(_, at, change)| at == depth && change != gfx::Change::Mask);
                if places_at_depth && body.len() >= 5 {
                    body[0] |= 0x40;
                    body.extend_from_slice(&clip.to_le_bytes());
                }
                push_tag(&mut sprite, span.code, &body);
            }
            tag.body = sprite;
        }
        reserialise(&taken)
    }

    /// A sheet of three sprite icons, two of which place the same background at
    /// depth two, and a third that places its own: the case where blanking the disc
    /// for one icon is a change the other needs too.
    fn shared_background_sheet() -> Vec<u8> {
        let sprite = |id: u16, ring: u16, disc: u16, glyph: u16| {
            let mut body = id.to_le_bytes().to_vec();
            body.extend_from_slice(&1u16.to_le_bytes());
            for (depth, child) in [(1u16, ring), (2, disc), (3, glyph)] {
                let mut place = vec![gfx::PLACE_NAMES_CHARACTER];
                place.extend_from_slice(&depth.to_le_bytes());
                place.extend_from_slice(&child.to_le_bytes());
                push_tag(&mut body, gfx::PLACE_OBJECT_2, &place);
            }
            push_tag(&mut body, gfx::SHOW_FRAME, &[]);
            push_tag(&mut body, gfx::END, &[]);
            body
        };
        let background = |id: u16| {
            shape_body(id, [0, 1280, 0, 1280], [255, 255, 255, 255], &[[30, 1250, 30, 1250]])
        };
        let ring = |id: u16| shape_body(id, [0, 1280, 0, 1280], [255, 0, 0, 255], &[]);
        let glyph = |id: u16| shape_body(id, [394, 885, 384, 897], [0, 0, 0, 255], &[]);
        movie(&[
            (gfx::DEFINE_SHAPE_3, ring(7)),
            (gfx::DEFINE_SHAPE_3, background(8)),
            (gfx::DEFINE_SHAPE_3, glyph(9)),
            (gfx::DEFINE_SHAPE_3, ring(10)),
            (gfx::DEFINE_SHAPE_3, glyph(11)),
            (gfx::DEFINE_SHAPE_3, ring(12)),
            (gfx::DEFINE_SHAPE_3, background(13)),
            (gfx::DEFINE_SHAPE_3, glyph(14)),
            (gfx::DEFINE_SPRITE, sprite(3, 7, 8, 9)),
            (gfx::DEFINE_SPRITE, sprite(4, 10, 8, 11)),
            (gfx::DEFINE_SPRITE, sprite(5, 12, 13, 14)),
            (
                76,
                class_table(&[
                    (3, "sheet.input_icons.Main_Button_31"),
                    (4, "sheet.input_icons.Main_Button_32"),
                    (5, "sheet.input_icons.Main_Button_33"),
                ]),
            ),
            (gfx::END, Vec::new()),
        ])
    }

    /// The shape of a blank body's inks: no fill a player can see, and a path of no
    /// area.
    fn assert_blank(body: &[u8], character: u16) {
        let Decoded {
            id,
            bounds,
            fills,
            paths,
            ..
        } = decode(body);
        assert_eq!(id, character, "the id the placement names");
        assert_eq!(fills.len(), 1, "one fill");
        assert_eq!(fills[0][3], 0, "a fill no player can see");
        assert_eq!(paths.len(), 1, "one path");
        assert!(
            bounds[1] - bounds[0] <= 1 && bounds[3] - bounds[2] <= 1,
            "a path of no area: {bounds:?}"
        );
        assert!(check_shape(body).is_ok(), "a shape a player reads");
    }

    #[test]
    fn the_disc_under_a_labelled_glyph_is_blanked_not_removed() {
        let sheet = sheet();
        let glyphs = letters();
        let asked: &[(u32, &str)] = &[(31, "Esc")];
        let plan = label_plan(&sheet, asked, &style(&glyphs)).unwrap();
        assert_eq!(plan.replacements.len(), 1);
        assert_eq!(
            plan.blanked.iter().copied().collect::<Vec<u16>>(),
            vec![7, 8],
            "the shapes the sprite places below the label's depth"
        );
        let labelled = label_movie(&sheet, asked, &style(&glyphs)).unwrap();
        let before = parse_tags(&sheet).unwrap();
        let after = parse_tags(&labelled).unwrap();
        // A whole movie of its own length, with no tag added or dropped.
        assert_eq!(after.tags.len(), before.tags.len(), "no tag is added");
        assert!(gfx::summary(&labelled).unwrap().complete);
        assert_eq!(
            u32::from_le_bytes(labelled[4..8].try_into().unwrap()) as usize,
            labelled.len(),
            "the length field is the file's length"
        );
        // Each background character is still defined and still placed, and its body
        // draws nothing, so the cap stands on its own.
        for character in [7u16, 8] {
            let blank = after
                .tags
                .iter()
                .find(|tag| tag.character() == Some(character))
                .expect("a background character");
            assert_eq!(blank.code, gfx::DEFINE_SHAPE_3);
            assert_blank(&blank.body, character);
        }
        // The sprite keeps its tag list and its frame count, byte for byte.
        let find = |tags: &[Tag]| {
            tags.iter()
                .find(|tag| tag.character() == Some(3))
                .expect("the sprite")
                .clone()
        };
        let was = find(&before.tags);
        let now = find(&after.tags);
        assert_eq!(now.body, was.body, "the sprite is untouched");
        // Every tag the label is not in is the tag it was.
        for (had, has) in before.tags.iter().zip(&after.tags) {
            if [3u16, 7, 8, 9].contains(&had.character().unwrap_or(0)) {
                continue;
            }
            assert_eq!(had, has, "a tag the label is not in");
        }
    }

    #[test]
    fn a_disc_two_icons_share_is_blanked_once() {
        let sheet = shared_background_sheet();
        let glyphs = letters();
        let asked: &[(u32, &str)] = &[(31, "Esc"), (32, "F")];
        let plan = label_plan(&sheet, asked, &style(&glyphs)).unwrap();
        assert_eq!(plan.replacements.len(), 2, "both icons are labelled");
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        assert_eq!(
            plan.blanked.iter().copied().collect::<Vec<u16>>(),
            vec![7, 8, 10],
            "the two rings and the disc both icons place"
        );
        let labelled = label_movie(&sheet, asked, &style(&glyphs)).unwrap();
        let before = parse_tags(&sheet).unwrap();
        let after = parse_tags(&labelled).unwrap();
        assert_eq!(after.tags.len(), before.tags.len(), "no tag is added");
        assert!(gfx::summary(&labelled).unwrap().complete);
        assert_eq!(
            u32::from_le_bytes(labelled[4..8].try_into().unwrap()) as usize,
            labelled.len()
        );
        // The shared character is defined once, blank, and read back as one shape.
        assert_eq!(
            after
                .tags
                .iter()
                .filter(|tag| tag.character() == Some(8))
                .count(),
            1,
            "one tag defines the shared disc"
        );
        for character in [7u16, 8, 10] {
            let blank = after
                .tags
                .iter()
                .find(|tag| tag.character() == Some(character))
                .expect("a blanked character");
            assert_blank(&blank.body, character);
        }
        // Both sprites keep their placements, and both glyphs carry the cap.
        for (sprite, cap) in [(3u16, 9u16), (4, 11)] {
            let was = before
                .tags
                .iter()
                .find(|tag| tag.character() == Some(sprite))
                .expect("a sprite");
            let now = after
                .tags
                .iter()
                .find(|tag| tag.character() == Some(sprite))
                .expect("a sprite");
            assert_eq!(now.body, was.body, "sprite {sprite} is untouched");
            let shape = after
                .tags
                .iter()
                .find(|tag| tag.character() == Some(cap))
                .expect("the redrawn shape");
            assert_eq!(decode(&shape.body).fills.len(), 2, "the cap and its label");
        }
        // The icon nothing asked for is the tag it was, and so is every other tag
        // the label is not in.
        for (had, has) in before.tags.iter().zip(&after.tags) {
            if [3u16, 4, 7, 8, 9, 10, 11].contains(&had.character().unwrap_or(0)) {
                continue;
            }
            assert_eq!(had, has, "a tag the label is not in");
        }
        // The unlabelled icon's own art is still the shapes they were.
        for character in [12u16, 13, 14] {
            let other = after
                .tags
                .iter()
                .find(|tag| tag.character() == Some(character))
                .expect("the third icon's art");
            assert_eq!(
                Some(&other.body),
                before
                    .tags
                    .iter()
                    .find(|tag| tag.character() == Some(character))
                    .map(|was| &was.body),
                "an icon not asked for keeps its background"
            );
        }
    }

    #[test]
    fn a_masked_icon_loses_its_mask_before_the_cap_is_drawn() {
        // The sprite of icon 31, with the shape under its glyph clipping the glyph's
        // depth to itself: a cap at that depth would be cut to that shape.
        let sheet = masked(&sheet(), 2, LABEL_DEPTH);
        let before = parse_tags(&sheet).unwrap();
        let was = before
            .tags
            .iter()
            .find(|tag| tag.character() == Some(3))
            .expect("the icon's sprite")
            .clone();
        let clips: Vec<u16> = gfx::sprite_timeline(&was.body)
            .unwrap()
            .iter()
            .filter_map(|span| gfx::clip_depth_of(span.code, &was.body[span.body.clone()]))
            .collect();
        assert_eq!(clips, vec![LABEL_DEPTH], "the sheet masks the glyph's depth");
        let labelled = label_movie(&sheet, &[(31, "Ent")], &style(&letters())).unwrap();
        let after = parse_tags(&labelled).unwrap();
        let now = after
            .tags
            .iter()
            .find(|tag| tag.character() == Some(3))
            .expect("the icon's sprite")
            .clone();
        // The sprite keeps its id and its frame count.
        assert_eq!(now.body.get(..4), was.body.get(..4), "the same id and frames");
        let was_timeline = gfx::sprite_timeline(&was.body).unwrap();
        let now_timeline = gfx::sprite_timeline(&now.body).unwrap();
        assert_eq!(
            now_timeline.len(),
            was_timeline.len(),
            "no placement is dropped"
        );
        // Nothing at the label's depth or nearer clips any more.
        for span in &now_timeline {
            let body = &now.body[span.body.clone()];
            if let Some((_, depth, _)) = gfx::placement_of(span.code, body) {
                assert!(
                    depth > LABEL_DEPTH || gfx::clip_depth_of(span.code, body).is_none(),
                    "depth {depth} still clips"
                );
            }
        }
        // Every sub-tag is the byte it was, except the mask's own placement, which
        // lost its clip flag and its clip depth and nothing else.
        for (had, has) in was_timeline.iter().zip(&now_timeline) {
            assert_eq!(had.code, has.code, "the tag codes are the ones they were");
            let before_body = &was.body[had.body.clone()];
            let after_body = &now.body[has.body.clone()];
            let depth = gfx::placement_of(had.code, before_body).map(|(_, depth, _)| depth);
            if depth == Some(2) {
                let expected = gfx::without_clip_depth(had.code, before_body)
                    .expect("a mask the writer walks");
                assert_eq!(
                    after_body,
                    &expected[..],
                    "the mask keeps every byte but its clip fields"
                );
            } else {
                assert_eq!(before_body, after_body, "a tag the mask is not in is untouched");
            }
        }
        // And the movie it comes out of is a whole movie that parses.
        let summary = gfx::summary(&labelled).unwrap();
        assert!(summary.complete && !summary.truncated);
        assert_eq!(summary.walked, labelled.len());
        assert_eq!(
            summary.declared_length,
            Some(u32::try_from(labelled.len()).unwrap())
        );
    }

    /// A sheet of one icon that is a shape, in `bounds`, and a second one nothing
    /// asks for: what a cap's own metrics are measured on, with no sprite in the way.
    fn shape_icon(bounds: [i32; 4]) -> Vec<u8> {
        movie(&[
            (
                gfx::DEFINE_SHAPE_3,
                shape_body(5, bounds, [255, 0, 0, 255], &[]),
            ),
            (
                gfx::DEFINE_SHAPE_3,
                shape_body(6, [0, 640, 0, 640], [0, 255, 0, 255], &[]),
            ),
            (
                76,
                class_table(&[
                    (5, "sheet.input_icons.Main_Button_4"),
                    (6, "sheet.input_icons.Main_Button_5"),
                ]),
            ),
            (gfx::END, Vec::new()),
        ])
    }

    /// The box a labelled icon's cap occupies and the box its text does, each as
    /// [min_x, max_x, min_y, max_y].
    fn cap_and_text(movie: &Movie, character: u16) -> ([i32; 4], [i32; 4]) {
        let tag = movie
            .tags
            .iter()
            .find(|tag| tag.character() == Some(character))
            .expect("the redrawn shape");
        let Decoded { fills, paths, .. } = decode(&tag.body);
        assert_eq!(fills, vec![CAP_COLOUR, GLYPH_COLOUR], "one shape, two fills");
        let (cap, text) = paths.split_first().expect("the cap is the first path");
        assert_eq!(cap.segments.len(), 8, "four edges and four corners");
        (
            paths_box(std::slice::from_ref(cap)).expect("the cap's box"),
            paths_box(text).expect("the text's box"),
        )
    }

    /// The padding a cap of this text is drawn with: a share of the text's ink height.
    fn cap_pad(text: [i32; 4]) -> i32 {
        (f64::from(text[3] - text[2]) * 0.22).round() as i32
    }

    #[test]
    fn a_single_key_is_a_square_and_a_word_a_wider_one_of_the_same_height() {
        // A box wide enough that no word is squeezed at a single key's size, so that
        // the cap's own rule is what the numbers below say.
        let sheet = shape_icon([0, 4000, 0, 1280]);
        let glyphs = letters();
        let mut measured: Vec<(&str, [i32; 4], [i32; 4])> = Vec::new();
        let mut scales: Vec<(&str, f64)> = Vec::new();
        for text in ["F", "E", "Ent", "Enter"] {
            let asked: &[(u32, &str)] = &[(4, text)];
            let plan = label_plan(&sheet, asked, &style(&glyphs)).unwrap();
            assert_eq!(plan.replacements.len(), 1, "{text}");
            assert!(plan.over.is_empty(), "{text}: a wide box holds every key");
            scales.push((text, plan.replacements[0].scale));
            let labelled = label_movie(&sheet, asked, &style(&glyphs)).unwrap();
            let movie = parse_tags(&labelled).unwrap();
            let (cap, drawn) = cap_and_text(&movie, 5);
            measured.push((text, cap, drawn));
            // The movie still parses, and the icon nothing asked for is the tag it
            // was, byte for byte.
            assert!(gfx::summary(&labelled).unwrap().complete, "{text}");
            let was = parse_tags(&sheet).unwrap();
            assert_eq!(movie.tags.len(), was.tags.len(), "{text}: no tag is added");
            for (had, has) in was.tags.iter().zip(&movie.tags) {
                if [5u16, 6].contains(&had.character().unwrap_or(0)) {
                    continue;
                }
                assert_eq!(had, has, "{text}: a tag the label is not in");
            }
            assert_eq!(
                movie
                    .tags
                    .iter()
                    .find(|tag| tag.character() == Some(6))
                    .expect("the icon nothing asked for")
                    .body,
                was.tags
                    .iter()
                    .find(|tag| tag.character() == Some(6))
                    .expect("the icon nothing asked for")
                    .body,
                "{text}: an icon not asked for is untouched"
            );
        }
        let find = |text: &str| {
            measured
                .iter()
                .find(|(was, _, _)| *was == text)
                .map(|(_, cap, drawn)| (*cap, *drawn))
                .expect("the label asked for")
        };
        // A single character's cap is a square: as wide as it is tall.
        let (f_cap, f_text) = find("F");
        assert_eq!(
            f_cap[1] - f_cap[0],
            f_cap[3] - f_cap[2],
            "F's cap is a square: {f_cap:?}"
        );
        assert_eq!(
            f_cap[3] - f_cap[2],
            f_text[3] - f_text[2] + 2 * cap_pad(f_text),
            "the square's side is the text's height and its padding"
        );
        assert!(
            ((f_text[0] - f_cap[0]) - (f_cap[1] - f_text[1])).abs() <= 1,
            "a single key's glyph is centred in it: cap {f_cap:?}, text {f_text:?}"
        );
        // One glyph scale for every label of the icon, whatever its length: 'F', 'Ent'
        // and 'Enter' are drawn at the very same size, so their text is the same height.
        let scale = scales[0].1;
        for (text, other) in &scales {
            assert!(
                (other - scale).abs() < 1.0,
                "{text} is drawn at {other} where F is drawn at {scale}"
            );
        }
        // Every label is drawn at the same height: a longer one is wider, not smaller.
        let side = f_cap[3] - f_cap[2];
        for (text, cap, drawn) in &measured {
            let height = cap[3] - cap[2];
            assert!((height - side).abs() <= 1, "{text}: the height {height} of {side}");
            let pad = cap_pad(*drawn);
            assert!((height - (drawn[3] - drawn[2] + 2 * pad)).abs() <= 1, "{text}: the padding");
        }
        // A word's cap is the square itself: its letters are condensed across until
        // they fit inside it, so the cap is exactly as wide as it is tall.
        {
            let text = "Ent";
            let (cap, drawn) = find(text);
            let room = word_side(drawn[3] - drawn[2]);
            assert_eq!(cap[1] - cap[0], side, "{text}: a word's cap is the square");
            assert!(
                drawn[1] - drawn[0] + 2 * room <= side + 1,
                "{text}: the letters do not fit the square: {drawn:?} of {side}"
            );
            assert!(
                drawn[3] - drawn[2] == find("F").1[3] - find("F").1[2],
                "{text}: the squeeze is across, not down"
            );
        }
        // The squeeze is what a word is drawn with, and it stops at the floor: a
        // label too long to fit the square at that floor takes a wider cap.
        let plan = label_plan(&sheet, &[(4, "Ent")], &style(&glyphs)).unwrap();
        assert!(plan.replacements[0].squeeze < 1.0, "a word is not drawn as it is");
        let long = label_plan(&sheet, &[(4, "Enter")], &style(&glyphs)).unwrap();
        assert!(
            (long.replacements[0].squeeze - SMALLEST_SQUEEZE).abs() < 0.01,
            "the squeeze stops at its floor: {}",
            long.replacements[0].squeeze
        );
        assert!(
            long.replacements[0].drawn[1] - long.replacements[0].drawn[0] > side,
            "a word that cannot be squeezed that far takes a wider cap"
        );
    }

    #[test]
    fn a_three_letter_key_is_condensed_into_a_square() {
        // The reference's look: ESC keeps a single key's square, and its letters are
        // squeezed across until they fit rather than the cap growing.
        let sheet = shape_icon([0, 4000, 0, 1280]);
        let none = crate::font_gdi::NoGlyphs;
        let asked: &[(u32, &str)] = &[(4, "ESC")];
        let plan = label_plan(&sheet, asked, &LabelStyle::new(&none)).unwrap();
        assert_eq!(plan.replacements.len(), 1, "{:?}", plan.skipped);
        let done = &plan.replacements[0];
        assert!(
            done.squeeze < 0.999,
            "a three-letter key is not condensed: {}",
            done.squeeze
        );
        assert!(
            done.squeeze >= SMALLEST_SQUEEZE - 0.001,
            "condensed past the floor: {}",
            done.squeeze
        );
        let labelled = label_movie(&sheet, asked, &LabelStyle::new(&none)).unwrap();
        let (cap, drawn) = cap_and_text(&parse_tags(&labelled).unwrap(), 5);
        assert_eq!(cap[1] - cap[0], cap[3] - cap[2], "a square cap: {cap:?}");
        assert!(
            drawn[1] - drawn[0] <= cap[1] - cap[0],
            "the letters fit inside it: {drawn:?} of {cap:?}"
        );
        // The height is not touched: the letters are as tall as one letter alone.
        let alone = label_plan(&sheet, &[(4, "E")], &LabelStyle::new(&none)).unwrap();
        assert_eq!(
            drawn[3] - drawn[2],
            alone.replacements[0].drawn[3] - alone.replacements[0].drawn[2],
            "the squeeze is across, not down"
        );
        // A single letter is never condensed.
        assert_eq!(alone.replacements[0].squeeze, 1.0);
    }

    #[test]
    fn a_key_wider_than_its_box_is_reported_and_only_clamped_on_request() {
        // A slot wide enough for a single key and far too narrow for a word.
        let sheet = shape_icon([0, 1200, 0, 1280]);
        let glyphs = letters();
        let asked: &[(u32, &str)] = &[(4, "Enter")];
        let plan = label_plan(&sheet, asked, &style(&glyphs)).unwrap();
        assert_eq!(
            plan.over.len(),
            1,
            "the icon whose key is wider than its box is reported"
        );
        assert_eq!(plan.over[0].0, 4);
        // Every key is drawn at one size, so the word's key reaches past the box: the
        // report says by how many twips on its wider side.
        let labelled = label_movie(&sheet, asked, &style(&glyphs)).unwrap();
        assert!(gfx::summary(&labelled).unwrap().complete);
        let movie = parse_tags(&labelled).unwrap();
        let (cap, drawn) = cap_and_text(&movie, 5);
        assert!(cap[1] - cap[0] > 1200, "the key reaches past the box: {cap:?}");
        assert_eq!(
            cap[1] - cap[0],
            cap_side(drawn[3] - drawn[2])
                .max(drawn[1] - drawn[0] + 2 * word_side(drawn[3] - drawn[2])),
            "the square, or the condensed text and its own room"
        );
        let past = (0 - cap[0]).max(cap[1] - 1200).max(0 - cap[2]).max(cap[3] - 1280);
        assert_eq!(
            plan.over[0].1, past,
            "the twips the key reaches past the box, on its wider side: {cap:?}"
        );
        // The same label with the clamp asked for is squeezed back inside, text and
        // cap together.
        let clamped = style(&glyphs).with_clamp(true);
        let plan = label_plan(&sheet, asked, &clamped).unwrap();
        assert!(plan.over.is_empty(), "the squeezed key fits the box");
        let labelled = label_movie(&sheet, asked, &clamped).unwrap();
        assert!(gfx::summary(&labelled).unwrap().complete);
        let movie = parse_tags(&labelled).unwrap();
        let (cap, drawn) = cap_and_text(&movie, 5);
        assert!(
            cap[0] >= 0 && cap[1] <= 1200,
            "the squeezed key stays inside the box: {cap:?}"
        );
        assert!(drawn[0] >= 0 && drawn[1] <= 1200, "and so does its text");
        assert!(
            cap[1] - cap[0]
                <= cap_side(drawn[3] - drawn[2])
                    .max(drawn[1] - drawn[0] + 2 * word_side(drawn[3] - drawn[2])),
            "the squeezed key is its text and its room, or less where the box cuts it"
        );
        assert!(cap[1] - cap[0] >= 1100, "and it fills the box: {cap:?}");
        // A single key in the same slot fits without being touched either way.
        let plan = label_plan(&sheet, &[(4, "F")], &style(&glyphs)).unwrap();
        assert!(plan.over.is_empty(), "a single key fits the box");
    }

    #[test]
    fn the_icon_number_is_the_one_the_class_name_spells() {
        assert_eq!(icon_of("sheet.input_icons.Main_Button_30"), Some(30));
        assert_eq!(icon_of("Button_7"), Some(7));
        assert_eq!(icon_of("a.b.Button_0"), Some(0));
        assert_eq!(icon_of("sheet.input_icons.Main"), None);
        assert_eq!(icon_of("sheet.input_icons.Button_"), None);
        assert_eq!(icon_of("sheet.input_icons.Button_x"), None);
        assert_eq!(icon_of(""), None);
        assert_eq!(icon_of("30"), None);
    }

    #[test]
    fn a_malformed_movie_is_an_error_not_a_panic() {
        assert!(matches!(parse_tags(&[]), Err(GfxError::ShortHeader(0))));
        assert!(matches!(parse_tags(b"GFX"), Err(GfxError::ShortHeader(3))));
        for not_a_movie in [
            &b"RIFF\x00\x00\x00\x00"[..],
            &b"FWS\x09\x00\x00\x00\x00"[..],
            &[0xff; 64][..],
        ] {
            assert!(parse_tags(not_a_movie).is_err(), "{not_a_movie:?}");
        }
        // A movie whose length says it is whole, and whose last tag runs past it.
        let sheet = sheet();
        let mut short = sheet.clone();
        let declared = u32::try_from(sheet.len() - 1).unwrap();
        short[4..8].copy_from_slice(&declared.to_le_bytes());
        assert!(parse_tags(&short).is_err(), "the end tag runs past the end");
        // A movie that claims to be whole and has no end tag.
        let no_end = movie(&[(
            gfx::DEFINE_SHAPE_3,
            shape_body(5, [0, 1, 0, 1], [1, 2, 3, 4], &[]),
        )]);
        assert!(matches!(
            parse_tags(&no_end),
            Err(GfxError::NoEndTag { .. })
        ));
        // A deflated movie is read but not written: its tags are not the file's.
        let deflated = miniz_oxide::deflate::compress_to_vec_zlib(&sheet[8..], 6);
        let mut compressed = sheet[..8].to_vec();
        compressed[0] = b'C';
        compressed.truncate(8);
        compressed.extend_from_slice(&deflated);
        assert_eq!(
            compressed[4..8],
            u32::try_from(sheet.len()).unwrap().to_le_bytes()
        );
        assert!(gfx::summary(&compressed).unwrap().complete, "it does read");
        assert!(matches!(parse_tags(&compressed), Err(GfxError::Compressed)));
        let glyphs = letters();
        assert!(matches!(
            label_movie(&compressed, &[(30, "Enter")], &style(&glyphs)),
            Err(GfxError::Compressed)
        ));
        assert!(label_plan(&compressed, &[(30, "Enter")], &style(&glyphs)).is_err());
        // Labelling an empty movie is an error, not a panic.
        assert!(label_movie(&[], &[(30, "Enter")], &style(&glyphs)).is_err());
        assert!(label_movie(&[], &[], &style(&glyphs)).is_err());
    }

    /// A glyph of width by height ems with an advance of advance: the fake
    /// fonts below say one thing about a glyph and another about the pen.
    fn driven(width: f64, height: f64, advance: f64) -> Glyph {
        let mut glyph = square(width, height, advance);
        glyph.advance_ems = advance;
        glyph
    }

    /// Twice the signed area of a path, its curves taken at their points: the sign
    /// is the winding a fill rule reads, and a hole is a contour of the other sign.
    fn signed_area(path: &Path) -> f64 {
        let points: Vec<Point> = path.points().collect();
        let mut area = 0.0;
        for pair in points.windows(2) {
            area += f64::from(pair[0].x) * f64::from(pair[1].y)
                - f64::from(pair[1].x) * f64::from(pair[0].y);
        }
        area / 2.0
    }

    #[test]
    fn a_pen_that_does_not_move_does_not_stack_the_letters() {
        // A host whose advance says nothing: every letter would be drawn on the
        // same spot, and the fit would make one letter fill the box.
        let mut glyphs = Glyphs::new();
        glyphs.insert('A', driven(0.5, 0.7, 0.0));
        glyphs.insert('B', driven(0.5, 0.7, 0.0));
        let map = outlines("AB", &glyphs);
        let (paths, scale) =
            label_fitted("AB", &map, [0.0, 0.0, 1280.0, 1280.0], 1.0, Fit::Both, 1.0).expect("a fit");
        assert_eq!(paths.len(), 2);
        let first = paths_box(&paths[..1]).expect("the first letter");
        let second = paths_box(&paths[1..]).expect("the second letter");
        assert!(second[0] > first[1]);
        assert!(scale > 0.0 && scale < 1280.0);
        let drawn = paths_box(&paths).expect("the label");
        assert!(drawn[1] - drawn[0] > 600);
        // An advance a hundred ems long is no advance either, and is replaced the
        // same way.
        let mut wild = Glyphs::new();
        wild.insert('A', driven(0.5, 0.7, 100.0));
        wild.insert('B', driven(0.5, 0.7, 100.0));
        let (paths, _) =
            label_fitted("AB", &outlines("AB", &wild), [0.0, 0.0, 1280.0, 1280.0], 1.0, Fit::Both, 1.0)
                .expect("a fit");
        let drawn = paths_box(&paths).expect("the label");
        assert!(drawn[1] - drawn[0] <= 1280);
    }

    #[test]
    fn a_label_with_a_hole_keeps_its_hole() {
        // A ring: an outer square and a smaller one the other way round, which is
        // what makes it a hole to a fill rule - the shape of every 'e' and 'n'.
        let mut glyphs = Glyphs::new();
        glyphs.insert(
            'o',
            Glyph {
                contours: vec![
                    // A rounded ring, so that the shape carries curves as a real
                    // letter's outline does.
                    Contour {
                        start: [0.1, 0.0],
                        edges: vec![
                            GlyphEdge::Line([0.5, 0.0]),
                            GlyphEdge::Curve {
                                control: [0.6, 0.0],
                                to: [0.6, 0.1],
                            },
                            GlyphEdge::Line([0.6, 0.6]),
                            GlyphEdge::Curve {
                                control: [0.6, 0.7],
                                to: [0.5, 0.7],
                            },
                            GlyphEdge::Line([0.1, 0.7]),
                            GlyphEdge::Curve {
                                control: [0.0, 0.7],
                                to: [0.0, 0.6],
                            },
                            GlyphEdge::Line([0.0, 0.1]),
                            GlyphEdge::Curve {
                                control: [0.0, 0.0],
                                to: [0.1, 0.0],
                            },
                        ],
                    },
                    Contour {
                        start: [0.2, 0.2],
                        edges: vec![
                            GlyphEdge::Line([0.2, 0.5]),
                            GlyphEdge::Line([0.4, 0.5]),
                            GlyphEdge::Line([0.4, 0.2]),
                            GlyphEdge::Line([0.2, 0.2]),
                        ],
                    },
                ],
                advance_ems: 0.7,
            },
        );
        let map = outlines("o", &glyphs);
        let (paths, _) =
            label_fitted("o", &map, [0.0, 0.0, 1280.0, 1280.0], 1.0, Fit::Both, 1.0).expect("a fit");
        assert_eq!(paths.len(), 2);

        let outer = signed_area(&paths[0]);
        let hole = signed_area(&paths[1]);
        // The fit turns y down, so a glyph's counter-clockwise outer contour comes
        // out the other way round; what matters to a fill rule is that the hole runs
        // opposite to the ring it sits in.
        assert!(outer * hole < 0.0, "{outer} {hole}");
        assert!(outer.abs() > hole.abs(), "{outer} {hole}");
        // And the shape the writer builds carries both, as two sub-paths of the one
        // fill.
        let body = shape_body_of(
            0,
            paths_box(&paths).expect("the label's box"),
            &[Fill {
                colour: GLYPH_COLOUR,
                paths,
            }],
        );
        let check = check_shape(&body).expect("a body a player reads");
        assert_eq!(check.fills, 1);
        assert_eq!(check.paths, 2, "the ring and its hole");
        assert_eq!(check.curves, 4, "the ring's rounded corners, as curves");
        assert_eq!(check.bytes, body.len());
        // And the curves read back as curves, not as their control points.
        let decoded = decode(&body);
        assert_eq!(decoded.curves, 4);
        assert_eq!(decoded.paths.len(), 2);
    }

    #[test]
    fn a_host_that_answers_with_a_hairline_is_never_asked() {
        let sheet = sheet();
        let mut glyphs = Glyphs::new();
        for character in "Enter".chars() {
            glyphs.insert(character, square(0.02, 0.7, 0.7));
        }
        // A host that answers with a hairline used to leave the icon alone. The
        // label is drawn with this crate's own pen now, so the icon is labelled and
        // the host's answer is never read.
        let plan = label_plan(&sheet, &[(30, "Enter")], &style(&glyphs)).unwrap();
        assert_eq!(plan.replacements.len(), 1, "{:?}", plan.skipped);
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        assert!(plan.missing.is_empty(), "{:?}", plan.missing);
        assert_ne!(
            label_movie(&sheet, &[(30, "Enter")], &style(&glyphs)).unwrap(),
            sheet
        );
        // And the shape does not depend on what the host's font says: a proper face
        // and no face at all draw the same label, byte for byte.
        let mut honest = Glyphs::new();
        for character in "Esc".chars() {
            honest.insert(character, square(0.55, 0.7, 0.62));
        }
        let none = crate::font_gdi::NoGlyphs;
        assert_eq!(
            label_movie(&sheet, &[(31, "Esc")], &style(&honest)).unwrap(),
            label_movie(&sheet, &[(31, "Esc")], &LabelStyle::new(&none)).unwrap(),
            "the host's font changes nothing"
        );
    }
}
