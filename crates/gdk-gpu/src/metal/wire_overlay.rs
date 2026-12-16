//! mac: `MACBOX_WIRE_OVERLAY=1` (off by default): the scene's power lines
//! drawn again at output resolution, after the upscaler.
//!
//! The title draws wires (thin scene geometry) with conservative
//! rasterization, which Metal has not; at the 720p internal render they
//! break into dots, and the temporal upscaler cannot join them. With this
//! switch the recorder keeps every draw of a scene (wire) pipeline
//! (`MetalPipeline::raster.scene`) as a small stream of its own: the
//! program's root arguments and the draw (direct, mesh or indirect), with
//! their title-address fixups. The G-buffer does not get them
//! (`MACBOX_WIRE_OVERLAY_KEEP=1` keeps them there too). Right after the
//! FidelityFX upscale (`list::metal::temporal_upscale`, MetalFX) the kept
//! draws run again at the output size into a coverage target, each with
//! the same program and a fragment program of the bridge's
//! (`metal-bridge.sh`, graphics kind flag `0x100`) that tests the 720p
//! scene depth (the nearest of the 4 texels around the pixel; reversed
//! depth from the upscaler's flags) and writes a coverage weight. A
//! compute pass then darkens the upscaled colour toward
//! `MACBOX_WIRE_OVERLAY_COLOR` by that coverage (never brightens). This
//! happens before the title's post-processing and before frame
//! interpolation, so both see the wires.
//!
//! Knobs (read once):
//! - `MACBOX_WIRE_OVERLAY_COLOR=r,g,b`: linear HDR colour (default 0.03 each).
//! - `MACBOX_WIRE_OVERLAY_SAMPLES=1|4|9`: draws per wire at sub-pixel
//!   offsets, each adding 1/N coverage (antialiasing; default 4).
//! - `MACBOX_WIRE_OVERLAY_GAIN`: coverage multiplier (default 1.5): thin far
//!   wires stay visible.
//! - `MACBOX_WIRE_OVERLAY_BIAS`: relative depth tolerance (default 0.01).
//! - `MACBOX_WIRE_OVERLAY_FADE=<metres>`: fade wires out toward this view
//!   distance (0: off, the default; reversed depth only).
//! - `MACBOX_WIRE_OVERLAY_JITTER=1|-1|0`: remove the upscaler's jitter from
//!   the replay (1, default), add it (-1, if the sign is wrong), or keep it (0).
//! - `MACBOX_WIRE_OVERLAY_REPLAY=0` (debugging): keep the draws (and skip
//!   them in the G-buffer) but never replay them.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use super::stream::{Attachment, RenderStage, Stream};
use super::{Handle, Metal, Object, TextureArgs};
use crate::pipeline::metal::{MetalPipeline, Raster};

struct Config {
    on: bool,
    keep: bool,
    color: [f32; 3],
    gain: f32,
    bias: f32,
    fade: f32,
    jitter: f32,
    samples: Vec<(f32, f32)>,
}

fn env_f32(name: &str) -> Option<f32> {
    std::env::var(name).ok().and_then(|v| v.trim().parse::<f32>().ok()).filter(|f| f.is_finite())
}

fn config() -> &'static Config {
    static C: OnceLock<Config> = OnceLock::new();
    C.get_or_init(|| {
        let on = std::env::var("MACBOX_WIRE_OVERLAY").is_ok_and(|v| v.trim() == "1");
        let color = std::env::var("MACBOX_WIRE_OVERLAY_COLOR")
            .ok()
            .and_then(|v| {
                let parts: Vec<f32> = v.split(',').filter_map(|p| p.trim().parse::<f32>().ok()).collect();
                match parts.as_slice() {
                    [g] => Some([*g; 3]),
                    [r, g, b] => Some([*r, *g, *b]),
                    _ => None,
                }
            })
            .map_or([0.03; 3], |c| c.map(|x| x.max(0.0)));
        let n = std::env::var("MACBOX_WIRE_OVERLAY_SAMPLES").ok().and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(4);
        let c = Config {
            on,
            keep: std::env::var("MACBOX_WIRE_OVERLAY_KEEP").is_ok_and(|v| v.trim() == "1"),
            color,
            gain: env_f32("MACBOX_WIRE_OVERLAY_GAIN").map_or(1.5, |g| g.max(0.0)),
            bias: env_f32("MACBOX_WIRE_OVERLAY_BIAS").map_or(0.01, |b| b.clamp(0.0, 1.0)),
            fade: env_f32("MACBOX_WIRE_OVERLAY_FADE").map_or(0.0, |f| f.max(0.0)),
            jitter: env_f32("MACBOX_WIRE_OVERLAY_JITTER").map_or(1.0, |j| j.clamp(-1.0, 1.0)),
            samples: sample_offsets(n),
        };
        if c.on {
            tracing::warn!(
                keep = c.keep,
                color = ?c.color,
                samples = c.samples.len(),
                gain = c.gain,
                bias = c.bias,
                fade = c.fade,
                jitter = c.jitter,
                "metal: wire overlay on (MACBOX_WIRE_OVERLAY): scene wire draws replayed at output resolution after the upscaler"
            );
        }
        c
    })
}

