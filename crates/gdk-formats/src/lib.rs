//! Platform-level data formats, shared by every Xbox Series title.
//!
//! Each module is pure (bytes in, bytes out, no I/O): `texture` (the
//! GPU's tiled texture layouts and copies to and from linear rows),
//! `pagetable` (the title-memory page table the GPU's shaders look
//! addresses up in), `extents` (where the copies a submission flushed
//! sit in memory, so a byte window reaches only the copies that can
//! hold it), `bcpack` (BCPack texture decompression), `xma` (the XMA2
//! audio decoder), `gfx` (the SWF/GFx movie streams the UI runtime
//! loads, a compressed one inflated with `miniz_oxide`), `gfx_write` (a
//! movie taken apart and written back again, and the shapes that draw a key
//! cap and its label in it), `font_gdi` (the host's own font outlines, read
//! through GDI, that such a label is fitted from, and which a drawn label no
//! longer asks), `vector_font` (the stroke font every key cap's text is drawn
//! with, so that no font has to have it) and `font5x7` (a bitmap font, which no
//! longer spells a label). Opus and the zlib streams used by
//! hardware decompression are decoded in `gdk-hle`, with `opus-pure` and
//! `miniz_oxide`.

pub mod bcpack;
pub mod extents;
pub mod font5x7;
pub mod font_gdi;
pub mod gfx;
pub mod gfx_write;
pub mod pagetable;
pub mod texture;
pub mod vector_font;
pub mod xma;
