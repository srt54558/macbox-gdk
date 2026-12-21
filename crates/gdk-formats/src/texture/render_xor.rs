//! Addresses in `SW_64KB_R_X`, the layout of a render target: like the other
//! 64 KiB modes, but address bits are XORs of coordinate bits, some of them
//! above the block, chosen by the GPU's pipes and packers.

use std::sync::OnceLock;

/// GFX10.3 pipe and packer rows of the two Series consoles: Series S has 8
/// pipes and 4 packers, Series X 32 and 8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderPipeConfig {
    Pipes8Packers4,
    Pipes32Packers8,
}

/// AMD addrlib `gfx10SwizzlePattern.h`,
/// `GFX10_SW_64K_R_X_1xaa_RBPLUS_PATINFO`: by configuration and log2 of the
/// element size, the coordinate bits each of the 16 address bits is the XOR
/// of (`-`: a bit inside the element).
const EQUATIONS: [[&str; 5]; 2] = [
    [
        "x0 x1 x2 x3 y0 y1 y2 y3 y4^x6^y6 z1^x4^y4 z0^x5^y5 x5 x6 y6^x9 x7^y8 y7^x8",
        "- x0 x1 x2 y0 y1 y2 x3 y4^x6^y6 z1^x4^y4 z0^x5^y5 y3 x5 x6^y8 y6^x8 x7^y7",
        "- - x0 x1 y0 y1 x2 y2 y4^x6^y6 z1^x4^y4 z0^x5^y5 x3 y3 x5^y8 x6^y7 y6^x7",
        "- - - x0 y0 x1 x2 y1 y4^x6^y6 z1^x4^y4 z0^x5^y5 y2 x3 y3^x7 x5^y7 x6^y6",
        "- - - - x0 y0 x1 y1 y4^x6^y6 z1^x4^y4 z0^x5^y5 x2 y2 x3^y7 y3^x6 x5^y6",
    ],
    [
        "x0 x1 x2 x3 y0 y1 y2 y3 y4^x7^y7 z2^x4^y4 z1^y5^x6 z0^x5^y6 x6^x8^y8 y6 x7 y7^x8",
        "- x0 x1 x2 y0 y1 y2 x3 y4^x7^y7 z2^x4^y4 z1^y5^x6 z0^x5^y6 x6^x8^y8 y3 y6 x7^y7",
        "- - x0 x1 y0 y1 x2 y2 y4^x7^y7 z2^x4^y4 z1^y5^x6 z0^x5^y6 x6^x8^y8 x3 y3 y6^x7",
        "- - - x0 y0 x1 x2 y1 y4^x7^y7 z2^x4^y4 z1^y5^x6 z0^x5^y6 x6^x8^y8 y2 x3 y3^x7",
        "- - - - x0 y0 x1 y1 y4^x7^y7 z2^x4^y4 z1^y5^x6 z0^x5^y6 x3^x8^y8 x2 y2 y3^x6",
    ],
];

/// The bytes that lie together from an element whose column is a multiple
/// of as many: in every equation the lowest column bits are the lowest
/// address bits.
pub(super) const RUN: usize = 16;

/// No equation takes a coordinate bit above the tenth.
const COORDS: usize = 1 << 10;

/// The part of an element's place in its block each coordinate gives; the
/// place is their XOR.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Equation {
    x: [u16; COORDS],
    y: [u16; COORDS],
    z: [u16; COORDS],
}

impl Equation {
    pub(super) fn of(config: RenderPipeConfig, element_log2: u32) -> &'static Equation {
        static MADE: [[OnceLock<Equation>; 5]; 2] = [const { [const { OnceLock::new() }; 5] }; 2];
        let (config, element) = (config as usize, element_log2 as usize);
        MADE[config][element].get_or_init(|| {
            let axis = |name: u8| {
                // The address bits each coordinate bit flips.
                let mut flips = [0u16; COORDS.trailing_zeros() as usize];
                for (to, terms) in EQUATIONS[config][element].split(' ').enumerate() {
                    for term in terms.split('^').map(str::as_bytes).filter(|t| t[0] == name) {
                        flips[usize::from(term[1] - b'0')] |= 1 << to;
                    }
                }
                std::array::from_fn(|c| {
                    flips.iter().enumerate().filter(|&(bit, _)| c >> bit & 1 != 0).fold(0, |at, (_, flip)| at ^ flip)
                })
            };
            Equation { x: axis(b'x'), y: axis(b'y'), z: axis(b'z') }
        })
    }

    /// The byte offset in its 64 KiB block of the element at (`x`, `y`) of
    /// slice `z`, coordinates counted from the start of the mip (of the
    /// tail block for a mip in the tail).
    pub(super) fn in_block(&self, x: u32, y: u32, z: u32) -> u64 {
        let part = |axis: &[u16; COORDS], c: u32| axis[c as usize % COORDS];
        u64::from(part(&self.x, x) ^ part(&self.y, y) ^ part(&self.z, z))
    }
}
