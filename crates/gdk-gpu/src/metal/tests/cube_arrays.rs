//! A cube array sampled by a translated console program on Metal, through the
//! direct MSL and through the converter.

use super::{Duration, Memory, Stream, TextureArgs, bridge};
use crate::metal::bridge::{Call, RegionArgs};
use gdk_shader::emit::root::{Visibility, with_root_signature};
use gdk_shader::emit::{self, Options};
use gdk_shader::native::{ComputeIo, StageIo};
use gdk_shader::{Container, HwStage, NativeProgram, ResourceType, RootParam, RootType, UsedResource};

/// User data: s0 a table with the cube array, s1 a table with a direction and
/// a cube a lane, s2 a table with the output. Samples as a console compiler
/// writes it, the third coordinate the face plus 8 times the cube, and stores
/// red to dword `lane`.
const CODE: &[u32] = &[
    0xBE84_0300, // s_mov_b32 s4, s0
    0xBE85_0380, // s_mov_b32 s5, 0
    0xF40C_0202,
    0xFA00_0000, // s_load_dwordx8 s[8:15], s[4:5], 0x0
    0xBE86_0301, // s_mov_b32 s6, s1
    0xBE87_0380, // s_mov_b32 s7, 0
    0xF408_0503,
    0xFA00_0000, // s_load_dwordx4 s[20:23], s[6:7], 0x0
    0xBE90_0302, // s_mov_b32 s16, s2
    0xBE91_0380, // s_mov_b32 s17, 0
    0xF408_0608,
    0xFA00_0000, // s_load_dwordx4 s[24:27], s[16:17], 0x0
    0xBE9C_0380, // s_mov_b32 s28, 0
    0xBE9D_0380, // s_mov_b32 s29, 0
    0xBE9E_0380, // s_mov_b32 s30, 0
    0xBE9F_0380, // s_mov_b32 s31, 0
    0x3414_0084, // v_lshlrev_b32_e32 v10, 4, v0
    0x3416_0082, // v_lshlrev_b32_e32 v11, 2, v0
    0xBF8C_C07F, // s_waitcnt lgkmcnt(0)
    0xE038_1000,
    0x8005_000A, // buffer_load_dwordx4 v[0:3], v10, s[20:23], 0 offen
    0xBF8C_3F70, // s_waitcnt vmcnt(0)
    0xD544_0004,
    0x040A_0300, // v_cubeid_f32 v4, v0, v1, v2
    0xD545_0005,
    0x040A_0300, // v_cubesc_f32 v5, v0, v1, v2
    0xD546_0006,
    0x040A_0300, // v_cubetc_f32 v6, v0, v1, v2
    0xD547_0007,
    0x040A_0300, // v_cubema_f32 v7, v0, v1, v2
    0xD5AA_0107,
    0x0201_0107, // v_rcp_f32_e64 v7, |v7|
    0xD541_0005,
    0x03FE_0F05,
    0x3FC0_0000, // v_mad_f32 v5, v5, v7, 0x3fc00000
    0xD541_0006,
    0x03FE_0F06,
    0x3FC0_0000, // v_mad_f32 v6, v6, v7, 0x3fc00000
    0xD541_0007,
    0x0411_FF03,
    0x4100_0000, // v_mad_f32 v7, v3, 0x41000000, v4
    0xF09C_0118,
    0x00E2_0805, // image_sample_lz v8, v[5:7], s[8:15], s[28:31] dmask:0x1 dim:SQ_RSRC_IMG_CUBE
    0xBF8C_3F70, // s_waitcnt vmcnt(0)
    0xE070_1000,
    0x8006_080B, // buffer_store_dword v8, v11, s[24:27], 0 offen
    0xBF81_0000, // s_endpgm
];

const LANES: u32 = 12;
const RGBA32_FLOAT: u64 = 125;
const CUBE_ARRAY: u64 = 6;

#[repr(C)]
struct Entry {
    gpu: u64,
    view: u64,
    metadata: u64,
}

