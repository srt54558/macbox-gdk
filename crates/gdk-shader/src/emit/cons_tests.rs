//! Conservative rasterization of mesh programs (`lower::cons`,
//! `Options::conservative`): what the lowering declares and emits.

use super::container::{self, SigElement};
use super::*;
use crate::native::{MeshIo, StageIo};

/// A one-wave (32-lane) triangle mesh program (as `tests::triangle_mesh`):
/// every lane exports primitive (0, 1, 2) and, as its vertex, a position.
fn mesh_input() -> (Vec<u8>, NativeProgram) {
    let words = [
        0xD765_0001u32, // v_mbcnt_lo_u32_b32 v1, -1, 0
        0x0001_00C1,
        0x3604_0281, // v_and_b32 v2, 1, v1
        0x3606_0282, // v_and_b32 v3, 2, v1
        0x7E04_0D02, // v_cvt_f32_u32 v2, v2
        0x7E06_0D03, // v_cvt_f32_u32 v3, v3
        0x1008_04F6, // v_mul_f32 v4, 4.0, v2
        0x0608_08F3, // v_add_f32 v4, -1.0, v4
        0x100A_06F4, // v_mul_f32 v5, 2.0, v3
        0x060A_0AF3, // v_add_f32 v5, -1.0, v5
        0x7E0C_02F0, // v_mov_b32 v6, 0.5
        0x7E0E_02F2, // v_mov_b32 v7, 1.0
        0x7E12_02FF, // v_mov_b32 v9, (0, 1, 2)
        1 << 10 | 2 << 20,
        0xF800_0941, // exp prim v9, off, off, off done
        0x0000_0009,
        0xF800_08CF, // exp pos0 v4, v5, v6, v7 done
        0x0706_0504,
        0xBF81_0000, // s_endpgm
    ];
    let native = NativeProgram {
        stage: HwStage::Ms,
        wave64: false,
        vgprs: 10,
        layout: vec![],
        used: vec![],
        io: StageIo::Ms(MeshIo {
            outputs: vec![],
            clip_cntl: 0,
            threads: 32,
            max_vertices: 32,
            max_primitives: 32,
            topology: 2,
            lds_bytes: 0,
        }),
        code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    };
    let position = SigElement {
        name: "SV_Position".into(),
        index: 0,
        kind: 3,
        comp: 9,
        interp: 0,
        row: Some(0),
        col: 0,
        cols: 4,
        usage: 0xF,
        half: false,
    };
    let osg1 = container::signature(&[position], false);
    (crate::dxbc::build(&[(FourCC::OSG1, &osg1)]), native)
}

/// [`mesh_input`] drawing a sliver a tenth of a pixel tall across a 64 by
/// 48 target, along the boundary between rows 23 and 24: corners (-0.9,
/// 0), (0.9, 0) and (-0.9, 0.1 / 24), where no pixel center is inside.
fn sliver_input() -> (Vec<u8>, NativeProgram) {
    let (bytes, mut native) = mesh_input();
    let words = [
        0xD765_0001u32, // v_mbcnt_lo_u32_b32 v1, -1, 0
        0x0001_00C1,
        0x3604_0281, // v_and_b32 v2, 1, v1
        0x3606_0282, // v_and_b32 v3, 2, v1
        0x7E04_0D02, // v_cvt_f32_u32 v2, v2
        0x7E06_0D03, // v_cvt_f32_u32 v3, v3
        0x1008_04FF, // v_mul_f32 v4, 1.8, v2
        1.8f32.to_bits(),
        0x0608_08FF, // v_add_f32 v4, -0.9, v4
        (-0.9f32).to_bits(),
        0x100A_06FF, // v_mul_f32 v5, 0.1 / 48, v3 (v3 is 0 or 2)
        (0.1f32 / 48.0).to_bits(),
        0x7E0C_02F0, // v_mov_b32 v6, 0.5
        0x7E0E_02F2, // v_mov_b32 v7, 1.0
        0x7E12_02FF, // v_mov_b32 v9, (0, 1, 2)
        1 << 10 | 2 << 20,
        0xF800_0941, // exp prim v9, off, off, off done
        0x0000_0009,
        0xF800_08CF, // exp pos0 v4, v5, v6, v7 done
        0x0706_0504,
        0xBF81_0000, // s_endpgm
    ];
    native.code = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    (bytes, native)
}