/// Sub-pixel offsets (output pixels) of the `n` draws per wire: 1, a 2x2
/// grid or a 3x3 grid, centred on the pixel.
fn sample_offsets(n: u32) -> Vec<(f32, f32)> {
    let grid = match n {
        0 | 1 => 1,
        2..=4 => 2,
        _ => 3,
    };
    let step = 1.0 / grid as f32;
    let first = -0.5 + step / 2.0;
    (0..grid * grid).map(|i| (first + (i % grid) as f32 * step, first + (i / grid) as f32 * step)).collect()
}

/// `MACBOX_WIRE_OVERLAY=1`, read once. Off when the Metal 4 command path
/// (`MACBOX_METAL4_CMD`) encodes, which this does not cover.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let c = config();
        let mtl4 = std::env::var("MACBOX_METAL4_CMD").is_ok_and(|v| {
            let v = v.trim();
            !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("off") && !v.eq_ignore_ascii_case("false")
        });
        if c.on && mtl4 {
            tracing::warn!("metal: MACBOX_WIRE_OVERLAY is not supported with MACBOX_METAL4_CMD; off");
        }
        c.on && !mtl4
    })
}

/// `MACBOX_WIRE_OVERLAY_KEEP=1`: the G-buffer keeps the wire draws too.
pub(crate) fn keep() -> bool {
    config().keep
}

/// A wire draw kept for the overlay.
struct Capture {
    pipeline: &'static MetalPipeline,
    viewports: Vec<[f32; 6]>,
    stream: Stream,
}

/// Wire draws recorded since the last upscale. More than this many means
/// no upscale is taking them (the title does not use one): the oldest go.
const MOST: usize = 8192;

static PENDING: Mutex<Vec<Capture>> = Mutex::new(Vec::new());

/// Counters: draws kept, upscales that replayed, draws replayed, draws
/// dropped (too many pending, or no variant).
static KEPT: AtomicU64 = AtomicU64::new(0);
static REPLAYS: AtomicU64 = AtomicU64::new(0);
static REPLAYED: AtomicU64 = AtomicU64::new(0);
static DROPPED: AtomicU64 = AtomicU64::new(0);

/// Keeps a wire draw: `stream` holds its non-pixel stages' arguments and
/// the draw; `viewports` are the title's at the scene's size.
pub(crate) fn push(pipeline: &'static MetalPipeline, viewports: Vec<[f32; 6]>, stream: Stream) {
    KEPT.fetch_add(1, Ordering::Relaxed);
    let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if p.len() >= MOST {
        let n = p.len() / 2;
        p.drain(..n);
        DROPPED.fetch_add(n as u64, Ordering::Relaxed);
    }
    p.push(Capture { pipeline, viewports, stream });
}

/// What the overlay draws over: the upscaler's output and the scene depth.
pub(crate) struct Target {
    pub(crate) dst_resource_id: u64,
    pub(crate) dst_format: u64,
    pub(crate) depth_resource_id: u64,
    pub(crate) input: [u32; 2],
    pub(crate) output: [u32; 2],
    /// The upscaler's jitter (input pixels).
    pub(crate) jitter: [f32; 2],
    pub(crate) reversed: bool,
    pub(crate) near: f32,
}

/// The coverage target, per output size.
fn coverage(m: &Metal, w: u32, h: u32) -> Option<Object> {
    static TEX: Mutex<Option<(u32, u32, Object)>> = Mutex::new(None);
    let mut t = TEX.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((tw, th, o)) = *t
        && (tw, th) == (w, h)
    {
        return Some(o);
    }
    let made = m.texture(TextureArgs {
        kind: 2, // MTLTextureType2D
        format: super::format::mtl::R16_FLOAT,
        width: u64::from(w),
        height: u64::from(h),
        depth: 1,
        layers: 1,
        levels: 1,
        samples: 1,
        usage: 1 | 4, // shader read, render target
        storage: 2,   // private
        ..Default::default()
    })?;
    // An older one may still be in flight: it stays (sizes rarely change).
    *t = Some((w, h, made));
    Some(made)
}

