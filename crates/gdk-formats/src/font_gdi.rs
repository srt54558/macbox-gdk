//! The host's font outlines, for the labels of the key caps.
//!
//! A label is drawn as real outlines, not a bitmap: a character's contour from
//! GDI, in ems, fitted into the icon's box by [crate::gfx_write]. This module
//! only reads them; it draws nothing, and it opens no window.
//!
//! Ported from the LarpCity "larp" project's crates/larp-game/src/prompts/font.rs
//! (LarpCity, CNF, Darner; GPL-3.0-or-later), with the same faces, the same
//! outline size and the same contour decoding. The GDI calls are declared here
//! rather than taken from a binding crate: this crate depends on nothing but
//! miniz_oxide.
//!
//! Outside Windows there is no GDI, so [Fonts] is a stub that has no glyph:
//! every label then leaves its icon alone, which is what the writer does with a
//! character the font lacks.

use std::collections::HashMap;

/// A position in ems of the glyph's own space: x to the right, y up from the
/// baseline.
pub type EmPoint = [f64; 2];

/// One edge of a contour: a straight line to a point, or a quadratic curve from
/// where the contour stands to "to", bending towards "control".
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    /// A straight line to the point.
    Line(EmPoint),
    /// A quadratic curve: this edge's control point, and the point it ends at.
    Curve {
        /// The point the curve bends towards.
        control: EmPoint,
        /// The point the curve ends at.
        to: EmPoint,
    },
}

impl Edge {
    /// The point the edge ends at.
    #[must_use]
    pub fn to(&self) -> EmPoint {
        match *self {
            Self::Line(to) => to,
            Self::Curve { to, .. } => to,
        }
    }

    /// The points the edge is drawn through, its control point included: the
    /// convex hull of a curve is the box its two points make.
    #[must_use]
    pub fn points(&self) -> [EmPoint; 2] {
        match *self {
            Self::Line(to) => [to, to],
            Self::Curve { control, to } => [control, to],
        }
    }

    /// The edge with every point placed by "place".
    #[must_use]
    pub fn map(&self, place: impl Fn(EmPoint) -> EmPoint) -> Self {
        match *self {
            Self::Line(to) => Self::Line(place(to)),
            Self::Curve { control, to } => Self::Curve {
                control: place(control),
                to: place(to),
            },
        }
    }
}

/// One closed path of a glyph: where it starts, and the edges that walk it back
/// to its start.
#[derive(Clone, Debug, PartialEq)]
pub struct Contour {
    /// The point the contour starts at.
    pub start: EmPoint,
    /// The edges, in drawing order.
    pub edges: Vec<Edge>,
}

impl Contour {
    /// Every point the contour passes through, its start first.
    pub fn points(&self) -> impl Iterator<Item = EmPoint> + '_ {
        std::iter::once(self.start).chain(self.edges.iter().flat_map(Edge::points))
    }

    /// The contour with every point placed by "place".
    #[must_use]
    pub fn map(&self, place: impl Fn(EmPoint) -> EmPoint) -> Self {
        Self {
            start: place(self.start),
            edges: self.edges.iter().map(|edge| edge.map(&place)).collect(),
        }
    }

    /// Whether the contour's last edge ends where it starts. A glyph's own
    /// contours need not: the last edge of a recorded outline can stop short of
    /// the start, and a fill closes it. The writer closes it itself.
    #[must_use]
    pub fn closed(&self) -> bool {
        self.edges.last().is_none_or(|edge| edge.to() == self.start)
    }
}

/// One character's outline, and how far the pen moves after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    /// The contours, outer ones clockwise. A hole runs the other way, which is
    /// what makes it a hole to a fill rule.
    pub contours: Vec<Contour>,
    /// The pen's advance, in ems of the outline's own size.
    pub advance_ems: f64,
}

impl Glyph {
    /// The box the outline's points occupy in ems, the x range and then the y
    /// range: what the fit measures a label by.
    #[must_use]
    pub fn box_ems(&self) -> Option<[f64; 4]> {
        let mut box_ = None::<[f64; 4]>;
        for [x, y] in self.contours.iter().flat_map(Contour::points) {
            box_ = Some(match box_ {
                None => [x, x, y, y],
                Some(box_) => [box_[0].min(x), box_[1].max(x), box_[2].min(y), box_[3].max(y)],
            });
        }
        box_
    }

