// Conservative rasterization emulation for mesh programs: the lowering.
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
// * The design follows Mullion's conservative mesh path
//   (`io_binding_map::ConservativeMesh` and the `export_conservative_mesh`
//   epilogue in src/airconv/dxil_converter.cpp, `conservative_point` in
//   src/airconv/dxbc_converter_gs.cpp; PRs #41 and #43): the program's
//   vertex and primitive outputs wait in threadgroup memory, then each
//   thread grows one triangle into vertices of its own, blending the
//   corners' outputs (flat and integer ones from the first corner); the
//   pixel shader discards pixels whose square misses the triangle
//   (`conservative_overlap` in src/airconv/dxbc_converter.cpp, PR #39).
// * Written for MacBox's RDNA-to-DXIL lowering; the math is in
//   `emit::conservative_mesh`. A group's triangles that do not fit one
//   Metal mesh are drawn in slices, each a pipeline of its own that runs
//   the program again (Mullion launches a threadgroup per slice from an
//   object function instead).

//! Mac (`Options::conservative`): conservative rasterization of a mesh
//! program's triangles (tier 1, Mullion's emulation; `emit::conservative_mesh`).
//!
//! In a linked pair that asks for it (`translate_linked`, which puts the
//! row of [`CONS_NAME`] in the kept outputs):
//!
//! * the mesh program's output stores and primitive exports go to
//!   threadgroup memory ([`Lower::cons_store`], [`Lower::cons_indices`]);
//!   every exit goes to an epilogue where, after a group barrier, thread
//!   `t` takes primitive `slice * S + t` and writes it as a triangle of
//!   three vertices of its own (`3t`, `3t + 1`, `3t + 2`), grown by
//!   [`conservative_mesh::grow_triangle`], with the triangle's corners
//!   relative to each vertex in [`CONS_NAME`] (interpolated without
//!   perspective);
//! * the pixel shader first discards a pixel whose square misses the
//!   triangle ([`conservative_mesh::square_misses`]).

use super::super::conservative_mesh::{self, Fp};
use super::super::container::SigElement;
use super::super::shader::Shader;
use super::{Attr, Bin, Cast, KeptOutputs, Lower, Term, V, Why, pred};

/// The semantic of the triangle's corners relative to a vertex: index 0
/// (row R) has the first two corners' x and y, index 1 (row R + 1) the
/// third's.
pub(crate) const CONS_NAME: &str = "VCONS";
/// The reserved [`KeptOutputs`] key under which a linked translation
/// carries the row of [`CONS_NAME`]'s first element (no semantic has this
/// name).
pub(crate) const CONS_ROW_KEY: &str = "\u{0}cons-row";
/// The prefix of the reserved [`KeptOutputs`] keys under which a linked
/// translation carries how the pixel shader interpolates an input: the key
/// is the prefix and the input's uppercase semantic name, with its index;
/// the value is the DXIL interpolation mode.
pub(crate) const CONS_INTERP_KEY: &str = "\u{0}cons-interp:";
/// Threadgroup memory a mesh program may take with the stash (D3D12's
/// limit for a mesh shader).
pub(crate) const CONS_GROUP_BYTES: u32 = 28 * 1024;
/// Vertices a Metal mesh may have.
const MESH_VERTICES: u32 = 256;

/// The row of [`CONS_NAME`] in `keep`, if the pair asks for it.
pub(crate) fn cons_row(keep: Option<&KeptOutputs>) -> Option<u32> {
    keep?.get(&(CONS_ROW_KEY.to_string(), 0)).map(|&r| u32::from(r))
}