/// `MACBOX_CONS_DUMP=<dir>`: the sliver's pair, conservative and not, for
/// a GPU check by hand (the host's shader converter, then a Metal mesh
/// pipeline drawing one group).
#[test]
fn the_sliver_pair_translates() {
    let (bytes, native) = sliver_input();
    let (pb, pn) = pixel_input();
    let keep = keep_row(1);
    let ms = lower_with(&bytes, &native, cons(0, 1), Some(&keep));
    let ps = lower_with(&pb, &pn, cons(0, 1), Some(&keep));
    let off = lower_with(&bytes, &native, Options::default(), None);
    let half0 = lower_with(&bytes, &native, cons(0, 2), Some(&keep));
    let half1 = lower_with(&bytes, &native, cons(1, 2), Some(&keep));
    if let Ok(dir) = std::env::var("MACBOX_CONS_DUMP") {
        let all = [
            ("sliver-mesh-cons", &ms),
            ("sliver-pixel-cons", &ps),
            ("sliver-mesh-off", &off),
            ("sliver-mesh-cons-s0of2", &half0),
            ("sliver-mesh-cons-s1of2", &half1),
        ];
        for (name, s) in all {
            std::fs::write(format!("{dir}/{name}.dxil"), &s.dxil).unwrap();
        }
    }
}

/// A pixel program writing a constant color to target 0.
fn pixel_input() -> (Vec<u8>, NativeProgram) {
    let words = [
        0x7E00_02F2u32, // v_mov_b32 v0, 1.0
        0x7E02_02F0,    // v_mov_b32 v1, 0.5
        0x7E04_0280,    // v_mov_b32 v2, 0
        0x7E06_02F2,    // v_mov_b32 v3, 1.0
        0xF800_180F,    // exp mrt0 v0, v1, v2, v3 done vm
        0x0302_0100,
        0xBF81_0000, // s_endpgm
    ];
    let native = NativeProgram {
        stage: HwStage::Ps,
        wave64: false,
        vgprs: 4,
        layout: vec![],
        used: vec![],
        io: StageIo::Ps { inputs: vec![], input_addr: 0, db_shader_control: 0, patches: vec![] },
        code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    };
    let target = SigElement {
        name: "SV_Target".into(),
        index: 0,
        kind: 16,
        comp: 9,
        interp: 0,
        row: Some(0),
        col: 0,
        cols: 4,
        usage: 0xF,
        half: false,
    };
    let osg1 = container::signature(&[target], false);
    let isg1 = container::signature(&[], false);
    (crate::dxbc::build(&[(FourCC::ISG1, &isg1), (FourCC::OSG1, &osg1)]), native)
}

fn lower_with(bytes: &[u8], native: &NativeProgram, options: Options, keep: Option<&lower::KeptOutputs>) -> HostShader {
    let c = Container::parse(bytes).unwrap();
    let p = ir::build(&native.patched_code(), native.wave64, native.vgprs).unwrap();
    let st = structure::structure(&p).unwrap();
    let res = resource::track(&p, &native.layout, native.stage, Some(&st)).unwrap();
    let io = io::raise(&p, native).unwrap();
    let input = EmitInput { c: &c, native, p: &p, st: &st, io: &io, res: &res };
    let out = emit_pruned(&input, options, keep).unwrap();
    // `MACBOX_CONS_DUMP=<dir>`: the DXIL, for the host's shader converter.
    if let Ok(dir) = std::env::var("MACBOX_CONS_DUMP") {
        let stage = if native.stage == HwStage::Ms { "mesh" } else { "pixel" };
        let tag = options.conservative.map_or("off".to_string(), |c| format!("s{}of{}", c.slice, c.slices));
        let keep_tag = if keep.is_some() { "linked" } else { "alone" };
        let _ = std::fs::write(format!("{dir}/{stage}-{tag}-{keep_tag}.dxil"), &out.dxil);
    }
    out
}

fn cons(slice: u8, slices: u8) -> Options {
    Options { conservative: Some(ConsRaster { width: 64, height: 48, slice, slices, adaptive: false, depth_clip: false, thin: false, edge_on: 0, clamp: false }), ..Options::default() }
}

fn keep_row(row: u8) -> lower::KeptOutputs {
    let mut keep = lower::KeptOutputs::new();
    keep.insert((lower::CONS_ROW_KEY.to_string(), 0), row);
    keep
}

fn signature_of(dxil: &[u8], fourcc: FourCC) -> Vec<SigElement> {
    let c = Container::parse(dxil).unwrap();
    c.part(fourcc).map(|p| signature(p.data).unwrap()).unwrap_or_default()
}

