//! Typed buffer views Metal cannot make at their own address or format
//! (RGB32, offsets that are no multiple of 16 bytes), read and written by a
//! translated program through a heap's slots: they follow the memory they
//! view with no new descriptor in between.

use super::*;
use gdk_shader::emit::root::{ParamKind, Visibility, with_root_signature};
use gdk_shader::emit::{MEMORY_SPACE, Options, VIEW_STRIDES, emit_with};
use gdk_shader::native::{ComputeIo, StageIo};
use gdk_shader::{
    Container, HwStage, NativeProgram, ResourceType, RootParam, RootType, UsedResource,
};
use std::time::Duration;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree,
};

const PAGE: usize = 1 << 16;
const LANES: usize = 32;

/// s0..s3: tables of a typed UAV, a raw SRV of element numbers, a raw UAV and
/// a typed SRV.
const PROLOGUE: &[u32] = &[
    0xBE84_0300, // s_mov_b32 s4, s0
    0xBE85_0380, // s_mov_b32 s5, 0
    0xF408_0202,
    0xFA00_0000, // s_load_dwordx4 s[8:11], s[4:5], 0x0
    0xBE86_0301, // s_mov_b32 s6, s1
    0xBE87_0380, // s_mov_b32 s7, 0
    0xF408_0303,
    0xFA00_0000, // s_load_dwordx4 s[12:15], s[6:7], 0x0
    0xBE94_0302, // s_mov_b32 s20, s2
    0xBE95_0380, // s_mov_b32 s21, 0
    0xF408_040A,
    0xFA00_0000, // s_load_dwordx4 s[16:19], s[20:21], 0x0
    0xBE96_0303, // s_mov_b32 s22, s3
    0xBE97_0380, // s_mov_b32 s23, 0
    0xF408_060B,
    0xFA00_0000, // s_load_dwordx4 s[24:27], s[22:23], 0x0
    0x3406_0082, // v_lshlrev_b32 v3, 2, v0
    0x3414_0084, // v_lshlrev_b32 v10, 4, v0
    0xBF8C_C07F, // s_waitcnt lgkmcnt(0)
    0xE030_1000,
    0x8003_0103, // buffer_load_dword v1, v3, s[12:15], 0 offen
    0xBF8C_3F70, // s_waitcnt vmcnt(0)
];

/// Element `v1` of the typed SRV, to the raw UAV at the lane's 16 bytes and to
/// element `v1` of the typed UAV.
const COPY: &[u32] = &[
    0xE00C_2000,
    0x8006_0401, // buffer_load_format_xyzw v[4:7], v1, s[24:27], 0 idxen
    0xBF8C_3F70, // s_waitcnt vmcnt(0)
    0xE078_1000,
    0x8004_040A, // buffer_store_dwordx4 v[4:7], v10, s[16:19], 0 offen
    0xE01C_2000,
    0x8002_0401, // buffer_store_format_xyzw v[4:7], v1, s[8:11], 0 idxen
    0xBF81_0000, // s_endpgm
];

/// The same with 16-bit registers.
const COPY_D16: &[u32] = &[
    0xE20C_2000,
    0x8006_0401, // buffer_load_format_d16_xyzw v[4:5], v1, s[24:27], 0 idxen
    0xBF8C_3F70, // s_waitcnt vmcnt(0)
    0xE074_1000,
    0x8004_040A, // buffer_store_dwordx2 v[4:5], v10, s[16:19], 0 offen
    0xE21C_2000,
    0x8002_0401, // buffer_store_format_d16_xyzw v[4:5], v1, s[8:11], 0 idxen
    0xBF81_0000, // s_endpgm
];

/// 1 added to byte `4 * v1` of the typed UAV (a raw access of a typed view).
const ADD: &[u32] = &[
    0x7E08_0281, // v_mov_b32_e32 v4, 1
    0x3404_0282, // v_lshlrev_b32 v2, 2, v1
    0xE0C8_1000,
    0x8002_0402, // buffer_atomic_add v4, v2, s[8:11], 0 offen
    0xBF81_0000, // s_endpgm
];

struct Rig {
    m: &'static crate::metal::Metal,
    pipeline: crate::metal::ComputePipeline,
    heap: Arc<MetalHeap>,
    arguments: Vec<u8>,
    at: usize,
    records: Box<[[u32; 4]; 4]>,
}

/// Page of the rig's memory each slot views.
const UAV: usize = 0;
const NUMBERS: usize = 1;
const OUT: usize = 2;
const SRV: usize = 3;

