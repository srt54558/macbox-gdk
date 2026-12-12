//! Platform-level data formats, shared by every Xbox Series title.
//!
//! Each module is pure (bytes in, bytes out, no I/O): [`texture`] (the
//! GPU's tiled texture layouts and copies to and from linear rows),
//! [`pagetable`] (the title-memory page table the GPU's shaders look
//! addresses up in), [`extents`] (where the copies a submission flushed
//! sit in memory, so a byte window reaches only the copies that can
//! hold it), [`bcpack`] (BCPack texture decompression), [`xma`] (the XMA2
//! audio decoder), [`gfx`] (the SWF/GFx movie streams the UI runtime loads, a
//! compressed one inflated with `miniz_oxide`), [`gfx_write`] (a movie taken
//! apart and written back again, and the key caps and labels drawn into it),
//! [`vector_font`] (the stroke font a key cap's text is drawn with, so no host
//! font has to have it) and [`font_gdi`] (the host's own font outlines, which a
//! drawn label asks only for a glyph the stroke font lacks). Opus and the zlib
//! streams used by hardware decompression are decoded in `gdk-hle`, with
//! `opus-pure` and `miniz_oxide`.

pub mod bcpack;
pub mod extents;
pub mod font_gdi;
pub mod gfx;
pub mod gfx_write;
pub mod pagetable;
pub mod texture;
pub mod vector_font;
pub mod xma;