    /// How many points the outline is drawn through, its starts included: the
    /// number a debug line reports.
    #[must_use]
    pub fn points(&self) -> usize {
        self.contours
            .iter()
            .map(|contour| 1 + contour.edges.len())
            .sum()
    }

    /// Whether the outline looks like a letter at all. A host that answers with a
    /// hairline, a speck, or something a thousand ems tall is not a font to draw
    /// a key's name with, and its icon is better left alone than drawn as a
    /// sliver.
    #[must_use]
    pub fn is_letter(&self) -> bool {
        let Some([min_x, max_x, min_y, max_y]) = self.box_ems() else {
            return false;
        };
        let (width, height) = (max_x - min_x, max_y - min_y);
        width.is_finite()
            && height.is_finite()
            && (0.05..=4.0).contains(&height)
            && width >= 0.12 * height
            && width <= 6.0 * height
            && self
                .contours
                .iter()
                .any(|contour| contour.edges.len() >= 2)
    }
}

/// The box a set of contours occupies in ems: the x range, then the y range.
#[cfg_attr(
    not(any(windows, test)),
    expect(dead_code, reason = "only the Windows provider has metrics to check it against")
)]
fn outline_box(contours: &[Contour]) -> Option<[f64; 4]> {
    let mut box_ = None::<[f64; 4]>;
    for [x, y] in contours.iter().flat_map(Contour::points) {
        box_ = Some(match box_ {
            None => [x, x, y, y],
            Some(box_) => [
                box_[0].min(x),
                box_[1].max(x),
                box_[2].min(y),
                box_[3].max(y),
            ],
        });
    }
    box_
}

/// The contours, scaled about the box they occupy so that the box is the ink box
/// GDI measured for the same glyph, both in ems.
///
/// The ink box and the traced outline normally agree to a pixel. When they do not
/// by more than a couple of percent, the host is answering in other units, or with
/// one axis scaled, and the ink box - which comes from the glyph's metrics, not
/// from the trace - is what says how big the glyph really is. The correction is
/// applied about the outline's own centre, so the glyph stays where the host put
/// it and only its size is made right.
#[cfg_attr(
    not(any(windows, test)),
    expect(dead_code, reason = "only the Windows provider has metrics to correct it with")
)]
fn stretch_to_ink(contours: Vec<Contour>, ink_ems: [f64; 2]) -> Vec<Contour> {
    let Some([min_x, max_x, min_y, max_y]) = outline_box(&contours) else {
        return contours;
    };
    let (width, height) = (max_x - min_x, max_y - min_y);
    if !(width > 0.0 && height > 0.0) || !width.is_finite() || !height.is_finite() {
        return contours;
    }
    let (scale_x, scale_y) = (ink_ems[0] / width, ink_ems[1] / height);
    if !scale_x.is_finite()
        || !scale_y.is_finite()
        || scale_x <= 0.0
        || scale_y <= 0.0
        || ((scale_x - 1.0).abs() < 0.02 && (scale_y - 1.0).abs() < 0.02)
    {
        return contours;
    }
    let (cx, cy) = (0.5 * (min_x + max_x), 0.5 * (min_y + max_y));
    contours
        .iter()
        .map(|contour| contour.map(|[x, y]| [cx + (x - cx) * scale_x, cy + (y - cy) * scale_y]))
        .collect()
}

/// Where outlines come from. The writer takes one of these so that tests can
/// draw with hand-made outlines instead of a font the host may not have.
pub trait GlyphProvider {
    /// The character's outline, None when the provider has no glyph for it.
    fn glyph(&self, character: char) -> Option<Glyph>;
}

/// The provider of a host with no fonts at all: it has no glyph, so nothing is
/// ever drawn with it.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoGlyphs;

impl GlyphProvider for NoGlyphs {
    fn glyph(&self, _character: char) -> Option<Glyph> {
        None
    }
}

/// A table of outlines a caller fills in: the writer's own provider for tests,
/// and a way to stand in for one face of a host.
#[derive(Clone, Debug, Default)]
pub struct Glyphs(HashMap<char, Glyph>);

impl Glyphs {
    /// An empty table.
    #[must_use]
    pub fn new() -> Self {
        Self(HashMap::new())
    }

