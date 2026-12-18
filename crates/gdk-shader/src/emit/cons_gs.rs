// Conservative rasterization emulation for vertex programs: the geometry
// shader.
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
// * Mullion emulates conservative rasterization of vertex pipelines with a
//   geometry stage that grows each triangle (`conservative_triangle`,
//   `conservative_point` in src/airconv/dxbc_converter_gs.cpp, PRs #39, #41,
//   #43). Written for MacBox: a DXIL geometry shader made for the vertex
//   program's outputs, run by Metal's shader converter's geometry emulation
//   (as `rect::rectangle_gs`), with the math of `emit::conservative_mesh`
//   and the pixel shader's test of `lower::cons`.

//! Mac (`MACBOX_CONSERVATIVE_RASTER`): conservative rasterization of a
//! vertex pipeline's triangles. A geometry shader made for the vertex
//! program's outputs grows each triangle
//! ([`conservative_mesh::grow_triangle`]) and passes its corners relative to
//! each vertex ([`lower::CONS_ROW_KEY`]'s row), as the conservative mesh
//! epilogue does; the pixel shader, translated with the same row, discards
//! the pixels the triangle does not touch.

use super::conservative_mesh::{self, ConsRaster, Fp};
use super::container::SigElement;
use super::lower::{self, Emit};
use super::shader::Shader;
use crate::ShaderError;
use crate::dxbc::{Container, FourCC};

/// How an output is blended from the corners (as the conservative mesh
/// epilogue does, `lower::cons`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Blend {
    Perspective,
    Linear,
    First,
}

fn blend_of(e: &SigElement, interps: &[(String, u32, u8)]) -> Blend {
    if e.comp != 9 {
        return Blend::First;
    }
    match e.kind {
        // Position, clip and cull distances.
        3 | 6 | 7 => return Blend::Perspective,
        0 => {}
        _ => return Blend::First,
    }
    let name = e.name.to_ascii_uppercase();
    match interps.iter().find(|(n, i, _)| *n == name && *i == e.index).map(|&(_, _, m)| m) {
        Some(1) => Blend::First,
        Some(4 | 5 | 7) => Blend::Linear,
        _ => Blend::Perspective,
    }
}

/// The row the triangle's corners take after the outputs of the vertex
/// program `vs` (a host DXIL container) and the inputs of the pixel shader
/// `ps` (one too).
pub fn conservative_row(vs: &[u8], ps: &[u8]) -> Result<u32, ShaderError> {
    let mut row = 0;
    for (bytes, fourcc) in [(vs, FourCC::OSG1), (ps, FourCC::ISG1)] {
        let c = Container::parse(bytes)?;
        if let Some(part) = c.part(fourcc) {
            for e in super::signature(part.data)? {
                if let Some(r) = e.row {
                    row = row.max(r + 1);
                }
            }
        }
    }
    Ok(row)
}