impl Rig {
    fn new(name: &str, body: &[u32]) -> Option<Rig> {
        let Some(m) = crate::metal::metal() else {
            println!("SKIPPED {name}: no Metal bridge");
            return None;
        };
        let used = |kind, slot| UsedResource {
            kind,
            root: RootType::Table,
            table_offset_dwords: 0,
            lower_bound: 0,
            stride: 0,
            dwords: 4,
            user_data: slot,
            slot,
        };
        let native = NativeProgram {
            stage: HwStage::Cs,
            wave64: false,
            vgprs: 16,
            layout: (0..4)
                .map(|slot| RootParam {
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    sgprs: 1,
                    base_register: 0,
                    user_data: slot,
                    slot,
                })
                .collect(),
            used: vec![
                used(ResourceType::Uav, 0),
                used(ResourceType::Srv, 1),
                used(ResourceType::Uav, 2),
                used(ResourceType::Srv, 3),
            ],
            io: StageIo::Cs(ComputeIo {
                rsrc2: 4 << 1,
                threads: [LANES as u32, 1, 1],
            }),
            code: PROLOGUE
                .iter()
                .chain(body)
                .flat_map(|w| w.to_le_bytes())
                .collect(),
        };
        let mut empty = b"DXBC".to_vec();
        empty.extend_from_slice(&[0; 16]);
        for word in [1u32, 32, 0] {
            empty.extend_from_slice(&word.to_le_bytes());
        }
        let container = Container::parse(&empty).expect("container");
        let ir = gdk_shader::ir::build(&native.code, native.wave64, native.vgprs).expect("ir");
        let st = gdk_shader::structure::structure(&ir).expect("structure");
        let res = gdk_shader::resource::track(&ir, &native.layout, native.stage, Some(&st))
            .expect("resources");
        let io = gdk_shader::io::raise(&ir, &native).expect("io");
        let options = Options {
            host_wave32: true,
            narrow_waves: true,
            live_typed_views: true,
            ..Default::default()
        };
        let shader =
            emit_with(&container, &native, &ir, &st, &io, &res, options).expect("translation");
        let built = crate::pipeline::layout::layout(&[(&shader, Visibility::All)], true, true);
        let signed =
            with_root_signature(&shader.dxil, &built.root.serialize()).expect("root signature");
        let pipeline = match m.compute_pipeline(&signed, false) {
            Ok(p) => p,
            Err(e) if e.contains("MACBOX_MSC_LIB") => {
                println!("SKIPPED {name}: {e}");
                return None;
            }
            Err(e) => panic!("pipeline: {e}"),
        };
        let heap = MetalHeap::new(false, 8).expect("a view heap");

        let mut arguments = Vec::new();
        for param in &built.root.params {
            if let ParamKind::Constants { dwords } = param.kind {
                let mut user_data = vec![0u32; dwords as usize];
                for u in &shader.user_data {
                    // The tables are the heap's slots 0..3, 32 bytes each.
                    user_data[u.index as usize] = 32 * u32::from(u.slot);
                }
                arguments.extend(user_data.iter().flat_map(|w| w.to_le_bytes()));
                continue;
            }
            let table = match (param.register, param.space) {
                (r, _) if r == u32::from(VIEW_STRIDES) => heap.strides(),
                // The view addresses a program with atomics binds.
                (1, MEMORY_SPACE) => heap.memory().map(|(_, addresses)| addresses),
                _ => panic!("{param:?}"),
            };
            arguments.resize(arguments.len().next_multiple_of(8), 0);
            arguments.extend(table.expect("a host table").to_le_bytes());
        }

        // SAFETY: a fresh allocation of ours.
        let at = unsafe {
            VirtualAlloc(
                std::ptr::null(),
                4 * PAGE,
                MEM_RESERVE | MEM_COMMIT,
                PAGE_READWRITE,
            )
        } as usize;
        assert_ne!(at, 0);
        crate::metal::memory::wrap(at, 4 * PAGE);
        pages::name_buffer(at as u64, 4 * PAGE as u64);
        let mut rig = Rig {
            m,
            pipeline,
            heap,
            arguments,
            at,
            records: Box::new([[0; 4]; 4]),
        };
        rig.raw(NUMBERS, false);
        rig.raw(OUT, true);
        Some(rig)
    }

