//! mac: `MACBOX_METAL_LAZY_POOL=<MiB>`: the title's big physical sections
//! (`XMemAllocatePhysicalPages`, [`crate::alias::MetalPhysicalHeap`]) as
//! chunks of that many MiB, each a Metal buffer of its own left out of the
//! residency set until GPU work can reach it. Off by default.
//!
//! Every byte of the residency set counts against the GPU's working set,
//! and the sections are most of the title's memory. Most of them hold
//! texture data, which the GPU reads from our detiled copies, never from
//! there. A chunk joins the residency set ([`touch`]) the first time a wrap
//! of it is handed to GPU work (`super::memory`, the wrap's `touched`) or a
//! page of it is named in the page table (`super::pages`, `exposed`):
//! shaders reach title memory no other way. It stays resident until the
//! section is freed.
//!
//! A chunk is made resident before [`touch`] returns, so before the
//! command list that will read it is submitted; submissions commit the
//! residency set before their command buffer.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};

use super::Handle;

/// Sections no bigger than this stay whole: they come from shared heaps.
pub(crate) const LAZY_MIN: usize = 32 << 20;

/// The chunk size in bytes, if lazy pools are on.
pub(crate) fn chunk_bytes() -> Option<usize> {
    static CHUNK: OnceLock<Option<usize>> = OnceLock::new();
    *CHUNK.get_or_init(|| {
        let asked = std::env::var("MACBOX_METAL_LAZY_POOL").ok()?;
        let chunk = parse(&asked);
        match chunk {
            Some(bytes) => tracing::info!(
                chunk_mib = bytes >> 20,
                "MACBOX_METAL_LAZY_POOL: the title's physical sections are chunks that take GPU memory only once GPU work reaches them"
            ),
            None if asked != "0" => tracing::warn!(
                value = asked.as_str(),
                "MACBOX_METAL_LAZY_POOL takes a chunk size in MiB, a power of two from 1 to 256; off"
            ),
            None => {}
        }
        chunk
    })
}

/// A chunk size in MiB: a power of two from 1 to 256.
fn parse(mib: &str) -> Option<usize> {
    let mib: usize = mib.trim().parse().ok()?;
    (mib.is_power_of_two() && mib <= 256).then_some(mib << 20)
}

struct Chunk {
    gpu: u64,
    len: u64,
    handle: Handle,
    resident: AtomicBool,
}

/// Chunks by GPU address.
static CHUNKS: RwLock<Vec<Chunk>> = RwLock::new(Vec::new());
/// Chunks not resident yet: none, and [`touch`] returns at once.
static COLD: AtomicUsize = AtomicUsize::new(0);
/// Held while a chunk is made resident, so nobody sees it resident first.
static MAKING: Mutex<()> = Mutex::new(());

/// A cold chunk of `len` bytes: buffer `handle` at GPU address `gpu`.
pub(crate) fn add(handle: Handle, gpu: u64, len: u64) {
    let mut chunks = CHUNKS.write().unwrap_or_else(|e| e.into_inner());
    let at = chunks.partition_point(|c| c.gpu < gpu);
    chunks.insert(at, Chunk { gpu, len, handle, resident: AtomicBool::new(false) });
    COLD.fetch_add(1, Ordering::AcqRel);
}

/// The chunk `handle` is going: its section was freed.
pub(crate) fn remove(handle: Handle) {
    let mut chunks = CHUNKS.write().unwrap_or_else(|e| e.into_inner());
    if let Some(at) = chunks.iter().position(|c| c.handle == handle) {
        if !chunks[at].resident.load(Ordering::Acquire) {
            COLD.fetch_sub(1, Ordering::AcqRel);
        }
        chunks.remove(at);
    }
}

/// What handed GPU work an address in a chunk.
#[derive(Clone, Copy, Debug)]
pub(crate) enum By {
    /// A wrap of it was handed out (`super::memory`).
    Wraps = 0,
    /// A page table names a page of it (`super::pages`).
    Pages = 1,
}

/// Chunk bytes made resident, by what reached them first ([`By`]).
static MADE_BY: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];

/// GPU work can reach GPU addresses `[gpu, gpu + len)`: every cold chunk
/// they touch is resident from the next submission on.
pub(crate) fn touch(gpu: u64, len: u64, by: By) {
    let made = touch_with(gpu, len, |handle| super::metal().is_some_and(|m| m.make_resident(handle)));
    if made > 0 {
        MADE_BY[by as usize].fetch_add(made, Ordering::Relaxed);
    }
}

