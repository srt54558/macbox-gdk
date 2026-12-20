//! What `Options::agx_fast_valu` (`MACBOX_AGX_FAST_VALU=1`) takes from the
//! host GPU, checked on it: synthetic console compute programs of the float
//! operations it lowers differently, each translated three ways (the exact
//! lowering, which defines the console's results; this backend's default
//! float settings; and those with the switch), run over edge values (zeros,
//! the smallest and largest denormals, the smallest normals, operands whose
//! sums and products fall into the denormal range, infinities, NaNs) and
//! random bit patterns. Each test is one premise of the switch and prints a
//! table of what differs from the exact results, by kind and by class of
//! operand. It fails where the switch makes a result differ from the exact
//! one that the default settings give exactly (what they already change is
//! theirs, and printed apart). A check may name a way its results are
//! known to differ (`check`'s `known`): it then fails on any other, and once
//! that way no longer shows. On Apple GPUs the minimum and maximum, and the
//! cube-map coordinates, pass a denormal they pick through unflushed, and
//! an output modifier keeps a -0 the console makes +0: the switch flushes
//! and fixes those, and the checks are strict.
//!
//! Results are compared bit for bit, but for NaNs: of two NaNs the payload
//! is the host's choice in every lowering (`lower::fast_math`'s notes), so
//! there only "both NaN" is required and payload differences are counted.
//! The test binary needs the converter (`MACBOX_MSC_LIB`) and runs from
//! tools/macos/test-metal.sh.

use super::{Duration, Entry, Memory, Stream, bridge};
use gdk_shader::emit::root::{Visibility, with_root_signature};
use gdk_shader::emit::{self, Options};
use gdk_shader::native::{ComputeIo, StageIo};
use gdk_shader::{
    Container, HwStage, NativeProgram, ResourceType, RootParam, RootType, UsedResource,
};
use std::collections::BTreeMap;

/// Lanes a group (the programs are wave32).
const LANES: usize = 32;

/// A VGPR as a source operand.
const fn v(n: u8) -> u32 {
    256 + n as u32
}
const A: u32 = v(1);
const B: u32 = v(2);
const C: u32 = v(3);
/// Inline constants.
const ZERO: u32 = 128;
const HALF: u32 = 240;
const ONE: u32 = 242;
const MINUS_ONE: u32 = 243;

/// VOP3 `op vdst, src0, src1, src2` with its modifiers.
#[derive(Clone, Copy, Default)]
struct V3 {
    op: u32,
    dst: u8,
    src: [u32; 3],
    abs: u8,
    neg: u8,
    clamp: bool,
    omod: u8,
}

impl V3 {
    fn new(op: u32, dst: u8, src: [u32; 3]) -> V3 {
        V3 {
            op,
            dst,
            src,
            ..V3::default()
        }
    }
    fn clamp(self) -> V3 {
        V3 {
            clamp: true,
            ..self
        }
    }
    fn omod(self, omod: u8) -> V3 {
        V3 { omod, ..self }
    }
    fn neg(self, neg: u8) -> V3 {
        V3 { neg, ..self }
    }
    fn abs(self, abs: u8) -> V3 {
        V3 { abs, ..self }
    }
    fn words(self) -> [u32; 2] {
        [
            0xD400_0000
                | self.op << 16
                | u32::from(self.clamp) << 15
                | u32::from(self.abs) << 8
                | u32::from(self.dst),
            self.src[0]
                | self.src[1] << 9
                | self.src[2] << 18
                | u32::from(self.omod) << 27
                | u32::from(self.neg) << 29,
        ]
    }
}

// VOP3 opcodes: VOPC as they are, VOP2 + 0x100, VOP1 + 0x180.
const CMP_LT: u32 = 0x001;
const CMP_EQ: u32 = 0x002;
const CMP_GT: u32 = 0x004;
const CMP_NEQ: u32 = 0x00D;
const CMP_NLT: u32 = 0x00E;
const CNDMASK: u32 = 0x101;
const ADD: u32 = 0x103;
const SUB: u32 = 0x104;
const MUL_LEGACY: u32 = 0x107;
const MUL: u32 = 0x108;
const MIN: u32 = 0x10F;
const MAX: u32 = 0x110;
const MAD_LEGACY: u32 = 0x140;
const MAD: u32 = 0x141;
const CUBEID: u32 = 0x144;
const CUBESC: u32 = 0x145;
const CUBETC: u32 = 0x146;
const CUBEMA: u32 = 0x147;
const FMA: u32 = 0x14B;
const MIN3: u32 = 0x151;
const MAX3: u32 = 0x154;
const MED3: u32 = 0x157;
const CVT_U32: u32 = 0x187;
const CVT_I32: u32 = 0x188;
const CVT_F16: u32 = 0x18A;
const CVT_RPI: u32 = 0x18C;
const CVT_FLR: u32 = 0x18D;
const UBYTE0: u32 = 0x191;
const FRACT: u32 = 0x1A0;
const TRUNC: u32 = 0x1A1;
const CEIL: u32 = 0x1A2;
const RNDNE: u32 = 0x1A3;
const FLOOR: u32 = 0x1A4;
const EXP: u32 = 0x1A5;
const LOG: u32 = 0x1A7;
const RCP: u32 = 0x1AA;
const RSQ: u32 = 0x1AE;
const SQRT: u32 = 0x1B3;
const SIN: u32 = 0x1B5;