/// A conservative mesh program draws each triangle with vertices of its
/// own (three per primitive, one slice of the group's primitives) and
/// passes the triangle's corners in two rows after its outputs.
#[test]
fn a_conservative_mesh_program_draws_each_triangle_alone() {
    let (bytes, native) = mesh_input();
    let keep = keep_row(1);
    for (slices, per) in [(1u8, 32u32), (2, 16)] {
        let ms = lower_with(&bytes, &native, cons(0, slices), Some(&keep));
        let o = mesh_outputs(&ms.dxil).expect("a mesh");
        assert_eq!((o.vertices, o.primitives), (3 * per, per), "{slices} slices");
        let outputs = signature_of(&ms.dxil, FourCC::OSG1);
        let corners: Vec<(u32, Option<u32>, u8)> =
            outputs.iter().filter(|e| e.name == "VCONS").map(|e| (e.index, e.row, e.cols)).collect();
        assert_eq!(corners, vec![(0, Some(1), 4), (1, Some(2), 3)]);
    }
}

/// Without a linked pair (no row in the kept outputs) or without the
/// option, the translation is what it was: no other shader changes.
#[test]
fn without_a_linked_pair_nothing_changes() {
    let (bytes, native) = mesh_input();
    let plain = lower_with(&bytes, &native, Options::default(), None);
    let asked = lower_with(&bytes, &native, cons(0, 1), None);
    assert_eq!(plain.dxil, asked.dxil);
    let kept = lower_with(&bytes, &native, Options::default(), Some(&keep_row(1)));
    let plain_kept = lower_with(&bytes, &native, Options::default(), Some(&lower::KeptOutputs::new()));
    assert_eq!(kept.dxil, plain_kept.dxil);
    let (bytes, native) = pixel_input();
    let plain = lower_with(&bytes, &native, Options::default(), None);
    let asked = lower_with(&bytes, &native, cons(0, 1), None);
    assert_eq!(plain.dxil, asked.dxil);
}

/// A slice that does not fit a Metal mesh is refused (the caller keeps
/// the pipeline as it is).
#[test]
fn a_slice_too_large_is_refused() {
    let (bytes, mut native) = mesh_input();
    if let StageIo::Ms(ms) = &mut native.io {
        ms.threads = 128;
        ms.max_vertices = 128;
        ms.max_primitives = 128;
    }
    let c = Container::parse(&bytes).unwrap();
    let p = ir::build(&native.patched_code(), native.wave64, native.vgprs).unwrap();
    let st = structure::structure(&p).unwrap();
    let res = resource::track(&p, &native.layout, native.stage, Some(&st)).unwrap();
    let io = io::raise(&p, &native).unwrap();
    let input = EmitInput { c: &c, native: &native, p: &p, st: &st, io: &io, res: &res };
    let keep = keep_row(1);
    let err = emit_pruned(&input, cons(0, 1), Some(&keep)).unwrap_err();
    assert!(err.to_string().contains("slice"), "{err}");
    assert_eq!(conservative_slices(128), 2);
    let ms = emit_pruned(&input, cons(1, 2), Some(&keep)).unwrap();
    let o = mesh_outputs(&ms.dxil).unwrap();
    assert_eq!((o.vertices, o.primitives), (192, 64));
}

/// The pixel shader of a conservative pair reads the triangle's corners,
/// without perspective, and may discard.
#[test]
fn a_conservative_pixel_shader_tests_its_square() {
    let (bytes, native) = pixel_input();
    let _ = lower::take_pixel_interps();
    let ps = lower_with(&bytes, &native, cons(0, 1), Some(&keep_row(1)));
    let inputs = signature_of(&ps.dxil, FourCC::ISG1);
    let corners: Vec<(u32, Option<u32>, u8)> =
        inputs.iter().filter(|e| e.name == "VCONS").map(|e| (e.index, e.row, e.cols)).collect();
    assert_eq!(corners, vec![(0, Some(1), 4), (1, Some(2), 3)]);
    let interps = lower::take_pixel_interps();
    assert!(interps.iter().any(|(n, i, m)| n == "VCONS" && *i == 0 && *m == 4), "{interps:?}");
}

