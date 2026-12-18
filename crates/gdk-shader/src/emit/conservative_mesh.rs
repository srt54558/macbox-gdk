// Conservative rasterization emulation for mesh programs: the math.
//
// Copyright (c) Mullion contributors (forked from DXMT, copyright (c) DXMT
// contributors).
//
// This file is adapted from Mullion and is licensed under the GNU Lesser
// General Public License version 2.1, as Mullion is. You can redistribute it
// and/or modify it under the terms of that license. It is distributed WITHOUT
// ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or
// FITNESS FOR A PARTICULAR PURPOSE. See the GNU Lesser General Public License
// version 2.1 for more details:
// https://github.com/dttdrv/mullion/blob/4a1038d89a1cfbd5277b3aaa80a569d88f96be7b/LICENSE
//
// Provenance (see PROVENANCE-conservative.md at the repository root):
// * repository: https://github.com/dttdrv/mullion
// * commit: 4a1038d89a1cfbd5277b3aaa80a569d88f96be7b
// * `grow_triangle` is adapted from `conservative_triangle` (its non-hull
//   path: the edges moved out, or half of a box twice the polygon's) and
//   `conservative_weigh` in src/airconv/dxbc_converter_gs.cpp (PRs #39, #41,
//   #43, #142); `square_misses` from `conservative_overlap` in
//   src/airconv/dxbc_converter.cpp (PRs #39, #43). Constants (a 256th of a
//   pixel of snapping and slack, growth by 1 + 1/64 pixel, the eye at w =
//   1e-6) are Mullion's.
// * Changed for MacBox: the operations are generic ([`Fp`]) so that one
//   algorithm is both emitted as DXIL (`lower::cons`) and run on the host by
//   the unit tests; the triangle is not clipped to the depth range first (a
//   corner at or behind the eye leaves it as it is instead); the grown
//   points keep a real w (Mullion gives them a w of 1 and divides in the
//   pixel shader), so their attributes are the corners' blended by
//   homogeneous barycentrics and the pixel shader is unchanged but for the
//   test, their positions being their window points times the plane's w
//   (not the corners blended, which rounding moves far off for a sliver);
//   the moved edges are used only where their corners stay within the
//   box's size of the box (else the box's half); and the pixel shader gets the triangle's corners relative to
//   each point, interpolated without perspective, instead of window
//   coordinates and its position.

//! Conservative rasterization of a mesh program's triangles, tier 1
//! (Mullion's emulation, adapted; see the file header).
//!
//! Each triangle is drawn as a triangle of its own grown to cover, a little
//! more than a pixel around it, every pixel whose square it touches
//! ([`grow_triangle`]); the pixel shader then discards the pixels whose
//! square misses the original triangle ([`square_misses`]). The algorithm
//! is written once over [`Fp`]: `lower::cons` emits it as DXIL and [`Host`]
//! runs it here for the tests.

/// Conservative rasterization of a linked mesh and pixel pair for one
/// viewport size (`emit::Options::conservative`, Mac): the mesh program
/// grows its triangles (in slice `slice` of `slices`: a group's triangles
/// that do not fit one Metal mesh are drawn by several pipelines, each
/// running the program for its share), the pixel shader discards what
/// the triangles do not touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConsRaster {
    pub width: u32,
    pub height: u32,
    pub slice: u8,
    pub slices: u8,
    /// The pixel square shrinks as the triangle gets thicker
    /// (`MACBOX_CONSERVATIVE_ADAPTIVE`): sub-pixel slivers (far wires) still
    /// cover a pixel, thicker ones (near wires) about their own width.
    pub adaptive: bool,
    /// The pipeline clips depth (D3D12 `DepthClipEnable`). D3D clips the
    /// triangle and then rasterizes conservatively; the grown triangle's
    /// depth plane runs far past the triangle's own depths (a steep sliver's
    /// by many times its range a pixel out), so Metal's clipping of the
    /// grown triangle cut away pixels D3D keeps. The draw clamps depth
    /// instead and the pixel shader discards a pixel whose square has no
    /// depth inside the clip range ([`depth_misses`]); the vertices pass
    /// their clip z and w for it (MacBox: Mullion has no such test).
    pub depth_clip: bool,
    /// The pixel square is `MACBOX_CONSERVATIVE_THIN`'s
    /// ([`conservative_pixel_half`]); only the scene (wire) pipeline's,
    /// the visibility passes keep the whole square.
    pub thin: bool,
    /// `MACBOX_CONSERVATIVE_EDGE_ON=<degrees>` (the scene pipeline only; 0
    /// off): a face turned more than this far from the eye (a near wire's
    /// sides, seen edge-on, are slivers) is not widened: widened,
    /// it drew a dark rim of grazing normals around near wires, an inked
    /// outline ([`grazing`]).
    pub edge_on: u8,
    /// `MACBOX_CONSERVATIVE_CLAMP=1` (the scene pipeline only): a triangle
    /// thinner than a pixel blends its outputs with weights clamped to
    /// 0..=1, so its widened pixels take values on the triangle, not
    /// extrapolated many times its width (normals, texture coordinates).
    pub clamp: bool,
}

impl ConsRaster {
    /// Rows of `VCONS` the pair passes (`lower::cons_elements`).
    pub fn rows(&self) -> u32 {
        2 + u32::from(self.depth_clip)
    }

    /// The half-width of the pixel square the vertices' margins are for.
    pub fn half(&self) -> f32 {
        if self.thin { conservative_pixel_half() } else { CONSERVATIVE_HALF }
    }
}

/// The slices a mesh program of `max_primitives` triangles is drawn in
/// (three vertices of its own each, at most 256 vertices a mesh).
pub fn conservative_slices(max_primitives: u32) -> u32 {
    max_primitives.max(1).div_ceil(256 / 3)
}

/// Floating-point and boolean operations the algorithm is written in.
pub(crate) trait Fp {
    type F: Copy;
    type B: Copy;
    fn k(&mut self, v: f32) -> Self::F;
    fn add(&mut self, a: Self::F, b: Self::F) -> Self::F;
    fn sub(&mut self, a: Self::F, b: Self::F) -> Self::F;
    fn mul(&mut self, a: Self::F, b: Self::F) -> Self::F;
    fn div(&mut self, a: Self::F, b: Self::F) -> Self::F;
    fn abs(&mut self, a: Self::F) -> Self::F;
    fn min(&mut self, a: Self::F, b: Self::F) -> Self::F;
    fn max(&mut self, a: Self::F, b: Self::F) -> Self::F;
    /// Round to nearest even.
    fn round(&mut self, a: Self::F) -> Self::F;
    /// Round toward minus infinity.
    fn sqrt(&mut self, a: Self::F) -> Self::F;
    fn lt(&mut self, a: Self::F, b: Self::F) -> Self::B;
    fn gt(&mut self, a: Self::F, b: Self::F) -> Self::B;
    fn le(&mut self, a: Self::F, b: Self::F) -> Self::B;
    fn eq(&mut self, a: Self::F, b: Self::F) -> Self::B;
    fn and(&mut self, a: Self::B, b: Self::B) -> Self::B;
    fn or(&mut self, a: Self::B, b: Self::B) -> Self::B;
    fn not(&mut self, a: Self::B) -> Self::B;
    fn yes(&mut self) -> Self::B;
    fn sel(&mut self, c: Self::B, t: Self::F, f: Self::F) -> Self::F;
}

/// A corner this near the eye (w at most this) is behind it (Mullion's).
pub const CONSERVATIVE_EYE: f32 = 1e-6;
/// How far the edges move out, in pixels along each axis: a square two
/// pixels wide (and a 64th), so every sample of a pixel the triangle
/// touches is inside (Mullion's).
pub const CONSERVATIVE_GROW: f32 = 1.0 + 1.0 / 64.0;
/// Half a pixel and a 256th: the pixel square the pixel shader tests, with
/// tier 2's uncertainty as slack (Mullion's).
pub const CONSERVATIVE_HALF: f32 = 0.5 + 1.0 / 256.0;

/// The half-width of the pixel square the pixel shader tests: half a pixel
/// times `MACBOX_CONSERVATIVE_THIN` (0.05..=1, default 1), and a 256th. Below
/// 1, the square shrinks and thin geometry (wires) covers fewer pixels; very
/// far wires may break up again.
pub fn conservative_pixel_half() -> f32 {
    static HALF: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *HALF.get_or_init(|| {
        let s = std::env::var("MACBOX_CONSERVATIVE_THIN")
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|s| s.is_finite())
            .map_or(1.0, |s| s.clamp(0.05, 1.0));
        0.5 * s + 1.0 / 256.0
    })
}
/// The plane's 1/w at a grown point at most this: the point is at or
/// behind the eye, and the points are placed in the window instead.
pub const CONSERVATIVE_RCP_W_MIN: f32 = 1e-12;
/// What the pixel shader gets for a triangle left as it is: corners of a
/// triangle around every pixel of any viewport, so no pixel is discarded.
pub const CONSERVATIVE_PASS: [[f32; 2]; 3] = [[-1.0e6, -1.0e6], [4.0e6, -1.0e6], [-1.0e6, 4.0e6]];