    /// Adds "glyph" as the outline of "character", replacing one it held.
    pub fn insert(&mut self, character: char, glyph: Glyph) {
        self.0.insert(character, glyph);
    }

    /// Whether the table has no glyph at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How many outlines the table holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

impl GlyphProvider for Glyphs {
    fn glyph(&self, character: char) -> Option<Glyph> {
        self.0.get(&character).cloned()
    }
}

impl FromIterator<(char, Glyph)> for Glyphs {
    fn from_iter<I: IntoIterator<Item = (char, Glyph)>>(glyphs: I) -> Self {
        Self(glyphs.into_iter().collect())
    }
}

/// The size outlines are taken at, in pixels of the notional device.
const EM_PIXELS: i32 = 1024;
/// The largest outline taken: a guard against a font that answers with a size
/// no buffer could hold.
#[cfg(windows)]
const LARGEST_OUTLINE_BYTES: u32 = 1 << 20;
/// The glyph index GDI gives a character the font lacks.
#[cfg(windows)]
const MISSING_GLYPH: u16 = 0xFFFF;
/// What GetGlyphOutlineW returns on failure (GDI_ERROR).
#[cfg(windows)]
const OUTLINE_FAILED: u32 = u32::MAX;
/// A polygon record's type for a run of straight lines.
const TT_PRIM_LINE: u32 = 1;
/// A polygon record's type for a run of quadratic splines.
const TT_PRIM_QSPLINE: u32 = 2;

/// The contours of a native glyph outline: polygon records (a size, a type and
/// a start point) of curve records (a kind, a count and that many points), every
/// point a pair of 16.16 fixed-point pixels.
///
/// None when a record runs past the bytes: a malformed outline is not a shape.
#[must_use]
pub fn contours(bytes: &[u8]) -> Option<Vec<Contour>> {
    let word = |at: usize| Some(u16::from_le_bytes(*bytes.get(at..)?.first_chunk()?));
    let long = |at: usize| Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?));
    let point = |at: usize| -> Option<EmPoint> {
        let fixed = |at: usize| {
            Some(f64::from(long(at)?.cast_signed()) / 65536.0 / f64::from(EM_PIXELS))
        };
        Some([fixed(at)?, fixed(at.checked_add(4)?)?])
    };
    let mut found = Vec::new();
    let mut at = 0usize;
    while at < bytes.len() {
        let size = usize::try_from(long(at)?).ok()?;
        let end = at
            .checked_add(size)
            .filter(|&end| size >= 16 && end <= bytes.len())?;
        let start = point(at + 8)?;
        let mut edges = Vec::new();
        let mut from = start;
        let mut record = at + 16;
        while record < end {
            let (kind, count) = (u32::from(word(record)?), usize::from(word(record + 2)?));
            let next = record + 4 + count * 8;
            if next > end {
                return None;
            }
            let points = (0..count)
                .map(|i| point(record + 4 + i * 8))
                .collect::<Option<Vec<_>>>()?;
            match kind {
                TT_PRIM_LINE => edges.extend(points.iter().map(|&to| Edge::Line(to))),
                // A spline's points are controls, each curve ending midway to the
                // next control, and the last point is the last end.
                TT_PRIM_QSPLINE => {
                    edges.extend(points.windows(2).enumerate().map(|(i, pair)| {
                        let (control, next) = (pair[0], pair[1]);
                        let to = if i + 2 == points.len() {
                            next
                        } else {
                            [(control[0] + next[0]) / 2.0, (control[1] + next[1]) / 2.0]
                        };
                        Edge::Curve { control, to }
                    }));
                }
                _ => return None,
            }
            from = edges.last().map_or(from, Edge::to);
            record = next;
        }
        if from != start {
            edges.push(Edge::Line(start));
        }
        found.push(Contour { start, edges });
        at = end;
    }
    Some(found)
}

/// The faces the labels are drawn with, each opened when the host has it.
#[cfg(windows)]
pub struct Fonts {
    letters: Option<Font>,
    signs: Option<Font>,
}

/// The provider of a host with no GDI, which has no outline of any character.
#[cfg(not(windows))]
#[derive(Clone, Copy, Debug, Default)]
pub struct Fonts;

#[cfg(not(windows))]
impl Fonts {
    /// A provider with no font behind it.
    #[must_use]
    pub fn open() -> Self {
        Self
    }