#[test]
fn a_translated_program_samples_every_cube_of_an_array() {
    let name = "a_translated_program_samples_every_cube_of_an_array";
    let Some(m) = bridge(name) else { return };
    let mut empty = b"DXBC".to_vec();
    empty.extend([0u8; 16]);
    empty.extend([1u32, 32, 0].iter().flat_map(|w| w.to_le_bytes()));
    let container = Container::parse(&empty).expect("an empty container");
    let param = |slot| RootParam {
        root: RootType::Table,
        table_offset_dwords: 0,
        sgprs: 1,
        base_register: 0,
        user_data: slot,
        slot,
    };
    let used = |kind, dwords, slot| UsedResource {
        kind,
        root: RootType::Table,
        table_offset_dwords: 0,
        lower_bound: 0,
        stride: 0,
        dwords,
        user_data: slot,
        slot,
    };
    let native = NativeProgram {
        stage: HwStage::Cs,
        wave64: false,
        vgprs: 16,
        layout: (0..3).map(param).collect(),
        used: vec![used(ResourceType::Srv, 8, 0), used(ResourceType::Srv, 4, 1), used(ResourceType::Uav, 4, 2)],
        io: StageIo::Cs(ComputeIo { rsrc2: 3 << 1, threads: [LANES, 1, 1] }),
        code: CODE.iter().flat_map(|w| w.to_le_bytes()).collect(),
    };
    let ir = gdk_shader::ir::build(&native.code, false, 16).expect("ir");
    let st = gdk_shader::structure::structure(&ir).expect("structure");
    let res = gdk_shader::resource::track(&ir, &native.layout, HwStage::Cs, Some(&st)).expect("resources");
    let io = gdk_shader::io::raise(&ir, &native).expect("io");
    let options = Options { host_wave32: true, narrow_waves: true, direct_msl: true, ..Default::default() };
    let sh = emit::emit_with(&container, &native, &ir, &st, &io, &res, options).expect("emit");
    let (msl, threads) = sh.msl.as_ref().expect("direct MSL");
    let built = crate::pipeline::layout::layout(&[(&sh, Visibility::All)], true, true);
    let signed = with_root_signature(&sh.dxil, &built.root.serialize()).expect("a root signature");
    let mut pipelines = vec![("MSL", m.compute_pipeline_msl(msl, threads.map(u64::from)).expect("an MSL pipeline"))];
    match m.compute_pipeline(&signed, false) {
        Ok(p) => pipelines.push(("converter", p)),
        Err(e) if e.contains("MACBOX_MSC_LIB") => println!("{name}: no converter: {e}"),
        Err(e) => panic!("pipeline: {e}"),
    }

    // Two cubes of one texel a face: layer `l` holds `l + 1`.
    let texture = m
        .texture(TextureArgs {
            kind: CUBE_ARRAY,
            format: RGBA32_FLOAT,
            width: 1,
            height: 1,
            layers: 2,
            usage: 1,
            ..Default::default()
        })
        .expect("a cube array");
    for layer in 0..12u32 {
        let texel = [(layer + 1) as f32; 4];
        let mut a = RegionArgs {
            texture: texture.handle,
            write: 1,
            slice: u64::from(layer),
            width: 1,
            height: 1,
            depth: 1,
            memory: texel.as_ptr() as u64,
            row_bytes: 16,
            image_bytes: 16,
            ..Default::default()
        };
        // SAFETY: the entry's struct; `texel` holds the region.
        unsafe { m.bridge.call(Call::Region, &mut a) };
        assert_eq!(a.ok, 1, "layer {layer}");
    }

    let (heap, samplers, data) = (Memory::new(1 << 16), Memory::new(1 << 16), Memory::new(1 << 16));
    let (wh, ws, wd) = (
        m.wrap(heap.at, heap.len).unwrap(),
        m.wrap(samplers.at, samplers.len).unwrap(),
        m.wrap(data.at, data.len).unwrap(),
    );
    const OUT: usize = 0x1000;
    // SAFETY: the heap holds well over 3 entries.
    unsafe {
        let views = heap.at.cast::<Entry>();
        views.write(Entry { gpu: 0, view: texture.resource_id, metadata: 0 });
        views.add(1).write(Entry { gpu: wd.gpu, view: 0, metadata: u64::from(LANES) * 16 });
        views.add(2).write(Entry { gpu: wd.gpu + OUT as u64, view: 0, metadata: u64::from(LANES) * 4 });
    }
    let words = data.words();
    for n in 0..LANES as usize {
        let mut lane = [0.25f32, 0.25, 0.25, (n / 6) as f32];
        lane[n % 6 / 2] = if n % 2 == 0 { 1.0 } else { -1.0 };
        words[4 * n..4 * n + 4].copy_from_slice(&lane.map(f32::to_bits));
    }
    // User data (heap index `slot`, 32 bytes an entry), then the static
    // samplers' table.
    let mut ud = vec![0u32; sh.user_data_dwords() as usize];
    for u in &sh.user_data {
        ud[u.index as usize] = 32 * u32::from(u.slot);
    }
    let mut arguments: Vec<u8> = ud.iter().flat_map(|w| w.to_le_bytes()).collect();
    arguments.resize(arguments.len().next_multiple_of(8), 0);
    let table = crate::descriptor::metal::static_sampler_table(&built.root.samplers).expect("a sampler table");
    arguments.extend(table.to_le_bytes());

    let want: Vec<f32> = (1..=LANES).map(|l| l as f32).collect();
    let errors = m.errors();
    for (path, p) in &pipelines {
        words[OUT / 4..OUT / 4 + LANES as usize].fill(0);
        let mut s = Stream::default();
        s.dispatch(p.handle, p.threads, (wh.handle, ws.handle), &arguments, [1, 1, 1]);
        let serial = m.submit(&mut s).expect("submit");
        assert!(m.wait(serial, Duration::from_secs(5)) >= serial, "{path}: the GPU did not finish");
        let got: Vec<f32> = words[OUT / 4..OUT / 4 + LANES as usize].iter().map(|&w| f32::from_bits(w)).collect();
        assert_eq!(got, want, "{path}");
    }
    assert_eq!(m.errors(), errors);
    for h in [wh.handle, ws.handle, wd.handle, texture.handle].into_iter().chain(pipelines.iter().map(|p| p.1.handle)) {
        m.release(h);
    }
}
