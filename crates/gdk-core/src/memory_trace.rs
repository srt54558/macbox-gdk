//! Opt-in memory history retained in-process until an unhandled fault.

use std::io::{self, Write};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering, fence};

// Storage writes and GPU progress must not displace startup mappings.
const CAPACITIES: [usize; 3] = [1 << 13, 1 << 18, 1 << 17];
const HISTORIES: [&str; 3] = ["virtual", "physical", "activity"];
static TRACE: OnceLock<Trace> = OnceLock::new();

/// Events identify ranges and backing allocations without reading their contents.
#[repr(u64)]
#[derive(Clone, Copy)]
pub enum Kind {
    VirtualAllocated,
    VirtualFreeRequested,
    VirtualFreed,
    PhysicalMapped,
    PhysicalUnmapping,
    StorageVirtualWrite,
    StoragePhysicalWrite,
    GpuCompleted,
}

const NAMES: [&str; 8] = [
    "virtual-allocated",
    "virtual-free-requested",
    "virtual-freed",
    "physical-mapped",
    "physical-unmapping",
    "storage-virtual-write",
    "storage-physical-write",
    "gpu-completed",
];

impl Kind {
    fn history(self) -> usize {
        match self {
            Self::VirtualAllocated | Self::VirtualFreeRequested | Self::VirtualFreed => 0,
            Self::PhysicalMapped | Self::PhysicalUnmapping => 1,
            Self::StorageVirtualWrite | Self::StoragePhysicalWrite | Self::GpuCompleted => 2,
        }
    }
}

/// Allocates the history before title threads start when tracing is enabled.
pub fn init() {
    if std::env::var_os("MACBOX_MEMORY_TRACE").is_some_and(|value| value == "1") {
        TRACE.get_or_init(|| Trace::new(CAPACITIES));
    }
}

/// Records an event without allocating, writing to disk or waiting.
///
/// Physical mappings and physical writes share a backing identity (`detail`)
/// and byte offset within that backing allocation (`offset`). Unmaps use
/// `detail` for the pending GPU token. GPU completions store the token and
/// command buffer serial in `detail` and `offset`.
pub fn record(kind: Kind, address: usize, length: usize, detail: u64, offset: u64) {
    if let Some(trace) = TRACE.get() {
        trace.record(kind, address, length, detail, offset);
    }
}

/// Stops recording and takes the one snapshot for the crash report.
pub fn finish() -> Option<Snapshot<'static>> {
    TRACE.get()?.finish()
}

// Global sequence, kind, address, length, detail, offset.
type Fields = [u64; 6];

#[derive(Default)]
struct Slot {
    // The low bit marks a writer in progress. The rest holds its sequence.
    state: AtomicU64,
    fields: [AtomicU64; 6],
}

impl Slot {
    fn write(&self, sequence: u64, fields: Fields) {
        let previous = self.state.load(Ordering::Relaxed);
        if previous & 1 != 0 || previous / 2 >= sequence {
            return;
        }
        let committed = sequence * 2;
        if self
            .state
            .compare_exchange(
                previous,
                committed | 1,
                Ordering::Acquire,
                Ordering::Relaxed,
            )
            .is_err()
        {
            return;
        }
        // A reader seeing any of the new fields must also see the busy state
        // when it rechecks the sequence after reading those fields.
        fence(Ordering::Release);
        for (field, value) in self.fields.iter().zip(fields) {
            field.store(value, Ordering::Relaxed);
        }
        self.state.store(committed, Ordering::Release);
    }

    fn read(&self, sequence: u64) -> Option<Fields> {
        let committed = sequence * 2;
        if self.state.load(Ordering::Acquire) != committed {
            return None;
        }
        let fields = std::array::from_fn(|i| self.fields[i].load(Ordering::Relaxed));
        fence(Ordering::Acquire);
        (self.state.load(Ordering::Relaxed) == committed).then_some(fields)
    }
}

struct History {
    slots: Box<[Slot]>,
    next: AtomicU64,
}

impl History {
    fn new(capacity: usize) -> Self {
        assert!(capacity.is_power_of_two());
        Self {
            slots: (0..capacity).map(|_| Slot::default()).collect(),
            next: AtomicU64::new(0),
        }
    }

    fn slot(&self, sequence: u64) -> &Slot {
        &self.slots[(sequence as usize - 1) & (self.slots.len() - 1)]
    }
}

struct Trace {
    histories: [History; 3],
    sequence: AtomicU64,
    finished: AtomicBool,
}

