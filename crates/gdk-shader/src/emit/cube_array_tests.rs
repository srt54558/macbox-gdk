//! Samples of a cube array. The console's third address is the face plus 8
//! times the cube, and a cube array has the dimension of a cube or of a 2D
//! array in the code, so only that sum tells it from either. Synthetic GFX10
//! programs lowered to DXIL and run on the host GPU and WARP.

use super::host::{Dispatch, Host, Root, View};
use super::{HostShader, StaticSampler, lower};
use crate::native::{
    ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource,
};
use crate::{io, ir, resource, structure};

/// User data: s0 a table with the texture, s1 a table with a raw buffer of a
/// direction and a cube a lane, s2 a table with a raw UAV. The face
/// coordinates as the ISA has them: v4 the face, v5 and v6 `s` and `t` in
/// [1, 2], v3 the cube, all as floats.
const SETUP: &[u32] = &[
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
];

/// Samples the cube at v5, v6, v7 and stores red to dword `lane`.
const CUBE_SAMPLE: &[u32] = &[
    0xF09C_0118,
    0x00E2_0805, // image_sample_lz v8, v[5:7], s[8:15], s[28:31] dmask:0x1 dim:SQ_RSRC_IMG_CUBE
    0xBF8C_3F70, // s_waitcnt vmcnt(0)
    0xE070_1000,
    0x8006_080B, // buffer_store_dword v8, v11, s[24:27], 0 offen
    0xBF81_0000, // s_endpgm
];

const PLAIN: &[u32] = &[
    0x7E0E_0304, // v_mov_b32_e32 v7, v4
];

const MAD: &[u32] = &[
    0xD541_0007,
    0x0411_FF03,
    0x4100_0000, // v_mad_f32 v7, v3, 0x41000000, v4
];

const FMA_SCALAR: &[u32] = &[
    0xBE92_03FF,
    0x4100_0000, // s_mov_b32 s18, 0x41000000
    0xD54B_0007,
    0x0412_0612, // v_fma_f32 v7, s18, v3, v4
];

const FMAMK: &[u32] = &[
    0x580E_0903,
    0x4100_0000, // v_fmamk_f32 v7, v3, 0x41000000, v4
];

const FMAC: &[u32] = &[
    0x5608_06FF,
    0x4100_0000, // v_fmac_f32_e32 v4, 0x41000000, v3
    0x7E0E_0304, // v_mov_b32_e32 v7, v4
];

const MUL_ADD: &[u32] = &[
    0x7E12_4703, // v_rndne_f32_e32 v9, v3
    0x1012_12FF,
    0x4100_0000, // v_mul_f32_e32 v9, 0x41000000, v9
    0x060E_1304, // v_add_f32_e32 v7, v4, v9
];

const BY_SIX: &[u32] = &[
    0xD541_0007,
    0x0411_FF03,
    0x40C0_0000, // v_mad_f32 v7, v3, 0x40c00000, v4
];

/// The same sample with the dimension of a 2D array.
fn array_sample() -> Vec<u32> {
    let mut words = CUBE_SAMPLE.to_vec();
    words[0] = words[0] & !0x38 | 5 << 3;
    words
}

const LANES: u32 = 24;
const CUBES: u32 = 2;

/// Lane `n`: the major axis and its sign from `n % 6` (the face), the two
/// others at texel centres of a face of 2x2, and the cube.
fn lane(n: u32) -> ([f32; 3], u32) {
    let (face, cube) = (n % 6, n / 6 % CUBES);
    let major = if face % 2 == 0 { 2.0 } else { -2.0 };
    let (a, b) = (if n / 12 == 0 { 1.0 } else { -1.0 }, if n % 5 < 2 { 1.0 } else { -1.0 });
    let dir = match face / 2 {
        0 => [major, a, b],
        1 => [a, major, b],
        _ => [a, b, major],
    };
    (dir, cube)
}

/// The texel of its face `lane(n)` points at (D3D's cube faces, as the ISA's
/// `v_cubesc` and `v_cubetc`).
fn texel(n: u32) -> u32 {
    let [x, y, z] = lane(n).0;
    let (s, t) = match n % 6 {
        0 => (-z, -y),
        1 => (z, -y),
        2 => (x, z),
        3 => (x, -z),
        4 => (x, -y),
        _ => (-x, -y),
    };
    u32::from(s > 0.0) + 2 * u32::from(t > 0.0)
}

