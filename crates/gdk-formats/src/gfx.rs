//! Scaleform GFx and SWF movies: the header, then the tag stream.
//!
//! A movie is a header followed by tags. The four signatures this module reads
//! are laid out the same way — three signature bytes, a version, a 32-bit
//! length, a frame rectangle, the frame rate and the frame count — and the
//! two `C` forms deflate the tag stream: `FWS`/`CWS` are SWF's, `GFX`/`CFX`
//! GFx's (the form the LarpCity reference reads). The length field is only
//! believed when it says something a movie could be
//! (`HEADER_BYTES..=MAX_DECLARED_BYTES`): a heap window that happens to
//! start with `FWS` carries another format's field there, and a length of
//! 1.7 GB is not a movie. When the field is not believed, or the bytes at
//! hand are shorter than it, the tags are walked to their end tag or to the
//! end of the bytes, and the summary reports what the walk found and how far
//! it went.
//!
//! `summary` reports what a movie holds without interpreting it: its header,
//! whether the rectangle is consistent, the length the header claims against
//! the length the walk used, how many tags of each code there are, and the
//! class names and ids it exports — which are listed even when the walk runs
//! off the end of the bytes. `glyphs` lists each exported class with the
//! characters it places, and `characters` the characters it defines. Nothing is
//! drawn and no script, font, bitmap or placement matrix is decoded.
//!
//! Two helpers serve a substitution of one movie for another: `names_movie`
//! is the header test the LarpCity reference makes before it trusts a buffer
//! (`GFX`/`FWS` style signature, and a length field equal to the size the
//! caller was told), and `recolor_fills` rewrites every solid fill colour of
//! every shape in place — same widths, so no tag moves and the result parses as
//! the movie it came from. Nothing else here writes.
//!
//! Compressed movies are inflated with `miniz_oxide`, as the hardware
//! decompression streams of `gdk-hle` are.
//!
//! Provenance: the tag stream's layout is the SWF file format's, and the
//! reading of it here follows the LarpCity "larp" project
//! (`larp_formats::gfx`, LarpCity, CNF, Darner; GPL-3.0-or-later),
//! re-implemented with this crate's idioms: shapes, sprites, placements and
//! class names are read the way it reads them, and the compressed form, the
//! `DefineShape`/`DefineShape2`/`DefineEditText` bodies, the length-trust rules
//! and the summary are added here. No code was copied. XCL (GPL-2.0-only) was
//! not consulted as code.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Range;

/// The bytes of a movie's header: the signature, a version and the length.
pub const HEADER_BYTES: usize = 8;

/// The longest length field this module believes: a length that says more is
/// another format's bytes, not a movie this module should read.
pub const MAX_DECLARED_BYTES: usize = 64 * 1024 * 1024;

/// The most this module inflates: a title movie is tens of KB.
pub const MAX_MOVIE_BYTES: usize = 16 * 1024 * 1024;

/// Tag codes this module reads by name.
pub const END: u16 = 0;
pub const SHOW_FRAME: u16 = 1;
const DEFINE_SHAPE: u16 = 2;
const PLACE_OBJECT: u16 = 4;
const REMOVE_OBJECT: u16 = 5;
const DEFINE_BITS: u16 = 6;
const SET_BACKGROUND_COLOR: u16 = 9;
const DO_ACTION: u16 = 12;
const DEFINE_BITS_LOSSLESS: u16 = 20;
const DEFINE_BITS_JPEG2: u16 = 21;
const DEFINE_SHAPE_2: u16 = 22;
pub const PLACE_OBJECT_2: u16 = 26;
const REMOVE_OBJECT_2: u16 = 28;
pub const DEFINE_SHAPE_3: u16 = 32;
const DEFINE_BITS_JPEG3: u16 = 35;
const DEFINE_BITS_LOSSLESS2: u16 = 36;
const DEFINE_EDIT_TEXT: u16 = 37;
pub const DEFINE_SPRITE: u16 = 39;
const FRAME_LABEL: u16 = 43;
const DEFINE_MORPH_SHAPE: u16 = 46;
const DEFINE_FONT_2: u16 = 48;
const EXPORT_ASSETS: u16 = 56;
const DO_INIT_ACTION: u16 = 59;
const DEFINE_FONT_3: u16 = 75;
const SYMBOL_CLASS: u16 = 76;
const PLACE_OBJECT_3: u16 = 70;
const DEFINE_FONT_4: u16 = 83;

/// A tag header's length field when the real length follows as a `u32`.
pub const LONG_TAG: u16 = 0x3f;

/// `PlaceObject2`/`PlaceObject3` flags: the placement moves and recolours the
/// character at its depth (or names a new one), names the character it
/// places, and clips the deeper characters.
const PLACE_MOVES: u8 = 0x01;
pub const PLACE_NAMES_CHARACTER: u8 = 0x02;
const PLACE_CLIPS: u8 = 0x40;

/// `DefineEditText` flags: which optional fields follow the flags.
const TEXT_HAS_FONT: u16 = 0x0001;
const TEXT_HAS_MAX_LENGTH: u16 = 0x0002;
const TEXT_HAS_COLOR: u16 = 0x0004;
const TEXT_HAS_TEXT: u16 = 0x0010;
const TEXT_HAS_FONT_CLASS: u16 = 0x8000;

/// How deep inside `DefineSprite` tags this module walks.
const MAX_SPRITE_DEPTH: u32 = 8;

/// The tags whose body starts with the id of the character they define:
/// shapes, morph shapes, bitmaps, fonts, texts, edit texts, sounds, buttons,
/// sprites, video streams and binary data.
const DEFINES: &[u16] = &[
    2, 6, 7, 10, 11, 14, 20, 21, 22, 32, 33, 34, 35, 36, 37, 39, 46, 48, 60, 75, 83, 84, 87, 90,
    91,
];

/// A movie header: what a stream says about itself before its tags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// `FWS`/`CWS` (SWF) or `GFX`/`CFX` (GFx): what the stream calls itself,
    /// as its first three bytes.
    pub signature: [u8; 3],
    /// The format version the movie is written in.
    pub version: u8,
    /// Whether the tag stream after the header is deflated.
    pub compressed: bool,
    /// The length the header gives, when it is believable: at least a header
    /// and at most `MAX_DECLARED_BYTES`. `None` when the field is nonsense,
    /// which is what a coincidental signature in other data looks like.
    pub declared_length: Option<u32>,
    /// The frame rectangle in twips, `(min_x, min_y, max_x, max_y)`, y down.
    pub frame_rect: [i32; 4],
    /// The frame rate in 8.8 fixed point, as the header stores it.
    pub frame_rate: u16,
    /// How many frames the movie's own timeline has, as the header says.
    pub frames: u16,
}

/// What `summary` reports about one movie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GfxSummary {
    /// The signature the movie gives.
    pub signature: [u8; 3],
    /// The format version the movie gives.
    pub version: u8,
    /// Whether its tag stream was deflated.
    pub compressed: bool,
    /// The frame count its header gives.
    pub frames: u16,
    /// The frame rate in 8.8 fixed point.
    pub frame_rate: u16,
    /// The frame rectangle in twips.
    pub frame_rect: [i32; 4],
    /// Whether the rectangle is consistent (`max >= min` on both axes). A
    /// coincidental signature or a wrong offset almost never gives one, so
    /// this is the first thing to check before trusting a candidate.
    pub rect_sane: bool,
    /// The length the header gives, when it is believable.
    pub declared_length: Option<u32>,
    /// How far the tag walk went, as an offset from the start of the movie,
    /// up to and including its end tag. Compare it with `declared_length`: a
    /// movie whose two agree is a whole movie with a truthful header.
    pub walked: usize,
    /// Whether the walk reached an end tag.
    pub complete: bool,
    /// How many tags of each code the stream holds, the tags of its sprites
    /// included, in code order. The end tag counts as code 0 and the frames
    /// of the movie's own timeline as code 1.
    pub tags: BTreeMap<u16, u32>,
    /// The class names the movie exports, in the order it lists them, even
    /// when the walk ran off the end of the bytes.
    pub classes: Vec<String>,
    /// The character ids of `classes`, one each, in the same order.
    pub class_ids: Vec<u16>,
    /// The bytes the tags were read from: the file's own for an uncompressed
    /// movie, the inflated ones for a compressed one.
    pub bytes: usize,
    /// Whether the walk ran off the end of the bytes before an end tag.
    pub truncated: bool,
}

/// One class a movie exports, and the characters it places.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glyph {
    /// The class name, as the class or export table gives it.
    pub name: String,
    /// The character the class names.
    pub character: u16,
    /// The placements of the character's own timeline, in the order its tags
    /// give them (a `DefineSprite`'s), removals included. Empty when the class
    /// names a shape, a text field or a bitmap, which have no timeline of
    /// their own.
    pub characters: Vec<PlaceObject>,
}

/// One placement tag of a timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaceObject {
    /// The frame of the timeline the placement is in, counted from 0.
    pub frame: u16,
    /// The depth it places at (deeper characters are drawn first).
    pub depth: u16,
    /// The character it places, when the tag names one.
    pub character: Option<u16>,
    /// The tag it came from: 4, 26 or 70 for a placement, 5 or 28 for a
    /// removal.
    pub tag: u16,
    /// What it does at its depth.
    pub change: Change,
}

/// What a placement tag does at its depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// A character placed at a free depth.
    Place,
    /// The character at the depth replaced by the named one.
    Replace,
    /// The character at the depth moved or recoloured.
    Modify,
    /// A character placed at a free depth as a mask over the deeper ones.
    Mask,
    /// The character at the depth removed.
    Remove,
}

