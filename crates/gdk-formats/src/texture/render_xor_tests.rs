use super::*;

const CONFIGS: [RenderPipeConfig; 2] = [RenderPipeConfig::Pipes8Packers4, RenderPipeConfig::Pipes32Packers8];

fn target(width: u32, height: u32, slices: u32, mips: u32, element_bytes: u32) -> Desc {
    Desc {
        dimension: Dimension::Tex2d,
        width,
        height,
        depth: slices,
        mips,
        element_bytes,
        block: 1,
        samples: 1,
        swizzle: Swizzle::SW_64KB_R_X,
    }
}

fn configured(desc: &Desc, config: RenderPipeConfig) -> Layout {
    let mut layout = Layout::new(desc).unwrap();
    layout.configure_render_xor(config);
    layout
}

/// FNV-1a digests of every element's byte offset (little-endian `u32`, by
/// slice, row, column) of a 300x200 array of three, computed apart from this
/// code from the rows of addrlib's `GFX10_SW_64K_R_X_1xaa_RBPLUS_PATINFO`.
/// The width passes 256, so the coordinate bits above a block take part.
#[test]
fn elements_of_every_size_lie_where_addrlib_puts_them() {
    let golden: [[u64; 5]; 2] = [
        [
            0x3c04_881e_f910_1185,
            0x498e_2f19_d024_82e5,
            0x999c_326f_bfde_b9a5,
            0xdf11_6356_6561_53e5,
            0x95b5_72e6_3d72_d8e5,
        ],
        [
            0xd8e6_6915_ed56_7085,
            0xcea4_9bc2_defd_21e5,
            0xacd6_5cff_8e6f_d5a5,
            0xb381_7952_ef97_9425,
            0xe69d_59b1_efaf_5e25,
        ],
    ];
    for (config, golden) in CONFIGS.into_iter().zip(golden) {
        for (log2, expected) in golden.into_iter().enumerate() {
            let layout = configured(&target(300, 200, 3, 1, 1 << log2), config);
            let mut digest = 0xcbf2_9ce4_8422_2325u64;
            for z in 0..3 {
                for y in 0..200 {
                    for x in 0..300 {
                        let at = layout.offset(0, x, y, z).expect("an address") as u32;
                        for b in at.to_le_bytes() {
                            digest = (digest ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
                        }
                    }
                }
            }
            assert_eq!(digest, expected, "{config:?}, {} bytes", 1 << log2);
        }
    }
}

/// Every mip and slice, the tail's too: no two elements share bytes, the
/// copies put each where `offset` says, and give it back.
#[test]
fn mips_and_slices_are_apart_and_copy_both_ways() {
    for config in CONFIGS {
        for (width, height) in [(1, 1), (65, 33), (300, 200)] {
            for element in [1u32, 2, 4, 8, 16] {
                let mips = 32 - u32::max(width, height).leading_zeros();
                let layout = configured(&target(width, height, 2, mips, element), config);
                let n = element as usize;
                let mut tiled = vec![0u8; layout.size as usize];
                let mut taken = vec![false; tiled.len()];
                for slice in 0..2 {
                    for mip in 0..mips {
                        let m = layout.mips[mip as usize];
                        let pitch = m.width as usize * n + 16;
                        let mut linear = vec![0xfe; pitch * m.height as usize];
                        for (y, row) in linear.chunks_exact_mut(pitch).enumerate() {
                            for (i, b) in row[..m.width as usize * n].iter_mut().enumerate() {
                                *b = (i * 7 + y * 31 + mip as usize * 5 + slice as usize * 3) as u8;
                            }
                        }
                        layout.tile(&mut tiled, mip, slice, &linear, pitch, linear.len()).unwrap();
                        for y in 0..m.height {
                            for x in 0..m.width {
                                let at = layout.offset(mip, x, y, slice).unwrap() as usize;
                                let from = y as usize * pitch + x as usize * n;
                                assert_eq!(tiled[at..at + n], linear[from..from + n]);
                                assert!(!taken[at..at + n].contains(&true), "mip {mip} ({x}, {y}) shares bytes");
                                taken[at..at + n].fill(true);
                            }
                        }
                        let mut back = vec![0xfe; linear.len()];
                        layout.detile(&tiled, mip, slice, &mut back, pitch, linear.len()).unwrap();
                        assert_eq!(back, linear);
                    }
                }
            }
        }
    }
}

/// Depth, volumes, samples and the modes without XOR are not this layout.
#[test]
fn other_layouts_are_left_alone() {
    let d = target(64, 64, 1, 1, 4);
    for other in [
        Desc { swizzle: Swizzle::SW_64KB_Z_X, ..d },
        Desc { dimension: Dimension::Tex3d, ..d },
        Desc { samples: 4, ..d },
    ] {
        assert!(!configured(&other, CONFIGS[0]).addressable(), "{other:?}");
    }
    let plain = Desc { swizzle: Swizzle::SW_64KB_S, ..d };
    assert_eq!(configured(&plain, CONFIGS[0]), Layout::new(&plain).unwrap());
}

/// Which rows changed bytes touch is not worked out for this layout: the
/// caller is told so rather than given a wrong band.
#[test]
fn touched_rows_are_not_told() {
    let layout = configured(&target(256, 256, 1, 1, 4), CONFIGS[0]);
    assert_eq!(layout.touched_rows(0, 0, &[(0, 65536)]), None);
}

/// Run with `cargo test --release -p gdk-formats render_target_timing -- --ignored --nocapture`.
#[test]
#[ignore]
fn render_target_timing() {
    for (width, height, element) in [(64, 64, 8), (512, 512, 4), (1920, 1080, 4)] {
        let layout = configured(&target(width, height, 1, 1, element), CONFIGS[0]);
        let pitch = (width * element) as usize;
        let linear = vec![1u8; pitch * height as usize];
        let mut tiled = vec![0u8; layout.size as usize];
        let mut times: Vec<_> = (0..15)
            .map(|_| {
                let start = std::time::Instant::now();
                layout.tile(std::hint::black_box(&mut tiled), 0, 0, &linear, pitch, linear.len()).unwrap();
                start.elapsed()
            })
            .collect();
        times.sort_unstable();
        println!("{width}x{height}, {element} bytes: {:?} (median)", times[7]);
    }
}