/// A program under test: its body (operands in v1..v3, results in v5..v8),
/// and how many of v1..v3 it reads.
struct Prog {
    name: &'static str,
    arity: usize,
    body: Vec<V3>,
}

fn prog(name: &'static str, arity: usize, body: &[V3]) -> Prog {
    Prog {
        name,
        arity,
        body: body.to_vec(),
    }
}

/// One instruction of `arity` operands into v5.
fn one(name: &'static str, op: u32, arity: usize) -> Prog {
    prog(
        name,
        arity,
        &[V3::new(
            op,
            5,
            [
                A,
                if arity > 1 { B } else { 0 },
                if arity > 2 { C } else { 0 },
            ],
        )],
    )
}

/// A compare of A and B, as 1 or 0 in v5.
fn compare(name: &'static str, op: u32) -> Prog {
    prog(
        name,
        2,
        &[
            V3::new(op, 20, [A, B, 0]),
            V3::new(CNDMASK, 5, [ZERO, 1 + 128, 20]),
        ],
    )
}

/// The compute program around `body`: each lane reads four dwords into
/// v1..v4 from the view at table offset 0 and stores v5..v8 through the
/// view at offset 8, at (group * 32 + lane) * 16.
fn native(body: &[V3]) -> NativeProgram {
    let s_mov_b32 = |sdst: u32, src0: u32| 0xBE80_0000 | sdst << 16 | 0x03 << 8 | src0;
    let s_load_x4 = |sdst: u32, sbase: u32, byte_off: u32| {
        [
            0x3D << 26 | 0x02 << 18 | sdst << 6 | sbase >> 1,
            125 << 25 | byte_off,
        ]
    };
    let mubuf = |op: u32, vaddr: u32, vdata: u32, srsrc: u32| {
        [
            0xE000_0000 | op << 18 | 1 << 12,
            vaddr | vdata << 8 | (srsrc >> 2) << 16 | 128 << 24,
        ]
    };
    let vop1 = |op: u32, vdst: u32, src0: u32| 0x7E00_0000 | vdst << 17 | op << 9 | src0;
    let vop2 =
        |op: u32, vdst: u32, src0: u32, vsrc1: u32| op << 25 | vdst << 17 | vsrc1 << 9 | src0;
    let mut w = vec![s_mov_b32(5, 128)];
    w.extend(s_load_x4(8, 4, 0));
    w.extend(s_load_x4(12, 4, 32));
    // v10 = ((s6 << 5) + v0) << 4: v_lshl_add_u32, v_lshlrev_b32.
    w.extend(V3::new(0x346, 10, [6, 128 + 5, v(0)]).words());
    w.push(vop2(0x1A, 10, 128 + 4, 10));
    w.extend(mubuf(0x0E, 10, 1, 8)); // buffer_load_dwordx4 v[1:4]
    w.extend((5..9).map(|k| vop1(0x001, k, 128))); // v5..v8 = 0
    for i in body {
        w.extend(i.words());
    }
    w.extend(mubuf(0x1E, 10, 5, 12)); // buffer_store_dwordx4 v[5:8]
    w.push(0xBF81_0000);
    let used = |kind, table_offset_dwords| UsedResource {
        kind,
        root: RootType::Table,
        table_offset_dwords,
        lower_bound: 0,
        stride: 0,
        dwords: 4,
        user_data: 4,
        slot: 0,
    };
    NativeProgram {
        stage: HwStage::Cs,
        wave64: false,
        vgprs: 32,
        layout: vec![RootParam {
            root: RootType::Table,
            table_offset_dwords: 0,
            sgprs: 1,
            base_register: 0,
            user_data: 4,
            slot: 0,
        }],
        used: vec![used(ResourceType::Srv, 0), used(ResourceType::Uav, 8)],
        // Six user SGPRs, then the group id in s6.
        io: StageIo::Cs(ComputeIo {
            rsrc2: 6 << 1 | 1 << 7,
            threads: [LANES as u32, 1, 1],
        }),
        code: w.iter().flat_map(|x| x.to_le_bytes()).collect(),
    }
}