const RESOLVE_MSL: &str = r#"
#include <metal_stdlib>
using namespace metal;
struct A {
    texture2d<half, access::read> cov;
#if DST_UINT
    texture2d<uint, access::read_write> dst;
#else
    texture2d<float, access::read_write> dst;
#endif
    uint2 size;
    float gain;
    float pad;
    float4 color;
};
static inline float3 unpack_rgb9e5(uint v) {
    float s = exp2(float(int(v >> 27u)) - 24.0f);
    return float3(float(v & 511u), float((v >> 9u) & 511u), float((v >> 18u) & 511u)) * s;
}
static inline uint pack_rgb9e5(float3 v) {
    float3 c = clamp(select(float3(0.0f), v, isfinite(v)), float3(0.0f), float3(65408.0f));
    float max_c = max(c.r, max(c.g, c.b));
    int exp_shared = max(-16, (max_c > 0.0f) ? int(floor(log2(max_c))) : -16) + 16;
    float denom = exp2(float(exp_shared - 24));
    int max_m = int(floor(max_c / denom + 0.5f));
    if (max_m == 512) { denom *= 2.0f; exp_shared += 1; }
    uint r = min(511u, uint(floor(c.r / denom + 0.5f)));
    uint g = min(511u, uint(floor(c.g / denom + 0.5f)));
    uint b = min(511u, uint(floor(c.b / denom + 0.5f)));
    return r | (g << 9u) | (b << 18u) | (uint(clamp(exp_shared, 0, 31)) << 27u);
}
kernel void main_cs(constant A &a [[buffer(2)]], uint2 p [[thread_position_in_grid]]) {
    if (any(p >= a.size)) return;
    float c = saturate(float(a.cov.read(p).r) * a.gain);
    if (c <= 0.0f) return;
#if DST_UINT
    float3 v = unpack_rgb9e5(a.dst.read(p).r);
    v = mix(v, min(v, a.color.rgb), c);
    a.dst.write(uint4(pack_rgb9e5(v), 0u, 0u, 0u), p);
#else
    float4 v = a.dst.read(p);
    v.rgb = mix(v.rgb, min(v.rgb, a.color.rgb), c);
    a.dst.write(v, p);
#endif
}
"#;

/// The compute pipeline that darkens the output by the coverage: for an
/// `R32Uint` (RGB9E5-packed, the MetalFX finish's) output, or a float one.
fn resolve_pipeline(m: &Metal, packed: bool) -> Option<Handle> {
    static P: [OnceLock<Option<Handle>>; 2] = [OnceLock::new(), OnceLock::new()];
    *P[usize::from(packed)].get_or_init(|| {
        let src = format!("#define DST_UINT {}\n{RESOLVE_MSL}", u8::from(packed));
        match m.compute_pipeline_msl(&src, [8, 8, 1]) {
            Ok(p) => Some(p.handle),
            Err(e) => {
                tracing::warn!(error = %e, packed, "metal: wire overlay resolve pipeline refused; the overlay is off");
                None
            }
        }
    })
}

fn put_u64(b: &mut [u8], at: usize, v: u64) {
    b[at..at + 8].copy_from_slice(&v.to_le_bytes());
}

fn put_f32(b: &mut [u8], at: usize, v: f32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

fn put_u32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// Records the overlay for the wire draws kept since the last upscale into
/// `s`, right after the upscale into the target; false when there was
/// nothing to draw (or no pipeline for it).
pub(crate) fn replay(s: &mut Stream, t: &Target) -> bool {
    let caps = std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()));
    // `MACBOX_WIRE_OVERLAY_REPLAY=0` (debugging): keep and drop, no replay.
    static REPLAY: OnceLock<bool> = OnceLock::new();
    if caps.is_empty() || !*REPLAY.get_or_init(|| !std::env::var("MACBOX_WIRE_OVERLAY_REPLAY").is_ok_and(|v| v.trim() == "0")) {
        return false;
    }
    let Some(m) = super::metal() else { return false };
    let items: Vec<Item> = caps
        .iter()
        .filter_map(|c| {
            Some(Item { pipeline: c.pipeline.wire_overlay()?, raster: c.pipeline.raster, viewports: &c.viewports, draw: &c.stream })
        })
        .collect();
    DROPPED.fetch_add((caps.len() - items.len()) as u64, Ordering::Relaxed);
    let Some(draws) = record(s, m, t, &items) else { return false };
    let n = REPLAYS.fetch_add(1, Ordering::Relaxed) + 1;
    let replayed = REPLAYED.fetch_add(items.len() as u64, Ordering::Relaxed) + items.len() as u64;
    if n == 1 || n % 600 == 0 {
        tracing::warn!(
            upscales = n,
            wires_this_frame = items.len(),
            overlay_draws = draws,
            kept = KEPT.load(Ordering::Relaxed),
            replayed,
            dropped = DROPPED.load(Ordering::Relaxed),
            "metal: wire overlay"
        );
    }
    true
}