/// A quad's triangle (0, 1, 2) in perspective (w 1 on the left, 4 on the
/// right) with `TEXCOORD0` = (x bit, y bit times 2, 0.5, 1) at row 1, and a
/// pixel shader writing its x and y (half) as red and green: a GPU check
/// that the grown triangle interpolates as the original
/// (`MACBOX_CONS_DUMP`, by hand).
#[test]
fn the_perspective_pair_translates() {
    let (_, mut native) = mesh_input();
    let words = [
        0xD765_0001u32, // v_mbcnt_lo_u32_b32 v1, -1, 0
        0x0001_00C1,
        0x3604_0281, // v_and_b32 v2, 1, v1
        0x3606_0282, // v_and_b32 v3, 2, v1
        0x7E04_0D02, // v_cvt_f32_u32 v2, v2
        0x7E06_0D03, // v_cvt_f32_u32 v3, v3
        0x1008_04FF, // v_mul_f32 v4, 1.6, v2
        1.6f32.to_bits(),
        0x0608_08FF, // v_add_f32 v4, -0.8, v4
        (-0.8f32).to_bits(),
        0x100A_06FF, // v_mul_f32 v5, 0.8, v3 (v3 is 0 or 2)
        0.8f32.to_bits(),
        0x060A_0AFF, // v_add_f32 v5, -0.8, v5
        (-0.8f32).to_bits(),
        0x1010_04FF, // v_mul_f32 v8, 3.0, v2
        3.0f32.to_bits(),
        0x0610_10F2, // v_add_f32 v8, 1.0, v8 (w: 1 or 4)
        0x1008_1104, // v_mul_f32 v4, v4, v8
        0x100A_1105, // v_mul_f32 v5, v5, v8
        0x100C_10F0, // v_mul_f32 v6, 0.5, v8
        0x7E0E_0308, // v_mov_b32 v7, v8
        0x7E14_02F0, // v_mov_b32 v10, 0.5
        0x7E16_02F2, // v_mov_b32 v11, 1.0
        0x7E12_02FF, // v_mov_b32 v9, (0, 1, 2)
        1 << 10 | 2 << 20,
        0xF800_0941, // exp prim v9, off, off, off done
        0x0000_0009,
        0xF800_020F, // exp param0 v2, v3, v10, v11
        0x0B0A_0302,
        0xF800_08CF, // exp pos0 v4, v5, v6, v7 done
        0x0706_0504,
        0xBF81_0000, // s_endpgm
    ];
    native.code = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    native.vgprs = 12;
    if let StageIo::Ms(ms) = &mut native.io {
        ms.outputs = vec![crate::native::VsOutput { usage: crate::native::Usage::Generic, row: 1, param: 0, fp16: false, pack2: false }];
    }
    let el = |name: &str, kind, row, usage| SigElement {
        name: name.into(),
        index: 0,
        kind,
        comp: 9,
        interp: 0,
        row: Some(row),
        col: 0,
        cols: 4,
        usage,
        half: false,
    };
    let osg1 = container::signature(&[el("SV_Position", 3, 0, 0xF), el("TEXCOORD", 0, 1, 0xF)], false);
    let mesh_bytes = crate::dxbc::build(&[(FourCC::OSG1, &osg1)]);
    let ps_words = [
        0xC808_0000u32, // v_interp_p1_f32 v2, v0, attr0.x
        0xC809_0001,    // v_interp_p2_f32 v2, v1, attr0.x
        0xC80C_0100,    // v_interp_p1_f32 v3, v0, attr0.y
        0xC80D_0101,    // v_interp_p2_f32 v3, v1, attr0.y
        0x1006_06F0,    // v_mul_f32 v3, 0.5, v3
        0x7E08_0280,    // v_mov_b32 v4, 0
        0x7E0A_02F2,    // v_mov_b32 v5, 1.0
        0xF800_180F,    // exp mrt0 v2, v3, v4, v5 done vm
        0x0504_0302,
        0xBF81_0000,
    ];
    let ps_native = NativeProgram {
        stage: HwStage::Ps,
        wave64: false,
        vgprs: 6,
        layout: vec![],
        used: vec![],
        io: StageIo::Ps {
            inputs: vec![crate::native::PsInput {
                usage: crate::native::Usage::Generic,
                row: 1,
                mask: 0b0011,
                attr: 0,
                flat: false,
                fp16: false,
                pack2: false,
                row2: 0,
            }],
            input_addr: 1 << 1,
            db_shader_control: 0,
            patches: vec![],
        },
        code: ps_words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    };
    let isg1 = container::signature(&[el("TEXCOORD", 0, 1, 0)], true);
    let ps_osg1 = container::signature(&[el("SV_Target", 16, 0, 0xF)], false);
    let ps_bytes = crate::dxbc::build(&[(FourCC::ISG1, &isg1), (FourCC::OSG1, &ps_osg1)]);
    // As `translate_linked` does: the pixel shader first, then the mesh
    // program with its interpolation modes.
    let mut keep = keep_row(2);
    keep.insert(("TEXCOORD".to_string(), 0), 0b0011);
    let _ = lower::take_pixel_interps();
    let ps = lower_with(&ps_bytes, &ps_native, cons(0, 1), Some(&keep));
    let interps = lower::take_pixel_interps();
    assert!(interps.iter().any(|(n, i, m)| n == "TEXCOORD" && *i == 0 && *m == 2), "{interps:?}");
    for (name, index, interp) in interps {
        keep.insert((format!("{}{name}", lower::CONS_INTERP_KEY), index), interp);
    }
    let ms = lower_with(&mesh_bytes, &native, cons(0, 1), Some(&keep));
    let mut plain_keep = lower::KeptOutputs::new();
    plain_keep.insert(("TEXCOORD".to_string(), 0), 0b0011);
    let ms_off = lower_with(&mesh_bytes, &native, Options::default(), Some(&plain_keep));
    let ps_off = lower_with(&ps_bytes, &ps_native, Options::default(), Some(&plain_keep));
    if let Ok(dir) = std::env::var("MACBOX_CONS_DUMP") {
        for (name, s) in [("persp-mesh-cons", &ms), ("persp-pixel-cons", &ps), ("persp-mesh-off", &ms_off), ("persp-pixel-off", &ps_off)] {
            std::fs::write(format!("{dir}/{name}.dxil"), &s.dxil).unwrap();
        }
    }
}