/// A character a movie defines, as the tag that defines it names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Character {
    /// The id the defining tag gives it.
    pub id: u16,
    /// The tag that defines it.
    pub tag: u16,
    /// A shape's or a text field's bounds in twips; `None` for the
    /// definitions that have none of their own.
    pub bounds: Option<[i32; 4]>,
    /// A text field's font id, when its flags name one.
    pub font: Option<u16>,
    /// A text field's initial text, when its flags say it has one and the
    /// fields before it could be read.
    pub text: Option<String>,
    /// A sprite's own frame count.
    pub frames: Option<u16>,
}

/// Why a stream could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Fewer bytes than a header.
    ShortHeader(usize),
    /// A signature this module does not read.
    Signature([u8; 3]),
    /// A tag stream that does not inflate.
    Inflate(String),
    /// A compressed movie, which this module reads but does not rewrite: its
    /// tags would have to be deflated again after the change, and a movie is
    /// substituted over the title's own bytes as it stands.
    Compressed,
    /// A frame rectangle whose fields run past the bytes.
    FrameRect {
        /// Where the rectangle starts.
        at: usize,
    },
    /// A tag that runs past the end of a movie whose own length says where
    /// its end is: a broken movie, not a window that stops early.
    Tag {
        /// Where the tag starts.
        at: usize,
        /// Its code.
        code: u16,
        /// The body length it declares.
        len: usize,
    },
    /// A movie that claims to be whole and has no end tag.
    NoEndTag {
        /// Where the walk stopped.
        at: usize,
    },
    /// A shape the writer built that does not read back as one a player reads:
    /// its fills, its place records, or where its records end.
    Invalid {
        /// What the check found.
        reason: &'static str,
    },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ShortHeader(len) => {
                write!(f, "a movie needs {HEADER_BYTES} header bytes, not {len}")
            }
            Self::Signature(signature) => write!(
                f,
                "not a movie signature: {:?}",
                String::from_utf8_lossy(signature)
            ),
            Self::Inflate(error) => write!(f, "the tag stream does not inflate: {error}"),
            Self::Compressed => write!(f, "a compressed movie is read but not rewritten"),
            Self::FrameRect { at } => write!(f, "the frame rectangle at {at:#x} does not fit"),
            Self::Tag { at, code, len } => {
                write!(f, "the tag {code} at {at:#x} does not fit its {len} bytes")
            }
            Self::NoEndTag { at } => write!(f, "the tag stream ends at {at:#x} without an end tag"),
            Self::Invalid { reason } => {
                write!(f, "the shape does not read back as one: {reason}")
            }
        }
    }
}

impl std::error::Error for Error {}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

/// The NUL-terminated text at `at`, and where the next field starts.
fn text_at(bytes: &[u8], at: usize) -> Option<(String, usize)> {
    let rest = bytes.get(at..)?;
    let end = rest.iter().position(|&byte| byte == 0)?;
    let text = String::from_utf8_lossy(&rest[..end]).into_owned();
    Some((text, at + end + 1))
}

/// A bit reader for the fields the format packs into whole bytes: the frame
/// rectangle's four signed fields, MSB first, and the 5-bit width that says
/// how many bits each has.
struct Bits<'a> {
    bytes: &'a [u8],
    /// The byte the next bit is in.
    at: usize,
    /// How many of that byte's bits have been read.
    read: u32,
}

impl<'a> Bits<'a> {
    fn new(bytes: &'a [u8], at: usize) -> Self {
        Self {
            bytes,
            at,
            read: 0,
        }
    }

    /// The next `bits` bits as an unsigned number, at most 32 of them.
    fn unsigned(&mut self, bits: u32) -> Option<u32> {
        if bits > 32 {
            return None;
        }
        let mut value = 0u32;
        let mut left = bits;
        while left > 0 {
            let byte = u32::from(*self.bytes.get(self.at)?);
            let take = (8 - self.read).min(left);
            let shift = 8 - self.read - take;
            value = (value << take) | ((byte >> shift) & ((1 << take) - 1));
            self.read += take;
            left -= take;
            if self.read == 8 {
                self.at += 1;
                self.read = 0;
            }
        }
        Some(value)
    }

    /// The next `bits` bits as a signed number, sign-extended.
    fn signed(&mut self, bits: u32) -> Option<i32> {
        if bits == 0 {
            return Some(0);
        }
        let value = self.unsigned(bits)?;
        let shift = 32 - bits;
        Some(((value << shift) as i32) >> shift)
    }

    /// Past the next `bits` bits, without reading them.
    fn skip(&mut self, mut bits: u32) -> Option<()> {
        while bits > 0 {
            let take = bits.min(32);
            self.unsigned(take)?;
            bits -= take;
        }
        Some(())
    }

    /// Where the field just read ends: the next byte after it.
    fn end(&self) -> usize {
        self.at + usize::from(self.read > 0)
    }
}

/// Reads a `RECT` at `at`: a 5-bit field width, then four signed fields of
/// that many bits (up to 31 each), and where the next field starts.
fn rect(bytes: &[u8], at: usize) -> Option<([i32; 4], usize)> {
    let mut bits = Bits::new(bytes, at);
    let width = bits.unsigned(5)?;
    let mut fields = [0i32; 4];
    for field in &mut fields {
        *field = bits.signed(width)?;
    }
    Some((fields, bits.end()))
}

/// A tag of a stream: its code, where its header starts, and its body.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Tag {
    code: u16,
    start: usize,
    body: Range<usize>,
}

/// What a tag walk found: the tags it read, how far it went, and whether it
/// ended at an end tag.
#[derive(Clone, Debug)]
struct Walk {
    tags: Vec<Tag>,
    /// The offset the walk stopped at: after the end tag when it saw one.
    walked: usize,
    /// Whether it saw an end tag.
    ended: bool,
}

/// The tags in `range` of `bytes`, up to and including the first end tag.
///
/// The walk stops at the end tag or where the bytes end: a window that holds
/// the start of a movie is read as far as it goes, and `Walk::ended` says
/// whether the movie's own end was in it. `end_required` is set only for a
/// stream whose own header claims to be whole, where a tag past the range is
/// a broken movie rather than the edge of a window.
fn tags(bytes: &[u8], range: Range<usize>, end_required: bool) -> Result<Walk, Error> {
    if range.start > range.end || range.end > bytes.len() {
        return Err(Error::Tag {
            at: range.start,
            code: 0,
            len: 0,
        });
    }
    let mut found = Vec::new();
    let mut at = range.start;
    while at < range.end {
        let head = u16_at(bytes, at).ok_or(Error::Tag {
            at,
            code: 0,
            len: 0,
        })?;
        let code = head >> 6;
        let (body, len) = match head & LONG_TAG {
            LONG_TAG => {
                let len = u32_at(bytes, at + 2).ok_or(Error::Tag { at, code, len: 4 })?;
                let len = usize::try_from(len).map_err(|_| Error::Tag {
                    at,
                    code,
                    len: usize::MAX,
                })?;
                (at + 6, len)
            }
            short => (at + 2, usize::from(short)),
        };
        let Some(end) = body.checked_add(len).filter(|&end| end <= range.end) else {
            if end_required {
                return Err(Error::Tag { at, code, len });
            }
            break;
        };
        found.push(Tag {
            code,
            start: at,
            body: body..end,
        });
        at = end;
        if code == END {
            return Ok(Walk {
                tags: found,
                walked: at,
                ended: true,
            });
        }
    }
    if end_required {
        return Err(Error::NoEndTag { at });
    }
    Ok(Walk {
        tags: found,
        walked: at,
        ended: false,
    })
}

/// A movie's header, and the bytes its tags are read from: the file's own,
/// or its header followed by the inflated tag stream.
struct Stream<'a> {
    header: Header,
    bytes: Cow<'a, [u8]>,
    /// Where the first tag starts: after the frame rate and the frame count.
    first: usize,
    /// Whether the frame rectangle is consistent.
    rect_sane: bool,
    /// Whether the bytes claim to be a whole movie: a believable length the
    /// bytes reach.
    whole: bool,
}

impl<'a> Stream<'a> {
    fn new(file: &'a [u8]) -> Result<Self, Error> {
        let header = Header::parse(file)?;
        // The rectangle, the frame rate and the frame count are in the tag
        // stream's own bytes, which a compressed movie deflates.
        let bytes = if header.compressed {
            Cow::Owned(inflate(file)?)
        } else {
            Cow::Borrowed(file)
        };
        let (frame_rect, at) = rect(&bytes, HEADER_BYTES).ok_or(Error::FrameRect {
            at: HEADER_BYTES,
        })?;
        let frame_rate = u16_at(&bytes, at).ok_or(Error::FrameRect { at })?;
        let frames = u16_at(&bytes, at + 2).ok_or(Error::FrameRect { at })?;
        let rect_sane = frame_rect[0] <= frame_rect[2] && frame_rect[1] <= frame_rect[3];
        let whole = header
            .declared_length
            .is_some_and(|declared| declared as usize <= bytes.len());
        Ok(Self {
            header: Header {
                frame_rect,
                frame_rate,
                frames,
                ..header
            },
            bytes,
            first: at + 4,
            rect_sane,
            whole,
        })
    }

    /// The bytes the tags end at: the movie's own length when it is believed
    /// and the bytes reach it, else the bytes at hand.
    fn end(&self) -> usize {
        match self.header.declared_length {
            Some(declared) if self.whole => declared as usize,
            _ => self.bytes.len(),
        }
    }

    /// The movie's own tags.
    fn walk(&self) -> Result<Walk, Error> {
        tags(&self.bytes, self.first..self.end(), self.whole)
    }
}