    /// Makes slot `slot` a view of its page of the rig's memory.
    fn view(&mut self, slot: usize, unordered: bool, desc: [u32; 10]) {
        let mut resource = [0u32; 14];
        (resource[0], resource[4]) = (1, PAGE as u32);
        let mut placed = [0u32; 16];
        placed[..10].copy_from_slice(&desc);
        let at = (self.at + slot * PAGE) as u64;
        (placed[10], placed[11]) = (at as u32, (at >> 32) as u32);
        let handle = self.records[slot].as_mut_ptr() as u64;
        super::super::record(handle, View::Placed(unordered, resource, placed));
        self.heap.mirror(slot as u32, handle);
    }

    fn raw(&mut self, slot: usize, unordered: bool) {
        let words = PAGE as u32 / 4;
        self.view(
            slot,
            unordered,
            if unordered {
                [39, 1, 0, 0, words, 0, 0, 0, 1, 0]
            } else {
                [39, 1, 0x1688, 0, 0, 0, words, 0, 1, 0]
            },
        );
    }

    /// A typed view of `count` elements from element `first`.
    fn typed(&mut self, slot: usize, format: u32, first: u32, count: u32) {
        let unordered = slot == UAV;
        self.view(
            slot,
            unordered,
            if unordered {
                [format, 1, first, 0, count, 0, 0, 0, 0, 0]
            } else {
                [format, 1, 0x1688, 0, first, 0, count, 0, 0, 0]
            },
        );
    }

    #[allow(clippy::mut_from_ref)]
    fn words(&self, slot: usize) -> &mut [u32] {
        // SAFETY: the slot's page, which only this thread and finished GPU
        // work touch.
        unsafe {
            std::slice::from_raw_parts_mut((self.at + slot * PAGE) as *mut u32, PAGE / 4)
        }
    }

    /// Runs the program with these element numbers (the other lanes read far
    /// past the views' ends) and gives each lane's four dwords.
    fn run(&self, numbers: &[u32]) -> Vec<[u32; 4]> {
        self.words(NUMBERS)[..LANES].fill(1000);
        self.words(NUMBERS)[..numbers.len()].copy_from_slice(numbers);
        self.words(OUT).fill(0xCCCC_CCCC);
        let errors = self.m.errors();
        let mut s = crate::metal::Stream::default();
        s.dispatch(
            self.pipeline.handle,
            self.pipeline.threads,
            (self.heap.handle(), 0),
            &self.arguments,
            [1, 1, 1],
        );
        let serial = self.m.submit(&mut s).expect("submit");
        assert!(
            self.m.wait(serial, Duration::from_secs(5)) >= serial,
            "the GPU did not finish"
        );
        assert_eq!(self.m.errors(), errors, "GPU errors");
        self.words(OUT)[..4 * numbers.len()]
            .chunks_exact(4)
            .map(|c| c.try_into().expect("four dwords"))
            .collect()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        pages::buffer_released(self.at as u64, 4 * PAGE as u64);
        crate::metal::memory::unwrap(self.at, 0);
        self.m.release(self.pipeline.handle);
        // SAFETY: ours, no longer used.
        unsafe { VirtualFree(self.at as *mut _, 0, MEM_RELEASE) };
    }
}

const RGB32_FLOAT: u32 = 6;
const RGB32_UINT: u32 = 7;
const RGBA16_UINT: u32 = 12;
const R32_UINT: u32 = 42;
const R16_UINT: u32 = 57;
const R8_UINT: u32 = 62;

/// Past the end, and element numbers a shift or a `* 12` would wrap.
const PAST: [u32; 4] = [4, u32::MAX, u32::MAX - 1, u32::MAX / 12 + 2];

#[test]
fn rgb32_views_follow_their_memory() {
    let Some(mut rig) = Rig::new("rgb32_views_follow_their_memory", COPY) else {
        return;
    };
    let numbers = [0, 1, 2, 3, PAST[0], PAST[1], PAST[2], PAST[3]];
    for (format, one) in [(RGB32_FLOAT, 1.0f32.to_bits()), (RGB32_UINT, 1)] {
        for first in [0u32, 1] {
            // Four elements, and a nonzero dword after them.
            rig.typed(SRV, format, first, 4);
            for round in 0..2u32 {
                let value = |k: u32| 0x3F80_0000 + 0x100 * round + k;
                for (k, w) in rig.words(SRV)[..64].iter_mut().enumerate() {
                    *w = value(k as u32);
                }
                let got = rig.run(&numbers);
                for k in 0..4u32 {
                    let at = 3 * (first + k);
                    assert_eq!(
                        got[k as usize],
                        [value(at), value(at + 1), value(at + 2), one],
                        "format {format}, first {first}, round {round}, element {k}"
                    );
                }
                for k in 4..8 {
                    assert_eq!(got[k], [0; 4], "format {format}: element {:#x}", numbers[k]);
                }
            }
        }
    }
}