/// [`mesh_input`] drawing a far needle (a palm trunk's triangle) on a 1280
/// by 720 target: corners (134.72, 646.08) and (134.79, 646.08) at w 1472.6,
/// (149.71, 168.17) at w 1113.3. Blending the corners by their weights put
/// its grown points hundreds of pixels off, and the test kept pixels away
/// from it (`MACBOX_CONS_DUMP`: the pair, and
/// `far-needle.mask`, the pixels it touches, for a GPU check by hand).
#[test]
fn the_far_needle_pair_translates() {
    let (bytes, mut native) = mesh_input();
    // VOP2 with a literal first operand, or two registers.
    let lit = |op: u32, d: u32, s: u32, k: f32| [op << 25 | d << 17 | s << 9 | 0xFF, k.to_bits()];
    let reg = |op: u32, d: u32, a: u32, b: u32| op << 25 | d << 17 | b << 9 | (256 + a);
    let (mul, add) = (8, 3);
    let mut words = vec![
        0xD765_0001u32, // v_mbcnt_lo_u32_b32 v1, -1, 0
        0x0001_00C1,
        0x3604_0281, // v_and_b32 v2, 1, v1
        0x3606_0282, // v_and_b32 v3, 2, v1
        0x7E04_0D02, // v_cvt_f32_u32 v2, v2
        0x7E06_0D03, // v_cvt_f32_u32 v3, v3
    ];
    let (a, b, dx, w0, w1) = ([134.72072f32, 646.0829], [149.71236f32, 168.173], 0.07104561f32, 1472.6418f32, 1113.3004f32);
    words.extend(lit(mul, 4, 2, (b[0] - a[0]) / 640.0)); // x: a + (b - a) v2 + dx v3 / 2
    words.extend(lit(add, 4, 4, a[0] / 640.0 - 1.0));
    words.extend(lit(mul, 10, 3, dx * 0.5 / 640.0));
    words.push(reg(add, 4, 4, 10));
    words.extend(lit(mul, 5, 2, -(b[1] - a[1]) / 360.0)); // y: a + (b - a) v2
    words.extend(lit(add, 5, 5, 1.0 - a[1] / 360.0));
    words.extend(lit(mul, 8, 2, w1 - w0)); // w: w0 + (w1 - w0) v2
    words.extend(lit(add, 8, 8, w0));
    words.push(reg(mul, 4, 4, 8));
    words.push(reg(mul, 5, 5, 8));
    words.extend([
        0x100C_10F0, // v_mul_f32 v6, 0.5, v8
        0x7E0E_0308, // v_mov_b32 v7, v8
        0x7E12_02FF, // v_mov_b32 v9, (0, 1, 2)
        1 << 10 | 2 << 20,
        0xF800_0941, // exp prim v9, off, off, off done
        0x0000_0009,
        0xF800_08CF, // exp pos0 v4, v5, v6, v7 done
        0x0706_0504,
        0xBF81_0000, // s_endpgm
    ]);
    native.code = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    native.vgprs = 11;
    let (pb, pn) = pixel_input();
    let keep = keep_row(1);
    let hd = Options { conservative: Some(ConsRaster { width: 1280, height: 720, slice: 0, slices: 1, adaptive: false, depth_clip: false, thin: false, edge_on: 0, clamp: false }), ..Options::default() };
    let ms = lower_with(&bytes, &native, hd, Some(&keep));
    let ps = lower_with(&pb, &pn, hd, Some(&keep));
    let off = lower_with(&bytes, &native, Options::default(), None);
    // Every scene switch together (`MACBOX_CONSERVATIVE_ADAPTIVE`,
    // `_EDGE_ON`, `_CLAMP`, depth clipping): the clip z and w after the margins.
    let scene = Options {
        conservative: Some(ConsRaster { adaptive: true, thin: true, edge_on: 70, clamp: true, depth_clip: true, ..hd.conservative.unwrap() }),
        ..hd
    };
    let (sms, sps) = (lower_with(&bytes, &native, scene, Some(&keep)), lower_with(&pb, &pn, scene, Some(&keep)));
    let outs: Vec<(u32, u8)> = signature_of(&sms.dxil, FourCC::OSG1).iter().filter(|e| e.name == "VCONS").map(|e| (e.index, e.cols)).collect();
    assert_eq!(outs, vec![(0, 4), (1, 4), (2, 2)]);
    if let Ok(dir) = std::env::var("MACBOX_CONS_DUMP") {
        for (name, s) in [("far-needle-mesh-scene", &sms), ("far-needle-pixel-scene", &sps)] {
            std::fs::write(format!("{dir}/{name}.dxil"), &s.dxil).unwrap();
        }
        for (name, s) in [("far-needle-mesh-cons", &ms), ("far-needle-pixel-cons", &ps), ("far-needle-mesh-off", &off)] {
            std::fs::write(format!("{dir}/{name}.dxil"), &s.dxil).unwrap();
        }
        // The pixels whose square (half a pixel each way) the needle touches.
        let t = [a, b, [a[0] + dx, a[1]]].map(|p| p.map(f64::from));
        let mut mask = vec![0u8; 1280 * 720];
        for y in 0..720u32 {
            for x in 0..1280u32 {
                let c = [f64::from(x) + 0.5, f64::from(y) + 0.5];
                let mut out = false;
                for axis in 0..2 {
                    let lo = t.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min);
                    let hi = t.iter().map(|p| p[axis]).fold(f64::NEG_INFINITY, f64::max);
                    out |= c[axis] + 0.5 < lo || c[axis] - 0.5 > hi;
                }
                let area: f64 = (0..3).map(|k| t[k][0] * t[(k + 1) % 3][1] - t[(k + 1) % 3][0] * t[k][1]).sum();
                let inward = area.signum();
                for i in 0..3 {
                    let (p, q) = (t[i], t[(i + 1) % 3]);
                    let (a, b) = ((p[1] - q[1]) * inward, (q[0] - p[0]) * inward);
                    out |= a * (c[0] - p[0]) + b * (c[1] - p[1]) + (a.abs() + b.abs()) * 0.5 < 0.0;
                }
                mask[(y * 1280 + x) as usize] = u8::from(!out);
            }
        }
        std::fs::write(format!("{dir}/far-needle.mask"), mask).unwrap();
    }
}