impl Header {
    /// The header `bytes` starts with.
    fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let head = bytes
            .get(..HEADER_BYTES)
            .ok_or(Error::ShortHeader(bytes.len()))?;
        let signature = [head[0], head[1], head[2]];
        // SWF's two forms and GFx's are laid out the same way; the compressed
        // ones (CWS, CFX) deflate the tag stream after the header.
        let compressed = match &signature {
            b"FWS" | b"GFX" => false,
            b"CWS" | b"CFX" => true,
            _ => return Err(Error::Signature(signature)),
        };
        let declared = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
        // A length of 1.7 GB is not a movie: the field is believed only when
        // it says something a movie could be.
        let declared_length = usize::try_from(declared)
            .ok()
            .filter(|&declared| (HEADER_BYTES..=MAX_DECLARED_BYTES).contains(&declared))
            .map(|_| declared);
        Ok(Self {
            signature,
            version: head[3],
            compressed,
            declared_length,
            frame_rect: [0; 4],
            frame_rate: 0,
            frames: 0,
        })
    }
}

/// The whole movie with the tag stream of a compressed one inflated: its
/// plain header, then the inflated bytes, so every offset is the one the
/// uncompressed form would have.
fn inflate(file: &[u8]) -> Result<Vec<u8>, Error> {
    let body = file.get(HEADER_BYTES..).unwrap_or_default();
    let inflated = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(body, MAX_MOVIE_BYTES)
        .map_err(|error| Error::Inflate(format!("{error:?}")))?;
    let mut out = Vec::with_capacity(HEADER_BYTES + inflated.len());
    out.extend_from_slice(&file[..HEADER_BYTES]);
    out.extend_from_slice(&inflated);
    Ok(out)
}

/// `tag`'s body in `bytes`.
fn body<'a>(bytes: &'a [u8], tag: &Tag) -> Option<&'a [u8]> {
    bytes.get(tag.body.clone())
}

/// How many tags of each code `found` holds, the tags of the sprites among
/// them included, walked up to `MAX_SPRITE_DEPTH`. A sprite whose body does
/// not hold its own tags counts as one tag and is not walked.
fn count(bytes: &[u8], found: &[Tag], depth: u32, counts: &mut BTreeMap<u16, u32>) {
    for tag in found {
        *counts.entry(tag.code).or_insert(0) += 1;
        if tag.code != DEFINE_SPRITE || depth >= MAX_SPRITE_DEPTH {
            continue;
        }
        let Some(own) = body(bytes, tag) else {
            continue;
        };
        if own.len() < 4 {
            continue;
        }
        let Ok(walk) = tags(bytes, tag.body.start + 4..tag.body.end, false) else {
            continue;
        };
        count(bytes, &walk.tags, depth + 1, counts);
    }
}

/// A name table: a count, then a character id and a NUL-terminated name each.
/// A table that runs past its tag gives the names it read before it did, so a
/// window that cuts a class table still lists the classes in it.
fn name_table(bytes: &[u8], tag: &Tag) -> Vec<(u16, String)> {
    let Some(table) = body(bytes, tag) else {
        return Vec::new();
    };
    let Some(count) = u16_at(table, 0) else {
        return Vec::new();
    };
    let mut at = 2;
    let mut found = Vec::new();
    for _ in 0..usize::from(count) {
        let Some(id) = u16_at(table, at) else {
            break;
        };
        at += 2;
        let Some((name, next)) = text_at(table, at) else {
            break;
        };
        found.push((id, name));
        at = next;
    }
    found
}

/// The class names a movie exports with their character ids: its
/// `SymbolClass` and `ExportAssets` tables, in the order it lists them.
fn named_classes(bytes: &[u8], found: &[Tag]) -> Vec<(u16, String)> {
    let mut classes = Vec::new();
    for tag in found {
        if !matches!(tag.code, SYMBOL_CLASS | EXPORT_ASSETS) {
            continue;
        }
        classes.extend(name_table(bytes, tag));
    }
    classes
}

/// What a placement tag does: the character it names, its depth, and how it
/// changes the timeline. `None` when its body is too short for its fields.
fn placement(tag: &Tag, body: &[u8]) -> Option<(Option<u16>, u16, Change)> {
    match tag.code {
        // A character, then a depth.
        PLACE_OBJECT => Some((
            Some(u16_at(body, 0)?),
            u16_at(body, 2)?,
            Change::Place,
        )),
        // Flags, a depth, then the character when the flags name one; a
        // `PlaceObject3` has two bytes of flags before the depth.
        PLACE_OBJECT_2 | PLACE_OBJECT_3 => {
            let flags = *body.first()?;
            let at = if tag.code == PLACE_OBJECT_2 { 1 } else { 2 };
            let depth = u16_at(body, at)?;
            let character = if flags & PLACE_NAMES_CHARACTER != 0 {
                Some(u16_at(body, at + 2)?)
            } else {
                None
            };
            let change = match character {
                None => Change::Modify,
                Some(_) if flags & PLACE_MOVES != 0 => Change::Replace,
                Some(_) if flags & PLACE_CLIPS != 0 => Change::Mask,
                Some(_) => Change::Place,
            };
            Some((character, depth, change))
        }
        // A character, then a depth; or the depth alone.
        REMOVE_OBJECT => Some((
            Some(u16_at(body, 0)?),
            u16_at(body, 2)?,
            Change::Remove,
        )),
        REMOVE_OBJECT_2 => Some((None, u16_at(body, 0)?, Change::Remove)),
        _ => None,
    }
}

/// Bytes a MATRIX record occupies at `start`, or `None` when the fields run
/// past the body.
///
/// The record is its flags and then the fields those flags ask for: a scale, a
/// rotate-skew and a translation, each two fixed-point numbers preceded by the
/// width they are stored in. The record ends on the next byte boundary.
fn matrix_len(body: &[u8], start: usize) -> Option<usize> {
    let mut bits = Bits::new(body, start);
    if bits.unsigned(1)? != 0 {
        let width = bits.unsigned(5)?;
        bits.skip(width * 2)?;
    }
    if bits.unsigned(1)? != 0 {
        let width = bits.unsigned(5)?;
        bits.skip(width * 2)?;
    }
    let width = bits.unsigned(5)?;
    bits.skip(width * 2)?;
    Some(bits.end())
}

/// Where a `PlaceObject2`'s clip fields are, when it has any: the flags byte, and
/// the offset of the `ClipDepth` field, which follows the character, the matrix,
/// the ratio and the name.
///
/// `None` for another tag code, for a `PlaceObject3` (whose extra flags this does
/// not walk), for a body without the clip flag, for one whose fields run past it,
/// and for a placement with a colour transform or clip actions, whose lengths
/// this does not know: leaving such a record alone is better than rewriting it
/// wrong.
fn clip_fields(code: u16, body: &[u8]) -> Option<(u8, usize)> {
    if code != PLACE_OBJECT_2 {
        return None;
    }
    let flags = *body.first()?;
    if flags & PLACE_CLIPS == 0 {
        return None;
    }
    // A colour transform and clip actions come before and after the clip depth in
    // fields whose lengths are not walked here.
    if flags & 0x08 != 0 || flags & 0x80 != 0 {
        return None;
    }
    let mut at: usize = 3;
    if flags & PLACE_NAMES_CHARACTER != 0 {
        at = at.checked_add(2)?;
    }
    if flags & 0x04 != 0 {
        at = matrix_len(body, at)?;
    }
    if flags & 0x10 != 0 {
        at = at.checked_add(2)?;
    }
    if flags & 0x20 != 0 {
        let rest = body.get(at..)?;
        at = at.checked_add(rest.iter().position(|&byte| byte == 0)? + 1)?;
    }
    if at.checked_add(2)? > body.len() {
        return None;
    }
    Some((flags, at))
}

/// The depth a `PlaceObject2` clips the deeper characters to, when it clips
/// them at all: the `ClipDepth` field its flags say follows. `None` for a
/// placement that clips nothing, for another tag code, and for a record this
/// cannot walk.
#[must_use]
pub fn clip_depth_of(code: u16, body: &[u8]) -> Option<u16> {
    let (_, at) = clip_fields(code, body)?;
    u16_at(body, at)
}

/// A `PlaceObject2` body with its clip fields removed: the mask bit cleared and
/// the `ClipDepth` field dropped, every other byte kept as it was. `None` for
/// another tag code, for a `PlaceObject3` (its extra flags are not handled), or
/// for a body this cannot walk.
#[must_use]
pub fn without_clip_depth(code: u16, body: &[u8]) -> Option<Vec<u8>> {
    let (flags, clip_at) = clip_fields(code, body)?;
    let mut out = body.get(..clip_at)?.to_vec();
    out.first_mut().map(|first| *first = flags & !PLACE_CLIPS)?;
    out.extend_from_slice(body.get(clip_at.checked_add(2)?..)?);
    Some(out)
}

/// The placements of the timeline `found` holds: the frame each is in is how many
/// `ShowFrame` tags came before it.
fn placements(bytes: &[u8], found: &[Tag]) -> Vec<PlaceObject> {
    let mut placed = Vec::new();
    let mut frame = 0u16;
    for tag in found {
        if tag.code == SHOW_FRAME {
            frame = frame.saturating_add(1);
            continue;
        }
        if !matches!(
            tag.code,
            PLACE_OBJECT | PLACE_OBJECT_2 | PLACE_OBJECT_3 | REMOVE_OBJECT | REMOVE_OBJECT_2
        ) {
            continue;
        }
        let Some(own) = body(bytes, tag) else {
            continue;
        };
        let Some((character, depth, change)) = placement(tag, own) else {
            continue;
        };
        placed.push(PlaceObject {
            frame,
            depth,
            character,
            tag: tag.code,
            change,
        });
    }
    placed
}