/// A triangle grown for conservative rasterization ([`grow_triangle`]).
pub(crate) struct Grown<F, B> {
    /// No pixel at all: no area before snapping. One with area that snapping
    /// takes away is drawn (as tier 2 and the console's tier 3 do; tier 1
    /// may cull it), the pixels it touches being those of the segment or
    /// point it snapped to.
    pub culled: B,
    /// How fast the triangle's depth (z over w) changes across the window:
    /// |d/dx| + |d/dy| per pixel (0 for a triangle left as it is), for
    /// [`depth_misses`].
    pub depth_reach: F,
    /// Each point's weights of the corners for perspective-interpolated
    /// values (they sum to 1): its position and such attributes are the
    /// corners' blended by them.
    pub persp: [[F; 3]; 3],
    /// Each point's weights for values interpolated without perspective
    /// (window barycentrics, summing to 1).
    pub linear: [[F; 3]; 3],
    /// Each point's clip position: its window point times the plane's w
    /// there where the plane is before the eye at every point (the corners
    /// blended by `persp` in exact arithmetic); where it is not (a
    /// steep, tiny triangle), the point in the window with a w of 1 and the
    /// plane's depth there, `persp` then being `linear` (attributes are
    /// interpolated without perspective over that triangle).
    pub position: [[F; 4]; 3],
    /// For each point, the snapped corners in the window minus the point
    /// (x, y), interpolated without perspective: at a pixel center, the
    /// corners relative to it, which [`square_misses`] tests.
    pub rel: [[[F; 2]; 3]; 3],
    /// Whether the pixel shader keeps every pixel: a triangle left as it is
    /// (a corner at or behind the eye).
    pub kept_whole: B,
    /// 1 or -1: which side of the snapped corners' edges is inside
    /// ([`margins`]; the same for every point).
    pub inward: F,
    /// How fast 1/w changes across the window, over 1/w (per pixel): the
    /// tangent of the face's angle from the eye over the focal length in
    /// pixels ([`grazing`]); 0 for a triangle left as it is.
    pub facing_slope: F,
}

/// Grows the triangle with clip-space corners `clip` (x, y, z, w) through
/// a `width` by `height` viewport for tier-1 conservative rasterization:
/// one triangle a little more than a pixel larger than it, so that every
/// sample of every pixel its square touches is inside. Its edges move out,
/// or, where those meet far out (a sharp corner), half of a box twice the
/// triangle's box. Where a corner is at or behind the eye, the points are
/// the corners themselves and the pixel shader
/// keeps every pixel ([`CONSERVATIVE_PASS`]); where only a grown point is
/// (the plane behind the eye there), the points are placed in the window
/// ([`Grown::position`]).
pub(crate) fn grow_triangle<A: Fp + ?Sized>(a: &mut A, clip: &[[A::F; 4]; 3], width: f32, height: f32) -> Grown<A::F, A::B> {
    let (half_w, half_h) = (a.k(width * 0.5), a.k(height * 0.5));
    let one = a.k(1.0);
    let zero = a.k(0.0);
    let eye = a.k(CONSERVATIVE_EYE);
    let snap = a.k(256.0);
    // The window, where pixels are squares a unit wide (y down).
    let window = |a: &mut A, x: A::F, y: A::F| -> [A::F; 2] {
        let xs = a.add(x, one);
        let ys = a.sub(one, y);
        [a.mul(xs, half_w), a.mul(ys, half_h)]
    };
    // Twice the signed area, positive turning clockwise in the window.
    let area = |a: &mut A, p: &[[A::F; 2]; 3]| -> A::F {
        let mut sum = a.k(0.0);
        for k in 0..3 {
            let (n0, n1) = (p[k], p[(k + 1) % 3]);
            let l = a.mul(n0[0], n1[1]);
            let r = a.mul(n1[0], n0[1]);
            let d = a.sub(l, r);
            sum = a.add(sum, d);
        }
        sum
    };
    // The corners in the window, unsnapped and snapped to a 256th of a pixel.
    let mut corner = [[zero; 2]; 3];
    let mut snapped = [[zero; 2]; 3];
    let mut before = a.yes();
    for k in 0..3 {
        let w = a.max(clip[k][3], eye);
        let in_front = a.gt(clip[k][3], eye);
        before = a.and(before, in_front);
        let x = a.div(clip[k][0], w);
        let y = a.div(clip[k][1], w);
        corner[k] = window(a, x, y);
        for axis in 0..2 {
            let s = a.mul(corner[k][axis], snap);
            let s = a.round(s);
            snapped[k][axis] = a.div(s, snap);
        }
    }
    let polygon_area = area(a, &snapped);
    // The corners' homogeneous barycentrics at a point of the window: the
    // inverse of the matrix of their x, y and w, rows the cross products of
    // its columns (Olano and Greer).
    let column: [[A::F; 3]; 3] = std::array::from_fn(|j| [clip[j][0], clip[j][1], clip[j][3]]);
    let mut row = [[zero; 3]; 3];
    for j in 0..3 {
        let (p, q) = (column[(j + 1) % 3], column[(j + 2) % 3]);
        for c in 0..3 {
            let l = a.mul(p[(c + 1) % 3], q[(c + 2) % 3]);
            let r = a.mul(p[(c + 2) % 3], q[(c + 1) % 3]);
            row[j][c] = a.sub(l, r);
        }
    }
    let det = {
        let d0 = a.mul(column[0][0], row[0][0]);
        let d1 = a.mul(column[0][1], row[0][1]);
        let d2 = a.mul(column[0][2], row[0][2]);
        let s = a.add(d0, d1);
        a.add(s, d2)
    };
    let no_area = a.eq(polygon_area, zero);
    let no_det = a.eq(det, zero);
    let degenerate = a.or(no_area, no_det);
    // The turn the grown triangle takes, and its edges move out by: the
    // corners' own, not the snapped ones' (snapping turns a sliver around
    // now and then; growing by that turn moved its edges inward and gave
    // the grown triangle the other face, which culling dropped, so its
    // pixels came and went with the camera's sub-pixel motion). The pixel
    // test's margins keep the snapped turn (`Grown::inward`).
    let clockwise = {
        let own = area(a, &corner);
        a.gt(own, zero)
    };
    // The triangle's edges moved out by the square.
    let grow = a.k(CONSERVATIVE_GROW);
    let minus_one = a.k(-1.0);
    let inward = a.sel(clockwise, one, minus_one);
    let mut nx = [zero; 3];
    let mut ny = [zero; 3];
    let mut c = [zero; 3];
    for i in 0..3 {
        let (p, q) = (corner[i], corner[(i + 1) % 3]);
        let dy = a.sub(p[1], q[1]);
        let dx = a.sub(q[0], p[0]);
        nx[i] = a.mul(dy, inward);
        ny[i] = a.mul(dx, inward);
        let along = {
            let l = a.mul(nx[i], p[0]);
            let r = a.mul(ny[i], p[1]);
            a.add(l, r)
        };
        let reach = {
            let ax = a.abs(nx[i]);
            let ay = a.abs(ny[i]);
            let s = a.add(ax, ay);
            a.mul(s, grow)
        };
        c[i] = a.sub(along, reach);
    }
    let mut moved = [[zero; 2]; 3];
    for (k, m) in moved.iter_mut().enumerate() {
        // The edges into and out of corner k.
        let (i, o) = ((k + 2) % 3, k);
        let d = {
            let l = a.mul(nx[i], ny[o]);
            let r = a.mul(ny[i], nx[o]);
            a.sub(l, r)
        };
        let x = {
            let l = a.mul(c[i], ny[o]);
            let r = a.mul(c[o], ny[i]);
            let n = a.sub(l, r);
            a.div(n, d)
        };
        let y = {
            let l = a.mul(nx[i], c[o]);
            let r = a.mul(nx[o], c[i]);
            let n = a.sub(l, r);
            a.div(n, d)
        };
        *m = [x, y];
    }
    // The box around the triangle, as much larger, and the half of the box
    // twice its size that has it.
    let mut low = [zero; 2];
    let mut high = [zero; 2];
    for axis in 0..2 {
        let (mut lo, mut hi) = (snapped[0][axis], snapped[0][axis]);
        for s in &snapped[1..] {
            lo = a.min(lo, s[axis]);
            hi = a.max(hi, s[axis]);
        }
        low[axis] = a.sub(lo, grow);
        high[axis] = a.add(hi, grow);
    }
    let bw = a.sub(high[0], low[0]);
    let bh = a.sub(high[1], low[1]);
    let two = a.k(2.0);
    let box_points = {
        let wide = a.mul(bw, two);
        let tall = a.mul(bh, two);
        [[low[0], low[1]], [a.add(low[0], wide), low[1]], [low[0], a.add(low[1], tall)]]
    };
    let moved_area = {
        let m = area(a, &moved);
        a.abs(m)
    };
    let box_area = {
        let m = a.mul(bw, bh);
        let four = a.k(4.0);
        a.mul(m, four)
    };
    let mut small = a.le(moved_area, box_area);
    // And every moved point within a box's width (height) of the box: a
    // sliver's (a wire's, a trunk's) moved corners otherwise land thousands
    // of pixels out along it, where the corners' weights are so large that
    // its attributes lose every bit they had (MacBox: Mullion has no bound).
    for m in &moved {
        for (axis, extent) in [(0, bw), (1, bh)] {
            let lo = a.sub(low[axis], extent);
            let hi = a.add(high[axis], extent);
            let above = a.le(lo, m[axis]);
            let below = a.le(m[axis], hi);
            let near = a.and(above, below);
            small = a.and(small, near);
        }
    }
    let not_degenerate = a.not(degenerate);
    let use_moved = {
        let x = a.and(before, not_degenerate);
        a.and(x, small)
    };
    let mut points = [[zero; 2]; 3];
    for u in 0..3 {
        let mirrored = if u == 0 { 0 } else { 3 - u };
        for axis in 0..2 {
            let b = a.sel(clockwise, box_points[u][axis], box_points[mirrored][axis]);
            points[u][axis] = a.sel(use_moved, moved[u][axis], b);
        }
    }
    // Each point's weights: over w (homogeneous barycentrics, summing to the
    // plane's 1/w there), then normalized; and in the window.
    let mut persp = [[zero; 3]; 3];
    let mut linear = [[zero; 3]; 3];
    let mut ndc = [[zero; 2]; 3];
    let rcp_w_min = a.k(CONSERVATIVE_RCP_W_MIN);
    let mut ahead = a.yes();
    let mut plane_w = [zero; 3];
    for u in 0..3 {
        let x = {
            let t = a.div(points[u][0], half_w);
            a.sub(t, one)
        };
        let y = {
            let t = a.div(points[u][1], half_h);
            a.sub(one, t)
        };
        ndc[u] = [x, y];
        let mut weight = [zero; 3];
        let mut rcp_w = zero;
        let mut sum = zero;
        for j in 0..3 {
            let rx = a.mul(row[j][0], x);
            let ry = a.mul(row[j][1], y);
            let s = a.add(rx, ry);
            let s = a.add(s, row[j][2]);
            weight[j] = a.div(s, det);
            rcp_w = a.add(rcp_w, weight[j]);
            let l = a.mul(weight[j], clip[j][3]);
            linear[u][j] = l;
            sum = a.add(sum, l);
        }
        let positive = a.gt(rcp_w, rcp_w_min);
        ahead = a.and(ahead, positive);
        plane_w[u] = a.div(one, rcp_w);
        for j in 0..3 {
            persp[u][j] = a.div(weight[j], rcp_w);
            linear[u][j] = a.div(linear[u][j], sum);
        }
    }
    // Grown (in perspective, or in the window), or the corners themselves.
    // A triangle snapping takes the area of is grown too (by its box).
    let has_det = a.not(no_det);
    let grown = a.and(before, has_det);
    let in_perspective = a.and(grown, ahead);
    let mut position = [[zero; 4]; 3];
    for u in 0..3 {
        for j in 0..3 {
            let id = a.k(if u == j { 1.0 } else { 0.0 });
            let l = a.sel(grown, linear[u][j], id);
            persp[u][j] = a.sel(in_perspective, persp[u][j], l);
            linear[u][j] = l;
        }
        // The plane's depth there (z over w is linear in the window).
        let mut z = zero;
        for j in 0..3 {
            let w = a.max(clip[j][3], eye);
            let zw = a.div(clip[j][2], w);
            let t = a.mul(linear[u][j], zw);
            z = a.add(z, t);
        }
        // The point itself, its window position exact: in perspective
        // (x, y, z) over w the point's and w the plane's there; in the
        // window a w of 1; not grown, the corner. (Blending the corners by
        // `persp` puts it where the weights' rounding does: thousands of
        // pixels off for a far sliver, whose pixels the test then keeps
        // around somewhere else.)
        let wu = a.sel(in_perspective, plane_w[u], one);
        let at = [a.mul(ndc[u][0], wu), a.mul(ndc[u][1], wu), a.mul(z, wu), wu];
        for c in 0..4 {
            position[u][c] = a.sel(grown, at[c], clip[u][c]);
        }
    }
    let mut rel = [[[zero; 2]; 3]; 3];
    for u in 0..3 {
        for k in 0..3 {
            for axis in 0..2 {
                let r = a.sub(snapped[k][axis], points[u][axis]);
                let pass = a.k(CONSERVATIVE_PASS[k][axis]);
                rel[u][k][axis] = a.sel(grown, r, pass);
            }
        }
    }
    // The depth plane's slope in the window, from the corners (z over w is
    // linear there). Where the corners have no area it is infinite or NaN,
    // which keeps every pixel (`depth_misses`).
    let depth_reach = {
        let zw: [A::F; 3] = std::array::from_fn(|k| {
            let w = a.max(clip[k][3], eye);
            a.div(clip[k][2], w)
        });
        let e1 = [a.sub(corner[1][0], corner[0][0]), a.sub(corner[1][1], corner[0][1])];
        let e2 = [a.sub(corner[2][0], corner[0][0]), a.sub(corner[2][1], corner[0][1])];
        let (dz1, dz2) = (a.sub(zw[1], zw[0]), a.sub(zw[2], zw[0]));
        let a2 = {
            let l = a.mul(e1[0], e2[1]);
            let r = a.mul(e1[1], e2[0]);
            a.sub(l, r)
        };
        let dx = {
            let l = a.mul(dz1, e2[1]);
            let r = a.mul(dz2, e1[1]);
            let n = a.sub(l, r);
            a.div(n, a2)
        };
        let dy = {
            let l = a.mul(dz2, e1[0]);
            let r = a.mul(dz1, e2[0]);
            let n = a.sub(l, r);
            a.div(n, a2)
        };
        let ax = a.abs(dx);
        let ay = a.abs(dy);
        let s = a.add(ax, ay);
        a.sel(grown, s, zero)
    };
    // No area before snapping, before the eye: no pixel.
    let culled = a.and(before, no_det);
    let facing_slope = {
        let r: [A::F; 3] = std::array::from_fn(|k| {
            let w = a.max(clip[k][3], eye);
            a.div(one, w)
        });
        let e1 = [a.sub(corner[1][0], corner[0][0]), a.sub(corner[1][1], corner[0][1])];
        let e2 = [a.sub(corner[2][0], corner[0][0]), a.sub(corner[2][1], corner[0][1])];
        let (d1, d2) = (a.sub(r[1], r[0]), a.sub(r[2], r[0]));
        let a2 = {
            let l = a.mul(e1[0], e2[1]);
            let rr = a.mul(e1[1], e2[0]);
            a.sub(l, rr)
        };
        let dx = {
            let l = a.mul(d1, e2[1]);
            let rr = a.mul(d2, e1[1]);
            let n = a.sub(l, rr);
            a.div(n, a2)
        };
        let dy = {
            let l = a.mul(d2, e1[0]);
            let rr = a.mul(d1, e2[0]);
            let n = a.sub(l, rr);
            a.div(n, a2)
        };
        let xx = a.mul(dx, dx);
        let yy = a.mul(dy, dy);
        let s = a.add(xx, yy);
        let len = a.sqrt(s);
        let mean = {
            let t = a.add(r[0], r[1]);
            let t = a.add(t, r[2]);
            let third = a.k(1.0 / 3.0);
            a.mul(t, third)
        };
        let slope = a.div(len, mean);
        a.sel(grown, slope, zero)
    };
    let kept_whole = a.not(grown);
    let inward = {
        let cw = a.gt(polygon_area, zero);
        a.sel(cw, one, minus_one)
    };
    Grown { culled, depth_reach, persp, linear, position, rel, kept_whole, inward, facing_slope }
}

