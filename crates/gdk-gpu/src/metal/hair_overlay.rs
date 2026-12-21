//! mac: `MACBOX_HAIR_OVERLAY=1` with `MACBOX_HAIR_OVERLAY_SHADERS=<path>`
//! (off by default): hair strand edges refined at output resolution after
//! the upscaler.
//!
//! A title may draw hair as strand geometry far thinner than a pixel at a
//! 720p internal render: the strands break into dots and the temporal
//! upscaler smears them into a soft band. The pipelines named in the local
//! shader list ([`super::shader_list`]; the strands' visibility or G-buffer
//! pass) keep their draws in the scene as they are, and the recorder also
//! keeps each one for this overlay (`crate::metal::wire_overlay::Capture`).
//! Right after the upscale they run again at the output size into a
//! coverage target, with the wire overlay's fragment program (depth tested
//! against the 720p scene depth) and sub-pixel offsets, so the target holds
//! each output pixel's strand coverage `c`.
//!
//! The image is not painted: a strand's colour comes from the image. A
//! compute pass (on a copy of the output) takes, in Reinhard space
//! (`v / (1 + v)`) over a small window, the hair colour `H` (pixels
//! weighted by coverage) and the background colour `B` (weighted by the
//! lack of it). The pixel's present place `e` on the line from `B` to `H`
//! is how much hair the upscaler left there; the pixel moves along that
//! line by `c - e` (gaps in a strand fill in, smear beside it fades) and
//! is clamped to the window's range, so it never leaves the colours around
//! it (no halos). Where `H` and `B` are alike (inside a dense mass of hair,
//! or a strand the low resolution lost entirely) nothing changes.
//!
//! Knobs (read once):
//! - `MACBOX_HAIR_OVERLAY_STRENGTH` (default 1): how far toward the
//!   coverage a pixel moves where strands are missing.
//! - `MACBOX_HAIR_OVERLAY_ERASE` (default 0.5): the same where the image
//!   has more hair than the strands cover (smear); 0 only adds.
//! - `MACBOX_HAIR_OVERLAY_SAMPLES=1|4|9` (default 4): coverage samples per
//!   pixel. 4 draws each strand draw once into a 4-sample target (the
//!   strand geometry is the cost); 1 and 9 draw it at that many sub-pixel
//!   offsets into a plain one (`MACBOX_HAIR_OVERLAY_MSAA=0` makes 4 that).
//! - `MACBOX_HAIR_OVERLAY_GAIN` (default 1), `_THIN` (default 0): coverage
//!   is `saturate((gain * c - thin) / (1 - thin))`; a thin > 0 narrows
//!   strands that the title widens to a pixel of its own resolution.
//! - `MACBOX_HAIR_OVERLAY_RADIUS=1|2|3` (default 2): window half-size.
//! - `MACBOX_HAIR_OVERLAY_BIAS` (default 0.01): relative depth tolerance.
//! - `MACBOX_HAIR_OVERLAY_DEBUG=1` paints the coverage magenta, `=2` the
//!   change (green: hair added, red: removed).
//! - `MACBOX_OVERLAY_TOGGLE=<path>` (shared, A/B): while it exists, off.

use std::sync::OnceLock;

use super::stream::Stream;
use super::wire_overlay::{Coverage, Item, Target, coverage_pass, put_f32, put_u32, put_u64, sample_offsets, scratch};
use super::{Handle, Metal};

pub(crate) struct Config {
    on: bool,
    pub(crate) strength: f32,
    pub(crate) erase: f32,
    pub(crate) gain: f32,
    pub(crate) thin: f32,
    pub(crate) radius: u32,
    pub(crate) bias: f32,
    pub(crate) debug: u32,
    pub(crate) samples: Vec<(f32, f32)>,
    /// The coverage target's sample count: 4 (one draw a strand draw) or 1.
    pub(crate) target_samples: u32,
}

fn env_f32(name: &str) -> Option<f32> {
    std::env::var(name).ok().and_then(|v| v.trim().parse::<f32>().ok()).filter(|f| f.is_finite())
}