/// What a text field's flags and fields say, as far as they can be read: each
/// optional field is read only when its flag is set and the bytes before it
/// lasted, and a field that runs short ends the read rather than the movie.
fn edit_text(bytes: &[u8], tag: &Tag) -> Option<Character> {
    let id = u16_at(bytes, 0)?;
    let (bounds, at) = rect(bytes, 2)?;
    let mut character = Character {
        id,
        tag: tag.code,
        bounds: Some(bounds),
        font: None,
        text: None,
        frames: None,
    };
    let Some(flags) = u16_at(bytes, at) else {
        return Some(character);
    };
    let mut at = at + 2;
    if flags & TEXT_HAS_FONT != 0 {
        character.font = u16_at(bytes, at);
        at += 2;
    }
    if flags & TEXT_HAS_FONT_CLASS != 0 {
        let Some((_, next)) = text_at(bytes, at) else {
            return Some(character);
        };
        at = next;
    }
    if flags & TEXT_HAS_MAX_LENGTH != 0 {
        at += 2;
    }
    if flags & TEXT_HAS_COLOR != 0 {
        at += 4;
    }
    // The variable name is always there, the initial text only when the
    // flags say so.
    let Some((_, next)) = text_at(bytes, at) else {
        return Some(character);
    };
    at = next;
    if flags & TEXT_HAS_TEXT != 0 {
        character.text = text_at(bytes, at).map(|(text, _)| text);
    }
    Some(character)
}

/// The character a defining tag introduces, with the fields this module reads
/// for the kinds it knows. `None` when its body is too short for its id.
fn defined(bytes: &[u8], tag: &Tag) -> Option<Character> {
    match tag.code {
        DEFINE_EDIT_TEXT => edit_text(bytes, tag),
        DEFINE_SHAPE | DEFINE_SHAPE_2 | DEFINE_SHAPE_3 => {
            let id = u16_at(bytes, 0)?;
            let (bounds, _) = rect(bytes, 2)?;
            Some(Character {
                id,
                tag: tag.code,
                bounds: Some(bounds),
                font: None,
                text: None,
                frames: None,
            })
        }
        DEFINE_SPRITE => Some(Character {
            id: u16_at(bytes, 0)?,
            tag: tag.code,
            bounds: None,
            font: None,
            text: None,
            frames: u16_at(bytes, 2),
        }),
        _ => Some(Character {
            id: u16_at(bytes, 0)?,
            tag: tag.code,
            bounds: None,
            font: None,
            text: None,
            frames: None,
        }),
    }
}

/// A shape's fill style types: a solid colour, the three gradients, and the
/// four bitmap forms.
pub const FILL_SOLID: u8 = 0x00;
const FILL_LINEAR: u8 = 0x10;
const FILL_FOCAL: u8 = 0x13;
const FILL_TILED: u8 = 0x40;
const FILL_CLIPPED: u8 = 0x43;

/// A `MATRIX` at `at`: the scale and the rotation, each a flag and, when it is
/// set, a width and two fields of that width, then the width of the
/// translation and its two fields. Packs its fields into bits, so it ends
/// anywhere. `None` when the bits run past the bytes.
fn matrix(bytes: &[u8], at: usize) -> Option<usize> {
    let mut bits = Bits::new(bytes, at);
    for _ in 0..2 {
        if bits.unsigned(1)? == 1 {
            let width = bits.unsigned(5)?;
            bits.signed(width)?;
            bits.signed(width)?;
        }
    }
    let width = bits.unsigned(5)?;
    bits.signed(width)?;
    bits.signed(width)?;
    Some(bits.end())
}

/// The solid fill colours of a shape's body, as `(offset, width)` from the front
/// of the body: a `DefineShape2` stores RGB and a `DefineShape3` RGBA, so the
/// width is 3 or 4. The styles the body does not hold a solid colour for are
/// walked over — a gradient's matrix, focal point and stops, a bitmap fill's
/// matrix and id — and the styles after them are still found.
///
/// `None` when a style is not one this module reads: its length is then
/// unknown, so the styles after it cannot be located and the shape is left
/// alone whole rather than rewritten at guessed offsets.
fn solid_fills(body: &[u8], rgba: bool) -> Option<Vec<(usize, usize)>> {
    // A shape's body: the id of the character it defines, then its bounds.
    let mut at = rect(body, 2)?.1;
    let width = if rgba { 4 } else { 3 };
    let count = *body.get(at)?;
    at += 1;
    let count = if count == u8::MAX {
        // The extended form: a `u16` count of styles after the marker.
        let extended = u16_at(body, at)?;
        at += 2;
        usize::from(extended)
    } else {
        usize::from(count)
    };
    let mut colours = Vec::new();
    for _ in 0..count {
        let style = *body.get(at)?;
        at += 1;
        match style {
            FILL_SOLID => {
                colours.push((at, width));
                at = at.checked_add(width).filter(|&end| end <= body.len())?;
            }
            FILL_LINEAR..=FILL_FOCAL => {
                at = matrix(body, at)?;
                if style == FILL_FOCAL {
                    // The focal point is a `FIXED8` between the matrix and the
                    // stops.
                    at = at.checked_add(2).filter(|&end| end <= body.len())?;
                }
                // The stops: a count, then a colour and a ratio each.
                let stops = usize::from(*body.get(at)?);
                at += 1;
                at = stops
                    .checked_mul(width + 1)?
                    .checked_add(at)
                    .filter(|&end| end <= body.len())?;
            }
            FILL_TILED..=FILL_CLIPPED => {
                // A matrix, then the id of the bitmap the fill tiles.
                at = matrix(body, at)?;
                at = at.checked_add(2).filter(|&end| end <= body.len())?;
            }
            _ => return None,
        }
    }
    Some(colours)
}

/// Where the solid fill colours of the shapes in `found` are, in `bytes`, and
/// those of the shapes in their sprites' own timelines, walked to
/// `MAX_SPRITE_DEPTH`. A shape whose fill array cannot be read contributes
/// nothing and does not stop the walk.
fn fill_colours(bytes: &[u8], found: &[Tag], depth: u32, out: &mut Vec<(usize, usize)>) {
    for tag in found {
        if !matches!(tag.code, DEFINE_SHAPE_2 | DEFINE_SHAPE_3) {
            if tag.code != DEFINE_SPRITE || depth >= MAX_SPRITE_DEPTH {
                continue;
            }
            let Some(own) = body(bytes, tag) else {
                continue;
            };
            if own.len() < 4 {
                continue;
            }
            let Ok(walk) = tags(bytes, tag.body.start + 4..tag.body.end, false) else {
                continue;
            };
            fill_colours(bytes, &walk.tags, depth + 1, out);
            continue;
        }
        let Some(own) = body(bytes, tag) else {
            continue;
        };
        let Some(colours) = solid_fills(own, tag.code == DEFINE_SHAPE_3) else {
            continue;
        };
        out.extend(
            colours
                .into_iter()
                .map(|(at, width)| (tag.body.start + at, width)),
        );
    }
}

/// What `bytes` holds: its header, the length the header claims against the
/// length the tags use, the tags of each code it has, and its exported class
/// names.
///
/// `Err` when the bytes are not a movie this module can read: a signature it
/// does not know, a stream that does not inflate, a frame rectangle that does
/// not fit, or a stream whose own header claims to be whole and is not (a tag
/// past that length, or no end tag). A window that stops early is read as far
/// as it goes, with `GfxSummary::complete` unset and the classes it reached
/// still listed.
pub fn summary(bytes: &[u8]) -> Result<GfxSummary, Error> {
    let stream = Stream::new(bytes)?;
    let walk = stream.walk()?;
    let mut counts = BTreeMap::new();
    count(&stream.bytes, &walk.tags, 0, &mut counts);
    let classes = named_classes(&stream.bytes, &walk.tags);
    Ok(GfxSummary {
        signature: stream.header.signature,
        version: stream.header.version,
        compressed: stream.header.compressed,
        frames: stream.header.frames,
        frame_rate: stream.header.frame_rate,
        frame_rect: stream.header.frame_rect,
        rect_sane: stream.rect_sane,
        declared_length: stream.header.declared_length,
        walked: walk.walked,
        complete: walk.ended,
        tags: counts,
        classes: classes.iter().map(|(_, name)| name.clone()).collect(),
        class_ids: classes.iter().map(|(id, _)| *id).collect(),
        bytes: stream.bytes.len(),
        truncated: !walk.ended,
    })
}

/// The classes `bytes` exports, each with the placements of the timeline of the
/// character it names.
pub fn glyphs(bytes: &[u8]) -> Result<Vec<Glyph>, Error> {
    let stream = Stream::new(bytes)?;
    let walk = stream.walk()?;
    let mut glyphs = Vec::new();
    for (character, name) in named_classes(&stream.bytes, &walk.tags) {
        let mut placed = Vec::new();
        for tag in &walk.tags {
            if tag.code != DEFINE_SPRITE {
                continue;
            }
            let Some(own) = body(&stream.bytes, tag) else {
                continue;
            };
            if u16_at(own, 0) != Some(character) {
                continue;
            }
            if let Ok(own) = tags(&stream.bytes, tag.body.start + 4..tag.body.end, false) {
                placed = placements(&stream.bytes, &own.tags);
            }
            break;
        }
        glyphs.push(Glyph {
            name,
            character,
            characters: placed,
        });
    }
    Ok(glyphs)
}

/// The characters `bytes` defines, as its own tags name them, in the order it
/// defines them.
pub fn characters(bytes: &[u8]) -> Result<Vec<Character>, Error> {
    let stream = Stream::new(bytes)?;
    let walk = stream.walk()?;
    let mut characters = Vec::new();
    for tag in &walk.tags {
        if !DEFINES.contains(&tag.code) {
            continue;
        }
        if let Some(character) = body(&stream.bytes, tag).and_then(|own| defined(own, tag)) {
            characters.push(character);
        }
    }
    Ok(characters)
}