/// Whether a conservative rasterizer leaves out the pixel whose center the
/// triangle's corners `rel` are relative to: its square (half a pixel and
/// a 256th each way) has no point in the triangle. The separating axis
/// test: the axes, then each edge's normal; a repeated corner's edge of no
/// length separates nothing.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn square_misses<A: Fp + ?Sized>(a: &mut A, rel: &[[A::F; 2]; 3]) -> A::B {
    square_misses_half(a, rel, CONSERVATIVE_HALF)
}

/// [`square_misses`] with a square of half-width `h`.
pub(crate) fn square_misses_half<A: Fp + ?Sized>(a: &mut A, rel: &[[A::F; 2]; 3], h: f32) -> A::B {
    let half = a.k(h);
    square_misses_with(a, rel, half)
}

/// The adaptive half-width: `thin_half` (the [`conservative_pixel_half`]
/// slack excluded) times how far the triangle is from a pixel thick, its
/// thickness being twice its area over its longest edge (the longest edge
/// measured as its larger axis: a diagonal sliver reads a little thicker).
pub(crate) fn adaptive_half<A: Fp + ?Sized>(a: &mut A, rel: &[[A::F; 2]; 3], thin_half: f32) -> A::F {
    let zero = a.k(0.0);
    let mut area = zero;
    let mut longest = a.k(1e-6);
    for k in 0..3 {
        let (p, q) = (rel[k], rel[(k + 1) % 3]);
        let l = a.mul(p[0], q[1]);
        let r = a.mul(q[0], p[1]);
        let d = a.sub(l, r);
        area = a.add(area, d);
        let dx = a.sub(q[0], p[0]);
        let dx = a.abs(dx);
        let dy = a.sub(q[1], p[1]);
        let dy = a.abs(dy);
        let m = a.max(dx, dy);
        longest = a.max(longest, m);
    }
    let area = a.abs(area);
    let thick = a.div(area, longest);
    let one = a.k(1.0);
    let gap = a.sub(one, thick);
    let gap = a.max(gap, zero);
    let gap = a.min(gap, one);
    let s = a.k(thin_half);
    let h = a.mul(gap, s);
    let slack = a.k(1.0 / 256.0);
    a.add(h, slack)
}