pub(crate) fn config() -> &'static Config {
    static C: OnceLock<Config> = OnceLock::new();
    C.get_or_init(|| {
        let asked = std::env::var("MACBOX_HAIR_OVERLAY").is_ok_and(|v| v.trim() == "1");
        let n = std::env::var("MACBOX_HAIR_OVERLAY_SAMPLES").ok().and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(4);
        let msaa = (2..=4).contains(&n) && !std::env::var("MACBOX_HAIR_OVERLAY_MSAA").is_ok_and(|v| v.trim() == "0");
        let c = Config {
            on: asked && list().is_some(),
            strength: env_f32("MACBOX_HAIR_OVERLAY_STRENGTH").map_or(1.0, |v| v.clamp(0.0, 2.0)),
            erase: env_f32("MACBOX_HAIR_OVERLAY_ERASE").map_or(0.5, |v| v.clamp(0.0, 2.0)),
            gain: env_f32("MACBOX_HAIR_OVERLAY_GAIN").map_or(1.0, |v| v.max(0.0)),
            thin: env_f32("MACBOX_HAIR_OVERLAY_THIN").map_or(0.0, |v| v.clamp(0.0, 0.95)),
            radius: std::env::var("MACBOX_HAIR_OVERLAY_RADIUS").ok().and_then(|v| v.trim().parse::<u32>().ok()).map_or(2, |r| r.clamp(1, 3)),
            bias: env_f32("MACBOX_HAIR_OVERLAY_BIAS").map_or(0.01, |b| b.clamp(0.0, 1.0)),
            debug: std::env::var("MACBOX_HAIR_OVERLAY_DEBUG").ok().and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0).min(2),
            samples: sample_offsets(if msaa { 1 } else { n }),
            target_samples: if msaa { 4 } else { 1 },
        };
        if asked && !c.on {
            tracing::warn!("metal: MACBOX_HAIR_OVERLAY=1 needs MACBOX_HAIR_OVERLAY_SHADERS (a local shader list); off");
        }
        if c.on {
            tracing::warn!(
                strength = c.strength,
                erase = c.erase,
                gain = c.gain,
                thin = c.thin,
                radius = c.radius,
                samples = c.samples.len() as u32 * c.target_samples,
                msaa = c.target_samples > 1,
                bias = c.bias,
                debug = c.debug,
                "metal: hair overlay on (MACBOX_HAIR_OVERLAY): listed strand draws refine the upscaled image's edges"
            );
        }
        c
    })
}

/// The sample count of the hair coverage target (and of the listed
/// pipelines' overlay variants).
pub(crate) fn target_samples() -> u64 {
    u64::from(config().target_samples)
}

/// `MACBOX_HAIR_OVERLAY_SHADERS`: the hair pipelines' list, read once.
pub(crate) fn list() -> Option<&'static super::shader_list::ShaderList> {
    static L: OnceLock<Option<super::shader_list::ShaderList>> = OnceLock::new();
    L.get_or_init(|| super::shader_list::ShaderList::from_env("MACBOX_HAIR_OVERLAY_SHADERS")).as_ref()
}

/// `MACBOX_HAIR_OVERLAY=1` with a shader list, read once; off with the
/// Metal 4 command path, as the wire overlay.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let mtl4 = std::env::var("MACBOX_METAL4_CMD").is_ok_and(|v| {
            let v = v.trim();
            !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("off") && !v.eq_ignore_ascii_case("false")
        });
        config().on && !mtl4
    })
}