    /// No face at all: there is no GDI here to open one.
    #[must_use]
    pub fn face_names(&self) -> Vec<String> {
        Vec::new()
    }
}

#[cfg(not(windows))]
impl GlyphProvider for Fonts {
    fn glyph(&self, _character: char) -> Option<Glyph> {
        None
    }
}

#[cfg(windows)]
mod gdi {
    //! The GDI calls larp's font.rs makes, declared by hand: the names are the
    //! host's own, which is why this module allows its case.
    #![allow(non_snake_case)]

    use core::ffi::c_void;

    /// A handle to a device context.
    pub type Hdc = *mut c_void;
    /// A handle to a font.
    pub type Hfont = *mut c_void;
    /// A handle to any GDI object.
    pub type Hgdiobj = *mut c_void;

    /// A FIXED: a 16.16 value in two halves.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Fixed {
        pub fract: u16,
        pub value: i16,
    }

    /// The transform GetGlyphOutlineW reads the outline through; the identity
    /// takes it at the font's own size.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Mat2 {
        pub eM11: Fixed,
        pub eM12: Fixed,
        pub eM21: Fixed,
        pub eM22: Fixed,
    }

    /// What GetGlyphOutlineW measures a glyph with.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    pub struct GlyphMetrics {
        pub black_box_x: u16,
        pub black_box_y: u16,
        pub origin_x: i32,
        pub origin_y: i32,
        pub cell_inc_x: i16,
        pub cell_inc_y: i16,
    }

    /// The weight of a bold face.
    pub const FW_BOLD: i32 = 700;
    /// The character set that defers to the host's own.
    pub const DEFAULT_CHARSET: u32 = 1;
    /// Outlines as the font's own curve records, not as hinted pixels.
    pub const GGO_NATIVE: u32 = 2;
    /// Outlines at their design size, unhinted.
    pub const GGO_UNHINTED: u32 = 0x0100;
    /// Marks a character the font has no glyph with.
    pub const GGI_MARK_NONEXISTING_GLYPHS: u32 = 1;

    #[link(name = "gdi32")]
    unsafe extern "system" {
        pub fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
        #[allow(clippy::too_many_arguments)]
        pub fn CreateFontW(
            height: i32,
            width: i32,
            escapement: i32,
            orientation: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strike_out: u32,
            charset: u32,
            out_precision: u32,
            clip_precision: u32,
            quality: u32,
            pitch_and_family: u32,
            face: *const u16,
        ) -> Hfont;
        pub fn SelectObject(hdc: Hdc, object: Hgdiobj) -> Hgdiobj;
        pub fn GetTextFaceW(hdc: Hdc, count: i32, name: *mut u16) -> i32;
        pub fn GetGlyphIndicesW(
            hdc: Hdc,
            text: *const u16,
            count: i32,
            indices: *mut u16,
            flags: u32,
        ) -> u32;
        pub fn GetGlyphOutlineW(
            hdc: Hdc,
            character: u32,
            format: u32,
            metrics: *mut GlyphMetrics,
            buffer: u32,
            outline: *mut c_void,
            transform: *const Mat2,
        ) -> u32;
        pub fn DeleteObject(object: Hgdiobj) -> i32;
        pub fn DeleteDC(hdc: Hdc) -> i32;
    }
}

/// A face of the host the labels are drawn with; both ship with Windows.
#[cfg(windows)]
#[derive(Clone, Copy, Debug)]
enum Face {
    /// Segoe UI in bold, for letters and words: heavy, like the letters of the
    /// title's own button pictures.
    Letters,
    /// Segoe UI Symbol, for the signs of Enter and Backspace, which the first
    /// face lacks.
    Signs,
}

#[cfg(windows)]
impl Face {
    /// The faces to ask for, in order. Wine has neither Segoe face; it has
    /// Tahoma, and the Linux fonts it can see often include DejaVu Sans, which
    /// has both signs. MS Gothic, which Proton ships, has the sign of Enter.
    fn names(self) -> &'static [&'static str] {
        match self {
            Self::Letters => &["Segoe UI", "Tahoma"],
            // Arial Unicode is the face macOS ships that has every sign the
            // key caps want (arrows, Enter, Space), so it comes first where it
            // exists; the Windows faces stay behind it.
            Self::Signs => &[
                "Segoe UI Symbol",
                "Arial Unicode MS",
                "DejaVu Sans",
                "MS Gothic",
            ],
        }
    }
}