fn build(coordinate: &[u32], sample: &[u32]) -> HostShader {
    let param = |slot| RootParam {
        root: RootType::Table,
        table_offset_dwords: 0,
        sgprs: 1,
        base_register: 0,
        user_data: slot,
        slot,
    };
    let entry = |kind, dwords, slot| UsedResource {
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
        used: vec![
            entry(ResourceType::Srv, 8, 0),
            entry(ResourceType::Srv, 4, 1),
            entry(ResourceType::Uav, 4, 2),
        ],
        io: StageIo::Cs(ComputeIo {
            rsrc2: 3 << 1,
            threads: [LANES, 1, 1],
        }),
        code: [SETUP, coordinate, sample]
            .concat()
            .iter()
            .flat_map(|w| w.to_le_bytes())
            .collect(),
    };
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let st = structure::structure(&p).expect("structure");
    let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("track");
    let io = io::raise(&p, &native).expect("io::raise");
    let lowered =
        lower::lower(&lower::Parts::for_test(&native, &p, &st, &io, &res)).expect("lower");
    HostShader {
        static_samplers: lowered
            .samplers
            .iter()
            .map(|&w| StaticSampler::from_words(w))
            .collect(),
        ..crate::emit::test_host_shader(lowered, HwStage::Cs)
    }
}

/// What each lane sampled of `texture`, per device there is.
fn run(shader: &HostShader, texture: View) -> Vec<Vec<f32>> {
    let lanes: Vec<u32> = (0..LANES)
        .flat_map(|n| {
            let ([x, y, z], cube) = lane(n);
            [x, y, z, cube as f32].map(f32::to_bits)
        })
        .collect();
    let views = [
        texture,
        View::Buffer {
            data: &lanes,
            stride: super::host::Stride::Raw,
        },
        View::RawUav(LANES),
    ];
    let _one = super::valu_tests::ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut results = Vec::new();
    for warp in [false, true] {
        let Ok(host) = Host::new(warp) else { continue };
        let (root, pso) = host.compute_pipeline(shader).expect("a pipeline");
        let mut ud = vec![0u32; shader.user_data_dwords().max(1) as usize];
        for u in &shader.user_data {
            // Heap index `slot`, 32 bytes an entry.
            ud[u.index as usize] = 32 * u32::from(u.slot);
        }
        let words = host
            .dispatch(
                &root,
                &pso,
                &Dispatch {
                    roots: vec![(0, Root::Constants(ud))],
                    views: &views,
                    samplers: &[],
                    groups: [1, 1, 1],
                },
            )
            .expect("a dispatch");
        results.push(words[0].iter().map(|&w| f32::from_bits(w)).collect());
    }
    assert!(!results.is_empty(), "neither hardware nor WARP SM 6.6 device available");
    results
}

/// Texel `t` of layer `l` holds `10 l + t`.
fn texels() -> Vec<[f32; 4]> {
    (0..6 * CUBES * 4)
        .map(|i| [(i / 4 * 10 + i % 4) as f32; 4])
        .collect()
}

fn want(cubes: bool) -> Vec<f32> {
    (0..LANES)
        .map(|n| {
            let layer = n % 6 + if cubes { 6 * lane(n).1 } else { 0 };
            (10 * layer + texel(n)) as f32
        })
        .collect()
}

#[test]
fn a_cube_array_samples_the_cube_named() {
    let texels = texels();
    let mut wrong = Vec::new();
    for (name, coordinate) in [
        ("mad", MAD),
        ("fma with a scalar", FMA_SCALAR),
        ("fmamk", FMAMK),
        ("fmac", FMAC),
        ("mul and add", MUL_ADD),
    ] {
        for (dim, sample) in [("cube", CUBE_SAMPLE.to_vec()), ("2D array", array_sample())] {
            for got in run(&build(coordinate, &sample), View::CubeArray(2, CUBES, &texels)) {
                if got != want(true) {
                    wrong.push(format!("{name}, {dim}: {got:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "want {:?}\n{}", want(true), wrong.join("\n"));
}

#[test]
fn a_cube_and_a_2d_array_of_faces_stay_what_they_are() {
    let texels = texels();
    for got in run(&build(PLAIN, CUBE_SAMPLE), View::Cube(2, &texels[..24])) {
        assert_eq!(got, want(false), "a cube");
    }
    // Faces of a 2D array, six a cube: the sampler wraps [1, 2] to [0, 1].
    for got in run(&build(BY_SIX, &array_sample()), View::Array(2, 6 * CUBES, &texels)) {
        assert_eq!(got, want(true), "a 2D array");
    }
}