/// The elements of [`CONS_NAME`] from row `row` for `cr`: the pixel test's
/// seven margins (`conservative_mesh::margins`; index 0 the first four,
/// index 1 the other three), linear in the window; with
/// `ConsRaster::depth_clip` the depth plane's slope (index 1, column 3)
/// and the clip z and w (index 2, with perspective).
pub(crate) fn cons_elements(row: u32, cr: &crate::emit::ConsRaster) -> Vec<SigElement> {
    let element = |index: u32, cols: u8, interp: u8| SigElement {
        name: CONS_NAME.to_string(),
        index,
        kind: 0,
        comp: 9,
        // 4: without perspective, at the center; 2: with.
        interp,
        row: Some(row + index),
        col: 0,
        cols,
        usage: 0,
        half: false,
    };
    let mut v = vec![element(0, 4, 4), element(1, if cr.depth_clip { 4 } else { 3 }, 4)];
    if cr.depth_clip {
        v.push(element(2, 2, 2));
    }
    v
}

thread_local! {
    /// The inputs (uppercase name, index, interpolation) of the last pixel
    /// shader this thread lowered for a conservative pair.
    static PIXEL_INTERPS: std::cell::RefCell<Vec<(String, u32, u8)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The inputs of the last conservative pair's pixel shader this thread
/// lowered, as (uppercase name, index, interpolation mode).
pub(crate) fn take_pixel_interps() -> Vec<(String, u32, u8)> {
    PIXEL_INTERPS.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

/// How the epilogue blends an output's channel from the corners.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Blend {
    /// With perspective (the point's `persp` weights).
    Perspective,
    /// Without (`linear` weights).
    Linear,
    /// The first corner's (flat or integer).
    First,
}

/// A conservative mesh program's stash and epilogue.
pub(super) struct ConsMesh {
    /// Each vertex output element's first slot in a vertex's stash, or
    /// `u32::MAX` (not stashed: [`CONS_NAME`]).
    vbase: Vec<u32>,
    /// Slots of one vertex.
    nv: u32,
    /// Each primitive output element's first slot after the indices word.
    pbase: Vec<u32>,
    /// Slots of one primitive (the indices word first).
    np: u32,
    /// The program's own vertices and primitives.
    max_v: u32,
    max_p: u32,
    /// Triangles a slice draws, and the first of this one's.
    per_slice: u32,
    first: u32,
    /// The stash: `[i32]` in threadgroup memory.
    stash: V,
    /// The DXIL block every exit goes to.
    epilogue: Option<usize>,
}

impl ConsMesh {
    fn vertex_slot(&self, id: usize, col: u8) -> Option<u32> {
        let b = *self.vbase.get(id)?;
        (b != u32::MAX).then(|| b + u32::from(col))
    }
}

/// [`Fp`] as DXIL in one block of a [`Shader`] (a [`Lower`]'s, or the
/// conservative geometry shader's, `emit::cons_gs`).
pub(crate) struct Emit<'s> {
    pub(crate) s: &'s mut Shader,
    pub(crate) b: usize,
}

impl Emit<'_> {
    fn unary(&mut self, op: u32, a: V) -> V {
        let f32t = self.s.t.f32;
        self.s.op(self.b, "unary.f32", Attr::ReadNone, f32t, op, &[a])
    }
    fn binary(&mut self, op: u32, a: V, b: V) -> V {
        let f32t = self.s.t.f32;
        self.s.op(self.b, "binary.f32", Attr::ReadNone, f32t, op, &[a, b])
    }
}