/// [`mesh_input`] drawing a needle whose depth runs steeply across it (a
/// face nearly edge-on, w 1): corners (100.25, 600.5) and (1100.75, 120.25)
/// at depth 0.5, and (100.4, 600.5) at 0.8, on a 1280 by 720 target. Its
/// depth plane leaves 0..=1 a fraction of a pixel off it, so Metal clipping
/// the grown triangle drew little more than the needle itself
/// (`MACBOX_CONS_DUMP`: the pair as it was, without the depth test, and
/// with it, and `steep-needle.mask`, the pixels it touches, for a GPU check
/// by hand: the first drawn with depth clipped, the second clamped).
#[test]
fn the_steep_needle_pair_translates() {
    let (bytes, mut native) = mesh_input();
    let lit = |op: u32, d: u32, s: u32, k: f32| [op << 25 | d << 17 | s << 9 | 0xFF, k.to_bits()];
    let reg = |op: u32, d: u32, a: u32, b: u32| op << 25 | d << 17 | b << 9 | (256 + a);
    let (mul, add) = (8, 3);
    let (a, b, dx, z0, z2) = ([100.25f32, 600.5], [1100.75f32, 120.25], 0.15f32, 0.5f32, 0.8f32);
    let mut words = vec![
        0xD765_0001u32, // v_mbcnt_lo_u32_b32 v1, -1, 0
        0x0001_00C1,
        0x3604_0281, // v_and_b32 v2, 1, v1
        0x3606_0282, // v_and_b32 v3, 2, v1
        0x7E04_0D02, // v_cvt_f32_u32 v2, v2
        0x7E06_0D03, // v_cvt_f32_u32 v3, v3
    ];
    words.extend(lit(mul, 4, 2, (b[0] - a[0]) / 640.0)); // x: a + (b - a) v2 + dx v3 / 2
    words.extend(lit(add, 4, 4, a[0] / 640.0 - 1.0));
    words.extend(lit(mul, 10, 3, dx * 0.5 / 640.0));
    words.push(reg(add, 4, 4, 10));
    words.extend(lit(mul, 5, 2, -(b[1] - a[1]) / 360.0)); // y: a + (b - a) v2
    words.extend(lit(add, 5, 5, 1.0 - a[1] / 360.0));
    words.extend(lit(mul, 6, 3, (z2 - z0) * 0.5)); // z: z0 + (z2 - z0) v3 / 2
    words.extend(lit(add, 6, 6, z0));
    words.extend([
        0x7E0E_02F2, // v_mov_b32 v7, 1.0
        0x7E12_02FF, // v_mov_b32 v9, (0, 1, 2)
        1 << 10 | 2 << 20,
        0xF800_0941, // exp prim v9, off, off, off done
        0x0000_0009,
        0xF800_08CF, // exp pos0 v4, v5, v6, v7 done
        0x0706_0504,
        0xBF81_0000, // s_endpgm
    ]);
    native.code = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    native.vgprs = 11;
    let (pb, pn) = pixel_input();
    let keep = keep_row(1);
    let hd = |depth_clip| Options {
        conservative: Some(ConsRaster { width: 1280, height: 720, slice: 0, slices: 1, adaptive: false, depth_clip, thin: false, edge_on: 0, clamp: false }),
        ..Options::default()
    };
    let was = (lower_with(&bytes, &native, hd(false), Some(&keep)), lower_with(&pb, &pn, hd(false), Some(&keep)));
    let _ = lower::take_pixel_interps();
    let now_ps = lower_with(&pb, &pn, hd(true), Some(&keep));
    let interps = lower::take_pixel_interps();
    let now = (lower_with(&bytes, &native, hd(true), Some(&keep)), now_ps);
    // With the test, the vertices pass the clip z and w with perspective.
    let outputs = signature_of(&now.0.dxil, FourCC::OSG1);
    let corners: Vec<(u32, u8)> = outputs.iter().filter(|e| e.name == "VCONS").map(|e| (e.index, e.cols)).collect();
    assert_eq!(corners, vec![(0, 4), (1, 4), (2, 2)]);
    let inputs = signature_of(&now.1.dxil, FourCC::ISG1);
    let corners: Vec<(u32, u8)> = inputs.iter().filter(|e| e.name == "VCONS").map(|e| (e.index, e.cols)).collect();
    assert_eq!(corners, vec![(0, 4), (1, 4), (2, 2)]);
    assert!(interps.iter().any(|(n, i, m)| n == "VCONS" && *i == 2 && *m == 2), "{interps:?}");
    if let Ok(dir) = std::env::var("MACBOX_CONS_DUMP") {
        for (name, s) in [("steep-mesh-was", &was.0), ("steep-pixel-was", &was.1), ("steep-mesh-now", &now.0), ("steep-pixel-now", &now.1)] {
            std::fs::write(format!("{dir}/{name}.dxil"), &s.dxil).unwrap();
        }
        let t = [a, b, [a[0] + dx, a[1]]].map(|p| p.map(f64::from));
        let mut mask = vec![0u8; 1280 * 720];
        for y in 0..720u32 {
            for x in 0..1280u32 {
                let c = [f64::from(x) + 0.5, f64::from(y) + 0.5];
                let mut out = false;
                for axis in 0..2 {
                    let lo = t.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min);
                    let hi = t.iter().map(|p| p[axis]).fold(f64::NEG_INFINITY, f64::max);
                    out |= c[axis] + 0.5 < lo || c[axis] - 0.5 > hi;
                }
                let area: f64 = (0..3).map(|k| t[k][0] * t[(k + 1) % 3][1] - t[(k + 1) % 3][0] * t[k][1]).sum();
                let inward = area.signum();
                for i in 0..3 {
                    let (p, q) = (t[i], t[(i + 1) % 3]);
                    let (a, b) = ((p[1] - q[1]) * inward, (q[0] - p[0]) * inward);
                    out |= a * (c[0] - p[0]) + b * (c[1] - p[1]) + (a.abs() + b.abs()) * 0.5 < 0.0;
                }
                mask[(y * 1280 + x) as usize] = u8::from(!out);
            }
        }
        std::fs::write(format!("{dir}/steep-needle.mask"), mask).unwrap();
    }
}

