//! Cube samples: the face coordinates back to a direction, and which samples
//! are of a cube array.
//!
//! The console's third address is the face (`v_cubeid`) plus 8 times the
//! cube. The dimension in the code does not name an array of cubes: it is a
//! cube's, or a 2D array's. That sum does (a 2D array of faces has 6 layers a
//! cube). Taken as a cube, every cube but the first sampled its face +x;
//! taken as a 2D array, the host's view has another shape and reads zero.

use super::*;

const EIGHT: u32 = 0x4100_0000;

/// Whether `f` only computes on whole dwords, unchanged by modifiers.
fn plain(f: &crate::gfx10::Valu) -> bool {
    f.sdwa.is_none() && f.dpp.is_none() && f.neg == 0 && f.abs == 0 && f.omod == 0 && !f.clamp
}

impl Lower<'_> {
    /// Whether `inst` samples a cube array: its third coordinate is a face
    /// plus 8 times a cube. A face alone stays a cube's: the code does not
    /// tell a cube from the first of an array.
    pub(super) fn samples_cube_array(&self, inst: &Inst) -> bool {
        let Fields::Image { addr, a16: false, .. } = &inst.fields else {
            return false;
        };
        let name = inst.name();
        let Some(rest) = name
            .strip_prefix("image_sample")
            .or_else(|| name.strip_prefix("image_gather4"))
        else {
            return false;
        };
        // The offset, bias and reference, then the gradients, come first.
        let before: usize = rest
            .split('_')
            .map(|t| match t {
                "o" | "b" | "c" => 1,
                "d" | "cd" => 4,
                _ => 0,
            })
            .sum();
        let third = addr
            .iter()
            .flat_map(|a| match *a {
                Operand::Vector { reg, dwords } => reg..reg + dwords,
                _ => 0..0,
            })
            .nth(before + 2);
        third
            .and_then(|r| inst.read(Reg::V(r)))
            .is_some_and(|v| self.face_and_cube(v, 4))
    }

    /// `v` as `cube * 8 + face`, through at most `depth` moves.
    fn face_and_cube(&self, v: Value, depth: u32) -> bool {
        let Some(i) = self.def_inst(v) else { return false };
        let Fields::Valu(f) = &i.fields else { return false };
        if !plain(f) {
            return false;
        }
        let face = |o: &Operand| self.source(i, o).is_some_and(|v| self.is_face(v, 4));
        let eight = |o: &Operand| self.is_eight(i, o);
        match (i.name(), &f.src[..]) {
            ("v_mov_b32", [a]) if depth > 0 => {
                self.source(i, a).is_some_and(|v| self.face_and_cube(v, depth - 1))
            }
            (
                "v_mad_f32" | "v_madmk_f32" | "v_madak_f32" | "v_fma_f32" | "v_fmamk_f32" | "v_fmaak_f32",
                [a, b, c],
            ) => (eight(a) || eight(b)) && face(c),
            ("v_mac_f32" | "v_fmac_f32", [a, b, ..]) => {
                (eight(a) || eight(b)) && f.dst.as_ref().is_some_and(face)
            }
            ("v_add_f32", [a, b]) => {
                let eights = |o: &Operand| {
                    self.source(i, o).and_then(|v| self.def_inst(v)).is_some_and(|m| {
                        matches!((m.name(), &m.fields), ("v_mul_f32", Fields::Valu(g))
                            if plain(g) && g.src.iter().any(|o| self.is_eight(m, o)))
                    })
                };
                face(a) && eights(b) || face(b) && eights(a)
            }
            _ => false,
        }
    }

    /// Whether `v` is a `v_cubeid_f32`, through at most `depth` moves and
    /// roundings.
    fn is_face(&self, v: Value, depth: u32) -> bool {
        let Some(i) = self.def_inst(v) else { return false };
        match (i.name(), &i.fields) {
            ("v_cubeid_f32", _) => true,
            ("v_mov_b32" | "v_rndne_f32", Fields::Valu(f)) if depth > 0 && plain(f) => f
                .src
                .first()
                .and_then(|o| self.source(i, o))
                .is_some_and(|v| self.is_face(v, depth - 1)),
            _ => false,
        }
    }

    fn is_eight(&self, i: &Inst, o: &Operand) -> bool {
        match *o {
            Operand::Literal(k) => k == EIGHT,
            _ => self.source(i, o).and_then(|v| self.konst(&Map::default(), v)) == Some(EIGHT),
        }
    }

    /// The value `i` reads through the one-dword register operand `o`.
    fn source(&self, i: &Inst, o: &Operand) -> Option<Value> {
        match *o {
            Operand::Vector { reg, .. } => i.read(Reg::V(reg)),
            Operand::Scalar { code, .. } => i.read(Reg::S(code)),
            _ => None,
        }
    }

    /// The direction a cube sample's face coordinates stand for, and the cube
    /// of an array: the console takes s and t in [1, 2]
    /// (`v_cubesc`/`v_cubetc` over `|v_cubema|`, plus 1.5) and the face id
    /// (`v_cubeid`) plus 8 times the cube, which the host's cube sampling
    /// turns back into the same texel.
    pub(super) fn cube_direction(&mut self, s: V, t: V, face: V, array: bool) -> ([V; 3], Option<V>) {
        let c = self.cur;
        let k = |l: &mut Self, v: f32| l.s.m.f32(v.to_bits());
        let (two, three) = (k(self, 2.0), k(self, 3.0));
        let u = self.s.m.bin(c, Bin::Mul, s, two);
        let u = self.s.m.bin(c, Bin::Sub, u, three);
        let v = self.s.m.bin(c, Bin::Mul, t, two);
        let v = self.s.m.bin(c, Bin::Sub, v, three);
        let z = self.s.m.f32(0x8000_0000);
        let (nu, nv) = (
            self.s.m.bin(c, Bin::Sub, z, u),
            self.s.m.bin(c, Bin::Sub, z, v),
        );
        let (one, mone) = (k(self, 1.0), k(self, -1.0));
        let id = self.s.m.cast(c, Cast::FpToUi, face, self.s.t.i32);
        let (mut f, mut cube) = (id, None);
        if array {
            let (three, seven) = (self.s.m.i32(3), self.s.m.i32(7));
            let n = self.s.m.bin(c, Bin::LShr, id, three);
            cube = Some(self.s.m.cast(c, Cast::UiToFp, n, self.s.t.f32));
            f = self.s.m.bin(c, Bin::And, id, seven);
        }
        // Per face +x, -x, +y, -y, +z, -z.
        let table = [
            [one, mone, u, u, u, nu],
            [nv, nv, one, mone, nv, nv],
            [nu, u, v, nv, one, mone],
        ];
        let direction = table.map(|row| {
            let mut r = row[0];
            for (n, &x) in row.iter().enumerate().skip(1) {
                let kn = self.s.m.i32(n as u32);
                let is = self.s.m.cmp(c, pred::EQ, f, kn);
                r = self.s.m.select(c, is, x, r);
            }
            r
        });
        (direction, cube)
    }
}