/// A host face, selected into a memory device context.
#[cfg(windows)]
struct Font {
    dc: gdi::Hdc,
    font: gdi::Hfont,
}

#[cfg(windows)]
impl Font {
    /// The first of the face's names the host has, or the first name, which GDI
    /// then substitutes a face of its own for.
    fn open(face: Face) -> Option<Self> {
        let names = face.names();
        names
            .iter()
            .find_map(|name| Self::open_named(name).filter(|font| font.is_named(name)))
            .or_else(|| names.first().and_then(|name| Self::open_named(name)))
    }

    /// The face GDI actually gave this font: the host may have substituted one of
    /// its own for the name asked for.
    fn name(&self) -> String {
        let mut got = [0u16; 64];
        // SAFETY: the buffer has room for the count given, and the call only
        // writes inside it.
        let len = unsafe { gdi::GetTextFaceW(self.dc, got.len() as i32, got.as_mut_ptr()) };
        let len = usize::try_from(len).unwrap_or(0).min(got.len());
        String::from_utf16_lossy(&got[..len])
            .trim_end_matches(char::from(0))
            .to_owned()
    }

    /// Whether GDI gave this font the face "name" asked for.
    fn is_named(&self, name: &str) -> bool {
        self.name().eq_ignore_ascii_case(name)
    }

    fn open_named(name: &str) -> Option<Self> {
        let face: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: plain GDI calls; "face" is NUL-terminated and outlives every
        // call that reads it, and both handles are deleted when a later call
        // fails or by Drop.
        unsafe {
            let dc = gdi::CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let font = gdi::CreateFontW(
                -EM_PIXELS,
                0,
                0,
                0,
                gdi::FW_BOLD,
                0,
                0,
                0,
                gdi::DEFAULT_CHARSET,
                0,
                0,
                0,
                0,
                face.as_ptr(),
            );
            if font.is_null() {
                gdi::DeleteDC(dc);
                return None;
            }
            gdi::SelectObject(dc, font);
            Some(Self { dc, font })
        }
    }

    /// The character's outline; None when the font has no glyph for it.
    fn glyph(&self, character: char) -> Option<Glyph> {
        let mut units = [0u16; 2];
        let [unit] = *character.encode_utf16(&mut units) else {
            return None;
        };
        let one = gdi::Fixed { fract: 0, value: 1 };
        let zero = gdi::Fixed { fract: 0, value: 0 };
        let identity = gdi::Mat2 {
            eM11: one,
            eM12: zero,
            eM21: zero,
            eM22: one,
        };
        let format = gdi::GGO_NATIVE | gdi::GGO_UNHINTED;
        let mut index = MISSING_GLYPH;
        let mut metrics = gdi::GlyphMetrics::default();
        // SAFETY: one UTF-16 unit in and one index out, both ours; the outline
        // call with no buffer only measures, and the transform outlives it.
        let size = unsafe {
            gdi::GetGlyphIndicesW(
                self.dc,
                &raw const unit,
                1,
                &raw mut index,
                gdi::GGI_MARK_NONEXISTING_GLYPHS,
            );
            if index == MISSING_GLYPH {
                return None;
            }
            gdi::GetGlyphOutlineW(
                self.dc,
                u32::from(unit),
                format,
                &raw mut metrics,
                0,
                std::ptr::null_mut(),
                &raw const identity,
            )
        };
        if size == OUTLINE_FAILED || size > LARGEST_OUTLINE_BYTES {
            return None;
        }
        let mut bytes = vec![0u8; usize::try_from(size).ok()?];
        // SAFETY: the buffer is "size" bytes, the size the call just asked for,
        // and the call writes no more than that.
        let written = unsafe {
            gdi::GetGlyphOutlineW(
                self.dc,
                u32::from(unit),
                format,
                &raw mut metrics,
                size,
                bytes.as_mut_ptr().cast(),
                &raw const identity,
            )
        };
        if written != size {
            return None;
        }
        // The metrics' ink box and the traced outline are two measures of the same
        // glyph; the fit is only as good as the outline's proportions, so they are
        // made to agree before the outline is handed on.
        let ink_ems = [
            f64::from(metrics.black_box_x) / f64::from(EM_PIXELS),
            f64::from(metrics.black_box_y) / f64::from(EM_PIXELS),
        ];
        Some(Glyph {
            contours: stretch_to_ink(contours(&bytes)?, ink_ems),
            advance_ems: f64::from(metrics.cell_inc_x) / f64::from(EM_PIXELS),
        })
    }
}