/// One tag of a movie as it sits in the bytes: its code, where its tag header
/// starts, and the range its body occupies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagSpan {
    /// The tag's code.
    pub code: u16,
    /// The tag's header: two bytes, or six for a tag whose length follows as a
    /// `u32`.
    pub header: Range<usize>,
    /// The tag's body, without its header.
    pub body: Range<usize>,
}

/// A movie's tags as they sit in its bytes, and where they start, so a writer
/// can take a movie apart and put it back together byte for byte: the bytes
/// from the header to `first` are the frame rectangle, the frame rate and the
/// frame count, and every tag body is copied as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagStream {
    /// The movie's header, as it gave it.
    pub header: Header,
    /// Where the first tag starts: after the frame rectangle, the frame rate
    /// and the frame count.
    pub first: usize,
    /// The tags, in the order the movie holds them.
    pub tags: Vec<TagSpan>,
    /// Where the walk stopped: after the end tag, or at the end of the bytes.
    pub walked: usize,
}

/// The tags of `bytes`, with the ranges their bodies occupy, so a writer can
/// reassemble the movie around them.
///
/// `Err` as [`summary`] errs, and `Error::Compressed` for a `CWS`/`CFX`
/// movie: its tags are the inflated ones, whose offsets are not the file's, and
/// a deflated movie is not what a substitution puts in place.
pub fn tag_stream(bytes: &[u8]) -> Result<TagStream, Error> {
    let stream = Stream::new(bytes)?;
    if stream.header.compressed {
        return Err(Error::Compressed);
    }
    let walk = stream.walk()?;
    Ok(TagStream {
        header: stream.header,
        first: stream.first,
        tags: walk
            .tags
            .iter()
            .map(|tag| TagSpan {
                code: tag.code,
                header: tag.start..tag.body.start,
                body: tag.body.clone(),
            })
            .collect(),
        walked: walk.walked,
    })
}

/// Whether `code` is a tag that introduces a character, whose body starts with
/// the id it defines.
#[must_use]
pub fn defines_character(code: u16) -> bool {
    DEFINES.contains(&code)
}

/// The id of the character a tag of `code` introduces, when its body holds one.
#[must_use]
pub fn defined_id(code: u16, body: &[u8]) -> Option<u16> {
    if defines_character(code) {
        u16_at(body, 0)
    } else {
        None
    }
}

/// Whether `code` is one of the three shape tags, whose bodies hold bounds and
/// fill styles.
#[must_use]
pub fn defines_shape(code: u16) -> bool {
    matches!(code, DEFINE_SHAPE | DEFINE_SHAPE_2 | DEFINE_SHAPE_3)
}

/// Whether `code` is the sprite tag, whose body is a timeline of its own.
#[must_use]
pub fn defines_sprite(code: u16) -> bool {
    code == DEFINE_SPRITE
}

/// The tags of a `DefineSprite`'s own timeline: the bytes after its id and frame
/// count, walked to their end tag. The spans are offsets into `body`.
///
/// `Err` when the body is too short to hold its id and frame count, or when a
/// tag of the timeline runs past the body.
pub fn sprite_timeline(body: &[u8]) -> Result<Vec<TagSpan>, Error> {
    if body.len() < 4 {
        return Err(Error::Tag {
            at: 0,
            code: DEFINE_SPRITE,
            len: body.len(),
        });
    }
    let walk = tags(body, 4..body.len(), false)?;
    Ok(walk
        .tags
        .iter()
        .map(|tag| TagSpan {
            code: tag.code,
            header: tag.start..tag.body.start,
            body: tag.body.clone(),
        })
        .collect())
}

/// The character a placement tag names, its depth, and what it does, from the
/// tag's code and body. `None` for a tag that places nothing, or a body too short
/// for the fields its flags ask for.
#[must_use]
pub fn placement_of(code: u16, body: &[u8]) -> Option<(Option<u16>, u16, Change)> {
    let tag = Tag {
        code,
        start: 0,
        body: 0..body.len(),
    };
    placement(&tag, body)
}

/// Whether `header`, a movie's first [`HEADER_BYTES`] bytes, names a movie of
/// exactly `len` bytes: a signature this module reads, and a length field that
/// says `len`.
///
/// This is the check the LarpCity reference makes before it trusts a buffer it
/// was told holds the icon movie (`gfx::names_movie`), and the one a
/// substitution has to pass: it is what says the bytes at an address really are
/// the movie whose size it was given, rather than whatever the store's buffer
/// holds now.
#[must_use]
pub fn names_movie(header: &[u8], len: usize) -> bool {
    let Ok(parsed) = Header::parse(header) else {
        return false;
    };
    parsed
        .declared_length
        .is_some_and(|declared| usize::try_from(declared).is_ok_and(|declared| declared == len))
}

/// Rewrites the solid fill colours of every shape in `movie`: `rgb` for each,
/// and `alpha` for the shapes whose third form stores one.
///
/// Gradients and bitmap fills are walked over and left alone, and a shape whose
/// fill array holds a style this module does not read is left alone whole (see
/// [`solid_fills`]). Every colour is the width of the field it replaces, so no
/// tag moves, no length field changes, and the result parses exactly as the
/// movie it came from did: a caller can substitute the bytes it transformed.
///
/// Returns how many colours were rewritten.
///
/// `Err` when the bytes are not a movie this module reads ([`summary`]'s
/// errors), and `Error::Compressed` for a `CWS`/`CFX` movie: its tags are the
/// inflated ones, whose offsets are not the file's, and a deflated movie is not
/// what a substitution puts in place.
pub fn recolor_fills(movie: &mut [u8], rgb: [u8; 3], alpha: u8) -> Result<usize, Error> {
    // The walk borrows the movie; the colours are offsets, so the borrow ends
    // before anything is written.
    let found = {
        let stream = Stream::new(movie)?;
        if stream.header.compressed {
            return Err(Error::Compressed);
        }
        let walk = stream.walk()?;
        let mut found = Vec::new();
        fill_colours(&stream.bytes, &walk.tags, 0, &mut found);
        found
    };
    let mut rewrote = 0;
    for (at, width) in found {
        let Some(colour) = movie.get_mut(at..at + width) else {
            continue;
        };
        match width {
            4 => colour.copy_from_slice(&[rgb[0], rgb[1], rgb[2], alpha]),
            _ => colour.copy_from_slice(&rgb),
        }
        rewrote += 1;
    }
    Ok(rewrote)
}