/// [`square_misses`] with a square of half-width `half`.
pub(crate) fn square_misses_with<A: Fp + ?Sized>(a: &mut A, rel: &[[A::F; 2]; 3], half: A::F) -> A::B {
    let zero = a.k(0.0);
    let neg_half = a.sub(zero, half);
    let mut outside = a.not_yes();
    for axis in 0..2 {
        let (mut low, mut high) = (rel[0][axis], rel[0][axis]);
        for r in &rel[1..] {
            low = a.min(low, r[axis]);
            high = a.max(high, r[axis]);
        }
        let past = a.lt(half, low);
        outside = a.or(outside, past);
        let before = a.gt(neg_half, high);
        outside = a.or(outside, before);
    }
    let mut area = zero;
    for k in 0..3 {
        let (p, q) = (rel[k], rel[(k + 1) % 3]);
        let l = a.mul(p[0], q[1]);
        let r = a.mul(q[0], p[1]);
        let d = a.sub(l, r);
        area = a.add(area, d);
    }
    let positive = a.gt(area, zero);
    let one = a.k(1.0);
    let minus_one = a.k(-1.0);
    let inward = a.sel(positive, one, minus_one);
    for i in 0..3 {
        let (p, q) = (rel[i], rel[(i + 1) % 3]);
        let ea = {
            let d = a.sub(p[1], q[1]);
            a.mul(d, inward)
        };
        let eb = {
            let d = a.sub(q[0], p[0]);
            a.mul(d, inward)
        };
        // The edge's value at the center (the origin), against its most at
        // any point of the square.
        let value = {
            let l = a.mul(ea, p[0]);
            let r = a.mul(eb, p[1]);
            let s = a.add(l, r);
            a.sub(zero, s)
        };
        let reach = {
            let x = a.abs(ea);
            let y = a.abs(eb);
            let s = a.add(x, y);
            a.mul(s, half)
        };
        let most = a.add(value, reach);
        let misses = a.lt(most, zero);
        outside = a.or(outside, misses);
    }
    outside
}

/// Margins a pixel shader tests instead of [`square_misses`]: seven values
/// linear in the window (so the rasterizer interpolates them exactly,
/// without perspective), each at least 0 at a pixel center exactly when the
/// square of half-width `half` there passes that axis of the separating
/// axis test: the three edges (inside by `inward`, [`Grown::inward`]; the
/// edge's value over |a| + |b|, plus `half`), then the box's low x, high x,
/// low y, high y. `rel` is the corners relative to a point (that point's
/// margins). An edge of no length gives NaN, which keeps the pixel as
/// [`square_misses`] does. A pixel is kept when no margin is below 0.
pub(crate) fn margins<A: Fp + ?Sized>(a: &mut A, rel: &[[A::F; 2]; 3], half: A::F, inward: A::F) -> [A::F; 7] {
    let zero = a.k(0.0);
    let mut out = [zero; 7];
    for i in 0..3 {
        let (p, q) = (rel[i], rel[(i + 1) % 3]);
        let ea = {
            let d = a.sub(p[1], q[1]);
            a.mul(d, inward)
        };
        let eb = {
            let d = a.sub(q[0], p[0]);
            a.mul(d, inward)
        };
        let value = {
            let l = a.mul(ea, p[0]);
            let r = a.mul(eb, p[1]);
            let s = a.add(l, r);
            a.sub(zero, s)
        };
        let n = {
            let x = a.abs(ea);
            let y = a.abs(eb);
            a.add(x, y)
        };
        let d = a.div(value, n);
        out[i] = a.add(d, half);
    }
    for axis in 0..2 {
        let (mut low, mut high) = (rel[0][axis], rel[0][axis]);
        for r in &rel[1..] {
            low = a.min(low, r[axis]);
            high = a.max(high, r[axis]);
        }
        out[3 + 2 * axis] = a.sub(half, low);
        out[4 + 2 * axis] = a.add(high, half);
    }
    out
}

/// The margins of a grown triangle's three points for `cons`: its pixel
/// square ([`ConsRaster::half`]), or with `adaptive` the square shrunk by
/// the triangle's thickness ([`adaptive_half`]); a triangle left as it is
/// keeps every pixel ([`CONSERVATIVE_KEEP`]).
pub(crate) fn vertex_margins<A: Fp + ?Sized>(a: &mut A, g: &Grown<A::F, A::B>, cons: &ConsRaster) -> [[A::F; 7]; 3] {
    let half = if cons.adaptive {
        adaptive_half(a, &g.rel[0], cons.half() - 1.0 / 256.0)
    } else {
        a.k(cons.half())
    };
    // A face seen edge-on is not widened: only the slack.
    let half = match grazing(a, g, cons) {
        Some(edge_on) => {
            let slack = a.k(1.0 / 256.0);
            a.sel(edge_on, slack, half)
        }
        None => half,
    };
    let keep = a.k(CONSERVATIVE_KEEP);
    std::array::from_fn(|u| {
        let m = margins(a, &g.rel[u], half, g.inward);
        m.map(|x| a.sel(g.kept_whole, keep, x))
    })
}

/// A triangle's thickness in pixels: twice its area over its longest edge.
pub(crate) fn thickness<A: Fp + ?Sized>(a: &mut A, g: &Grown<A::F, A::B>) -> A::F {
    let rel = &g.rel[0];
    let zero = a.k(0.0);
    let mut area = zero;
    let mut longest = a.k(1e-12);
    for k in 0..3 {
        let (p, q) = (rel[k], rel[(k + 1) % 3]);
        let l = a.mul(p[0], q[1]);
        let r = a.mul(q[0], p[1]);
        let d = a.sub(l, r);
        area = a.add(area, d);
        let dx = a.sub(q[0], p[0]);
        let dy = a.sub(q[1], p[1]);
        let xx = a.mul(dx, dx);
        let yy = a.mul(dy, dy);
        let ll = a.add(xx, yy);
        longest = a.max(longest, ll);
    }
    let area = a.abs(area);
    let length = a.sqrt(longest);
    a.div(area, length)
}

/// The focal length in pixels [`grazing`] takes: the viewport's height for
/// a 60 degree vertical field of view (the title's is about that; the
/// test's angle is only as good as this guess).
pub const CONSERVATIVE_FOCAL: f32 = 0.866;

/// Whether the face is seen edge-on (`ConsRaster::edge_on`; `None` when
/// that is off): its angle from the eye, from how fast its 1/w changes
/// across the window ([`Grown::facing_slope`]) and [`CONSERVATIVE_FOCAL`],
/// past `edge_on` degrees.
pub(crate) fn grazing<A: Fp + ?Sized>(a: &mut A, g: &Grown<A::F, A::B>, cons: &ConsRaster) -> Option<A::B> {
    if cons.edge_on == 0 {
        return None;
    }
    let focal = CONSERVATIVE_FOCAL * cons.height as f32;
    let tan = f32::from(cons.edge_on.min(89)).to_radians().tan();
    let f = a.k(focal);
    let t = a.mul(g.facing_slope, f);
    let limit = a.k(tan);
    Some(a.gt(t, limit))
}

/// `MACBOX_CONSERVATIVE_CLAMP`: point `u`'s blend weights `w` clamped to
/// 0..=1 and normalized again when the triangle is thinner than a pixel,
/// else `w`.
pub(crate) fn clamped_weights<A: Fp + ?Sized>(a: &mut A, g: &Grown<A::F, A::B>, w: [A::F; 3]) -> [A::F; 3] {
    let thick = thickness(a, g);
    let one = a.k(1.0);
    let zero = a.k(0.0);
    let c: [A::F; 3] = w.map(|x| {
        let x = a.max(x, zero);
        a.min(x, one)
    });
    let sum = {
        let s = a.add(c[0], c[1]);
        a.add(s, c[2])
    };
    let tiny = a.k(1e-20);
    let sum = a.max(sum, tiny);
    let thin = {
        let not_whole = a.not(g.kept_whole);
        let t = a.lt(thick, one);
        a.and(t, not_whole)
    };
    std::array::from_fn(|j| {
        let n = a.div(c[j], sum);
        a.sel(thin, n, w[j])
    })
}

/// What [`margins`] gives a triangle whose pixels are all kept.
pub const CONSERVATIVE_KEEP: f32 = 1.0e6;

/// Whether the pixel the margins (interpolated) are at is left out.
pub(crate) fn margins_miss<A: Fp + ?Sized>(a: &mut A, m: &[A::F; 7]) -> A::B {
    let zero = a.k(0.0);
    let mut out = a.not_yes();
    for &x in m {
        let below = a.lt(x, zero);
        out = a.or(out, below);
    }
    out
}

/// Whether a pixel is outside the depth clip range (z over w in 0..=1)
/// everywhere in its square: depth `z / w` at its center (the clip z and w
/// interpolated with perspective), changing by `reach`
/// ([`Grown::depth_reach`]) a pixel. D3D clips the triangle to that range
/// and then rasterizes conservatively; together with [`square_misses`] this
/// keeps a pixel whose square touches the triangle and the range (a little
/// more than touching their common part). NaN keeps the pixel.
pub(crate) fn depth_misses<A: Fp + ?Sized>(a: &mut A, z: A::F, w: A::F, reach: A::F) -> A::B {
    let zw = a.div(z, w);
    let half = a.k(CONSERVATIVE_HALF);
    let r = a.mul(reach, half);
    let low = a.sub(zw, r);
    let high = a.add(zw, r);
    let one = a.k(1.0);
    let zero = a.k(0.0);
    let past = a.gt(low, one);
    let before = a.lt(high, zero);
    a.or(past, before)
}