#[cfg(windows)]
impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: both handles are ours, and neither is used after this.
        unsafe {
            gdi::DeleteDC(self.dc);
            gdi::DeleteObject(self.font);
        }
    }
}

#[cfg(windows)]
impl Fonts {
    /// The faces the host has, each opened once.
    #[must_use]
    pub fn open() -> Self {
        Self {
            letters: Font::open(Face::Letters),
            signs: Font::open(Face::Signs),
        }
    }

    /// The faces GDI actually gave, in the order they are asked for the letters and
    /// then for the signs: what a debug line reports, because a host that has
    /// neither Segoe face answers with one of its own.
    #[must_use]
    pub fn face_names(&self) -> Vec<String> {
        [self.letters.as_ref(), self.signs.as_ref()]
            .into_iter()
            .flatten()
            .map(Font::name)
            .collect()
    }
}

#[cfg(windows)]
impl GlyphProvider for Fonts {
    /// The character's outline from the first face that has it.
    fn glyph(&self, character: char) -> Option<Glyph> {
        let from = |font: &Option<Font>| font.as_ref()?.glyph(character);
        from(&self.letters).or_else(|| from(&self.signs))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Contour, EM_PIXELS, Edge, GlyphProvider, Glyphs, NoGlyphs, contours,
    };

    fn fixed(pixels: i32) -> [u8; 4] {
        (pixels << 16).to_le_bytes()
    }

    fn point(x: i32, y: i32) -> Vec<u8> {
        [fixed(x), fixed(y)].concat()
    }

    #[test]
    fn a_polygon_of_a_line_and_a_spline_is_closed_back_to_its_start() {
        let em = EM_PIXELS;
        let mut bytes = Vec::new();
        // One polygon: 16 header bytes, a line record of one point and a spline
        // record of three points.
        bytes.extend(56u32.to_le_bytes());
        bytes.extend(24u32.to_le_bytes());
        bytes.extend(point(0, 0));
        bytes.extend([1, 0, 1, 0]);
        bytes.extend(point(em, 0));
        bytes.extend([2, 0, 3, 0]);
        bytes.extend(point(em, em));
        bytes.extend(point(0, em));
        bytes.extend(point(0, em / 2));

        assert_eq!(
            contours(&bytes),
            Some(vec![Contour {
                start: [0.0, 0.0],
                edges: vec![
                    Edge::Line([1.0, 0.0]),
                    Edge::Curve {
                        control: [1.0, 1.0],
                        to: [0.5, 1.0],
                    },
                    Edge::Curve {
                        control: [0.0, 1.0],
                        to: [0.0, 0.5],
                    },
                    Edge::Line([0.0, 0.0]),
                ],
            }])
        );
    }

    #[test]
    fn a_record_past_the_buffer_is_refused() {
        let mut bytes = Vec::new();
        bytes.extend(64u32.to_le_bytes());
        bytes.extend(24u32.to_le_bytes());
        bytes.extend(point(0, 0));

        assert_eq!(contours(&bytes), None);
    }

    #[test]
    fn a_curve_count_past_its_polygon_is_refused() {
        // The first polygon's line names two points and holds one; the second
        // point would be the next polygon's header.
        let mut bytes = Vec::new();
        bytes.extend(28u32.to_le_bytes());
        bytes.extend(24u32.to_le_bytes());
        bytes.extend(point(0, 0));
        bytes.extend([1, 0, 2, 0]);
        bytes.extend(point(1, 1));
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(24u32.to_le_bytes());
        bytes.extend(point(0, 0));

        assert_eq!(contours(&bytes), None);
    }