/// The geometry shader that draws the triangles of the vertex program `vs`
/// (a host DXIL container; its output signature is the shader's input)
/// conservatively for `cons` (its viewport size; `slice` and `slices` are
/// not used): each triangle grown, its outputs blended as the pixel shader
/// interpolates them (`interps`, from `lower::take_pixel_interps`), and the
/// triangle's corners at row `row` ([`conservative_row`]).
pub fn conservative_gs(vs: &[u8], cons: ConsRaster, row: u32, interps: &[(String, u32, u8)]) -> Result<Vec<u8>, ShaderError> {
    let c = Container::parse(vs)?;
    let part = c.part(FourCC::OSG1).ok_or(ShaderError::Malformed("a vertex shader without outputs"))?;
    let mut elements = super::signature(part.data)?;
    elements.retain(|e| e.row.is_some());
    for e in &mut elements {
        e.usage = (1 << e.cols) - 1;
    }
    let pos = elements
        .iter()
        .position(|e| e.kind == 3 && e.cols == 4 && e.comp == 9)
        .ok_or(ShaderError::Malformed("conservative rasterization of a vertex shader without a position"))?;
    if row + cons.rows() > 32 {
        return Err(ShaderError::Malformed("conservative rasterization: no row is left for the triangle"));
    }
    let mut s = Shader::new(false);
    s.gs = Some(3);
    let b = s.entry;
    // Corner k's values, element by element, component by component.
    let mut corners: Vec<Vec<Vec<super::bitcode::V>>> = Vec::new();
    for k in 0..3u32 {
        let mut values = Vec::new();
        for (id, e) in elements.iter().enumerate() {
            let (ty, suffix) = if e.comp == 9 { (s.t.f32, ".f32") } else { (s.t.i32, ".i32") };
            let mut comps = Vec::new();
            for col in 0..e.cols {
                let args = [s.m.i32(id as u32), s.m.i32(0), s.m.i8(col), s.m.i32(k)];
                comps.push(s.op(b, &format!("loadInput{suffix}"), super::bitcode::Attr::ReadNone, ty, 4, &args));
            }
            values.push(comps);
        }
        corners.push(values);
    }
    let clip: [[super::bitcode::V; 4]; 3] = std::array::from_fn(|k| std::array::from_fn(|col| corners[k][pos][col]));
    let g = {
        let mut em = Emit { s: &mut s, b };
        conservative_mesh::grow_triangle(&mut em, &clip, cons.width as f32, cons.height as f32)
    };
    let margins = {
        let mut em = Emit { s: &mut s, b };
        conservative_mesh::vertex_margins(&mut em, &g, &cons)
    };
    let cons_elements = lower::cons_elements(row, &cons);
    let first_cons = elements.len();
    let mut outputs = elements.clone();
    outputs.extend(cons_elements.iter().cloned().map(|mut e| {
        e.usage = (1 << e.cols) - 1;
        e
    }));
    // Every value first, then each vertex's stores.
    let mut vertices: Vec<Vec<(usize, u8, super::bitcode::V, bool)>> = vec![Vec::new(); 3];
    for (u, stores) in vertices.iter_mut().enumerate() {
        for (id, e) in elements.iter().enumerate() {
            let blend = blend_of(e, interps);
            for col in 0..e.cols {
                let corner = |k: usize| corners[k][id][usize::from(col)];
                let x = if id == pos {
                    // A culled triangle: all three at its first corner (no
                    // area, nothing drawn).
                    let mut em = Emit { s: &mut s, b };
                    em.sel(g.culled, corner(0), g.position[u][usize::from(col)])
                } else {
                    match blend {
                        Blend::First => corner(0),
                        Blend::Perspective | Blend::Linear => {
                            let w = if blend == Blend::Linear { g.linear[u] } else { g.persp[u] };
                            let mut em = Emit { s: &mut s, b };
                            let w = if cons.clamp { conservative_mesh::clamped_weights(&mut em, &g, w) } else { w };
                            let mut sum = em.k(0.0);
                            for (j, &wj) in w.iter().enumerate() {
                                let m = em.mul(wj, corner(j));
                                sum = em.add(sum, m);
                            }
                            sum
                        }
                    }
                };
                stores.push((id, col, x, e.comp == 9));
            }
        }
        for (n, e) in cons_elements.iter().enumerate() {
            for col in 0..e.cols {
                let x = match (e.index, col) {
                    (0, c) => margins[u][usize::from(c)],
                    (1, 3) => g.depth_reach,
                    (1, c) => margins[u][4 + usize::from(c)],
                    (_, c) => g.position[u][2 + usize::from(c.min(1))],
                };
                stores.push((first_cons + n, col, x, true));
            }
        }
    }
    for stores in vertices {
        for (id, col, x, float) in stores {
            let suffix = if float { ".f32" } else { ".i32" };
            let args = [s.m.i32(id as u32), s.m.i32(0), s.m.i8(col), x];
            s.op(b, &format!("storeOutput{suffix}"), super::bitcode::Attr::NoUnwind, s.t.void, 5, &args);
        }
        let stream = [s.m.i8(0)];
        s.op(b, "emitStream", super::bitcode::Attr::NoUnwind, s.t.void, 97, &stream);
    }
    let stream = [s.m.i8(0)];
    s.op(b, "cutStream", super::bitcode::Attr::NoUnwind, s.t.void, 98, &stream);
    s.inputs = elements;
    s.outputs = outputs;
    s.m.terminate(b, super::bitcode::Term::Ret);
    Ok(s.finish())
}