/// A host vertex program writing its inputs (position, TEXCOORD0.xy) to
/// its outputs, as the vertex pipelines' translations come.
fn host_vertex() -> Vec<u8> {
    use super::bitcode::{Attr, Term};
    use super::shader::Shader;
    let el = |name: &str, kind, row, cols: u8| SigElement {
        name: name.into(),
        index: 0,
        kind,
        comp: 9,
        interp: 0,
        row: Some(row),
        col: 0,
        cols,
        usage: (1 << cols) - 1,
        half: false,
    };
    let mut s = Shader::new(false);
    let b = s.entry;
    let inputs = vec![el("POSITION", 0, 0, 4), el("TEXCOORD", 0, 1, 2)];
    let outputs = vec![el("SV_Position", 3, 0, 4), el("TEXCOORD", 0, 1, 2)];
    for (id, e) in outputs.iter().enumerate() {
        for col in 0..e.cols {
            let args = [s.m.i32(id as u32), s.m.i32(0), s.m.i8(col), s.m.undef(s.t.i32)];
            let v = s.op(b, "loadInput.f32", Attr::ReadNone, s.t.f32, 4, &args);
            let args = [s.m.i32(id as u32), s.m.i32(0), s.m.i8(col), v];
            s.op(b, "storeOutput.f32", Attr::NoUnwind, s.t.void, 5, &args);
        }
    }
    s.inputs = inputs;
    s.outputs = outputs;
    s.m.terminate(b, Term::Ret);
    s.finish()
}