/// The three translations compared.
fn settings() -> [(&'static str, Options); 3] {
    let exact = Options {
        host_wave32: true,
        narrow_waves: true,
        ..Default::default()
    };
    let base = Options {
        fast_math: true,
        fast_flush: true,
        fast_fp: true,
        ..exact
    };
    [
        ("exact", exact),
        ("base", base),
        (
            "valu",
            Options {
                agx_fast_valu: 1,
                ..base
            },
        ),
    ]
}

/// `body` translated with `options`, run over `inputs` on the GPU: v5..v8
/// of each lane.
fn run(m: &super::Metal, body: &[V3], options: Options, inputs: &[[u32; 4]]) -> Vec<[u32; 4]> {
    let mut empty = Vec::with_capacity(32);
    empty.extend_from_slice(b"DXBC");
    empty.extend_from_slice(&[0u8; 16]);
    empty.extend_from_slice(&1u32.to_le_bytes());
    empty.extend_from_slice(&32u32.to_le_bytes());
    empty.extend_from_slice(&0u32.to_le_bytes());
    let container = Container::parse(&empty).expect("empty container");
    let native = native(body);
    let ir = gdk_shader::ir::build(&native.code, false, native.vgprs).expect("ir");
    let st = gdk_shader::structure::structure(&ir).expect("structure");
    let res = gdk_shader::resource::track(&ir, &native.layout, HwStage::Cs, Some(&st))
        .expect("resources");
    let io = gdk_shader::io::raise(&ir, &native).expect("io");
    let sh = emit::emit_with(&container, &native, &ir, &st, &io, &res, options).expect("emit");
    let built = crate::pipeline::layout::layout(&[(&sh, Visibility::All)], true, true);
    let signed = with_root_signature(&sh.dxil, &built.root.serialize()).expect("root signature");
    let pipe = m
        .compute_pipeline(&signed, false)
        .expect("compute pipeline");
    let groups = inputs.len().div_ceil(LANES);
    let bytes = groups * LANES * 16;
    let heap = Memory::new(0x1_0000);
    let wh = m.wrap(heap.at, heap.len).expect("wrap heap");
    let (input, output) = (
        m.new_buffer(bytes).expect("input"),
        m.new_buffer(bytes).expect("output"),
    );
    // SAFETY: new shared buffers of `bytes` bytes.
    let words = unsafe { std::slice::from_raw_parts_mut(input.cpu as *mut u32, bytes / 4) };
    for (k, x) in inputs.iter().enumerate() {
        words[4 * k..4 * k + 4].copy_from_slice(x);
    }
    // SAFETY: `heap` holds well over two entries.
    unsafe {
        let e = heap.at.cast::<Entry>();
        e.add(0).write(Entry {
            gpu: input.gpu,
            view: 0,
            metadata: bytes as u64,
        });
        e.add(1).write(Entry {
            gpu: output.gpu,
            view: 0,
            metadata: bytes as u64,
        });
    }
    let mut s = Stream::default();
    s.dispatch(
        pipe.handle,
        pipe.threads,
        (wh.handle, 0),
        &[0u8; 64],
        [groups as u32, 1, 1],
    );
    s.barrier();
    let serial = m.submit(&mut s).expect("submit");
    assert!(
        m.wait(serial, Duration::from_secs(20)) >= serial,
        "the GPU did not finish"
    );
    assert_eq!(m.errors(), 0, "a command buffer ended in an error");
    // SAFETY: the GPU finished with the buffer.
    let out = unsafe { std::slice::from_raw_parts(output.cpu as *const u32, bytes / 4) };
    let got = (0..inputs.len())
        .map(|k| out[4 * k..4 * k + 4].try_into().expect("4 dwords"))
        .collect();
    for h in [pipe.handle, input.handle, output.handle, wh.handle] {
        m.release(h);
    }
    got
}

/// Edge values: zeros, denormals, the smallest normals, operands whose
/// products and sums underflow, ordinary numbers, the largest finite
/// values, infinities and NaNs (quiet, signalling, with a payload).
const EDGES: &[u32] = &[
    0x0000_0000,
    0x8000_0000, // ±0
    0x0000_0001,
    0x8000_0001, // ±smallest denormal
    0x0000_0002,
    0x0040_0000,
    0x8040_0000, // denormals
    0x007F_FFFF,
    0x807F_FFFF, // ±largest denormal
    0x0080_0000,
    0x8080_0000, // ±smallest normal
    0x0080_0001,
    0x8080_0001,
    0x00FF_FFFF, // its neighbours
    0x1C80_0000,
    0x9C80_0000, // ±2^-70: products underflow
    0x2180_0000,
    0x0C00_0000,
    0x3380_0000, // 2^-60, 2^-103, 2^-24
    0x3F80_0000,
    0xBF80_0000,
    0x3F00_0000,
    0xBF00_0000, // ±1, ±0.5
    0x3FC0_0000,
    0x4000_0000,
    0x3F7F_FFFF,
    0xBF7F_FFFF, // 1.5, 2, just under ±1
    0x4B00_0000,
    0xCB00_0001, // 2^23, -(2^23 + 2)
    0x7F00_0000,
    0x7F7F_FFFF,
    0xFF7F_FFFF, // 2^127, ±largest finite
    0x7F80_0000,
    0xFF80_0000, // ±infinity
    0x7FC0_0000,
    0xFFC0_0000,
    0x7F80_0001,
    0x7FC1_2345, // NaNs
];

/// A random float's bits, biased toward small exponents (denormal results)
/// and the edges of the exponent range.
fn random(seed: &mut u64) -> u32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    let x = (*seed >> 16) as u32;
    let mantissa = x & 0x7F_FFFF;
    let sign = x & 0x8000_0000;
    let pick = (*seed >> 48) as u32;
    let exponent = match pick % 6 {
        0 => 0,
        1 => 1 + pick / 6 % 3,
        2 => pick / 6 % 40,
        3 => 100 + pick / 6 % 55,
        4 => 230 + pick / 6 % 26,
        _ => return (*seed >> 8) as u32,
    };
    sign | exponent << 23 | mantissa
}