/// The name of a tag code this module knows, for a summary's output.
#[must_use]
pub fn tag_name(code: u16) -> Option<&'static str> {
    Some(match code {
        END => "End",
        SHOW_FRAME => "ShowFrame",
        DEFINE_SHAPE => "DefineShape",
        PLACE_OBJECT => "PlaceObject",
        REMOVE_OBJECT => "RemoveObject",
        DEFINE_BITS => "DefineBits",
        SET_BACKGROUND_COLOR => "SetBackgroundColor",
        DO_ACTION => "DoAction",
        DEFINE_BITS_LOSSLESS => "DefineBitsLossless",
        DEFINE_BITS_JPEG2 => "DefineBitsJPEG2",
        DEFINE_SHAPE_2 => "DefineShape2",
        PLACE_OBJECT_2 => "PlaceObject2",
        REMOVE_OBJECT_2 => "RemoveObject2",
        DEFINE_SHAPE_3 => "DefineShape3",
        DEFINE_BITS_JPEG3 => "DefineBitsJPEG3",
        DEFINE_BITS_LOSSLESS2 => "DefineBitsLossless2",
        DEFINE_EDIT_TEXT => "DefineEditText",
        DEFINE_SPRITE => "DefineSprite",
        FRAME_LABEL => "FrameLabel",
        DEFINE_MORPH_SHAPE => "DefineMorphShape",
        DEFINE_FONT_2 => "DefineFont2",
        EXPORT_ASSETS => "ExportAssets",
        DO_INIT_ACTION => "DoInitAction",
        PLACE_OBJECT_3 => "PlaceObject3",
        DEFINE_FONT_3 => "DefineFont3",
        SYMBOL_CLASS => "SymbolClass",
        DEFINE_FONT_4 => "DefineFont4",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes of a frame rectangle whose four fields are 15 bits each and
    /// zero: the width most of the tests' movies use.
    const RECT: [u8; 9] = [0x78, 0, 0, 0, 0, 0, 0, 0, 0];

    /// A tag of `code` with `body` appended to `out`.
    fn tag(out: &mut Vec<u8>, code: u16, body: &[u8]) {
        match u16::try_from(body.len()) {
            Ok(len) if len < LONG_TAG => out.extend_from_slice(&((code << 6) | len).to_le_bytes()),
            _ => {
                out.extend_from_slice(&((code << 6) | LONG_TAG).to_le_bytes());
                out.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
            }
        }
        out.extend_from_slice(body);
    }

    /// A frame rectangle of `width`-bit fields, packed MSB first as the format
    /// does.
    fn rect_bytes(width: u32, fields: [i32; 4]) -> Vec<u8> {
        let mut bits: Vec<bool> = Vec::new();
        let push = |bits: &mut Vec<bool>, value: u32, count: u32| {
            for shift in (0..count).rev() {
                bits.push((value >> shift) & 1 == 1);
            }
        };
        push(&mut bits, width, 5);
        for field in fields {
            push(&mut bits, (field as u32) & ((1 << width) - 1), width);
        }
        let mut out = vec![0u8; bits.len().div_ceil(8)];
        for (at, bit) in bits.iter().enumerate() {
            if *bit {
                out[at / 8] |= 0x80 >> (at % 8);
            }
        }
        out
    }

    /// A movie whose tags are `tags`, over the rectangle `rect`, with `frames`
    /// frames and a header that gives the movie's own length.
    fn movie_with(rect: &[u8], tags: &[(u16, Vec<u8>)], frames: u16) -> Vec<u8> {
        let mut out = vec![b'F', b'W', b'S', 9, 0, 0, 0, 0];
        out.extend_from_slice(rect);
        out.extend_from_slice(&0x1800u16.to_le_bytes());
        out.extend_from_slice(&frames.to_le_bytes());
        for (code, body) in tags {
            tag(&mut out, *code, body);
        }
        let len = u32::try_from(out.len()).unwrap();
        out[4..8].copy_from_slice(&len.to_le_bytes());
        out
    }

    /// An uncompressed movie of one frame at 24 fps whose tags are `tags`.
    fn movie_of(tags: &[(u16, Vec<u8>)]) -> Vec<u8> {
        movie_with(&RECT, tags, 1)
    }

    /// A `DefineShape3` body for `id`: its id and a zeroed frame rectangle.
    fn shape_body(id: u16) -> Vec<u8> {
        let mut body = id.to_le_bytes().to_vec();
        body.extend_from_slice(&RECT);
        body
    }

    /// A class table of one name for the character `id`.
    fn class_body(id: u16, name: &str) -> Vec<u8> {
        let mut body = 1u16.to_le_bytes().to_vec();
        body.extend_from_slice(&id.to_le_bytes());
        body.extend_from_slice(name.as_bytes());
        body.push(0);
        body
    }

    /// The movie the tests read: a shape, a sprite that places it, and the
    /// class the sprite is exported under.
    fn icon_movie() -> Vec<u8> {
        let mut sprite = 2u16.to_le_bytes().to_vec();
        sprite.extend_from_slice(&1u16.to_le_bytes());
        tag(&mut sprite, PLACE_OBJECT_2, &[PLACE_NAMES_CHARACTER, 1, 0, 1, 0]);
        tag(&mut sprite, SHOW_FRAME, &[]);
        tag(&mut sprite, END, &[]);
        movie_of(&[
            (DEFINE_SHAPE_3, shape_body(1)),
            (DEFINE_SPRITE, sprite),
            (SYMBOL_CLASS, class_body(2, "Icon")),
            (END, Vec::new()),
        ])
    }

    #[test]
    fn a_small_movie_summarises_its_header_tags_and_classes() {
        let movie = icon_movie();
        let summary = crate::gfx::summary(&movie).unwrap();
        assert_eq!(summary.signature, *b"FWS");
        assert_eq!(summary.version, 9);
        assert!(!summary.compressed);
        assert_eq!(summary.frames, 1);
        assert_eq!(summary.frame_rate, 0x1800);
        assert_eq!(summary.frame_rect, [0; 4]);
        assert!(summary.rect_sane);
        assert_eq!(summary.bytes, movie.len());
        // The header's length and the walk's agree: a whole movie.
        assert_eq!(summary.declared_length, Some(u32::try_from(movie.len()).unwrap()));
        assert_eq!(summary.walked, movie.len());
        assert!(summary.complete);
        assert!(!summary.truncated);
        // The sprite's own tags count too: its end tag is the second of each.
        assert_eq!(summary.tags.get(&END), Some(&2));
        assert_eq!(summary.tags.get(&SHOW_FRAME), Some(&1));
        assert_eq!(summary.tags.get(&DEFINE_SHAPE_3), Some(&1));
        assert_eq!(summary.tags.get(&DEFINE_SPRITE), Some(&1));
        assert_eq!(summary.tags.get(&PLACE_OBJECT_2), Some(&1));
        assert_eq!(summary.tags.get(&SYMBOL_CLASS), Some(&1));
        assert_eq!(summary.classes, vec!["Icon".to_owned()]);
        assert_eq!(summary.class_ids, vec![2]);

        let found = characters(&movie).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].id, 1);
        assert_eq!(found[0].tag, DEFINE_SHAPE_3);
        assert_eq!(found[0].bounds, Some([0; 4]));
        assert_eq!(found[1].id, 2);
        assert_eq!(found[1].tag, DEFINE_SPRITE);
        assert_eq!(found[1].frames, Some(1));
        assert_eq!(found[1].bounds, None);

        let glyphs = glyphs(&movie).unwrap();
        assert_eq!(glyphs.len(), 1);
        assert_eq!(glyphs[0].name, "Icon");
        assert_eq!(glyphs[0].character, 2);
        assert_eq!(
            glyphs[0].characters,
            vec![PlaceObject {
                frame: 0,
                depth: 1,
                character: Some(1),
                tag: PLACE_OBJECT_2,
                change: Change::Place,
            }]
        );

        // The GFx spelling of an uncompressed movie reads the same.
        let mut gfx = movie.clone();
        gfx[0..3].copy_from_slice(b"GFX");
        assert_eq!(crate::gfx::summary(&gfx).unwrap().signature, *b"GFX");
        assert_eq!(crate::gfx::summary(&gfx).unwrap().classes, summary.classes);
    }

    #[test]
    fn a_compressed_movie_reads_as_the_uncompressed_one() {
        let plain = icon_movie();
        let deflated = miniz_oxide::deflate::compress_to_vec_zlib(&plain[HEADER_BYTES..], 6);
        let mut compressed = plain[..HEADER_BYTES].to_vec();
        compressed[0] = b'C';
        compressed.extend_from_slice(&deflated);
        let summary = crate::gfx::summary(&compressed).unwrap();
        assert!(summary.compressed);
        assert_eq!(summary.signature, *b"CWS");
        assert_eq!(summary.bytes, plain.len());
        assert_eq!(summary.frames, 1);
        assert_eq!(summary.frame_rect, [0; 4]);
        assert_eq!(summary.classes, vec!["Icon".to_owned()]);
        assert_eq!(summary.tags.get(&DEFINE_SPRITE), Some(&1));
        assert!(summary.complete);
        // The GFx spelling of the compressed form, too.
        let mut cfx = compressed.clone();
        cfx[0..3].copy_from_slice(b"CFX");
        assert_eq!(crate::gfx::summary(&cfx).unwrap().classes, summary.classes);
    }

    #[test]
    fn a_place_object_3_placement_and_a_removal_are_read() {
        let mut sprite = 2u16.to_le_bytes().to_vec();
        sprite.extend_from_slice(&2u16.to_le_bytes());
        tag(&mut sprite, PLACE_OBJECT_3, &[PLACE_NAMES_CHARACTER, 0, 3, 0, 9, 0]);
        tag(&mut sprite, SHOW_FRAME, &[]);
        tag(&mut sprite, REMOVE_OBJECT_2, &[3, 0]);
        tag(&mut sprite, END, &[]);
        let movie = movie_of(&[
            (DEFINE_SPRITE, sprite),
            (SYMBOL_CLASS, class_body(2, "Button")),
            (END, Vec::new()),
        ]);
        let glyphs = glyphs(&movie).unwrap();
        assert_eq!(glyphs.len(), 1);
        assert_eq!(glyphs[0].name, "Button");
        assert_eq!(
            glyphs[0].characters,
            vec![
                PlaceObject {
                    frame: 0,
                    depth: 3,
                    character: Some(9),
                    tag: PLACE_OBJECT_3,
                    change: Change::Place,
                },
                PlaceObject {
                    frame: 1,
                    depth: 3,
                    character: None,
                    tag: REMOVE_OBJECT_2,
                    change: Change::Remove,
                },
            ]
        );
    }

    #[test]
    fn a_clip_depth_field_is_dropped_and_nothing_else_is_touched() {
        // A placement that clips, names its character and has no matrix: the
        // flags, the depth, the character and the clip depth.
        let body = [0x42u8, 0x02, 0x00, 0x91, 0x00, 0x03, 0x03];
        assert_eq!(clip_depth_of(PLACE_OBJECT_2, &body), Some(0x0303));
        let stripped = without_clip_depth(PLACE_OBJECT_2, &body).unwrap();
        assert_eq!(stripped.len(), body.len() - 2, "the clip depth is gone");
        assert_eq!(stripped[0], 0x02, "the clip flag is cleared");
        assert_eq!(&stripped[1..], &body[1..5], "every other byte is the one it was");
        assert_eq!(clip_depth_of(PLACE_OBJECT_2, &stripped), None);
        // The same with the matrix the sheet's own icons carry: the fields before
        // the clip depth have widths the flags give, and the walk has to reach the
        // clip depth through them.
        let placed = [
            0x06u8, 0x02, 0x00, 0x91, 0x00, 0xc9, 0x00, 0x00, 0x40, 0x00, 0x01, 0x00,
        ];
        let mut clipping = placed.to_vec();
        clipping[0] |= 0x40;
        clipping.extend_from_slice(&[0x03, 0x00]);
        assert_eq!(clip_depth_of(PLACE_OBJECT_2, &clipping), Some(3));
        assert_eq!(
            without_clip_depth(PLACE_OBJECT_2, &clipping).as_deref(),
            Some(&placed[..]),
            "the matrix is walked to its end and everything else is kept"
        );
        // A placement that clips nothing is not rewritten, and neither is another
        // tag code: nothing changes what is not a mask.
        assert_eq!(without_clip_depth(PLACE_OBJECT_2, &placed), None);
        assert_eq!(without_clip_depth(PLACE_OBJECT_3, &clipping), None);
        // A body that ends before its clip depth is left alone rather than guessed at.
        assert_eq!(without_clip_depth(PLACE_OBJECT_2, &body[..6]), None);
    }

    #[test]
    fn a_text_field_is_read_with_its_font_and_text() {
        let mut body = 7u16.to_le_bytes().to_vec();
        body.extend_from_slice(&RECT);
        body.extend_from_slice(&(TEXT_HAS_FONT | TEXT_HAS_TEXT).to_le_bytes());
        body.extend_from_slice(&3u16.to_le_bytes());
        body.extend_from_slice(b"variable\0");
        body.extend_from_slice(b"Hi\0");
        let movie = movie_of(&[(DEFINE_EDIT_TEXT, body), (END, Vec::new())]);
        let found = characters(&movie).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, 7);
        assert_eq!(found[0].tag, DEFINE_EDIT_TEXT);
        assert_eq!(found[0].bounds, Some([0; 4]));
        assert_eq!(found[0].font, Some(3));
        assert_eq!(found[0].text.as_deref(), Some("Hi"));
    }

    #[test]
    fn a_window_that_stops_early_lists_the_classes_it_reached() {
        let movie = icon_movie();
        // Cut the end tag off: the walk stops at the cliff, and the class
        // table it did reach is still listed.
        let window = &movie[..movie.len() - 2];
        let summary = crate::gfx::summary(window).unwrap();
        assert!(!summary.complete);
        assert!(summary.truncated);
        assert_eq!(summary.classes, vec!["Icon".to_owned()]);
        assert_eq!(summary.class_ids, vec![2]);
        assert_eq!(summary.tags.get(&SYMBOL_CLASS), Some(&1));
        // The bytes claim their own length, which this window does not reach.
        assert_eq!(
            summary.declared_length,
            Some(u32::try_from(movie.len()).unwrap())
        );
        assert!(summary.walked <= window.len());
        assert_eq!(summary.bytes, window.len());
        // A window cut inside the class table still lists the names it read,
        // and one cut before it lists none.
        let earlier = crate::gfx::summary(&movie[..21]).unwrap();
        assert!(earlier.classes.is_empty());
    }

    #[test]
    fn an_unbelievable_length_field_is_not_trusted() {
        // The shape a live capture found: FWS, version 1, then a length of
        // 1.7 GB (bytes 17 1c 01 66) and a rectangle that is not one.
        let mut movie = vec![b'F', b'W', b'S', 1];
        movie.extend_from_slice(&0x6601_1c17u32.to_le_bytes());
        movie.extend_from_slice(&[0x49, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80]);
        // The frame rate and the frame count, one junk tag (568, two zero
        // bytes of body), then the end tag: the live capture's first 24 bytes.
        movie.extend_from_slice(&[0x46, 0x1b, 0x02, 0x8e, 0x00, 0x00, 0x00, 0x00]);
        assert_eq!(movie.len(), 24);
        let summary = crate::gfx::summary(&movie).unwrap();
        assert_eq!(summary.signature, *b"FWS");
        assert_eq!(summary.declared_length, None, "1.7 GB is not a movie");
        assert!(!summary.rect_sane, "the rectangle is not one");
        // The tags are walked anyway: a junk code, then an end tag.
        assert_eq!(summary.tags.get(&568), Some(&1));
        assert_eq!(summary.tags.get(&END), Some(&1));
        assert_eq!(summary.walked, movie.len());
        assert!(summary.complete);

        // The same header with a rectangle the format really packs: still no
        // length to trust, but a sane rectangle and a class table to read.
        let mut table = 2u16.to_le_bytes().to_vec();
        table.extend_from_slice(&1u16.to_le_bytes());
        table.extend_from_slice(b"Glyph\0");
        table.extend_from_slice(&2u16.to_le_bytes());
        table.extend_from_slice(b"Icon\0");
        let mut movie = vec![b'F', b'W', b'S', 1];
        movie.extend_from_slice(&0x6601_1c17u32.to_le_bytes());
        // Nine-bit fields hold -256..=255 twips each.
        movie.extend_from_slice(&rect_bytes(9, [8, 8, 200, 120]));
        movie.extend_from_slice(&0x1800u16.to_le_bytes());
        movie.extend_from_slice(&1u16.to_le_bytes());
        tag(&mut movie, SYMBOL_CLASS, &table);
        tag(&mut movie, END, &[]);
        let summary = crate::gfx::summary(&movie).unwrap();
        assert_eq!(summary.declared_length, None);
        assert!(summary.rect_sane);
        assert_eq!(summary.frame_rect, [8, 8, 200, 120]);
        assert_eq!(summary.frames, 1);
        assert!(summary.complete);
        assert_eq!(summary.walked, movie.len());
        assert_eq!(summary.classes, vec!["Glyph".to_owned(), "Icon".to_owned()]);
        assert_eq!(summary.class_ids, vec![1, 2]);
    }

    #[test]
    fn a_length_longer_than_the_bytes_is_read_to_the_end_tag() {
        let movie = icon_movie();
        // The same bytes, claiming far more than they hold: a window of a
        // longer movie, read as far as it goes.
        let mut wider = movie.clone();
        let declared = u32::try_from(movie.len() + 0x10_0000).unwrap();
        wider[4..8].copy_from_slice(&declared.to_le_bytes());
        let summary = crate::gfx::summary(&wider).unwrap();
        assert_eq!(summary.declared_length, Some(declared));
        assert!(summary.complete);
        assert_eq!(summary.walked, movie.len());
        assert_eq!(summary.classes, vec!["Icon".to_owned()]);
    }

    #[test]
    fn a_rectangle_of_31_bit_fields_is_read() {
        // The widest fields the format packs: five bits of width, four of
        // 31 bits, in twips.
        let fields = [-1024, -2048, 4096, 8192];
        let movie = movie_with(&rect_bytes(31, fields), &[(END, Vec::new())], 1);
        let summary = crate::gfx::summary(&movie).unwrap();
        assert_eq!(summary.frame_rect, fields);
        assert!(summary.rect_sane);
        assert!(summary.complete);
        // And the reader refuses a rectangle that runs past the bytes.
        let tiny = vec![b'F', b'W', b'S', 9, 8, 0, 0, 0, 0xff];
        assert!(matches!(crate::gfx::summary(&tiny), Err(Error::FrameRect { .. })));
    }

    #[test]
    fn a_malformed_stream_is_an_error() {
        assert!(matches!(summary(&[]), Err(Error::ShortHeader(0))));
        assert!(matches!(summary(b"FWS"), Err(Error::ShortHeader(3))));
        assert!(matches!(
            summary(b"NOT A MOVIE AT ALL!"),
            Err(Error::Signature(_))
        ));
        // A movie whose own length claims to be whole, with a tag that runs
        // past that length: broken, not a window.
        let mut overrun = movie_of(&[]);
        overrun.extend_from_slice(&((PLACE_OBJECT_2 << 6) | 0x20).to_le_bytes());
        let len = u32::try_from(overrun.len()).unwrap();
        overrun[4..8].copy_from_slice(&len.to_le_bytes());
        assert!(matches!(summary(&overrun), Err(Error::Tag { .. })));
        // A movie whose own length claims to be whole and has no end tag.
        let unterminated = movie_of(&[(PLACE_OBJECT_2, vec![0x02, 1, 0, 1, 0])]);
        assert!(matches!(summary(&unterminated), Err(Error::NoEndTag { .. })));
        // A compressed movie whose stream is not zlib.
        let mut unsure = icon_movie();
        unsure[0] = b'C';
        unsure[HEADER_BYTES..].fill(0xff);
        assert!(matches!(summary(&unsure), Err(Error::Inflate(_))));
        // Every error says what it is, so a log line is readable.
        for error in [
            Error::ShortHeader(0),
            Error::Signature(*b"XYZ"),
            Error::Inflate("bad".to_owned()),
            Error::FrameRect { at: 8 },
            Error::Tag {
                at: 21,
                code: 26,
                len: 32,
            },
            Error::NoEndTag { at: 21 },
        ] {
            assert!(!error.to_string().is_empty());
        }
    }

    /// Reads the movie `GFX_DUMP_PATH` names and prints what this module makes
    /// of it, so a movie the dump wrote can be read without a command of its
    /// own:
    ///
    /// `GFX_DUMP_PATH=/tmp/dump/input_icons.gfx-28.bin cargo test -p gdk-formats gfx_dump_demo -- --nocapture`
    #[test]
    fn gfx_dump_demo() {
        let Ok(path) = std::env::var("GFX_DUMP_PATH") else {
            println!("GFX_DUMP_PATH is not set: set it to a dumped movie's bytes");
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            println!("{path}: the file could not be read");
            return;
        };
        println!("{path}: {} bytes", bytes.len());
        let summary = match summary(&bytes) {
            Ok(summary) => summary,
            Err(error) => {
                println!("not a movie this module reads: {error}");
                return;
            }
        };
        let declared = match summary.declared_length {
            Some(declared) => format!("{declared} ({} bytes)", declared),
            None => "unbelievable".to_owned(),
        };
        println!(
            "signature {} version {} compressed {} bytes {}",
            String::from_utf8_lossy(&summary.signature),
            summary.version,
            summary.compressed,
            summary.bytes
        );
        println!(
            "declared {declared}; walked {} bytes; complete {}; truncated {}",
            summary.walked, summary.complete, summary.truncated
        );
        println!(
            "frames {} at {:.2} fps; frame rectangle (twips) {:?}; rectangle sane {}",
            summary.frames,
            f32::from(summary.frame_rate) / 256.0,
            summary.frame_rect,
            summary.rect_sane
        );
        print!("tags:");
        for (code, count) in &summary.tags {
            match tag_name(*code) {
                Some(name) => print!(" {name} x{count} ({code})"),
                None => print!(" {code} x{count}"),
            }
        }
        println!();
        println!("classes ({}):", summary.classes.len());
        for (name, id) in summary.classes.iter().zip(&summary.class_ids) {
            println!("  {name} -> character {id}");
        }
        match glyphs(&bytes) {
            Ok(glyphs) => {
                for glyph in &glyphs {
                    println!(
                        "glyph {} -> character {} ({} placements)",
                        glyph.name,
                        glyph.character,
                        glyph.characters.len()
                    );
                    for placed in &glyph.characters {
                        println!(
                            "  frame {} depth {} character {:?} tag {} {:?}",
                            placed.frame, placed.depth, placed.character, placed.tag, placed.change
                        );
                    }
                }
            }
            Err(error) => println!("glyphs: {error}"),
        }
        match characters(&bytes) {
            Ok(found) => {
                println!("characters ({}):", found.len());
                for character in &found {
                    println!(
                        "  id {} tag {}{}{}{}",
                        character.id,
                        character.tag,
                        if character.bounds.is_some() {
                            " with bounds"
                        } else {
                            ""
                        },
                        character
                            .frames
                            .map(|frames| format!(" {frames} frames"))
                            .unwrap_or_default(),
                        character
                            .font
                            .map(|font| format!(" font {font}"))
                            .unwrap_or_default()
                    );
                    if let Some(text) = &character.text {
                        println!("    text {text:?}");
                    }
                }
            }
            Err(error) => println!("characters: {error}"),
        }
    }

    /// A shape body for `id`: its id, a zeroed frame rectangle, a fill style
    /// count of `fills.len()`, then the styles `fills` spells out.
    fn filled_shape(id: u16, fills: &[&[u8]]) -> Vec<u8> {
        let mut body = id.to_le_bytes().to_vec();
        body.extend_from_slice(&RECT);
        body.push(u8::try_from(fills.len()).unwrap());
        for fill in fills {
            body.extend_from_slice(fill);
        }
        body
    }

    /// A shape body for `id` whose fill style count is the extended form: the
    /// `0xff` marker, the count, then the styles `fills` spells out.
    fn extended_shape(id: u16, count: u16, fills: &[&[u8]]) -> Vec<u8> {
        let mut body = id.to_le_bytes().to_vec();
        body.extend_from_slice(&RECT);
        body.push(u8::MAX);
        body.extend_from_slice(&count.to_le_bytes());
        for fill in fills {
            body.extend_from_slice(fill);
        }
        body
    }

    /// Where the first tag's body starts: after the header, the rectangle, the
    /// frame rate and the frame count, and the tag's own two-byte header.
    const FIRST_BODY: usize = HEADER_BYTES + RECT.len() + 4 + 2;

    /// Where a shape's fill style count is: after its id and its bounds.
    const FIRST_FILLS: usize = 2 + RECT.len();

    /// Where a shape's first fill style type is, and where its colour is.
    const FIRST_STYLE: usize = FIRST_FILLS + 1;
    const FIRST_COLOUR: usize = FIRST_STYLE + 1;

    #[test]
    fn a_header_names_a_movie_of_its_own_length() {
        let movie = icon_movie();
        assert!(names_movie(&movie[..HEADER_BYTES], movie.len()));
        // The length field is the whole test: a buffer of another size is not
        // the movie this was asked about.
        assert!(!names_movie(&movie[..HEADER_BYTES], movie.len() + 1));
        assert!(!names_movie(&movie[..HEADER_BYTES], movie.len() - 1));
        assert!(!names_movie(&movie[..HEADER_BYTES], 0));
        // A signature this module does not read, and a header too short.
        let mut other = movie[..HEADER_BYTES].to_vec();
        other[0] = b'X';
        assert!(!names_movie(&other, movie.len()));
        assert!(!names_movie(&movie[..4], movie.len()));
        assert!(!names_movie(&[], movie.len()));
        // A length field no movie could have is not a name for anything.
        let mut huge = movie[..HEADER_BYTES].to_vec();
        huge[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(!names_movie(&huge, usize::try_from(u32::MAX).unwrap()));
        // The GFx and the compressed spellings read the same way.
        for signature in [b"GFX", b"CWS", b"CFX"] {
            let mut spelled = movie[..HEADER_BYTES].to_vec();
            spelled[..3].copy_from_slice(signature);
            assert!(names_movie(&spelled, movie.len()), "{signature:?}");
        }
    }

    #[test]
    fn a_recolour_rewrites_a_solid_fill_in_place() {
        // A third-form shape's solid fill is RGBA, so four bytes become four.
        let fill = [0x00u8, 0x10, 0x20, 0x30, 0xff];
        let mut movie = movie_of(&[(DEFINE_SHAPE_3, filled_shape(1, &[&fill])), (END, Vec::new())]);
        let at = FIRST_BODY + FIRST_COLOUR;
        let mut expected = movie.clone();
        expected[at..at + 4].copy_from_slice(&[255, 0, 0, 255]);
        assert_eq!(recolor_fills(&mut movie, [255, 0, 0], 255), Ok(1));
        assert_eq!(movie, expected, "only the colour changed");
        assert!(summary(&movie).unwrap().complete, "the tags still walk");
    }

    #[test]
    fn a_recolour_of_a_second_form_shape_keeps_its_three_byte_colour() {
        // Its second form stores RGB, so three bytes become three: a fourth
        // would eat the tag's next field.
        let fill = [0x00u8, 0x40, 0x50, 0x60];
        let mut movie = movie_of(&[(DEFINE_SHAPE_2, filled_shape(1, &[&fill])), (END, Vec::new())]);
        let at = FIRST_BODY + FIRST_COLOUR;
        let mut expected = movie.clone();
        expected[at..at + 3].copy_from_slice(&[255, 0, 0]);
        assert_eq!(recolor_fills(&mut movie, [255, 0, 0], 8), Ok(1));
        assert_eq!(movie, expected, "only the colour changed");
        assert!(summary(&movie).unwrap().complete);
    }

    #[test]
    fn a_recolour_skips_gradients_bitmaps_and_styles_it_cannot_read() {
        // A linear gradient: its matrix (a zeroed translation only, one byte),
        // two stops of a colour and a ratio each.
        let gradient = [0x10u8, 0x00, 0x02, 1, 2, 3, 4, 0, 5, 6, 7, 8, 255];
        // A clipped bitmap fill: a matrix and the bitmap's id.
        let bitmap = [0x41u8, 0x00, 0x01, 0x00];
        let solid = [0x00u8, 0x10, 0x20, 0x30, 0xff];
        // A style type this module does not read, whose length it therefore
        // cannot know: the shape holding it is left alone whole.
        let unknown = [0x0fu8];
        let before = movie_of(&[
            (DEFINE_SHAPE_3, filled_shape(1, &[&gradient])),
            (DEFINE_SHAPE_3, filled_shape(2, &[&bitmap, &solid])),
            (DEFINE_SHAPE_3, filled_shape(3, &[&unknown, &solid])),
            // Three styles in the extended form, and a fourth that the count
            // does not reach: it is another tag's field lookalike, and reading
            // past the count would have made it a colour.
            (DEFINE_SHAPE_3, extended_shape(4, 3, &[&solid, &gradient, &solid, &bitmap])),
            (END, Vec::new()),
        ]);
        let mut movie = before.clone();
        // Three colours: the one after the bitmap fill, and the extended
        // form's first and last solid.
        assert_eq!(recolor_fills(&mut movie, [255, 0, 0], 255), Ok(3));
        let changed = before
            .iter()
            .zip(&movie)
            .filter(|(had, now)| had != now)
            .count();
        // Three colours, and of each only the three bytes that differ: the
        // alpha these tests use is the one the movie already had.
        assert_eq!(changed, 9, "three colours, and nothing else");
        assert_eq!(
            movie
                .windows(4)
                .filter(|window| *window == [255, 0, 0, 255])
                .count(),
            3
        );
        // The gradient and the unread style are untouched.
        assert!(
            movie.windows(gradient.len()).any(|window| window == gradient),
            "the gradient's stops are not colours this rewrote"
        );
        assert!(movie.windows(bitmap.len()).any(|window| window == bitmap));
        // And the transformed movie still parses as the one it came from.
        let after = summary(&movie).unwrap();
        let had = summary(&before).unwrap();
        assert!(after.complete);
        assert_eq!(after.walked, had.walked);
        assert_eq!(after.declared_length, had.declared_length);
        assert_eq!(after.tags, had.tags);
        assert_eq!(after.classes, had.classes);
        assert_eq!(after.bytes, had.bytes);
    }

    #[test]
    fn a_recolour_reaches_a_shape_inside_a_sprite() {
        let solid = [0x00u8, 0x10, 0x20, 0x30, 0xff];
        let mut sprite = 2u16.to_le_bytes().to_vec();
        sprite.extend_from_slice(&1u16.to_le_bytes());
        tag(&mut sprite, DEFINE_SHAPE_3, &filled_shape(1, &[&solid]));
        tag(&mut sprite, SHOW_FRAME, &[]);
        tag(&mut sprite, END, &[]);
        let mut movie = movie_of(&[(DEFINE_SPRITE, sprite), (END, Vec::new())]);
        assert_eq!(recolor_fills(&mut movie, [255, 0, 0], 255), Ok(1));
        assert!(movie.windows(4).any(|window| window == [255, 0, 0, 255]));
        assert!(summary(&movie).unwrap().complete);
    }

    #[test]
    fn a_recolour_refuses_a_movie_it_would_have_to_deflate_again() {
        let plain = icon_movie();
        let deflated = miniz_oxide::deflate::compress_to_vec_zlib(&plain[HEADER_BYTES..], 6);
        let mut compressed = plain[..HEADER_BYTES].to_vec();
        compressed[0] = b'C';
        compressed.extend_from_slice(&deflated);
        let before = compressed.clone();
        assert_eq!(
            recolor_fills(&mut compressed, [255, 0, 0], 255),
            Err(Error::Compressed)
        );
        assert_eq!(compressed, before, "nothing was written");
    }
}