/// A vertex pipeline drawn conservatively: the geometry shader takes the
/// vertex program's outputs and passes them on with the triangle's corners
/// after them, at the row the pixel shader reads them from; with depth
/// clipping, the clip z and w too (`MACBOX_CONS_DUMP`: the three, for the
/// host's shader converter).
#[test]
fn a_vertex_pipeline_gets_a_conservative_geometry_shader() {
    let vs = host_vertex();
    let (pb, pn) = pixel_input();
    for depth_clip in [false, true] {
        let cons = ConsRaster { width: 64, height: 48, slice: 0, slices: 1, adaptive: false, depth_clip, thin: false, edge_on: 0, clamp: false };
        let options = Options { conservative: Some(cons), ..Options::default() };
        let (ps, gs) = {
            let c = Container::parse(&pb).unwrap();
            let p = ir::build(&pn.patched_code(), pn.wave64, pn.vgprs).unwrap();
            let st = structure::structure(&p).unwrap();
            let res = resource::track(&p, &pn.layout, pn.stage, Some(&st)).unwrap();
            let io = io::raise(&p, &pn).unwrap();
            pixel_conservative(&vs, &EmitInput { c: &c, native: &pn, p: &p, st: &st, io: &io, res: &res }, options).unwrap()
        };
        // After the vertex program's two rows.
        let gs_in = signature_of(&gs, FourCC::ISG1);
        let gs_out = signature_of(&gs, FourCC::OSG1);
        assert_eq!(gs_in.len(), 2);
        let corners: Vec<(u32, Option<u32>, u8)> =
            gs_out.iter().filter(|e| e.name == "VCONS").map(|e| (e.index, e.row, e.cols)).collect();
        let want = if depth_clip {
            vec![(0, Some(2), 4), (1, Some(3), 4), (2, Some(4), 2)]
        } else {
            vec![(0, Some(2), 4), (1, Some(3), 3)]
        };
        assert_eq!(corners, want);
        let ps_in: Vec<(u32, Option<u32>, u8)> =
            signature_of(&ps.dxil, FourCC::ISG1).iter().filter(|e| e.name == "VCONS").map(|e| (e.index, e.row, e.cols)).collect();
        assert_eq!(ps_in, want);
        #[cfg(windows)]
        if let Ok(mut v) = super::validator::Validator::load(super::validator::Validator::default_path().as_deref()) {
            for c in [&vs, &gs, &ps.dxil] {
                v.validate(&mut c.clone()).unwrap();
            }
        }
        if let Ok(dir) = std::env::var("MACBOX_CONS_DUMP") {
            let tag = if depth_clip { "clip" } else { "noclip" };
            for (name, bytes) in [("vs", &vs), ("gs", &gs), ("ps", &ps.dxil)] {
                std::fs::write(format!("{dir}/vertex-{tag}-{name}.dxil"), bytes).unwrap();
            }
        }
    }
}