/// Chunk bytes made resident through page tables so far.
pub(crate) fn made_by_pages() -> u64 {
    MADE_BY[By::Pages as usize].load(Ordering::Relaxed)
}

/// For the memory breakdown: chunk MiB made resident through wraps, then
/// through page tables.
pub(crate) fn made_by_mib() -> (u64, u64) {
    (MADE_BY[0].load(Ordering::Relaxed) >> 20, MADE_BY[1].load(Ordering::Relaxed) >> 20)
}

/// Makes the cold chunks `[gpu, gpu + len)` reaches resident with `make`;
/// returns their bytes.
fn touch_with(gpu: u64, len: u64, mut make: impl FnMut(Handle) -> bool) -> u64 {
    if COLD.load(Ordering::Acquire) == 0 {
        return 0;
    }
    let end = gpu.saturating_add(len.max(1));
    if cold_in(gpu, end).is_empty() {
        return 0;
    }
    let mut made = 0;
    let _making = MAKING.lock().unwrap_or_else(|e| e.into_inner());
    // Again under `MAKING`: another thread may have made some resident.
    for handle in cold_in(gpu, end) {
        if !make(handle) {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!(handle, "MACBOX_METAL_LAZY_POOL: a chunk could not be made resident"));
        }
        let chunks = CHUNKS.read().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = chunks.iter().find(|c| c.handle == handle)
            && !c.resident.swap(true, Ordering::AcqRel)
        {
            COLD.fetch_sub(1, Ordering::AcqRel);
            made += c.len;
        }
    }
    made
}

/// The cold chunks holding any of `[gpu, end)`.
fn cold_in(gpu: u64, end: u64) -> Vec<Handle> {
    let chunks = CHUNKS.read().unwrap_or_else(|e| e.into_inner());
    let first = chunks.partition_point(|c| c.gpu + c.len <= gpu);
    chunks[first..]
        .iter()
        .take_while(|c| c.gpu < end)
        .filter(|c| !c.resident.load(Ordering::Acquire))
        .map(|c| c.handle)
        .collect()
}

/// Whether chunk `handle` is resident (`None`: no such chunk).
#[cfg(test)]
pub(crate) fn is_resident(handle: Handle) -> Option<bool> {
    let chunks = CHUNKS.read().unwrap_or_else(|e| e.into_inner());
    chunks.iter().find(|c| c.handle == handle).map(|c| c.resident.load(Ordering::Acquire))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_sizes_are_powers_of_two_mib_up_to_256() {
        assert_eq!(parse("4"), Some(4 << 20));
        assert_eq!(parse(" 1 "), Some(1 << 20));
        assert_eq!(parse("256"), Some(256 << 20));
        for bad in ["0", "3", "512", "", "x", "-4"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    /// A touch makes the chunks its range reaches resident, once; other
    /// chunks stay cold; addresses no chunk holds change nothing.
    #[test]
    fn a_touch_makes_only_the_chunk_holding_the_address_resident_once() {
        // GPU addresses no other test uses: handles are fake.
        let base = 0x7f00_0000_0000u64;
        let (a, b) = (0xa11ce_0001, 0xa11ce_0002);
        add(b, base + 0x10_0000, 0x10_0000);
        add(a, base, 0x10_0000);
        let (c, d) = (0xa11ce_0003, 0xa11ce_0004);
        add(c, base + 0x30_0000, 0x10_0000);
        add(d, base + 0x40_0000, 0x10_0000);
        let mut made = Vec::new();
        let mut make = |h| {
            made.push(h);
            true
        };
        touch_with(base + 0x10_0040, 0x40, &mut make);
        touch_with(base + 0x1f_ffc0, 0x40, &mut make);
        touch_with(base + 0x20_0000, 0x1_0000, &mut make);
        touch_with(base + 0x40_0010, 0x10, &mut make);
        // A range over two chunks, one of them resident already.
        touch_with(base + 0x3f_0000, 0x2_0000, &mut make);
        assert_eq!(made, [b, d, c], "only the chunks the ranges reach, and once each");
        assert_eq!(is_resident(a), Some(false));
        for h in [a, b, c, d] {
            remove(h);
        }
        assert_eq!(is_resident(a), None);
    }
}
