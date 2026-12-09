# Metal: binocular/scope mask renders as a coarse mosaic

**Build:** `srt54558/macbox-gdk` @ `db8079ed` (beta) · Wine 26.3.0 built from CodeWeavers sources with `tools/macos/patches` · Metal backend
**Host:** MacBook Pro M4 Pro (16-core GPU), 24 GB, macOS 27.2.1 (26B131) · 1280x720 drawable · Series S · `balanced` preset

## Symptom

Chapter 1 (fishing) segment: hold Tab (LB) to open the equipment wheel, move the right stick onto the *binoculars* slot (keyboard stand-in: I/J/K/L), release Tab.
The full-screen scope mask is drawn as a **coarse mosaic** (a low-resolution image stretched over the screen), while UI, subtitles and the world behind it stay correct.
Frame rate is unaffected (13-25 native fps, same as the surrounding scene), no `gpu_errors`, no OOM, no first-chance exception.

## Evidence (MACBOX_LOG=info, MACBOX_METAL_STATS=1)

```
INFO gdk_gpu::metal::texture: MACBOX_METAL_MAX_TEX_DIM: capping streamed compressed mipmapped textures max_dim=256
WARN gdk_gpu::metal::texture: metal: texture remade memory=0x665b75000 old_format=130 new_format=130 w=1024 h=1024 d=1 ...
WARN gdk_gpu::metal::texture: metal: texture remade memory=0x665c75000 ... w=1024 h=1024 ...
WARN gdk_gpu::descriptor::metal: metal: a typed view outside any wrap address=0x86d770000 size=1175488 dxgi=12 vm_state="unmapped_phys_res"
```

- `format 130` is BC7: a single-mip 1024x1024 BC7 surface is ~1.05 MB, the same order as `size=1175488`.
- The five `texture remade` events all land in the window where this segment starts.

## Likely mechanism

### A. `MACBOX_METAL_MAX_TEX_DIM` demotes the mask texture

`crates/gdk-gpu/src/metal/texture.rs:1559` (`cap_mip_for_dims`) exempts only `mips <= 4`:

```rust
if cap == 0 || !compressed || mips <= 4 { return 0; }
// halve until <= cap, return the starting mip
```

A 1024x1024 BC7 mask with a full mip chain therefore starts allocating at mip 2 (256x256), and stretching 256px over the screen gives exactly the 4x4 block look.
It also explains why the UI and subtitles stay crisp (they are usually uncompressed or mips <= 4).

### B. Typed view into unmapped physical memory

`crates/gdk-gpu/src/descriptor/metal.rs:2845` logs the warning and returns `Err(3)`, so the slot keeps a stand-in (reads return zero/stale bytes).
If the mask descriptor takes that path the result is garbage rather than merely low resolution.

## How to tell A from B

| run | flag | expected |
|---|---|---|
| 1 | `--max-tex-dim 0` | mosaic disappears -> A |
| 2 | `--max-tex-dim 512` | blocks get 2x finer -> A |
| 3 | if 1 still breaks | B: rerun with `MACBOX_LOG=debug` and read `wrap_below`/`wrap_above` for that slot |

## Possible fixes

1. `MACBOX_METAL_MAX_TEX_DIM_EXCLUDE=<hash,...>` escape hatch (same style as `MACBOX_SKIP_PIPELINES`); cheapest and user-controllable.
2. Extend `cap_mip_for_dims` with a "full-screen sampling" exemption: textures whose `width*height` is close to the viewport area are not demoted.
3. For B: do not silently keep a stand-in; reuse the existing `meta.missed_va` mechanism so the slot is rebuilt once the pages arrive (or fall back to the nearest live wrap's valid prefix).

## Notes

- Workaround used while testing: `MACBOX_MLOCK_XMEM=0` (memory pressure), otherwise defaults.
- Text only; no game files, screenshots or binaries are attached.
