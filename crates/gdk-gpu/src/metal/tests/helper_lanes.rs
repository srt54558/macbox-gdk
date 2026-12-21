//! Helper lanes of a translated pixel program in a loop that serves each
//! distinct value of the wave once.

use super::*;
use gdk_shader::emit::root::{Visibility, with_root_signature};
use gdk_shader::emit::{Options, emit_with};
use gdk_shader::native::StageIo;
use gdk_shader::{Container, HwStage, NativeProgram};

const VERTEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/metal-draw-small-vs.dxil"));
const SIZE: u64 = 256;
const TRIANGLES: u64 = 64 * 64;

const fn vop1(op: u32, vdst: u32, src0: u32) -> u32 {
    0x7E00_0000 | vdst << 17 | op << 9 | src0
}

const fn vop2(op: u32, vdst: u32, src0: u32, vsrc1: u32) -> u32 {
    op << 25 | vdst << 17 | vsrc1 << 9 | src0
}

const fn vop3(op: u32, vdst: u32, src: [u32; 3]) -> [u32; 2] {
    [0xD400_0000 | op << 16 | vdst, src[0] | src[1] << 9 | src[2] << 18]
}

const fn v(n: u32) -> u32 {
    256 + n
}

/// Red: the pass of `loop { if WaveActiveMin(x) == x { break } }` in which the
/// pixel or its neighbour in the quad left, whichever is later, `x` being the
/// column modulo 16.
fn program() -> Vec<u32> {
    const EXEC: u32 = 126;
    const VCC: u32 = 106;
    const MINUS_ONE: u32 = 0xC1;
    const MIN_U32: u32 = 0x13;
    let mut w = vec![
        0xBE9E_047E,             // s_mov_b64 s[30:31], exec
        0xBEFE_0A7E,             // s_wqm_b64 exec, exec
        vop1(0x07, 1, v(0)),     // v_cvt_u32_f32 v1, v0
        vop2(0x1B, 1, 128 + 15, 1), // v_and_b32 v1, 15, v1
        vop1(0x01, 6, 128),      // v_mov_b32 v6, 0
    ];
    let head = w.len();
    w.extend([
        0xBEAC_047E, // s_mov_b64 s[44:45], exec
        0xBE80_25C1, // s_or_saveexec_b64 s[0:1], -1
        0x8782_002C, // s_and_b64 s[2:3], s[44:45], s[0:1]
    ]);
    w.extend(vop3(0x101, 5, [MINUS_ONE, v(1), 2])); // v_cndmask_b32 v5, -1, v1, s[2:3]
    for lanes in [
        [1, 0, 3, 2, 5, 4, 7, 6],
        [2, 2, 0, 0, 6, 6, 4, 4],
        [4, 4, 4, 4, 0, 0, 0, 0],
    ] {
        let dpp8 = lanes.iter().enumerate().fold(0u32, |a, (i, &l)| a | l << (3 * i));
        w.extend([vop2(MIN_U32, 5, 0xE9, 5), dpp8 << 8 | 5]);
    }
    w.extend([vop2(MIN_U32, 5, 0xFA, 5), 0xFF08_0000 | 0x140 << 8 | 5]); // row_share:0
    w.extend(vop3(0x378, 8, [v(5), 128, 128])); // v_permlanex16_b32 v8, v5, 0, 0
    w.push(vop2(MIN_U32, 5, v(8), 5));
    w.extend(vop3(0x360, 2, [v(5), 128 + 32, 0])); // v_readlane_b32 s2, v5, 32
    w.push(vop2(MIN_U32, 5, 2, 5));
    w.extend(vop3(0x360, 2, [v(5), 128, 0])); // v_readlane_b32 s2, v5, 0
    w.extend([
        0xBEFE_0400,                   // s_mov_b64 exec, s[0:1]
        vop2(0x25, 6, 129, 6),         // v_add_nc_u32 v6, 1, v6
        0x7C00_0000 | 0xC2 << 17 | 1 << 9 | 2, // v_cmp_eq_u32 vcc, s2, v1
        0x8000_0000 | 0x15 << 23 | EXEC << 16 | VCC << 8 | EXEC, // s_andn2_b64 exec, exec, vcc
    ]);
    let back = head as i32 - (w.len() as i32 + 1);
    w.extend([
        0xBF89_0000 | u32::from(back as u16), // s_cbranch_execnz head
        0xBEFE_041E,                          // s_mov_b64 exec, s[30:31]
        0xBEFE_0A7E,                          // s_wqm_b64 exec, exec
        vop1(0x01, 9, 0xFA),
        0xFF00_0000 | 0xB1 << 8 | 6, // v_mov_b32_dpp v9, v6 quad_perm:[1,0,3,2]
        vop2(0x14, 6, v(9), 6),      // v_max_u32 v6, v9, v6
        0xBEFE_041E,                 // s_mov_b64 exec, s[30:31]
        vop1(0x06, 0, v(6)),                  // v_cvt_f32_u32 v0, v6
        0xF800_180F,
        0x0000_0000, // exp mrt0 v0, v0, v0, v0 done vm
        0xBF81_0000, // s_endpgm
    ]);
    w
}