    #[test]
    fn a_contour_closes_and_keeps_a_hole_the_other_way() {
        let square = |x: f64, size: f64| Contour {
            start: [x, 0.0],
            edges: vec![
                Edge::Line([x + size, 0.0]),
                Edge::Line([x + size, size]),
                Edge::Line([x, size]),
                Edge::Line([x, 0.0]),
            ],
        };
        let outer = square(0.0, 1.0);
        // The same square walked the other way round, which is what makes it a hole:
        // down the left side, across the bottom, up the right, and back along the top.
        let hole = Contour {
            start: [0.3, 0.0],
            edges: vec![
                Edge::Line([0.3, 0.4]),
                Edge::Line([0.7, 0.4]),
                Edge::Line([0.7, 0.0]),
                Edge::Line([0.3, 0.0]),
            ],
        };
        assert!(outer.closed());
        assert!(hole.closed());
        // A contour recorded without its closing edge is not closed, and the
        // writer closes it itself.
        let mut open = square(0.0, 1.0);
        open.edges.pop();
        assert!(!open.closed());
        // Its start, and the two points of each of its three edges.
        assert_eq!(open.points().count(), 7);
    }

    #[test]
    fn a_provider_without_fonts_has_no_glyph() {
        let none: &dyn GlyphProvider = &NoGlyphs;
        assert_eq!(none.glyph('A'), None);
        let empty = Glyphs::new();
        assert!(empty.is_empty());
        assert_eq!(Glyphs::len(&empty), 0);
        assert_eq!(empty.glyph('A'), None);
    }

    #[test]
    fn a_glyph_that_is_not_a_letter_is_refused() {
        // A square is a letter.
        let square = |width: f64, height: f64| super::Glyph {
            contours: vec![Contour {
                start: [0.0, 0.0],
                edges: vec![
                    Edge::Line([width, 0.0]),
                    Edge::Line([width, height]),
                    Edge::Line([0.0, height]),
                    Edge::Line([0.0, 0.0]),
                ],
            }],
            advance_ems: width + 0.1,
        };
        assert!(square(0.5, 0.7).is_letter());
        // A hairline: the shape a host answering in the wrong units leaves behind,
        // and the one that draws a key's name as a bar.
        assert!(!square(0.02, 0.7).is_letter());
        // A speck.
        assert!(!square(0.01, 0.01).is_letter());
        // Something a thousand ems tall.
        assert!(!square(500.0, 700.0).is_letter());
        // Nothing at all.
        assert!(
            !super::Glyph {
                contours: Vec::new(),
                advance_ems: 0.5,
            }
            .is_letter()
        );
        // And the books the debug line reports.
        let glyph = square(0.5, 0.7);
        assert_eq!(glyph.box_ems(), Some([0.0, 0.5, 0.0, 0.7]));
        assert_eq!(glyph.points(), 5);
    }

    #[test]
    fn an_outline_in_other_units_is_stretched_onto_its_ink_box() {
        // A square em, and a host that says its ink is 0.5 by 0.7 ems: the outline
        // is made to agree with the metrics, about its own centre.
        let glyph = super::Glyph {
            contours: vec![Contour {
                start: [-0.5, -0.5],
                edges: vec![
                    Edge::Line([0.5, -0.5]),
                    Edge::Line([0.5, 0.5]),
                    Edge::Line([-0.5, 0.5]),
                    Edge::Line([-0.5, -0.5]),
                ],
            }],
            advance_ems: 1.0,
        };
        let fixed = super::stretch_to_ink(glyph.contours.clone(), [0.5, 0.7]);
        let box_ = super::Contour::points(&fixed[0])
            .fold((f64::MAX, f64::MIN, f64::MAX, f64::MIN), |(lx, hx, ly, hy), [x, y]| {
                (lx.min(x), hx.max(x), ly.min(y), hy.max(y))
            });
        assert!((box_.1 - box_.0 - 0.5).abs() < 1e-9, "{box_:?}");
        assert!((box_.3 - box_.2 - 0.7).abs() < 1e-9, "{box_:?}");
        // Centred where it was.
        assert!(((box_.0 + box_.1) / 2.0).abs() < 1e-9);
        assert!(((box_.2 + box_.3) / 2.0).abs() < 1e-9);
        // A box that already agrees is left exactly as it came: no host is nudged
        // by the correction.
        let agree = super::Glyph {
            contours: vec![Contour {
                start: [0.0, 0.0],
                edges: vec![
                    Edge::Line([0.5, 0.0]),
                    Edge::Line([0.5, 0.7]),
                    Edge::Line([0.0, 0.7]),
                    Edge::Line([0.0, 0.0]),
                ],
            }],
            advance_ems: 0.6,
        };
        assert_eq!(
            super::stretch_to_ink(agree.contours.clone(), [0.5, 0.7]),
            agree.contours
        );
    }
}