impl Fp for Emit<'_> {
    type F = V;
    type B = V;
    fn k(&mut self, v: f32) -> V {
        self.s.m.f32(v.to_bits())
    }
    fn add(&mut self, a: V, b: V) -> V {
        self.s.m.bin(self.b, Bin::Add, a, b)
    }
    fn sub(&mut self, a: V, b: V) -> V {
        self.s.m.bin(self.b, Bin::Sub, a, b)
    }
    fn mul(&mut self, a: V, b: V) -> V {
        self.s.m.bin(self.b, Bin::Mul, a, b)
    }
    fn div(&mut self, a: V, b: V) -> V {
        self.s.m.bin(self.b, Bin::SDiv, a, b)
    }
    fn abs(&mut self, a: V) -> V {
        self.unary(6, a)
    }
    fn min(&mut self, a: V, b: V) -> V {
        self.binary(36, a, b)
    }
    fn max(&mut self, a: V, b: V) -> V {
        self.binary(35, a, b)
    }
    fn round(&mut self, a: V) -> V {
        self.unary(26, a)
    }
    fn sqrt(&mut self, a: V) -> V {
        self.unary(24, a)
    }
    fn lt(&mut self, a: V, b: V) -> V {
        self.s.m.cmp(self.b, pred::OLT, a, b)
    }
    fn gt(&mut self, a: V, b: V) -> V {
        self.s.m.cmp(self.b, pred::OGT, a, b)
    }
    fn le(&mut self, a: V, b: V) -> V {
        self.s.m.cmp(self.b, pred::OLE, a, b)
    }
    fn eq(&mut self, a: V, b: V) -> V {
        self.s.m.cmp(self.b, pred::OEQ, a, b)
    }
    fn and(&mut self, a: V, b: V) -> V {
        self.s.m.bin(self.b, Bin::And, a, b)
    }
    fn or(&mut self, a: V, b: V) -> V {
        self.s.m.bin(self.b, Bin::Or, a, b)
    }
    fn not(&mut self, a: V) -> V {
        let t = self.s.m.bool(true);
        self.s.m.bin(self.b, Bin::Xor, a, t)
    }
    fn yes(&mut self) -> V {
        self.s.m.bool(true)
    }
    fn sel(&mut self, c: V, t: V, f: V) -> V {
        self.s.m.select(self.b, c, t, f)
    }
}

