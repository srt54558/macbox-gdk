# Provenance: conservative rasterization emulation

MacBox's conservative rasterization emulation for mesh and vertex
pipelines (`MACBOX_CONSERVATIVE_RASTER=1` or `scene`; vertex pipelines
only with `MACBOX_CONSERVATIVE_VERTEX=1`) is adapted from Mullion.

- Source repository: https://github.com/dttdrv/mullion
- Commit: `4a1038d89a1cfbd5277b3aaa80a569d88f96be7b`
- License: GNU Lesser General Public License, version 2.1 (Mullion's
  `LICENSE`; Mullion is a fork of DXMT, which has the same license)
- Pull requests read: #39 (tier 1, vertex pipelines), #41 (tessellated
  triangles), #43 (tier 3: snapping, degenerate triangles, inner coverage),
  #142 (the pixels' hull at one sample)

Each file below has Mullion's license header and a provenance comment.

## License

The adapted files stay under the GNU Lesser General Public License, version
2.1 ([text](docs/licenses/LGPL-2.1.txt)), with Mullion's and DXMT's
copyright notices. This project is GPL-3.0-or-later. LGPL-2.1 section 3
lets a copy of LGPL-2.1 code be used under the GNU GPL version 2 or any
later version, so the files can be part of this project's GPL-3.0-or-later
work. The LGPL notices are kept so that the files can still be taken back
under their original license.

## Adapted pieces

| MacBox file | What | Mullion source |
| --- | --- | --- |
| `crates/gdk-shader/src/emit/conservative_mesh.rs` | `grow_triangle`: window coordinates snapped to 1/256 pixel, the homogeneous-barycentric matrix (Olano and Greer), the edges moved out by `1 + 1/64` pixel, the fallback to half of a box twice the triangle's box for sharp corners, the point weights | `conservative_triangle` (the non-hull path) and `conservative_weigh` in `src/airconv/dxbc_converter_gs.cpp` |
| `crates/gdk-shader/src/emit/conservative_mesh.rs` | `square_misses`: the separating-axis test of the pixel square (half size `0.5 + 1/256`) against the triangle | `conservative_overlap` in `src/airconv/dxbc_converter.cpp` |
| `crates/gdk-shader/src/emit/conservative_mesh.rs` | The constants `CONSERVATIVE_EYE` (1e-6), `CONSERVATIVE_GROW` (1 + 1/64), `CONSERVATIVE_HALF` (0.5 + 1/256) | the same functions |
| `crates/gdk-shader/src/emit/cons_gs.rs` | The vertex path: a geometry stage grows each triangle and passes the corners' outputs blended (flat and integer ones from the first corner) | `conservative_triangle` and `conservative_point` in `src/airconv/dxbc_converter_gs.cpp` (PR #39) |
| `crates/gdk-shader/src/emit/lower/cons.rs` | The design of the mesh path: outputs and primitive indices are stashed in threadgroup memory, then each thread exports one triangle with three vertices of its own and blends the corners' outputs (flat and integer outputs come from the first corner); the pixel shader discards pixels whose square misses the triangle | `io_binding_map::ConservativeMesh` and the `export_conservative_mesh` epilogue in `src/airconv/dxil_converter.cpp`; `conservative_point` in `src/airconv/dxbc_converter_gs.cpp` |

## What MacBox changed

- The math is generic over a small trait (`Fp`). The same code is emitted as
  DXIL and run on the host by the unit tests.
- The triangle is not clipped to the depth range first. If a corner is at or
  behind the eye, the triangle is drawn as it is and the pixel test keeps
  every pixel.
- The grown points keep a real w. Mullion gives them a w of 1 and divides in
  the pixel shader. In MacBox, attributes are blended by homogeneous
  barycentrics, so the pixel shader only adds the test. If the plane is
  behind the eye at a grown point (a steep, tiny triangle), the points are
  placed in the window with a w of 1, and the attributes of that triangle
  are interpolated without perspective. A grown point's position is its
  window point times the plane's w there, not the corners blended by the
  weights: for a far sliver, the weights' rounding moved the blended points
  hundreds of pixels, and the pixel test then kept pixels away from the
  triangle and lost pixels on it.
- The edges moved out are used only when every moved corner is within the
  box's width (height) of the box. Otherwise the half of a box twice the
  triangle's box is used. Mullion has no such bound: a sliver's moved
  corners land thousands of pixels out, where the weights lose the
  attributes' precision.
- The pixel shader gets the triangle's corners relative to each vertex,
  interpolated without perspective (`VCONS`). It does not get window
  coordinates and its position.
- If a group's triangles do not fit one Metal mesh (at most 256 vertices,
  three for each triangle), the draw is made once for each slice, with one
  pipeline for each slice. Mullion launches one threadgroup for each slice
  from an object function instead.
- Depth: Metal would clip the grown triangle against the depth range, while
  D3D clips the original triangle and then covers every pixel it touches
  (a steep sliver's grown triangle was cut back to about the sliver). When
  the pipeline clips depth, the emulated draw clamps depth instead and the
  pixel shader discards a pixel whose square has no depth in range (the
  clip z and w with perspective, and the plane's slope, in `VCONS`).
- A triangle that snapping to 1/256 pixel takes the area of is drawn (tier 2
  and 3, the console's), not culled.
- The vertex path is a DXIL geometry shader made for the vertex program's
  outputs, run by Metal's shader converter's geometry emulation, with the
  same math and pixel test as the mesh path. Only triangle lists without an
  input layout.
- Only the tier 1 grown-triangle path is ported. Mullion's one-sample hull
  (#142), tier 3 inner coverage (#43), and the geometry and tessellation
  paths (#41) are not ported.

## Not copied

No Mullion test, build file, or other source file is copied.