#[test]
fn unaligned_typed_views_follow_their_memory() {
    let Some(mut rig) = Rig::new("unaligned_typed_views_follow_their_memory", COPY) else {
        return;
    };
    let numbers = [0, 1, 2, 3, PAST[0], PAST[1], PAST[2], PAST[3]];
    for (format, bytes) in [(R32_UINT, 4usize), (R16_UINT, 2), (R8_UINT, 1)] {
        for first in 1..(16 / bytes) {
            rig.typed(SRV, format, first as u32, 4);
            for round in 0..2usize {
                let byte = |i: usize| (1 + i * 7 + round * 101) as u8 | 1;
                // SAFETY: inside the slot's page; the GPU is idle.
                let data = unsafe {
                    std::slice::from_raw_parts_mut(rig.words(SRV).as_mut_ptr().cast::<u8>(), 256)
                };
                for (i, b) in data.iter_mut().enumerate() {
                    *b = byte(i);
                }
                let got = rig.run(&numbers);
                for k in 0..4 {
                    let want = (0..bytes)
                        .map(|j| u32::from(byte((first + k) * bytes + j)) << (8 * j))
                        .sum::<u32>();
                    assert_eq!(
                        got[k][0], want,
                        "format {format}, first {first}, round {round}, element {k}"
                    );
                }
                for k in 4..8 {
                    assert_eq!(
                        got[k][0], 0,
                        "format {format}, first {first}: element {:#x}",
                        numbers[k]
                    );
                }
            }
        }
    }
}

#[test]
fn unaligned_typed_views_take_writes_in_their_range_only() {
    let Some(mut rig) = Rig::new("unaligned_typed_views_take_writes_in_their_range_only", COPY)
    else {
        return;
    };
    rig.typed(SRV, R32_UINT, 0, 4);
    for first in 1..4usize {
        rig.typed(UAV, R32_UINT, first as u32, 4);
        for (k, w) in rig.words(SRV)[..4].iter_mut().enumerate() {
            *w = 0x100 + k as u32;
        }
        rig.words(UAV).fill(0xAAAA_AAAA);
        rig.run(&[0, 1, 2, 3, PAST[0], PAST[1], PAST[2], PAST[3]]);
        let mut want = [0xAAAA_AAAA; 16];
        for k in 0..4 {
            want[first + k] = 0x100 + k as u32;
        }
        assert_eq!(rig.words(UAV)[..16], want, "first {first}");
    }
}

#[test]
fn unaligned_16_bit_accesses_reach_the_viewed_elements() {
    let Some(mut rig) = Rig::new("unaligned_16_bit_accesses_reach_the_viewed_elements", COPY_D16)
    else {
        return;
    };
    // Elements of eight bytes: the only unaligned start is element 1.
    rig.typed(SRV, RGBA16_UINT, 1, 4);
    rig.typed(UAV, RGBA16_UINT, 1, 4);
    for round in 0..2u32 {
        for (k, w) in rig.words(SRV)[..32].iter_mut().enumerate() {
            *w = 0x0101_0001 * (1 + k as u32) + round;
        }
        rig.words(UAV).fill(0xAAAA_AAAA);
        let got = rig.run(&[0, 1, 2, 3, PAST[0], PAST[1], PAST[2]]);
        let source = rig.words(SRV)[2..10].to_vec();
        for k in 0..4 {
            assert_eq!(got[k][..2], source[2 * k..2 * k + 2], "round {round}, element {k}");
        }
        let written = &rig.words(UAV)[..12];
        assert_eq!(written[..2], [0xAAAA_AAAA; 2], "before the view");
        assert_eq!(written[2..10], source, "round {round}");
        assert_eq!(written[10..], [0xAAAA_AAAA; 2], "after the view");
    }
}

#[test]
fn atomics_on_unaligned_integer_views_reach_the_viewed_element() {
    let Some(mut rig) = Rig::new("atomics_on_unaligned_integer_views_reach_the_viewed_element", ADD)
    else {
        return;
    };
    for first in 1..4usize {
        rig.typed(UAV, R32_UINT, first as u32, 4);
        rig.words(UAV).fill(10);
        rig.run(&[0, 1, 2, 3, 3]);
        let mut want = [10; 16];
        want[first..first + 4].copy_from_slice(&[11, 11, 11, 12]);
        assert_eq!(rig.words(UAV)[..16], want, "first {first}");
    }
}