/// `false`, from the operations a [`Fp`] has.
trait NotYes: Fp {
    fn not_yes(&mut self) -> Self::B {
        let y = self.yes();
        self.not(y)
    }
}
impl<A: Fp + ?Sized> NotYes for A {}

/// The operations on the host, in `f32` as the GPU does them.
#[cfg(test)]
pub(crate) struct Host;

#[cfg(test)]
impl Fp for Host {
    type F = f32;
    type B = bool;
    fn k(&mut self, v: f32) -> f32 {
        v
    }
    fn add(&mut self, a: f32, b: f32) -> f32 {
        a + b
    }
    fn sub(&mut self, a: f32, b: f32) -> f32 {
        a - b
    }
    fn mul(&mut self, a: f32, b: f32) -> f32 {
        a * b
    }
    fn div(&mut self, a: f32, b: f32) -> f32 {
        a / b
    }
    fn abs(&mut self, a: f32) -> f32 {
        a.abs()
    }
    fn min(&mut self, a: f32, b: f32) -> f32 {
        a.min(b)
    }
    fn max(&mut self, a: f32, b: f32) -> f32 {
        a.max(b)
    }
    fn round(&mut self, a: f32) -> f32 {
        a.round_ties_even()
    }
    fn sqrt(&mut self, a: f32) -> f32 {
        a.sqrt()
    }
    fn lt(&mut self, a: f32, b: f32) -> bool {
        a < b
    }
    fn gt(&mut self, a: f32, b: f32) -> bool {
        a > b
    }
    fn le(&mut self, a: f32, b: f32) -> bool {
        a <= b
    }
    fn eq(&mut self, a: f32, b: f32) -> bool {
        a == b
    }
    fn and(&mut self, a: bool, b: bool) -> bool {
        a && b
    }
    fn or(&mut self, a: bool, b: bool) -> bool {
        a || b
    }
    fn not(&mut self, a: bool) -> bool {
        !a
    }
    fn yes(&mut self) -> bool {
        true
    }
    fn sel(&mut self, c: bool, t: f32, f: f32) -> f32 {
        if c { t } else { f }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f32 = 24.0;
    const H: f32 = 24.0;

    /// A viewport's size.
    type View = (f32, f32);

    /// Clip coordinates of a window point (y down) at depth `z`, scaled by `w`.
    fn clip_of(x: f32, y: f32, z: f32, w: f32) -> [f32; 4] {
        clip_in((W, H), x, y, z, w)
    }

    fn clip_in(v: View, x: f32, y: f32, z: f32, w: f32) -> [f32; 4] {
        let nx = x / (v.0 * 0.5) - 1.0;
        let ny = 1.0 - y / (v.1 * 0.5);
        [nx * w, ny * w, z * w, w]
    }

    fn window_of(c: [f32; 4]) -> [f64; 2] {
        window_in((W, H), c)
    }

    fn window_in(v: View, c: [f32; 4]) -> [f64; 2] {
        let (x, y, w) = (f64::from(c[0]), f64::from(c[1]), f64::from(c[3]));
        [(x / w + 1.0) * f64::from(v.0) * 0.5, (1.0 - y / w) * f64::from(v.1) * 0.5]
    }

    /// Whether the square of half size `half` around `c` overlaps the
    /// triangle `t` (f64, exact enough): separating axes.
    fn overlaps(t: &[[f64; 2]; 3], c: [f64; 2], half: f64) -> bool {
        for axis in 0..2 {
            let lo = t.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min);
            let hi = t.iter().map(|p| p[axis]).fold(f64::NEG_INFINITY, f64::max);
            if c[axis] + half < lo || c[axis] - half > hi {
                return false;
            }
        }
        let area: f64 = (0..3).map(|k| t[k][0] * t[(k + 1) % 3][1] - t[(k + 1) % 3][0] * t[k][1]).sum();
        let inward = if area > 0.0 { 1.0 } else { -1.0 };
        for i in 0..3 {
            let (p, q) = (t[i], t[(i + 1) % 3]);
            let (a, b) = ((p[1] - q[1]) * inward, (q[0] - p[0]) * inward);
            let value = a * (c[0] - p[0]) + b * (c[1] - p[1]);
            if value + (a.abs() + b.abs()) * half < 0.0 {
                return false;
            }
        }
        true
    }

    /// Whether point `c` is inside triangle `t` (either winding, edges
    /// included).
    fn inside(t: &[[f64; 2]; 3], c: [f64; 2]) -> bool {
        let e = |p: [f64; 2], q: [f64; 2]| (q[0] - p[0]) * (c[1] - p[1]) - (q[1] - p[1]) * (c[0] - p[0]);
        let (a, b, d) = (e(t[0], t[1]), e(t[1], t[2]), e(t[2], t[0]));
        (a >= 0.0 && b >= 0.0 && d >= 0.0) || (a <= 0.0 && b <= 0.0 && d <= 0.0)
    }

    /// The pixels of `v` (and two around it) conservative rasterization
    /// emulated as the GPU runs it draws: centers inside the grown triangle,
    /// where its points' positions put it, whose square the test keeps.
    fn drawn_in(v: View, clip: &[[f32; 4]; 3]) -> Vec<(i32, i32)> {
        drawn_with(v, clip, Depth::Ignored)
    }