impl Trace {
    fn new(capacities: [usize; 3]) -> Self {
        Self {
            histories: capacities.map(History::new),
            sequence: AtomicU64::new(0),
            finished: AtomicBool::new(false),
        }
    }

    fn record(&self, kind: Kind, address: usize, length: usize, detail: u64, offset: u64) {
        if !self.finished.load(Ordering::Relaxed) {
            let history = &self.histories[kind.history()];
            let position = history.next.fetch_add(1, Ordering::Relaxed) + 1;
            let sequence = self.sequence.fetch_add(1, Ordering::Relaxed) + 1;
            history.slot(position).write(
                position,
                [
                    sequence,
                    kind as u64,
                    address as u64,
                    length as u64,
                    detail,
                    offset,
                ],
            );
        }
    }

    fn finish(&self) -> Option<Snapshot<'_>> {
        if self.finished.swap(true, Ordering::Relaxed) {
            return None;
        }
        Some(Snapshot {
            trace: self,
            ends: self
                .histories
                .each_ref()
                .map(|history| history.next.load(Ordering::Relaxed)),
        })
    }
}

/// The recent events, available without taking locks from a crash handler.
pub struct Snapshot<'a> {
    trace: &'a Trace,
    ends: [u64; 3],
}

impl Snapshot<'_> {
    /// Writes each history separately. The position range is local to that
    /// history. The sequence at the start of each row orders events across
    /// histories. Missing positions were unfinished or overtaken by writers.
    pub fn write_to(&self, mut out: impl Write) -> io::Result<()> {
        for ((name, history), end) in HISTORIES
            .into_iter()
            .zip(&self.trace.histories)
            .zip(self.ends)
        {
            let first = end.saturating_sub(history.slots.len() as u64) + 1;
            writeln!(out, "memory trace {name} first={first} last={end}")?;
            let mut missing = 0;
            for position in first..=end {
                if let Some([sequence, kind, address, length, detail, offset]) =
                    history.slot(position).read(position)
                {
                    writeln!(
                        out,
                        "{sequence} {} address={address:#x} length={length:#x} detail={detail:#x} offset={offset:#x}",
                        NAMES[kind as usize]
                    )?;
                } else {
                    missing += 1;
                }
            }
            writeln!(out, "memory trace {name} missing={missing}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_histories_cannot_overwrite_startup_allocations() {
        let trace = Trace::new([2, 2, 2]);
        trace.record(Kind::VirtualAllocated, 8, 16, 0, 0);
        for address in [16, 32, 48] {
            trace.record(Kind::PhysicalMapped, address, 16, 0, 0);
            trace.record(Kind::StorageVirtualWrite, address, 16, 0, 0);
        }
        let snapshot = trace.finish().unwrap();
        trace.record(Kind::VirtualFreed, 8, 16, 0, 0);
        assert!(trace.finish().is_none());
        let mut output = Vec::new();
        snapshot.write_to(&mut output).unwrap();
        let output = String::from_utf8(output).unwrap();
        assert_eq!(
            output,
            concat!(
                "memory trace virtual first=1 last=1\n",
                "1 virtual-allocated address=0x8 length=0x10 detail=0x0 offset=0x0\n",
                "memory trace virtual missing=0\n",
                "memory trace physical first=2 last=3\n",
                "4 physical-mapped address=0x20 length=0x10 detail=0x0 offset=0x0\n",
                "6 physical-mapped address=0x30 length=0x10 detail=0x0 offset=0x0\n",
                "memory trace physical missing=0\n",
                "memory trace activity first=2 last=3\n",
                "5 storage-virtual-write address=0x20 length=0x10 detail=0x0 offset=0x0\n",
                "7 storage-virtual-write address=0x30 length=0x10 detail=0x0 offset=0x0\n",
                "memory trace activity missing=0\n",
            )
        );
    }

    #[test]
    fn busy_writers_cannot_block_a_snapshot_or_publish_an_old_record() {
        let slot = Slot::default();
        slot.state.store(3, Ordering::Relaxed);
        slot.write(2, [7; 6]);
        assert_eq!(slot.read(1), None);
        assert_eq!(slot.read(2), None);
        slot.state.store(2, Ordering::Relaxed);
        slot.write(2, [7; 6]);
        slot.write(1, [9; 6]);
        assert_eq!(slot.read(1), None);
        assert_eq!(slot.read(2), Some([7; 6]));
    }
}