/// One wire draw to replay: its overlay pipeline, raster state, the
/// title's viewports (scene size) and its arguments and draw.
pub(crate) struct Item<'a> {
    pub(crate) pipeline: Handle,
    pub(crate) raster: Raster,
    pub(crate) viewports: &'a [[f32; 6]],
    pub(crate) draw: &'a Stream,
}

/// Records the coverage pass of `items` and the resolve into the target;
/// the draws recorded, `None` when there is nothing to draw or no target.
pub(crate) fn record(s: &mut Stream, m: &Metal, t: &Target, items: &[Item]) -> Option<u64> {
    if items.is_empty() || t.input.contains(&0) || t.output.contains(&0) || t.depth_resource_id == 0 || t.dst_resource_id == 0 {
        return None;
    }
    let cfg = config();
    let packed = t.dst_format == super::format::mtl::R32_UINT;
    let (ow, oh) = (t.output[0], t.output[1]);
    let cov = coverage(m, ow, oh)?;
    let resolve = resolve_pipeline(m, packed)?;
    let sx = ow as f32 / t.input[0] as f32;
    let sy = oh as f32 / t.input[1] as f32;
    // The replay's viewport shift: the upscaler's output has no jitter.
    let shift = [-cfg.jitter * t.jitter[0] * sx, -cfg.jitter * t.jitter[1] * sy];
    let weight = 1.0 / cfg.samples.len() as f32;
    // struct WireArgs (metal-bridge.sh): depth, scale, offset, k, near,
    // fade, weight, flags.
    let mut frag = [0u8; 48];
    put_u64(&mut frag, 0, t.depth_resource_id);
    put_f32(&mut frag, 8, 1.0 / sx);
    put_f32(&mut frag, 12, 1.0 / sy);
    put_f32(&mut frag, 16, shift[0]);
    put_f32(&mut frag, 20, shift[1]);
    put_f32(&mut frag, 24, if t.reversed { 1.0 + cfg.bias } else { cfg.bias * 0.02 });
    put_f32(&mut frag, 28, t.near);
    put_f32(&mut frag, 32, if t.reversed && t.near > 0.0 { cfg.fade } else { 0.0 });
    put_f32(&mut frag, 36, weight);
    put_u32(&mut frag, 40, u32::from(t.reversed));
    let clear = Attachment { texture: cov.handle, level: 0, slice: 0, load: 1, store: 0 };
    s.pass(&[(clear, [0.0; 4])], None, None, (ow, oh), 1, 1);
    let mut current = None;
    let mut draws = 0u64;
    let mut vps: Vec<[f32; 6]> = Vec::new();
    for it in items {
        if current != Some(it.pipeline) {
            s.render_pipeline(it.pipeline, 0);
            s.args(RenderStage::Fragment, (0, 0), &frag);
            s.scissors(&[[0, 0, ow, oh]]);
            current = Some(it.pipeline);
        }
        let r = it.raster;
        s.raster(r.cull, r.winding, r.fill, [0.0; 3], r.clip);
        for &(ox, oy) in &cfg.samples {
            vps.clear();
            vps.extend(
                it.viewports.iter().map(|v| [v[0] * sx + shift[0] + ox, v[1] * sy + shift[1] + oy, v[2] * sx, v[3] * sy, v[4], v[5]]),
            );
            s.viewports(&vps);
            s.append(it.draw);
            draws += 1;
        }
    }
    s.end_pass();
    s.barrier();
    // struct A (RESOLVE_MSL): cov, dst, size, gain, pad, color.
    let mut args = [0u8; 48];
    put_u64(&mut args, 0, cov.resource_id);
    put_u64(&mut args, 8, t.dst_resource_id);
    put_u32(&mut args, 16, ow);
    put_u32(&mut args, 20, oh);
    put_f32(&mut args, 24, cfg.gain);
    for (i, c) in cfg.color.iter().enumerate() {
        put_f32(&mut args, 32 + 4 * i, *c);
    }
    s.dispatch(resolve, [8, 8, 1], (0, 0), &args, [ow.div_ceil(8), oh.div_ceil(8), 1]);
    s.barrier();
    Some(draws)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_grids_are_centred_in_the_pixel() {
        assert_eq!(sample_offsets(1), vec![(0.0, 0.0)]);
        assert_eq!(sample_offsets(4), vec![(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)]);
        let nine = sample_offsets(9);
        assert_eq!(nine.len(), 9);
        assert!(nine.iter().all(|&(x, y)| x.abs() < 0.5 && y.abs() < 0.5));
        assert!((nine.iter().map(|p| p.0).sum::<f32>()).abs() < 1e-5);
    }
}