    /// How the emulated draw treats depth outside the clip range.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Depth {
        /// Not at all (z inside the range, or no depth clipping).
        Ignored,
        /// Metal clips the grown triangle (the draw as it was).
        ClipGrown,
        /// The draw clamps depth; the pixel shader tests the square's depth
        /// ([`depth_misses`]).
        Tested,
    }

    fn drawn_with(v: View, clip: &[[f32; 4]; 3], depth: Depth) -> Vec<(i32, i32)> {
        let g = grow_triangle(&mut Host, clip, v.0, v.1);
        if g.culled {
            return Vec::new();
        }
        let pts: [[f64; 2]; 3] = std::array::from_fn(|u| window_in(v, g.position[u]));
        let area = |a: [f64; 2], b: [f64; 2], d: [f64; 2]| (b[0] - a[0]) * (d[1] - a[1]) - (b[1] - a[1]) * (d[0] - a[0]);
        let total = area(pts[0], pts[1], pts[2]);
        let mut out = Vec::new();
        for py in -2..v.1 as i32 + 2 {
            for px in -2..v.0 as i32 + 2 {
                let c = [f64::from(px) + 0.5, f64::from(py) + 0.5];
                if !inside(&pts, c) {
                    continue;
                }
                // `rel` interpolated without perspective at the center:
                // window barycentrics of the center in the grown triangle.
                let l = [
                    area(c, pts[1], pts[2]) / total,
                    area(pts[0], c, pts[2]) / total,
                    area(pts[0], pts[1], c) / total,
                ];
                let rel: [[f32; 2]; 3] = std::array::from_fn(|k| {
                    std::array::from_fn(|axis| {
                        (0..3).map(|u| l[u] * f64::from(g.rel[u][k][axis])).sum::<f64>() as f32
                    })
                });
                // The margins the vertices pass, interpolated as `rel` is.
                let at: [[f32; 7]; 3] = std::array::from_fn(|u| {
                    if g.kept_whole {
                        [CONSERVATIVE_KEEP; 7]
                    } else {
                        margins(&mut Host, &g.rel[u], CONSERVATIVE_HALF, g.inward)
                    }
                });
                let m: [f32; 7] = std::array::from_fn(|i| (0..3).map(|u| l[u] * f64::from(at[u][i])).sum::<f64>() as f32);
                let by_margins = !margins_miss(&mut Host, &m);
                // The margins test is the square test, but within a 4096th
                // of a pixel of an edge.
                if by_margins != !square_misses(&mut Host, &rel) && !g.kept_whole {
                    let close = m.iter().any(|x| x.abs() < 1.0 / 4096.0)
                        || (0..3).all(|u| at[u].iter().any(|x| x.is_nan()));
                    assert!(close, "({px}, {py}): margins {m:?} disagree with the square test ({clip:?})");
                }
                // The clip z and w with perspective at the center (the
                // grown points' own), and z over w.
                let rw: f64 = (0..3).map(|u| l[u] / f64::from(g.position[u][3])).sum();
                let zc = (0..3).map(|u| l[u] * f64::from(g.position[u][2]) / f64::from(g.position[u][3])).sum::<f64>() / rw;
                let wc = 1.0 / rw;
                let kept = match depth {
                    Depth::Ignored => true,
                    // z over w is the plane's, linear in the window.
                    Depth::ClipGrown => (0.0..=1.0).contains(&(zc / wc)),
                    Depth::Tested => !depth_misses(&mut Host, zc as f32, wc as f32, g.depth_reach),
                };
                if kept && by_margins {
                    out.push((px, py));
                }
            }
        }
        out
    }

    fn check(name: &str, clip: [[f32; 4]; 3]) {
        check_in(name, (W, H), clip);
    }

    /// The pixels drawn are those the triangle touches (to a 128th).
    fn check_in(name: &str, v: View, clip: [[f32; 4]; 3]) {
        let t: [[f64; 2]; 3] = std::array::from_fn(|k| window_in(v, clip[k]));
        let got = drawn_in(v, &clip);
        for py in -2..v.1 as i32 + 2 {
            for px in -2..v.0 as i32 + 2 {
                let c = [f64::from(px) + 0.5, f64::from(py) + 0.5];
                let must = overlaps(&t, c, 0.5);
                let may = overlaps(&t, c, 0.5 + 1.0 / 128.0);
                let has = got.contains(&(px, py));
                assert!(!must || has, "{name}: pixel ({px}, {py}) the triangle overlaps is missing ({clip:?})");
                assert!(may || !has, "{name}: pixel ({px}, {py}) more than 1/128 px away is drawn ({clip:?})");
            }
        }
    }

    #[test]
    fn grown_triangles_draw_exactly_the_pixels_they_touch() {
        let flat = |p: [[f32; 2]; 3]| -> [[f32; 4]; 3] { std::array::from_fn(|k| clip_of(p[k][0], p[k][1], 0.5, 1.0)) };
        check("large", flat([[2.3, 3.1], [20.6, 5.2], [8.4, 19.7]]));
        check("large, other winding", flat([[2.3, 3.1], [8.4, 19.7], [20.6, 5.2]]));
        check("inside one pixel", flat([[10.1, 10.1], [10.4, 10.2], [10.2, 10.35]]));
        check("sliver", flat([[1.2, 4.0], [22.7, 4.3], [1.3, 4.1]]));
        check("needle", flat([[3.0, 3.0], [21.0, 20.0], [3.05, 3.02]]));
        // A wire: a long, thin, diagonal quad's two triangles.
        check("wire a", flat([[1.5, 2.25], [22.5, 19.5], [22.55, 19.6]]));
        check("wire b", flat([[1.5, 2.25], [22.55, 19.6], [1.55, 2.35]]));
        check("past the viewport", flat([[-5.0, 3.0], [12.0, -6.0], [30.0, 30.0]]));
    }

    #[test]
    fn grown_triangles_in_perspective_draw_what_they_touch() {
        let persp = |p: [[f32; 3]; 3]| -> [[f32; 4]; 3] { std::array::from_fn(|k| clip_of(p[k][0], p[k][1], 0.5, p[k][2])) };
        check("perspective", persp([[3.0, 4.0, 1.0], [20.0, 6.0, 4.0], [9.0, 18.0, 0.5]]));
        // Mullion's review case (steep perspective inside one pixel).
        check("steep", persp([[10.1, 10.1, 1.0], [10.4, 10.2, 4.0], [10.2, 10.35, 0.5]]));
        check("thin, far", persp([[2.0, 5.0, 40.0], [21.0, 7.0, 2.0], [2.02, 5.05, 40.0]]));
    }

    /// Perspective-interpolated attributes over the grown triangle are the
    /// original's wherever the original covers the center.
    #[test]
    fn attributes_extend_the_triangles_plane() {
        let clip = [clip_of(3.0, 4.0, 0.2, 1.0), clip_of(20.0, 6.0, 0.6, 4.0), clip_of(9.0, 18.0, 0.9, 0.5)];
        let attr = [1.0f32, 7.0, -3.0];
        let g = grow_triangle(&mut Host, &clip, W, H);
        assert!(!g.culled);
        let pts: [[f64; 2]; 3] = std::array::from_fn(|u| window_of(g.position[u]));
        // The grown points' positions (w included) and attributes.
        let pos: [[f64; 4]; 3] = std::array::from_fn(|u| g.position[u].map(f64::from));
        let val: [f64; 3] = std::array::from_fn(|u| (0..3).map(|j| f64::from(g.persp[u][j]) * f64::from(attr[j])).sum());
        // Perspective-correct interpolation over a triangle at window point c.
        let interp = |p: &[[f64; 2]; 3], w: [f64; 3], v: [f64; 3], c: [f64; 2]| -> f64 {
            let area = |a: [f64; 2], b: [f64; 2], d: [f64; 2]| (b[0] - a[0]) * (d[1] - a[1]) - (b[1] - a[1]) * (d[0] - a[0]);
            let t = area(p[0], p[1], p[2]);
            let l = [area(c, p[1], p[2]) / t, area(p[0], c, p[2]) / t, area(p[0], p[1], c) / t];
            let num: f64 = (0..3).map(|k| l[k] * v[k] / w[k]).sum();
            let den: f64 = (0..3).map(|k| l[k] / w[k]).sum();
            num / den
        };
        let orig: [[f64; 2]; 3] = std::array::from_fn(|k| window_of(clip[k]));
        let ow = [1.0, 4.0, 0.5];
        let ov = attr.map(f64::from);
        for py in 0..H as i32 {
            for px in 0..W as i32 {
                let c = [f64::from(px) + 0.5, f64::from(py) + 0.5];
                if !inside(&orig, c) {
                    continue;
                }
                let want = interp(&orig, ow, ov, c);
                let have = interp(&pts, [pos[0][3], pos[1][3], pos[2][3]], val, c);
                assert!((want - have).abs() < 1e-3 * (1.0 + want.abs()), "({px}, {py}): {have} != {want}");
            }
        }
    }

    #[test]
    fn degenerate_triangles_are_culled_and_ones_behind_the_eye_kept_whole() {
        let p = clip_of(4.0, 4.0, 0.5, 1.0);
        let q = clip_of(9.0, 9.0, 0.5, 1.0);
        let r = clip_of(14.0, 14.0, 0.5, 1.0);
        assert!(grow_triangle(&mut Host, &[p, q, r], W, H).culled, "a segment");
        assert!(grow_triangle(&mut Host, &[p, p, p], W, H).culled, "a point");
        let behind = [p, q, [0.2, 0.1, -1.0, -1.0]];
        let g = grow_triangle(&mut Host, &behind, W, H);
        assert!(!g.culled);
        for u in 0..3 {
            for j in 0..3 {
                assert_eq!(g.persp[u][j], if u == j { 1.0 } else { 0.0 });
            }
            assert!(!square_misses(&mut Host, &g.rel[u]), "a triangle left as it is keeps its pixels");
        }
    }

    /// A small generator for the game-like cases below.
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 40) as f32) / (1u64 << 24) as f32
        }
    }

    /// A sliver along `len` pixels at angle `ang` and `thick` pixels across,
    /// from window point `at`, its first corner at w `w0` and the others at
    /// `w1`, in viewport `v`.
    fn sliver_in(v: View, at: [f32; 2], len: f32, ang: f32, thick: f32, w0: f32, w1: f32) -> [[f32; 4]; 3] {
        let (dx, dy) = (ang.cos() * len, ang.sin() * len);
        let (nx, ny) = (-ang.sin() * thick, ang.cos() * thick);
        [
            clip_in(v, at[0], at[1], 0.5, w0),
            clip_in(v, at[0] + dx, at[1] + dy, 0.5, w1),
            clip_in(v, at[0] + dx + nx, at[1] + dy + ny, 0.5, w1),
        ]
    }

    /// Far slivers (wire segments, palm trunks: a 50th to a third of a pixel
    /// wide, at w up to 2000) are drawn where they are. Blending the
    /// corners by their weights put the grown points up to thousands of
    /// pixels off, and the test then kept a box of pixels somewhere else.
    #[test]
    fn far_slivers_draw_what_they_touch() {
        let v = (160.0, 90.0);
        let mut r = Lcg(7);
        for n in 0..300 {
            let w0 = 5.0 + r.next() * 2000.0;
            let w1 = w0 * (0.5 + r.next());
            let at = [10.0 + r.next() * 140.0, 10.0 + r.next() * 70.0];
            let clip = sliver_in(v, at, 3.0 + r.next() * 150.0, r.next() * std::f32::consts::TAU, 0.02 + r.next() * 0.3, w0, w1);
            check_in(&format!("far sliver {n}"), v, clip);
        }
        // A palm trunk: vertical, a tenth of a pixel wide, far.
        check_in("trunk", v, sliver_in(v, [80.3, 10.0], 60.0, std::f32::consts::FRAC_PI_2, 0.1, 900.0, 880.0));
    }

    /// A sliver whose depth runs steeply across it (a face nearly edge-on:
    /// a trunk's side seen from the sun, a box's side far off): its depth
    /// plane leaves 0..=1 within a fraction of a pixel. D3D clips the
    /// triangle, then covers every pixel it touches; Metal clipping the
    /// grown triangle cut it back to about the sliver itself, so the far,
    /// thin things the visibility passes mark came and went (the flicker
    /// with `MACBOX_CONSERVATIVE_RASTER=1`). With the depth clamped and the
    /// square's depth tested, every pixel it touches is drawn again.
    #[test]
    fn steep_slivers_keep_their_pixels_inside_the_depth_range() {
        let v = (160.0, 90.0);
        let mut r = Lcg(5);
        let mut lost_clipped = 0;
        for n in 0..400 {
            let w0 = if n % 2 == 0 { 1.0 } else { 5.0 + r.next() * 500.0 };
            let w1 = if n % 2 == 0 { 1.0 } else { w0 * (0.5 + r.next()) };
            let at = [10.0 + r.next() * 140.0, 10.0 + r.next() * 70.0];
            let (len, ang, thick) = (3.0 + r.next() * 100.0, r.next() * std::f32::consts::TAU, 0.02 + r.next() * 0.4);
            let mut clip = sliver_in(v, at, len, ang, thick, w0, w1);
            // Depth across the sliver: its third corner (the one across)
            // deeper or nearer by up to 0.3, all of it inside 0..=1.
            let z = 0.05 + r.next() * 0.6;
            let dz = 0.02 + r.next() * 0.28;
            for (k, zk) in [(0, z), (1, z), (2, z + dz)] {
                clip[k][2] = zk * clip[k][3];
            }
            check_in(&format!("steep sliver {n}"), v, clip);
            let tested = drawn_with(v, &clip, Depth::Tested);
            let t: [[f64; 2]; 3] = std::array::from_fn(|k| window_in(v, clip[k]));
            for py in -2..v.1 as i32 + 2 {
                for px in -2..v.0 as i32 + 2 {
                    let c = [f64::from(px) + 0.5, f64::from(py) + 0.5];
                    let must = overlaps(&t, c, 0.5);
                    let may = overlaps(&t, c, 0.5 + 1.0 / 128.0);
                    let has = tested.contains(&(px, py));
                    assert!(!must || has, "steep sliver {n}: pixel ({px}, {py}) dropped by the depth test ({clip:?})");
                    assert!(may || !has, "steep sliver {n}: pixel ({px}, {py}) drawn ({clip:?})");
                }
            }
            let clipped = drawn_with(v, &clip, Depth::ClipGrown);
            lost_clipped += drawn_in(v, &clip).iter().filter(|p| !clipped.contains(p)).count();
        }
        assert!(lost_clipped > 1000, "clipping the grown triangles lost only {lost_clipped} pixels");
    }

    /// A triangle through the far (or near) plane: the pixels whose square
    /// touches its part inside the range are drawn, those touching only the
    /// part outside mostly not.
    #[test]
    fn triangles_through_the_depth_range_keep_their_inside_part() {
        let v = (64.0, 48.0);
        let mut r = Lcg(9);
        for n in 0..60 {
            let p: [[f32; 2]; 3] = std::array::from_fn(|_| [4.0 + r.next() * 56.0, 4.0 + r.next() * 40.0]);
            let zs = [r.next() * 1.6 - 0.3, r.next() * 1.6 - 0.3, r.next() * 1.6 - 0.3];
            let w = if n % 2 == 0 { [1.0; 3] } else { [2.0 + r.next() * 50.0, 2.0 + r.next() * 50.0, 2.0 + r.next() * 50.0] };
            let clip: [[f32; 4]; 3] = std::array::from_fn(|k| clip_in(v, p[k][0], p[k][1], zs[k], w[k]));
            let t: [[f64; 2]; 3] = std::array::from_fn(|k| window_in(v, clip[k]));
            // z over w at a window point, linear in the window.
            let area = |a: [f64; 2], b: [f64; 2], d: [f64; 2]| (b[0] - a[0]) * (d[1] - a[1]) - (b[1] - a[1]) * (d[0] - a[0]);
            let total = area(t[0], t[1], t[2]);
            if total.abs() < 1.0 {
                continue;
            }
            let zw = |c: [f64; 2]| {
                let l = [area(c, t[1], t[2]) / total, area(t[0], c, t[2]) / total, area(t[0], t[1], c) / total];
                (0..3).map(|k| l[k] * f64::from(zs[k])).sum::<f64>()
            };
            let got = drawn_with(v, &clip, Depth::Tested);
            for py in 0..v.1 as i32 {
                for px in 0..v.0 as i32 {
                    // Points of the square (edges included) in the triangle
                    // and the range: the pixel must be drawn.
                    let mut must = false;
                    for j in 0..=8 {
                        for i in 0..=8 {
                            let s = [f64::from(px) + f64::from(i) / 8.0, f64::from(py) + f64::from(j) / 8.0];
                            must |= inside(&t, s) && (0.0..=1.0).contains(&zw(s));
                        }
                    }
                    let c = [f64::from(px) + 0.5, f64::from(py) + 0.5];
                    let has = got.contains(&(px, py));
                    assert!(!must || has, "{n}: pixel ({px}, {py}) in range is missing ({clip:?})");
                    assert!(overlaps(&t, c, 0.5 + 1.0 / 128.0) || !has, "{n}: pixel ({px}, {py}) drawn off the triangle");
                }
            }
        }
    }

    /// A triangle that snapping to a 256th takes the area of still draws the
    /// pixels it touches (the console's tier 3 does not cull it).
    #[test]
    fn triangles_snapping_takes_the_area_of_still_draw() {
        let flat = |p: [[f32; 2]; 3]| -> [[f32; 4]; 3] { std::array::from_fn(|k| clip_of(p[k][0], p[k][1], 0.5, 1.0)) };
        let tiny = flat([[10.3, 7.6], [10.3012, 7.6005], [10.3004, 7.6011]]);
        assert!(!grow_triangle(&mut Host, &tiny, W, H).culled);
        check("snapped to a point", tiny);
        // A segment after snapping: along x, a 1000th of a pixel tall.
        let flat_line = flat([[3.2, 11.9], [19.7, 11.9], [11.0, 11.9005]]);
        check("snapped to a segment", flat_line);
        // On a pixel's edge exactly.
        check("snapped onto an edge", flat([[6.0, 12.0], [14.0, 12.0], [9.0, 12.0008]]));
    }

    /// Slivers that snapping to a 256th turns the other way: the grown
    /// triangle still covers every pixel the sliver touches and turns as
    /// the sliver does (the rasterizer culls by that turn). Growing by the
    /// snapped turn moved the edges inward: pixels came and went as the
    /// camera moved by fractions of a pixel.
    #[test]
    fn slivers_snapping_turns_around_still_grow_outward() {
        let v = (160.0, 90.0);
        let mut r = Lcg(21);
        let (mut flipped, mut n) = (0, 0);
        while flipped < 200 && n < 2_000_000 {
            n += 1;
            let a = [10.0 + r.next() * 140.0, 10.0 + r.next() * 70.0];
            let b = [a[0] + (r.next() - 0.5) * 60.0, a[1] + (r.next() - 0.5) * 60.0];
            // The third corner a hair off the segment.
            let t = r.next();
            let off = (r.next() - 0.5) * 0.004;
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len = (dx * dx + dy * dy).sqrt().max(1e-3);
            let c = [a[0] + t * dx - dy / len * off, a[1] + t * dy + dx / len * off];
            let p = [a, b, c];
            let own: f64 = (0..3).map(|k| f64::from(p[k][0]) * f64::from(p[(k + 1) % 3][1]) - f64::from(p[(k + 1) % 3][0]) * f64::from(p[k][1])).sum();
            let snap = |x: f32| (x * 256.0).round_ties_even() / 256.0;
            let sp = p.map(|q| [snap(q[0]), snap(q[1])]);
            let snapped: f32 = (0..3).map(|k| sp[k][0] * sp[(k + 1) % 3][1] - sp[(k + 1) % 3][0] * sp[k][1]).sum();
            if snapped == 0.0 || own == 0.0 || (snapped > 0.0) == (own > 0.0) {
                continue;
            }
            flipped += 1;
            let clip: [[f32; 4]; 3] = std::array::from_fn(|k| clip_in(v, p[k][0], p[k][1], 0.5, 1.0));
            check_in(&format!("flipped sliver {flipped}"), v, clip);
            let g = grow_triangle(&mut Host, &clip, v.0, v.1);
            let pts: [[f64; 2]; 3] = std::array::from_fn(|u| window_in(v, g.position[u]));
            let grown: f64 = (0..3).map(|k| pts[k][0] * pts[(k + 1) % 3][1] - pts[(k + 1) % 3][0] * pts[k][1]).sum();
            assert!((grown > 0.0) == (own > 0.0), "flipped sliver {flipped}: grown turns {grown}, the sliver {own} ({clip:?})");
        }
        assert!(flipped >= 50, "only {flipped} flipped slivers in {n}");
    }

    /// The grown points' positions are the points the test measures from,
    /// to a 64th of a pixel, however far and thin the triangle.
    #[test]
    fn grown_points_are_where_the_test_has_them() {
        let v = (1280.0, 720.0);
        let mut r = Lcg(11);
        for _ in 0..20000 {
            let w0 = 5.0 + r.next() * 2000.0;
            let w1 = w0 * (0.5 + r.next());
            let at = [r.next() * 1280.0, r.next() * 720.0];
            let clip = sliver_in(v, at, 2.0 + r.next() * 200.0, r.next() * std::f32::consts::TAU, 0.02 + r.next() * 0.5, w0, w1);
            let g = grow_triangle(&mut Host, &clip, v.0, v.1);
            assert!(!g.culled);
            let snapped0 = window_in(v, clip[0]).map(|c| (c * 256.0).round_ties_even() / 256.0);
            for u in 0..3 {
                let p = window_in(v, g.position[u]);
                let want = [snapped0[0] - f64::from(g.rel[u][0][0]), snapped0[1] - f64::from(g.rel[u][0][1])];
                let err = (p[0] - want[0]).abs().max((p[1] - want[1]).abs());
                let tol = 1.0 / 64.0 + 1e-6 * want[0].abs().max(want[1].abs());
                assert!(err < tol, "{clip:?}: point {u} at {p:?}, the test's at {want:?}");
            }
        }
    }

    /// Corners at or behind the eye, or before the near plane: the
    /// triangle is drawn as it is (not grown) or grown where it is.
    #[test]
    fn triangles_through_the_near_plane() {
        let v = (160.0, 90.0);
        let p = clip_in(v, 40.0, 30.0, 0.5, 10.0);
        let q = clip_in(v, 120.0, 40.0, 0.5, 12.0);
        // Behind the eye (w < 0) and at it (w = 0): left as it is.
        for w in [-3.0f32, 0.0, 1e-7] {
            let behind = [p, q, [0.3 * w.abs(), -0.2 * w.abs(), -1.0, w]];
            let g = grow_triangle(&mut Host, &behind, v.0, v.1);
            assert!(!g.culled);
            for (u, corner) in behind.iter().enumerate() {
                assert_eq!(&g.position[u], corner, "w {w}: corner {u} moved");
                assert!(!square_misses(&mut Host, &g.rel[u]));
            }
        }
        // Before the eye but before the near plane too (z < 0): the
        // projection reaches far out; the pixels are still the triangle's.
        for w in [1e-3f32, 0.05, 0.5] {
            let near = [p, q, [0.1 * w, 0.05 * w, -0.2, w]];
            check_in(&format!("near w {w}"), v, near);
        }
    }

    /// Attributes over a far sliver (an alpha-tested trunk's texture
    /// coordinates) are its plane's wherever it covers a center.
    #[test]
    fn attributes_of_a_far_sliver_stay_its_plane() {
        let v = (160.0, 90.0);
        let clip = sliver_in(v, [30.2, 40.0], 100.0, 0.05, 0.2, 800.0, 400.0);
        let attr = [0.0f32, 1.0, 1.0];
        let g = grow_triangle(&mut Host, &clip, v.0, v.1);
        let pts: [[f64; 2]; 3] = std::array::from_fn(|u| window_in(v, g.position[u]));
        let pw = [g.position[0][3], g.position[1][3], g.position[2][3]].map(f64::from);
        let val: [f64; 3] = std::array::from_fn(|u| (0..3).map(|j| f64::from(g.persp[u][j]) * f64::from(attr[j])).sum());
        let area = |a: [f64; 2], b: [f64; 2], d: [f64; 2]| (b[0] - a[0]) * (d[1] - a[1]) - (b[1] - a[1]) * (d[0] - a[0]);
        let interp = |p: &[[f64; 2]; 3], w: [f64; 3], val: [f64; 3], c: [f64; 2]| -> f64 {
            let t = area(p[0], p[1], p[2]);
            let l = [area(c, p[1], p[2]) / t, area(p[0], c, p[2]) / t, area(p[0], p[1], c) / t];
            let num: f64 = (0..3).map(|k| l[k] * val[k] / w[k]).sum();
            let den: f64 = (0..3).map(|k| l[k] / w[k]).sum();
            num / den
        };
        let orig: [[f64; 2]; 3] = std::array::from_fn(|k| window_in(v, clip[k]));
        let ow = [800.0, 400.0, 400.0];
        let mut seen = 0;
        // Points along the sliver's middle line.
        for i in 1..100 {
            let t = f64::from(i) / 100.0;
            let c = [
                orig[0][0] + t * ((orig[1][0] + orig[2][0]) * 0.5 - orig[0][0]),
                orig[0][1] + t * ((orig[1][1] + orig[2][1]) * 0.5 - orig[0][1]),
            ];
            let want = interp(&orig, ow, attr.map(f64::from), c);
            let have = interp(&pts, pw, val, c);
            assert!((want - have).abs() < 0.02, "at {c:?}: {have} != {want}");
            seen += 1;
        }
        assert_eq!(seen, 99);
    }

    #[test]
    fn the_square_test_is_exact_to_a_256th() {
        // A triangle whose edge x = 10 runs vertically; pixel centers at
        // x = 9.5 (square up to 10.0) touch it, at 8.5 they do not.
        let t = [[10.0f32, 0.0], [20.0, 0.0], [10.0, 20.0]];
        let rel = |c: [f32; 2]| -> [[f32; 2]; 3] { t.map(|p| [p[0] - c[0], p[1] - c[1]]) };
        assert!(!square_misses(&mut Host, &rel([9.5, 5.5])));
        assert!(!square_misses(&mut Host, &rel([9.5 - 0.5 / 256.0, 5.5])));
        assert!(square_misses(&mut Host, &rel([9.5 - 2.0 / 256.0, 5.5])));
        assert!(square_misses(&mut Host, &rel([8.5, 5.5])));
        // Past the hypotenuse.
        assert!(square_misses(&mut Host, &rel([17.0, 17.0])));
        assert!(!square_misses(&mut Host, &rel([15.0, 5.5])));
    }
}