/// A quad only partly covered leaves helper lanes whose value no covered lane
/// has. They leave the loop with the others, not at its limit of 2^14 passes.
#[test]
fn helper_lanes_leave_a_loop_over_the_waves_values() {
    let name = "helper_lanes_leave_a_loop_over_the_waves_values";
    let Some(m) = bridge(name) else { return };
    let native = NativeProgram {
        stage: HwStage::Ps,
        wave64: true,
        vgprs: 16,
        layout: vec![],
        used: vec![],
        // POS_X_FLOAT, in v0.
        io: StageIo::Ps { inputs: vec![], input_addr: 1 << 8, db_shader_control: 0, patches: vec![] },
        code: program().iter().flat_map(|w| w.to_le_bytes()).collect(),
    };
    // A container of an input signature (SV_Position) and an output one
    // (SV_Target0). An element: stream, name offset, index, system value,
    // component type, register, mask, precision.
    let signature = |tag: &[u8; 4], name: &[u8; 12], system_value: u32, mask: u32| {
        let mut part = tag.to_vec();
        part.extend([52u32, 1, 8, 0, 40, 0, system_value, 3, 0, mask, 0].iter().flat_map(|w| w.to_le_bytes()));
        part.extend_from_slice(name);
        part
    };
    let input = signature(b"ISG1", b"SV_Position\0", 1, 0x010F);
    let output = signature(b"OSG1", b"SV_Target\0\0\0", 64, 0xF);
    let (first, second) = (40, 40 + input.len() as u32);
    let mut container = b"DXBC".to_vec();
    container.extend_from_slice(&[0; 16]);
    container.extend([1, second + output.len() as u32, 2, first, second].iter().flat_map(|w| w.to_le_bytes()));
    container.extend(input);
    container.extend(output);
    let container = Container::parse(&container).expect("container");
    let ir = gdk_shader::ir::build(&native.code, native.wave64, native.vgprs).expect("ir");
    let st = gdk_shader::structure::structure(&ir).expect("structure");
    let res = gdk_shader::resource::track(&ir, &native.layout, native.stage, Some(&st)).expect("resources");
    let io = gdk_shader::io::raise(&ir, &native).expect("io");
    let options = Options { host_wave32: true, narrow_waves: true, ..Default::default() };
    let shader = emit_with(&container, &native, &ir, &st, &io, &res, options).expect("translation");
    let built = crate::pipeline::layout::layout(&[(&shader, Visibility::Pixel)], true, true);
    let root = built.root.serialize();
    let pixel = with_root_signature(&shader.dxil, &root).expect("root signature");
    let vertex = with_root_signature(VERTEX, &root).expect("root signature");
    let format = format::mtl::R32_FLOAT;
    let mut targets = RenderTargets { samples: 1, topology: 3, ..Default::default() };
    targets.colors[0] = format;
    targets.blend[0] = blend_word(false, [1, 0, 0], [1, 0, 0], 15);
    let pipeline = match m.render_pipeline(crate::metal::Program::Vertex(&vertex), Some(&pixel), &targets, &[]) {
        Ok(p) => p,
        Err(e) if e.contains("MACBOX_MSC_LIB") => return println!("SKIPPED {name}: {e}"),
        Err(e) => panic!("pipeline: {e}"),
    };
    let texture = m
        .texture(TextureArgs { kind: 2, format, width: SIZE, height: SIZE, usage: 1 | 4, storage: 0, ..Default::default() })
        .expect("target");
    let errors = m.errors();
    let mut fastest = Duration::MAX;
    for _ in 0..5 {
        let mut s = Stream::default();
        let attachment = stream::Attachment { texture: texture.handle, load: 2, ..Default::default() };
        s.pass(&[(attachment, [0.0; 4])], None, None, (SIZE as u32, SIZE as u32), 1, 1);
        s.render_pipeline(pipeline.handle, 0);
        s.raster(0, 0, 0, [0.0; 3], 0);
        s.viewports(&[[0.0, 0.0, SIZE as f32, SIZE as f32, 0.0, 1.0]]);
        s.scissors(&[[0, 0, SIZE as u32, SIZE as u32]]);
        s.draw(3, 0, 3 * TRIANGLES as u32, 1, 0);
        s.end_pass();
        let start = Instant::now();
        let serial = m.submit(&mut s).expect("submit");
        assert!(m.wait(serial, Duration::from_secs(20)) >= serial, "the GPU did not finish");
        fastest = fastest.min(start.elapsed());
    }
    assert_eq!(m.errors(), errors, "GPU errors");
    let mut pixels = vec![0f32; (SIZE * SIZE) as usize];
    m.texture_region(texture.handle, false, (SIZE as u32, SIZE as u32), pixels.as_mut_ptr().cast(), 4 * SIZE as usize);
    let covered = pixels.iter().filter(|p| **p != 0.0).count();
    println!("{covered} pixels covered, {:.2} ms", fastest.as_secs_f64() * 1e3);
    assert!(covered as u64 >= TRIANGLES, "{covered} pixels");
    let most = pixels.iter().copied().fold(0.0, f32::max);
    assert!(most <= 16.0, "a pixel left after {most} passes for 16 values");
    m.release(texture.handle);
    m.release(pipeline.handle);
}