const REFINE_MSL: &str = r#"
#include <metal_stdlib>
using namespace metal;
struct A {
#if COV_MS
    texture2d_ms<half, access::read> cov;
#else
    texture2d<half, access::read> cov;
#endif
#if DST_UINT
    texture2d<uint, access::read> src;
    texture2d<uint, access::read_write> dst;
#else
    texture2d<float, access::read> src;
    texture2d<float, access::read_write> dst;
#endif
    uint2 size;
    float gain;
    float thin;
    float add;
    float erase;
    uint radius;
    uint debug;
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
static inline float3 tm(float3 v) { v = max(select(float3(0.0f), v, isfinite(v)), float3(0.0f)); return v / (1.0f + v); }
static inline float3 itm(float3 t) { t = clamp(t, float3(0.0f), float3(0.9999f)); return t / (1.0f - t); }
static inline float3 load(constant A &a, int2 q) {
    q = clamp(q, int2(0), int2(a.size) - 1);
#if DST_UINT
    return unpack_rgb9e5(a.src.read(uint2(q)).r);
#else
    return a.src.read(uint2(q)).rgb;
#endif
}
static inline float covat(constant A &a, int2 q) {
    q = clamp(q, int2(0), int2(a.size) - 1);
#if COV_MS
    float c = 0.25f * float(a.cov.read(uint2(q), 0).r + a.cov.read(uint2(q), 1).r + a.cov.read(uint2(q), 2).r + a.cov.read(uint2(q), 3).r);
    c *= a.gain;
#else
    float c = float(a.cov.read(uint2(q)).r) * a.gain;
#endif
    return saturate((c - a.thin) / max(1.0f - a.thin, 1e-3f));
}
// 8x8 threads per group; the group's window (apron 3) is read once into
// threadgroup memory, and a group with no coverage stops after that.
#define TG 8
#define AP 3
#define TW (TG + 2 * AP)
kernel void main_cs(constant A &a [[buffer(2)]], uint2 gid [[thread_position_in_grid]],
                    uint2 lid [[thread_position_in_threadgroup]], uint2 tg [[threadgroup_position_in_grid]]) {
    threadgroup half cv[TW * TW];
    threadgroup half3 cl[TW * TW];
    threadgroup atomic_uint any_cov;
    uint li = lid.y * TG + lid.x;
    if (li == 0u) atomic_store_explicit(&any_cov, 0u, memory_order_relaxed);
    threadgroup_barrier(mem_flags::mem_threadgroup);
    int2 origin = int2(tg * TG) - AP;
    bool mine = false;
    for (uint i = li; i < TW * TW; i += TG * TG) {
        float c = covat(a, origin + int2(i % TW, i / TW));
        cv[i] = half(c);
        mine = mine || c >= 1.0f / 64.0f;
    }
    if (mine) atomic_store_explicit(&any_cov, 1u, memory_order_relaxed);
    threadgroup_barrier(mem_flags::mem_threadgroup);
    if (atomic_load_explicit(&any_cov, memory_order_relaxed) == 0u) return;
    for (uint i = li; i < TW * TW; i += TG * TG)
        cl[i] = half3(tm(load(a, origin + int2(i % TW, i / TW))));
    threadgroup_barrier(mem_flags::mem_threadgroup);
    if (any(gid >= a.size)) return;
    int r = int(min(a.radius, uint(AP)));
    int2 c0i = int2(lid) + AP;
    // Hair colour: the window weighted by coverage.
    float cmax = 0.0f, wh = 0.0f;
    float3 h = 0.0f;
    for (int y = -r; y <= r; y++) {
        for (int x = -r; x <= r; x++) {
            int i = (c0i.y + y) * TW + c0i.x + x;
            float c = float(cv[i]);
            cmax = max(cmax, c);
            h += float3(cl[i]) * (c * c);
            wh += c * c;
        }
    }
    if (cmax < 1.0f / 64.0f || wh < 0.25f) return;
    h /= wh;
    // Background colour: the window weighted by the lack of coverage and,
    // since the upscaler smears hair into its neighbours, by how unlike the
    // hair colour each pixel is.
    float3 b = 0.0f, lo = 1.0f, hi = 0.0f;
    float wb = 0.0f, nb = 0.0f;
    for (int y = -r; y <= r; y++) {
        for (int x = -r; x <= r; x++) {
            int i = (c0i.y + y) * TW + c0i.x + x;
            float c = float(cv[i]);
            float3 t = float3(cl[i]);
            float3 u = t - h;
            float k = (1.0f - c) * (1.0f - c);
            float kb = k * (0.01f + dot(u, u));
            b += t * kb; wb += kb; nb += k;
            lo = min(lo, t); hi = max(hi, t);
        }
    }
    float c0 = float(cv[c0i.y * TW + c0i.x]);
    float3 o = tm(load(a, int2(gid)));
    float3 res = o;
    if (nb >= 0.25f && wb > 0.0f) {
        b /= wb;
        float3 d = h - b;
        float len2 = dot(d, d);
        if (len2 >= 1e-4f) {
            float e = saturate(dot(o - b, d) / len2);
            float delta = c0 - e;
            if (delta != 0.0f)
                res = clamp(o + (delta > 0.0f ? a.add : a.erase) * delta * d, min(lo, o), max(hi, o));
        }
    }
    if (a.debug == 1u) res = mix(o, float3(0.47f, 0.0f, 0.47f), c0);
    if (a.debug == 2u) {
        float l = dot(res - o, float3(0.33f));
        res = mix(o, l > 0.0f ? float3(0.0f, 0.47f, 0.0f) : float3(0.47f, 0.0f, 0.0f), saturate(abs(l) * 8.0f));
    }
    if (all(res == o)) return;
#if DST_UINT
    a.dst.write(uint4(pack_rgb9e5(itm(res)), 0u, 0u, 0u), gid);
#else
    float4 v = a.dst.read(gid);
    v.rgb = itm(res);
    a.dst.write(v, gid);
#endif
}
"#;

/// The refining compute pipeline, for an `R32Uint` (RGB9E5) or a float
/// output, and a 4-sample (`ms`) or plain coverage target.
fn refine_pipeline(m: &Metal, packed: bool, ms: bool) -> Option<Handle> {
    static P: [OnceLock<Option<Handle>>; 4] = [const { OnceLock::new() }; 4];
    *P[usize::from(packed) | usize::from(ms) << 1].get_or_init(|| {
        let src = format!("#define DST_UINT {}\n#define COV_MS {}\n{REFINE_MSL}", u8::from(packed), u8::from(ms));
        match m.compute_pipeline_msl(&src, [8, 8, 1]) {
            Ok(p) => Some(p.handle),
            Err(e) => {
                tracing::warn!(error = %e, packed, "metal: hair overlay refine pipeline refused; the hair overlay is off");
                None
            }
        }
    })
}

/// Records the hair coverage pass of `items` and the refinement of the
/// target; the draws recorded, `None` when there is nothing to draw.
pub(crate) fn record(s: &mut Stream, m: &Metal, t: &Target, items: &[Item]) -> Option<u64> {
    record_with(s, m, t, items, config())
}

/// [`record`] with these settings.
pub(crate) fn record_with(s: &mut Stream, m: &Metal, t: &Target, items: &[Item], cfg: &Config) -> Option<u64> {
    let (ow, oh) = (t.output[0], t.output[1]);
    if items.is_empty() || t.dst_resource_id == 0 || t.dst_handle == 0 || ow == 0 || oh == 0 {
        return None;
    }
    let packed = t.dst_format == super::format::mtl::R32_UINT;
    let ms = cfg.target_samples > 1;
    let cov = scratch(m, 1, super::format::mtl::R16_FLOAT, ow, oh, u64::from(cfg.target_samples))?;
    let copy = scratch(m, 2, t.dst_format, ow, oh, 1)?;
    let refine = refine_pipeline(m, packed, ms)?;
    let c = Coverage { target: cov, samples: &cfg.samples, bias: cfg.bias, fade: 0.0, jitter: 1.0, target_samples: cfg.target_samples };
    let draws = coverage_pass(s, t, items, &c)?;
    // The window reads neighbours: from a copy of the output.
    s.copy_texture((t.dst_handle, 0, 0), [0; 3], [ow, oh, 1], (copy.handle, 0, 0), [0; 3]);
    s.barrier();
    // struct A (REFINE_MSL): cov, src, dst, size, gain, thin, add, erase,
    // radius, debug.
    let mut args = [0u8; 64];
    put_u64(&mut args, 0, cov.resource_id);
    put_u64(&mut args, 8, copy.resource_id);
    put_u64(&mut args, 16, t.dst_resource_id);
    put_u32(&mut args, 24, ow);
    put_u32(&mut args, 28, oh);
    put_f32(&mut args, 32, cfg.gain);
    put_f32(&mut args, 36, cfg.thin);
    put_f32(&mut args, 40, cfg.strength);
    put_f32(&mut args, 44, cfg.erase);
    put_u32(&mut args, 48, cfg.radius);
    put_u32(&mut args, 52, cfg.debug);
    s.dispatch(refine, [8, 8, 1], (0, 0), &args, [ow.div_ceil(8), oh.div_ceil(8), 1]);
    s.barrier();
    Some(draws)
}

#[cfg(all(test, macbox_dxc_metal))]
impl Config {
    /// Default settings, for tests.
    pub(crate) fn for_test(msaa: bool) -> Config {
        let (samples, target_samples) = if msaa { (sample_offsets(1), 4) } else { (sample_offsets(4), 1) };
        Config { on: true, strength: 1.0, erase: 0.5, gain: 1.0, thin: 0.0, radius: 2, bias: 0.01, debug: 0, samples, target_samples }
    }
}