#[cfg(test)]
mod adaptive_tests {
    use super::*;

    /// A sub-pixel sliver keeps nearly the whole square; a triangle a few
    /// pixels thick keeps only the slack.
    #[test]
    fn adaptive_half_follows_thickness() {
        let sliver = [[-20.0, 0.0], [20.0, 0.1], [20.0, 0.2]];
        let thick = [[-20.0, -3.0], [20.0, -3.0], [0.0, 3.0]];
        let h = adaptive_half(&mut Host, &sliver, 0.5);
        assert!(h > 0.45 && h < 0.51, "{h}");
        let h = adaptive_half(&mut Host, &thick, 0.5);
        assert!((h - 1.0 / 256.0).abs() < 1e-6, "{h}");
    }
}

#[cfg(test)]
mod scene_tests {
    use super::*;

    /// Clip coordinates of window point (x, y) at w, 1280 by 720.
    fn hd(x: f32, y: f32, w: f32) -> [f32; 4] {
        [(x / 640.0 - 1.0) * w, (1.0 - y / 360.0) * w, 0.5 * w, w]
    }

    const SCENE: ConsRaster =
        ConsRaster { width: 1280, height: 720, slice: 0, slices: 1, adaptive: true, depth_clip: false, thin: true, edge_on: 70, clamp: true };