/// Inputs for a program of `arity` operands: every combination of edges
/// (pairs and triples), then random operands.
fn corpus(arity: usize) -> Vec<[u32; 4]> {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64 ^ arity as u64;
    let mut out = Vec::new();
    match arity {
        1 => out.extend(EDGES.iter().map(|&a| [a, 0, 0, 0])),
        2 => {
            for &a in EDGES {
                out.extend(EDGES.iter().map(|&b| [a, b, 0, 0]));
            }
        }
        _ => {
            for &a in EDGES {
                for &b in EDGES {
                    out.extend(EDGES.iter().map(|&c| [a, b, c, 0]));
                }
            }
        }
    }
    for _ in 0..8192 {
        out.push([random(&mut seed), random(&mut seed), random(&mut seed), 0]);
    }
    // Products and sums that land near and in the denormal range.
    for _ in 0..2048 {
        let (a, b) = (random(&mut seed), random(&mut seed));
        // Biased exponents summing to 104..129: products of 2^-23 to 2^2.
        let ea = 70 + (a >> 23) % 31;
        let eb = 104 - ea + (b >> 23) % 26;
        out.push([
            a & 0x807F_FFFF | ea << 23,
            b & 0x807F_FFFF | eb << 23,
            random(&mut seed),
            0,
        ]);
    }
    for k in &mut out {
        for x in k.iter_mut().skip(arity) {
            *x = 0;
        }
    }
    out
}

/// The class of an operand, for the table.
fn class(x: u32) -> &'static str {
    match (x >> 23 & 0xFF, x & 0x7F_FFFF) {
        (0, 0) => "zero",
        (0, _) => "denormal",
        (0xFF, 0) => "infinity",
        (0xFF, _) => "NaN",
        (1, _) => "smallest normals",
        _ => "normal",
    }
}

/// What kind of difference `got` is from `want` (the exact lowering's).
fn kind(got: u32, want: u32) -> &'static str {
    let tiny = |x: u32| x & 0x7F80_0000 == 0;
    let zero = |x: u32| x & 0x7FFF_FFFF == 0;
    let nan = |x: u32| x & 0x7FFF_FFFF > 0x7F80_0000;
    if zero(got) && zero(want) {
        if got == NEG_ZERO {
            MINUS_ZERO_FOR_PLUS
        } else {
            "+0 where the console gives -0"
        }
    } else if tiny(got) && zero(want) {
        DENORMAL_FOR_ZERO
    } else if zero(got) && tiny(want) {
        "a zero where the console gives a denormal"
    } else if nan(got) && nan(want) {
        "NaN payload"
    } else if nan(got) != nan(want) {
        NAN_FOR_NUMBER
    } else {
        ANOTHER_VALUE
    }
}

const NEG_ZERO: u32 = 0x8000_0000;
/// The switch's known divergences, as [`kind`] names them.
const DENORMAL_FOR_ZERO: &str = "a denormal where the console gives a zero";
const MINUS_ZERO_FOR_PLUS: &str = "-0 where the console gives +0";
const ANOTHER_VALUE: &str = "another value";
const NAN_FOR_NUMBER: &str = "NaN where the console gives a number, or the reverse";