impl Lower<'_> {
    /// Whether this mesh program is lowered for conservative rasterization.
    pub(super) fn cons_mesh_wanted(&self) -> bool {
        self.s.mesh.is_some() && self.x.mac.conservative.is_some() && cons_row(self.keep).is_some()
    }

    /// Mesh: the conservative prologue in place of `mesh_prologue`'s: the
    /// output counts of this slice's triangles, the stash, and every
    /// primitive of the program culled until it exports one.
    pub(super) fn cons_prologue(&mut self, mesh: super::super::shader::Mesh) -> Result<(), Why> {
        let cr = self.x.mac.conservative.expect("asked");
        let threads = self.s.threads.expect("mesh")[0];
        if mesh.topology != 2 {
            return Err("conservative rasterization of a mesh shader not drawing triangles");
        }
        if self.paired {
            return Err("conservative rasterization of a paired mesh shader");
        }
        // A lane writes its own vertex and primitive: those past the
        // threads are never written (the primitives stay culled).
        let (max_v, max_p) = (mesh.max_vertices.min(threads), mesh.max_primitives.min(threads));
        let slices = u32::from(cr.slices.max(1));
        let per_slice = max_p.div_ceil(slices);
        if 3 * per_slice > MESH_VERTICES || u32::from(cr.slice) >= slices {
            return Err("conservative rasterization: a slice's triangles do not fit a mesh");
        }
        if !self.s.outputs.iter().any(|o| o.kind == 3) {
            return Err("conservative rasterization of a mesh shader without a position");
        }
        let mut vbase = Vec::with_capacity(self.s.outputs.len());
        let mut nv = 0;
        for o in &self.s.outputs {
            if o.name == CONS_NAME && o.kind == 0 {
                vbase.push(u32::MAX);
            } else {
                vbase.push(nv);
                nv += u32::from(o.cols);
            }
        }
        let mut pbase = Vec::with_capacity(self.s.prims.len());
        let mut np = 1;
        for o in &self.s.prims {
            pbase.push(np);
            np += u32::from(o.cols);
        }
        // A primitive for every thread: each culls its own first.
        let dwords = max_v * nv + threads * np;
        if (self.s.lds_dwords + dwords) * 4 > CONS_GROUP_BYTES {
            return Err("conservative rasterization: the stash does not fit threadgroup memory");
        }
        let i32t = self.s.t.i32;
        let arr = self.s.m.array(dwords, i32t);
        let stash = self.s.m.global("cons_stash", arr, 3);
        self.cons = Some(Box::new(ConsMesh {
            vbase,
            nv,
            pbase,
            np,
            max_v,
            max_p,
            per_slice,
            first: u32::from(cr.slice) * per_slice,
            stash,
            epilogue: None,
        }));
        self.s.mesh = Some(super::super::shader::Mesh {
            max_vertices: 3 * per_slice,
            max_primitives: per_slice,
            topology: 2,
        });
        let e = self.s.entry;
        let void = self.s.t.void;
        let (v, p) = (self.s.m.i32(3 * per_slice), self.s.m.i32(per_slice));
        self.s.op(e, "setMeshOutputCounts", Attr::NoUnwind, void, 168, &[v, p]);
        // Every primitive of the program culled (bit 31) until its lane
        // exports it.
        let flat = self.mesh_thread();
        let at = self.prim_slot(e, flat, 0);
        let culled = self.s.m.i32(0x8000_0000);
        self.s.m.store(e, at, culled);
        Ok(())
    }

    /// The stash address of slot `slot` of primitive `p` (in `block`).
    fn prim_slot(&mut self, block: usize, p: V, slot: u32) -> V {
        let c = self.cons.as_deref().expect("conservative");
        let (base, np, stash) = (c.max_v * c.nv, c.np, c.stash);
        let k = self.s.m.i32(np);
        let at = self.s.m.bin(block, Bin::Mul, p, k);
        let k = self.s.m.i32(base + slot);
        let at = self.s.m.bin(block, Bin::Add, at, k);
        self.s.m.element(block, stash, at)
    }

    /// The stash address of slot `slot` of vertex `v` (in `block`).
    fn vertex_slot(&mut self, block: usize, v: V, slot: u32) -> V {
        let c = self.cons.as_deref().expect("conservative");
        let (nv, stash) = (c.nv, c.stash);
        let k = self.s.m.i32(nv);
        let at = self.s.m.bin(block, Bin::Mul, v, k);
        let k = self.s.m.i32(slot);
        let at = self.s.m.bin(block, Bin::Add, at, k);
        self.s.m.element(block, stash, at)
    }

    /// Mesh: an output store of this lane's vertex (or primitive, with
    /// `primitive`) goes to the stash, as its bits.
    pub(super) fn cons_store(&mut self, primitive: bool, id: usize, col: u8, x: V) -> Result<(), Why> {
        let c = self.cur;
        let bits = if self.s.m.type_of(x) == self.s.t.f32 { self.as_int(x) } else { x };
        let thread = self.mesh_thread();
        let at = if primitive {
            let base = *self
                .cons
                .as_deref()
                .expect("conservative")
                .pbase
                .get(id)
                .ok_or("a primitive output the stash lacks")?;
            self.prim_slot(c, thread, base + u32::from(col))
        } else {
            let slot = self
                .cons
                .as_deref()
                .expect("conservative")
                .vertex_slot(id, col)
                .ok_or("a vertex output the stash lacks")?;
            self.vertex_slot(c, thread, slot)
        };
        self.s.m.store(c, at, bits);
        Ok(())
    }

    /// Mesh: `exp prim` (the packed indices, bit 31 culling) goes to the
    /// stash.
    pub(super) fn cons_indices(&mut self, x: V) {
        let c = self.cur;
        let thread = self.mesh_thread();
        let at = self.prim_slot(c, thread, 0);
        self.s.m.store(c, at, x);
    }

    /// Mesh: the block every exit of a conservative program branches to.
    pub(super) fn cons_epilogue_block(&mut self) -> usize {
        if let Some(b) = self.cons.as_deref().and_then(|c| c.epilogue) {
            return b;
        }
        let b = self.s.m.new_block();
        self.cons.as_deref_mut().expect("conservative").epilogue = Some(b);
        b
    }

    /// How the epilogue blends vertex output `o` (the pixel shader's mode
    /// for it, from the kept outputs).
    fn blend_of(&self, o: &SigElement) -> Blend {
        if o.comp != 9 {
            return Blend::First;
        }
        if matches!(o.kind, 3 | 6 | 7) {
            return Blend::Perspective;
        }
        let key = (format!("{CONS_INTERP_KEY}{}", o.name.to_ascii_uppercase()), o.index);
        match self.keep.and_then(|k| k.get(&key)) {
            Some(1) => Blend::First,
            Some(4 | 5 | 7) => Blend::Linear,
            _ => Blend::Perspective,
        }
    }

    /// The conservative epilogue, after every block of the program: each
    /// thread of the slice draws its primitive as a grown triangle.
    pub(super) fn cons_finish(&mut self) -> Result<(), Why> {
        if self.s.pixel && cons_row(self.keep).is_some() && self.x.mac.conservative.is_some() {
            let inputs = self
                .s
                .inputs
                .iter()
                .map(|e| (e.name.to_ascii_uppercase(), e.index, e.interp))
                .collect();
            PIXEL_INTERPS.with(|p| *p.borrow_mut() = inputs);
            return Ok(());
        }
        let Some(cons) = self.cons.as_deref() else {
            return Ok(());
        };
        let (per_slice, first, max_v, max_p) = (cons.per_slice, cons.first, cons.max_v, cons.max_p);
        let e = self.cons_epilogue_block();
        let (work, done) = (self.s.m.new_block(), self.s.m.new_block());
        self.tgsm_barrier(e);
        let t = self.mesh_thread();
        let k = self.s.m.i32(per_slice);
        let mine = self.s.m.cmp(e, pred::IULT, t, k);
        self.s.m.terminate(e, Term::CondBr(mine, work, done));
        self.s.m.terminate(done, Term::Ret);
        let b = work;
        // The program's primitive this thread draws.
        let k = self.s.m.i32(first);
        let p = self.s.m.bin(b, Bin::Add, t, k);
        let k = self.s.m.i32(max_p);
        let valid = self.s.m.cmp(b, pred::IULT, p, k);
        let zero = self.s.m.i32(0);
        let p = self.s.m.select(b, valid, p, zero);
        let at = self.prim_slot(b, p, 0);
        let word = self.s.m.load(b, at);
        let negative = self.s.m.cmp(b, pred::SLT, word, zero);
        let invalid = {
            let tr = self.s.m.bool(true);
            self.s.m.bin(b, Bin::Xor, valid, tr)
        };
        let mut culled = self.s.m.bin(b, Bin::Or, negative, invalid);
        let mut corner = [zero; 3];
        for (k, c) in corner.iter_mut().enumerate() {
            let shift = self.s.m.i32(10 * k as u32);
            let mask = self.s.m.i32(0x1FF);
            let i = self.s.m.bin(b, Bin::LShr, word, shift);
            let i = self.s.m.bin(b, Bin::And, i, mask);
            let n = self.s.m.i32(max_v);
            let inside = self.s.m.cmp(b, pred::IULT, i, n);
            *c = self.s.m.select(b, inside, i, zero);
        }
        // Each corner's stashed outputs, as their bits.
        let outputs = self.s.outputs.clone();
        let mut raw: Vec<Vec<[V; 3]>> = Vec::with_capacity(outputs.len());
        for (id, o) in outputs.iter().enumerate() {
            let mut cols = Vec::new();
            for col in 0..o.cols {
                let slot = self.cons.as_deref().expect("conservative").vertex_slot(id, col);
                let Some(slot) = slot else {
                    cols.push([zero; 3]);
                    continue;
                };
                let mut v = [zero; 3];
                for j in 0..3 {
                    let at = self.vertex_slot(b, corner[j], slot);
                    v[j] = self.s.m.load(b, at);
                }
                cols.push(v);
            }
            raw.push(cols);
        }
        let pos = outputs.iter().position(|o| o.kind == 3).ok_or("a mesh shader without a position")?;
        let clip: [[V; 4]; 3] = std::array::from_fn(|j| {
            std::array::from_fn(|c| {
                let x = raw[pos][c][j];
                self.s.m.cast(b, Cast::Bitcast, x, self.s.t.f32)
            })
        });
        let (width, height) = {
            let cr = self.x.mac.conservative.expect("asked");
            (cr.width as f32, cr.height as f32)
        };
        let g = {
            let mut em = Emit { s: &mut self.s, b };
            conservative_mesh::grow_triangle(&mut em, &clip, width, height)
        };
        culled = self.s.m.bin(b, Bin::Or, culled, g.culled);
        let cr = self.x.mac.conservative.expect("asked");
        let margins = {
            let mut em = Emit { s: &mut self.s, b };
            conservative_mesh::vertex_margins(&mut em, &g, &cr)
        };
        // The three vertices.
        let void = self.s.t.void;
        let three = self.s.m.i32(3);
        let base = self.s.m.bin(b, Bin::Mul, t, three);
        let mut vertex = [zero; 3];
        for (u, v) in vertex.iter_mut().enumerate() {
            let k = self.s.m.i32(u as u32);
            *v = self.s.m.bin(b, Bin::Add, base, k);
        }
        // Every value first, then the stores, vertex by vertex and an
        // element's channels side by side (as `Lower::export`: Metal's
        // converter makes one vector write of an element's channel stores,
        // and the Apple GPU compiler crashes on a channel computed between
        // two of them).
        let mut stores: Vec<(usize, usize, u8, V, bool)> = Vec::new();
        for (id, o) in outputs.iter().enumerate() {
            let blend = self.blend_of(o);
            for col in 0..o.cols {
                for u in 0..3 {
                    let x = if o.name == CONS_NAME && o.kind == 0 {
                        match (o.index, col) {
                            (0, c) => margins[u][usize::from(c)],
                            // The depth slope; the clip z and w.
                            (1, 3) => g.depth_reach,
                            (1, c) => margins[u][4 + usize::from(c)],
                            (_, c) => g.position[u][2 + usize::from(c.min(1))],
                        }
                    } else if id == pos {
                        g.position[u][usize::from(col)]
                    } else {
                        let bits = raw[id][usize::from(col)];
                        match blend {
                            Blend::First => bits[0],
                            Blend::Perspective | Blend::Linear => {
                                let w = if blend == Blend::Linear { g.linear[u] } else { g.persp[u] };
                                let w = if cr.clamp {
                                    let mut em = Emit { s: &mut self.s, b };
                                    conservative_mesh::clamped_weights(&mut em, &g, w)
                                } else {
                                    w
                                };
                                let f32t = self.s.t.f32;
                                let mut sum = self.s.m.f32(0);
                                for j in 0..3 {
                                    let f = self.s.m.cast(b, Cast::Bitcast, bits[j], f32t);
                                    let m = self.s.m.bin(b, Bin::Mul, w[j], f);
                                    sum = self.s.m.bin(b, Bin::Add, sum, m);
                                }
                                sum
                            }
                        }
                    };
                    let float = o.comp == 9;
                    let is_float = self.s.m.type_of(x) == self.s.t.f32;
                    let x = match (float, is_float) {
                        (true, false) => self.s.m.cast(b, Cast::Bitcast, x, self.s.t.f32),
                        (false, true) => self.s.m.cast(b, Cast::Bitcast, x, self.s.t.i32),
                        _ => x,
                    };
                    stores.push((u, id, col, x, float));
                }
                self.s.outputs[id].usage |= 1 << col;
            }
        }
        stores.sort_by_key(|&(u, id, col, ..)| (u, id, col));
        for (u, id, col, x, float) in stores {
            let args = [self.s.m.i32(id as u32), self.s.m.i32(0), self.s.m.i8(col), x, vertex[u]];
            let name = if float { "storeVertexOutput.f32" } else { "storeVertexOutput.i32" };
            self.s.op(b, name, Attr::NoUnwind, void, 171, &args);
        }
        // The primitive's own outputs.
        let prims = self.s.prims.clone();
        let mut prim_stores = Vec::new();
        for (id, o) in prims.iter().enumerate() {
            let pb = self.cons.as_deref().expect("conservative").pbase[id];
            for col in 0..o.cols {
                let at = self.prim_slot(b, p, pb + u32::from(col));
                let mut x = self.s.m.load(b, at);
                let float = o.comp == 9;
                if float {
                    x = self.s.m.cast(b, Cast::Bitcast, x, self.s.t.f32);
                }
                prim_stores.push((id, col, x, float));
                self.s.prims[id].usage |= 1 << col;
            }
        }
        for (id, col, x, float) in prim_stores {
            let args = [self.s.m.i32(id as u32), self.s.m.i32(0), self.s.m.i8(col), x, t];
            let name = if float { "storePrimitiveOutput.f32" } else { "storePrimitiveOutput.i32" };
            self.s.op(b, name, Attr::NoUnwind, void, 172, &args);
        }
        let mut args = vec![t];
        for v in vertex {
            args.push(self.s.m.select(b, culled, zero, v));
        }
        self.s.op(b, "emitIndices", Attr::NoUnwind, void, 169, &args);
        self.s.m.terminate(b, Term::Br(done));
        Ok(())
    }

    /// Pixel: first thing, a pixel whose square misses the conservative
    /// triangle is discarded.
    pub(super) fn cons_pixel_test(&mut self) {
        if !self.s.pixel || self.x.mac.conservative.is_none() {
            return;
        }
        let ids: Vec<usize> =
            (0..self.s.inputs.len()).filter(|&i| self.s.inputs[i].kind == 0 && self.s.inputs[i].name == CONS_NAME).collect();
        let cr = self.x.mac.conservative.expect("asked");
        let depth = cr.depth_clip;
        if ids.len() != cr.rows() as usize {
            return;
        }
        let e = self.s.entry;
        let (f32t, i32t, void) = (self.s.t.f32, self.s.t.i32, self.s.t.void);
        let zero = self.s.m.f32(0);
        let mut margins = [zero; 7];
        // The depth slope, the clip z and w.
        let (mut reach, mut zw) = (zero, [zero; 2]);
        for id in ids {
            let index = self.s.inputs[id].index as usize;
            for col in 0..self.s.inputs[id].cols {
                self.s.inputs[id].usage |= 1 << col;
                let args = [self.s.m.i32(id as u32), self.s.m.i32(0), self.s.m.i8(col), self.s.m.undef(i32t)];
                let v = self.s.op(e, "loadInput.f32", Attr::ReadNone, f32t, 4, &args);
                match (index, col) {
                    (0, c) => margins[usize::from(c)] = v,
                    (1, 3) => reach = v,
                    (1, c) => margins[4 + usize::from(c)] = v,
                    (_, c) => zw[usize::from(c.min(1))] = v,
                }
            }
        }
        let outside = {
            let mut em = Emit { s: &mut self.s, b: e };
            let square = conservative_mesh::margins_miss(&mut em, &margins);
            if depth {
                let clipped = conservative_mesh::depth_misses(&mut em, zw[0], zw[1], reach);
                em.or(square, clipped)
            } else {
                square
            }
        };
        self.s.op(e, "discard", Attr::NoUnwind, void, 82, &[outside]);
        self.has_discard = true;
    }
}