    /// Pixels a grown triangle keeps by its margins (all in the box).
    fn kept_pixels(g: &Grown<f32, bool>, cons: &ConsRaster, corners: [[f32; 2]; 3]) -> usize {
        let lo = corners.iter().fold([f32::MAX; 2], |a, p| [a[0].min(p[0]), a[1].min(p[1])]);
        let hi = corners.iter().fold([f32::MIN; 2], |a, p| [a[0].max(p[0]), a[1].max(p[1])]);
        let half = {
            let h = if cons.adaptive { adaptive_half(&mut Host, &g.rel[0], cons.half() - 1.0 / 256.0) } else { cons.half() };
            if grazing(&mut Host, g, cons) == Some(true) { 1.0 / 256.0 } else { h }
        };
        let mut n = 0;
        for py in (lo[1] - 3.0) as i32..(hi[1] + 3.0) as i32 {
            for px in (lo[0] - 3.0) as i32..(hi[0] + 3.0) as i32 {
                let c = [px as f32 + 0.5, py as f32 + 0.5];
                let rel = corners.map(|q| [q[0] - c[0], q[1] - c[1]]);
                if !square_misses_half(&mut Host, &rel, half) {
                    n += 1;
                }
            }
        }
        n
    }

    /// A near wire's side seen edge-on (a sliver whose far edge is 10%
    /// deeper) is not widened with `edge_on`: it keeps about the pixels a
    /// plain rasterizer draws, not a pixel-wide band (the inked rim). A far
    /// wire's face toward the eye (as thin, its depth along it) still is.
    #[test]
    fn faces_seen_edge_on_are_not_widened() {
        let side = [[200.2, 300.4], [600.7, 340.1], [600.7, 340.4]];
        let edge_on = [hd(side[0][0], side[0][1], 5.0), hd(side[1][0], side[1][1], 5.0), hd(side[2][0], side[2][1], 5.5)];
        let g = grow_triangle(&mut Host, &edge_on, 1280.0, 720.0);
        assert_eq!(grazing(&mut Host, &g, &SCENE), Some(true));
        let off = ConsRaster { edge_on: 0, ..SCENE };
        assert_eq!(grazing(&mut Host, &g, &off), None);
        let (narrow, wide) = (kept_pixels(&g, &SCENE, side), kept_pixels(&g, &off, side));
        assert!(narrow * 4 < wide, "edge-on side keeps {narrow} pixels, widened {wide}");
        // The same sliver facing the eye, its depth running along it.
        let facing = [hd(side[0][0], side[0][1], 50.0), hd(side[1][0], side[1][1], 60.0), hd(side[2][0], side[2][1], 60.0)];
        let g = grow_triangle(&mut Host, &facing, 1280.0, 720.0);
        assert_eq!(grazing(&mut Host, &g, &SCENE), Some(false));
    }

    /// With `clamp`, a sliver's grown points take values on the triangle
    /// (an output 0 on one long edge and 1 on the other stays in 0..=1);
    /// without, they run far past it. A thick triangle keeps its plane.
    #[test]
    fn clamped_slivers_do_not_extrapolate() {
        let sliver = [hd(200.2, 300.4, 20.0), hd(600.7, 340.1, 20.0), hd(600.7, 340.35, 20.0)];
        let attr = [0.0f32, 0.0, 1.0];
        let g = grow_triangle(&mut Host, &sliver, 1280.0, 720.0);
        let value = |w: [f32; 3]| (0..3).map(|j| w[j] * attr[j]).sum::<f32>();
        let raw: Vec<f32> = (0..3).map(|u| value(g.persp[u])).collect();
        assert!(raw.iter().any(|v| !(-0.01..=1.01).contains(v)), "extrapolated {raw:?}");
        for u in 0..3 {
            let v = value(clamped_weights(&mut Host, &g, g.persp[u]));
            assert!((0.0..=1.0).contains(&v), "point {u}: {v}");
        }
        let thick = [hd(200.0, 300.0, 20.0), hd(600.0, 340.0, 20.0), hd(400.0, 500.0, 20.0)];
        let g = grow_triangle(&mut Host, &thick, 1280.0, 720.0);
        for u in 0..3 {
            assert_eq!(clamped_weights(&mut Host, &g, g.persp[u]), g.persp[u]);
        }
    }
}