/// Differences of `got` from `want` over `inputs`, by (dword, kind, operand
/// classes), with the first input of each; NaN payloads are counted apart.
type Table = BTreeMap<(usize, &'static str, String), (usize, [u32; 4], u32, u32)>;

fn differences(
    arity: usize,
    inputs: &[[u32; 4]],
    got: &[[u32; 4]],
    want: &[[u32; 4]],
    only: Option<&[[u32; 4]]>,
) -> (Table, usize) {
    let (mut table, mut payloads) = (Table::new(), 0);
    for (k, ((i, g), w)) in inputs.iter().zip(got).zip(want).enumerate() {
        for d in 0..4 {
            // Only where `only` (the default settings) gives the exact results.
            if g[d] == w[d] || only.is_some_and(|o| o[k][d] != w[d]) {
                continue;
            }
            let k = kind(g[d], w[d]);
            if k == "NaN payload" {
                payloads += 1;
                continue;
            }
            let mut classes: Vec<&str> = i[..arity].iter().map(|&x| class(x)).collect();
            classes.sort_unstable();
            classes.dedup();
            let e = table
                .entry((d, k, classes.join(", ")))
                .or_insert((0, *i, g[d], w[d]));
            e.0 += 1;
        }
    }
    (table, payloads)
}

/// Runs `progs` with each setting and fails where the switch makes results
/// differ from the exact lowering's that the default settings give exactly,
/// other than in the `known` ways; and where a `known` way never shows
/// (then the check should be made strict). Prints, for each program, how
/// each setting differs from the exact one.
fn check(test: &str, progs: &[Prog], known: &[&str]) {
    check_with(test, progs, known, settings(), false);
}

/// [`check`] with other `settings`: the exact lowering, a reference and the
/// settings under test, which fail where they differ from the exact results
/// that the reference gives exactly, other than in the `known` ways. With
/// `reference_exact`, the reference fails where it is not exact.
fn check_with(test: &str, progs: &[Prog], known: &[&str], settings: [(&'static str, Options); 3], reference_exact: bool) {
    let Some(m) = bridge(test) else { return };
    if std::env::var_os("MACBOX_MSC_LIB").is_none() {
        println!("SKIPPED {test}: MACBOX_MSC_LIB unset");
        return;
    }
    let _one = gdk_shader_lock();
    let (mut failures, mut seen) = (Vec::new(), BTreeMap::<&str, usize>::new());
    let mut lanes = 0;
    for p in progs {
        let inputs = corpus(p.arity);
        lanes += inputs.len();
        let [(_, exact), (reference, base), (tested, valu)] = settings;
        let want = run(m, &p.body, exact, &inputs);
        let at_base = run(m, &p.body, base, &inputs);
        let at_valu = run(m, &p.body, valu, &inputs);
        for (label, got, only) in [
            (reference, &at_base, None),
            (tested, &at_valu, Some(&at_base[..])),
        ] {
            let (table, payloads) = differences(p.arity, &inputs, got, &want, only);
            let total: usize = table.values().map(|e| e.0).sum();
            let scope = if only.is_some() {
                &format!(" where {reference} is exact")[..]
            } else {
                ""
            };
            println!(
                "{test}: {} ({} inputs), {label} vs exact{scope}: {total} differ, {payloads} NaN payloads",
                p.name,
                inputs.len()
            );
            for ((d, k, classes), (n, i, g, w)) in &table {
                println!(
                    "    v{} {k} [{classes}]: {n}, e.g. {:08x?} -> {g:08x}, exact {w:08x}",
                    5 + d,
                    &i[..p.arity]
                );
                if only.is_some() {
                    if known.contains(k) {
                        *seen.entry(k).or_default() += n;
                    } else {
                        failures.push(format!("{}: {n} {k} [{classes}]", p.name));
                    }
                } else if reference_exact {
                    failures.push(format!("{} with {reference}: {n} {k} [{classes}]", p.name));
                }
            }
        }
    }
    println!(
        "{test}: {} programs, {lanes} inputs in all, each in three settings; known divergences {seen:?}",
        progs.len()
    );
    assert!(
        failures.is_empty(),
        "results not the exact lowering's: {failures:#?}"
    );
    for k in known {
        assert!(
            seen.contains_key(k),
            "{k}: no longer seen, so this check can be made strict"
        );
    }
}

/// One GPU test at a time (the bridge's tests run on one thread; this keeps
/// it so if they ever do not).
fn gdk_shader_lock() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

// Intermediate results of the chains below (not stored).
const T1: u8 = 12;
const T2: u8 = 13;
const T3: u8 = 14;

/// Premise: the host's add, subtract, multiply and multiply-add read
/// denormal operands as zeros and flush denormal results to zeros of their
/// sign, so the switch leaves out the flush around them. Holds on Apple
/// GPUs: checked strictly.
#[test]
fn agx_fast_valu_arithmetic_reads_and_gives_denormals_as_zeros() {
    check(
        "agx_fast_valu_arithmetic_reads_and_gives_denormals_as_zeros",
        &[
            one("v_add_f32", ADD, 2),
            one("v_sub_f32", SUB, 2),
            one("v_mul_f32", MUL, 2),
            one("v_fma_f32", FMA, 3),
            one("v_mad_f32", MAD, 3),
            prog("v_mul_f32 x, 1.0", 1, &[V3::new(MUL, 5, [A, ONE, 0])]),
            prog(
                "v_add_f32 -x, 0",
                1,
                &[V3::new(ADD, 5, [A, ZERO, 0]).neg(1)],
            ),
            prog(
                "v_mul_f32 |x|, -y",
                2,
                &[V3::new(MUL, 5, [A, B, 0]).abs(1).neg(2)],
            ),
            prog(
                "a sum's floor",
                2,
                &[
                    V3::new(ADD, T1, [A, B, 0]),
                    V3::new(FLOOR, 5, [v(T1), 0, 0]),
                ],
            ),
            prog(
                "a difference to an integer, floored",
                2,
                &[
                    V3::new(SUB, T1, [A, B, 0]),
                    V3::new(CVT_FLR, 5, [v(T1), 0, 0]),
                ],
            ),
            prog(
                "a product's product",
                3,
                &[V3::new(MUL, T1, [A, B, 0]), V3::new(MUL, 5, [v(T1), C, 0])],
            ),
        ],
        &[],
    );
}

/// Premise: the host's minimum and maximum leave a denormal operand they
/// pick as it is (Apple GPUs do not flush it), so the switch flushes what
/// they give, as the default settings do; the median and the shortcuts
/// (the same operand twice, a constant) too. Checked strictly.
#[test]
fn agx_fast_valu_minimum_and_maximum_flush_what_they_pick() {
    check(
        "agx_fast_valu_minimum_and_maximum_flush_what_they_pick",
        &[
            one("v_min_f32", MIN, 2),
            one("v_max_f32", MAX, 2),
            one("v_min3_f32", MIN3, 3),
            one("v_max3_f32", MAX3, 3),
            one("v_med3_f32", MED3, 3),
            prog("v_max_f32 x, x", 1, &[V3::new(MAX, 5, [A, A, 0])]),
            prog("v_min_f32 x, x", 1, &[V3::new(MIN, 5, [A, A, 0])]),
            prog(
                "v_max_f32 x, x clamp",
                1,
                &[V3::new(MAX, 5, [A, A, 0]).clamp()],
            ),
            prog("v_max_f32 x, 0", 1, &[V3::new(MAX, 5, [A, ZERO, 0])]),
            prog("v_min_f32 x, 0", 1, &[V3::new(MIN, 5, [A, ZERO, 0])]),
            prog("v_max_f32 x, 1.0", 1, &[V3::new(MAX, 5, [A, ONE, 0])]),
            prog(
                "v_max_f32 x, -1.0",
                1,
                &[V3::new(MAX, 5, [A, MINUS_ONE, 0])],
            ),
            prog("v_min_f32 x, 1.0", 1, &[V3::new(MIN, 5, [A, ONE, 0])]),
            prog(
                "v_min_f32 x, -1.0",
                1,
                &[V3::new(MIN, 5, [A, MINUS_ONE, 0])],
            ),
            prog(
                "v_med3_f32 x, 0, 1.0",
                1,
                &[V3::new(MED3, 5, [A, ZERO, ONE])],
            ),
            prog(
                "v_med3_f32 x, -1.0, 1.0",
                1,
                &[V3::new(MED3, 5, [A, MINUS_ONE, ONE])],
            ),
            prog("v_max_f32 -x, y", 2, &[V3::new(MAX, 5, [A, B, 0]).neg(1)]),
            prog(
                "a product's minimum",
                3,
                &[V3::new(MUL, T1, [A, B, 0]), V3::new(MIN, 5, [v(T1), C, 0])],
            ),
            prog(
                "a maximum's sum",
                3,
                &[V3::new(MAX, T1, [A, B, 0]), V3::new(ADD, 5, [v(T1), C, 0])],
            ),
        ],
        &[],
    );
}

/// Premise: the host's roundings, conversions and other one-operand
/// operations read denormals as zeros where the exact lowering flushes
/// their operands first (cube-map coordinates, the flooring conversions).
/// Checked strictly.
#[test]
fn agx_fast_valu_roundings_and_conversions_read_denormals_as_zeros() {
    check(
        "agx_fast_valu_roundings_and_conversions_read_denormals_as_zeros",
        &[
            one("v_floor_f32", FLOOR, 1),
            one("v_ceil_f32", CEIL, 1),
            one("v_trunc_f32", TRUNC, 1),
            one("v_rndne_f32", RNDNE, 1),
            one("v_fract_f32", FRACT, 1),
            one("v_cvt_flr_i32_f32", CVT_FLR, 1),
            one("v_cvt_rpi_i32_f32", CVT_RPI, 1),
            one("v_cvt_i32_f32", CVT_I32, 1),
            one("v_cvt_u32_f32", CVT_U32, 1),
            one("v_cvt_f16_f32", CVT_F16, 1),
            one("v_rcp_f32", RCP, 1),
            one("v_rsq_f32", RSQ, 1),
            one("v_sqrt_f32", SQRT, 1),
            one("v_exp_f32", EXP, 1),
            one("v_log_f32", LOG, 1),
            one("v_sin_f32", SIN, 1),
            one("v_cubeid_f32", CUBEID, 3),
            one("v_cubema_f32", CUBEMA, 3),
        ],
        &[],
    );
}

/// As for the minimum and maximum: the cube-map face coordinates pick a
/// coordinate (and negate it) as it is, so the switch flushes what they
/// give. Checked strictly.
#[test]
fn agx_fast_valu_cube_coordinates_flush_what_they_pick() {
    check(
        "agx_fast_valu_cube_coordinates_flush_what_they_pick",
        &[
            one("v_cubesc_f32", CUBESC, 3),
            one("v_cubetc_f32", CUBETC, 3),
        ],
        &[],
    );
}

/// An output modifier's multiply needs no flush after it (the host's
/// multiply flushes), but the console gives +0 for a result that is a zero
/// or a denormal of either sign after the modifier: the switch makes a -0
/// +0 there as the default settings do. Checked strictly.
#[test]
fn agx_fast_valu_output_modifiers_give_the_consoles_zeros() {
    check(
        "agx_fast_valu_output_modifiers_give_the_consoles_zeros",
        &[
            prog(
                "v_add_f32 x, 0 mul:2",
                1,
                &[V3::new(ADD, 5, [A, ZERO, 0]).omod(1)],
            ),
            prog(
                "v_add_f32 x, 0 mul:4",
                1,
                &[V3::new(ADD, 5, [A, ZERO, 0]).omod(2)],
            ),
            prog(
                "v_add_f32 x, 0 div:2",
                1,
                &[V3::new(ADD, 5, [A, ZERO, 0]).omod(3)],
            ),
            prog(
                "v_mul_f32 x, y div:2",
                2,
                &[V3::new(MUL, 5, [A, B, 0]).omod(3)],
            ),
            prog(
                "v_add_f32 x, y mul:2",
                2,
                &[V3::new(ADD, 5, [A, B, 0]).omod(1)],
            ),
            prog(
                "v_fma_f32 x, y, z div:2",
                3,
                &[V3::new(FMA, 5, [A, B, C]).omod(3)],
            ),
            prog(
                "v_max_f32 x, y mul:2",
                2,
                &[V3::new(MAX, 5, [A, B, 0]).omod(1)],
            ),
        ],
        &[],
    );
}

/// Premise: a legacy multiply (`0 * anything = +0`) of operands the
/// switch's intervals prove finite is the host's multiply, and its zero
/// tests compare with 0.0 (denormals equal to it). Checked strictly on the
/// multiply's result.
#[test]
fn agx_fast_valu_legacy_multiplies_give_the_consoles_zeros() {
    check(
        "agx_fast_valu_legacy_multiplies_give_the_consoles_zeros",
        &[
            one("v_mul_legacy_f32", MUL_LEGACY, 2),
            one("v_mad_legacy_f32", MAD_LEGACY, 3),
            prog(
                "v_mul_legacy_f32 x, x",
                1,
                &[V3::new(MUL_LEGACY, 5, [A, A, 0])],
            ),
            prog(
                "v_mul_legacy_f32 -x, |y|",
                2,
                &[V3::new(MUL_LEGACY, 5, [A, B, 0]).neg(1).abs(2)],
            ),
            prog(
                "v_mul_legacy_f32 x, 0.5",
                1,
                &[V3::new(MUL_LEGACY, 5, [A, HALF, 0])],
            ),
            prog(
                "of a byte and a float",
                2,
                &[
                    V3::new(UBYTE0, T1, [B, 0, 0]),
                    V3::new(MUL_LEGACY, 5, [v(T1), A, 0]),
                ],
            ),
            prog(
                "of a saturated value and a float",
                2,
                &[
                    V3::new(MAX, T1, [A, A, 0]).clamp(),
                    V3::new(MUL_LEGACY, 5, [v(T1), B, 0]),
                ],
            ),
            prog(
                "of two clamped values",
                2,
                &[
                    V3::new(MED3, T1, [A, MINUS_ONE, ONE]),
                    V3::new(MED3, T2, [B, MINUS_ONE, ONE]),
                    V3::new(MUL_LEGACY, 5, [v(T1), v(T2), 0]),
                ],
            ),
            prog(
                "of a [0, 1] value and a byte",
                2,
                &[
                    V3::new(MED3, T1, [A, ZERO, ONE]),
                    V3::new(UBYTE0, T2, [B, 0, 0]),
                    V3::new(MUL_LEGACY, 5, [v(T1), v(T2), 0]),
                ],
            ),
            prog(
                "of a sum of saturated values and a float",
                3,
                &[
                    V3::new(MAX, T1, [A, A, 0]).clamp(),
                    V3::new(MAX, T2, [B, B, 0]).clamp(),
                    V3::new(ADD, T3, [v(T1), v(T2), 0]),
                    V3::new(MUL_LEGACY, 5, [v(T3), C, 0]),
                ],
            ),
            prog(
                "of a multiply-add and a float",
                3,
                &[
                    V3::new(FMA, T1, [A, B, C]),
                    V3::new(MUL_LEGACY, 5, [v(T1), A, 0]),
                ],
            ),
            prog(
                "of a selected float and a float",
                3,
                &[
                    V3::new(CMP_GT, 20, [A, B, 0]),
                    V3::new(CNDMASK, T1, [A, B, 20]),
                    V3::new(MUL_LEGACY, 5, [v(T1), C, 0]),
                ],
            ),
        ],
        &[],
    );
}

/// Control: compares, which the switch lowers as before (the default float
/// settings already compare denormals as zeros on Apple GPUs).
#[test]
fn agx_fast_valu_compares_read_denormals_as_zeros() {
    check(
        "agx_fast_valu_compares_read_denormals_as_zeros",
        &[
            compare("v_cmp_eq_f32", CMP_EQ),
            compare("v_cmp_lt_f32", CMP_LT),
            compare("v_cmp_gt_f32", CMP_GT),
            compare("v_cmp_neq_f32", CMP_NEQ),
            compare("v_cmp_nlt_f32", CMP_NLT),
        ],
        &[],
    );
}

/// The default float settings: `fast_fp` (`MACBOX_FAST_FP`, on by default
/// on Metal) lets the converter treat float adds, subtracts and multiplies
/// as fast math (`UnsafeAlgebra | NSZ | ARCP`, `emit::Options::fast_fp`),
/// which by its design does not keep every result. Without it the other
/// default settings (`fast_math`, `fast_flush`) are exact here; with it, an
/// output modifier's multiply after a product is reassociated with it (the
/// constant scales an operand first: a different rounding, a product that
/// overflows or underflows another way, an infinity times a flushed zero).
#[test]
fn fast_fp_reassociates_a_scaled_product() {
    check_with(
        "fast_fp_reassociates_a_scaled_product",
        &[
            prog("v_mul_f32 x, y div:2", 2, &[V3::new(MUL, 5, [A, B, 0]).omod(3)]),
            prog("v_mul_f32 x, y mul:4", 2, &[V3::new(MUL, 5, [A, B, 0]).omod(2)]),
        ],
        &[ANOTHER_VALUE, NAN_FOR_NUMBER],
        default_settings(),
        true,
    );
}

/// The default float settings: under `fast_math` a minimum, maximum or
/// median that only float arithmetic reads (`Lower::float_only_result`) is
/// the host's own, unflushed (its readers read a denormal as the zero of
/// its sign). The fix-up for two zeros of opposite signs must stay: the
/// sign of a zero shows in a sum of zeros, a product, a minimum and a
/// maximum. Checked strictly, with and without `fast_fp`.
#[test]
fn fast_math_extremes_read_by_arithmetic_keep_the_sign_of_a_zero() {
    let then = |op: u32, first: V3, name: &'static str| prog(name, 3, &[first, V3::new(op, 5, [v(T1), C, 0])]);
    let max = V3::new(MAX, T1, [A, B, 0]);
    let min = V3::new(MIN, T1, [A, B, 0]);
    check_with(
        "fast_math_extremes_read_by_arithmetic_keep_the_sign_of_a_zero",
        &[
            then(ADD, max, "a maximum's sum"),
            then(ADD, min, "a minimum's sum"),
            then(SUB, max, "a maximum's difference"),
            then(MUL, min, "a minimum's product"),
            then(MAX, min, "a minimum's maximum"),
            then(MIN, max, "a maximum's minimum"),
            then(ADD, V3::new(MAX3, T1, [A, B, C]), "a three-way maximum's sum"),
            then(ADD, V3::new(MIN3, T1, [A, B, C]), "a three-way minimum's sum"),
            then(MUL, V3::new(MED3, T1, [A, B, C]), "a median's product"),
            prog("a maximum's multiply-add", 3, &[max, V3::new(FMA, 5, [v(T1), C, A])]),
        ],
        &[],
        default_settings(),
        true,
    );
}

/// The exact lowering, the default float settings without `fast_fp`, and
/// with it.
fn default_settings() -> [(&'static str, Options); 3] {
    let [exact, (_, base), _] = settings();
    [exact, ("no fast_fp", Options { fast_fp: false, ..base }), ("base", base)]
}
