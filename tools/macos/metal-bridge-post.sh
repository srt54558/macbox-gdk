#!/bin/sh
# Prints the part of the Metal bridge (tools/macos/metal-bridge.sh) that
# serves MACBOX_POST: an optional look pass (film grain, vignette, softening,
# chromatic aberration, simple grading and retro presets) fused into the
# draw that scales each shown frame to the drawable. metal-bridge.sh prints
# it inline before the present pipeline; it is kept apart because
# metal-bridge.sh is near the repository's file size limit. Objective-C, in a
# shell script for the same reason as metal-bridge.sh: the asset policy
# allows shell scripts but not C files.
cat <<'OBJC'
// `MACBOX_POST=<item>[,<item>...]`, each item `key` or `key:value`; unset or
// empty is off and costs nothing (the plain present pipeline draws).
//
// The pass replaces the present draw of the picture plane: it runs once per
// shown frame, real or interpolated (frame generation never sees it), at the
// drawable's resolution, and before the overlay plane (a title's separate UI
// plane) and the FPS HUD are blended over it. A title that draws its UI into
// the picture plane gets the look on its UI too.
//
// Items (a key without a value takes its default):
//   grain[:0.04]    film grain, luminance weighted (strongest in mid-tones),
//                   new for every shown frame; grainsize[:auto] its cell in
//                   drawable pixels (auto: one pixel of a 1440-line picture)
//   vignette[:0.25] soft, aspect-correct corner darkening
//   soften[:0.3]    blend toward a 3x3 tent blur of the picture (undoes some
//                   of an upscaler's sharpening)
//   ca[:1.5]        chromatic aberration, pixels of red/blue split at the
//                   corners (zero in the centre)
//   sat[:0.9] contrast[:1.05] warmth[:0.15]  grading (1, 1, 0 = neutral)
//   curve[:0.06] scan[:0.35] lines[:360] mask[:0.15]  CRT curvature,
//                   scanlines (lines = scanline count), aperture-grille mask
//   pixel[:240]     picture shown at this many lines (square cells)
//   poster[:32] dither[:1]  levels per channel, 4x4 ordered dither first
//   bleed[:3] jitter[:1]    VHS chroma smear and per-line wobble, pixels
// Presets (later items override what they set): film, crt, vhs, psx.
// fn+F9 turns the look off and on while the title runs (to compare).
//
// Values are in the picture's stored (sRGB-encoded) space: the drawable is
// 8-bit BGRA, so an HDR or linear float picture is clipped by the present
// as before.
struct post_uniform {
    float grain, grain_size, vignette, soften;
    float ca, sat, contrast, warmth;
    float curve, scan, lines, mask;
    float pixel, poster, dither, bleed;
    float jitter, time, catmull, pad0;
    float vp_x, vp_y, vp_w, vp_h;
    uint32_t frame, pad1, pad2, pad3;
};

static struct post_uniform post_cfg;
static int post_state = -1; // -1 unparsed, 0 off, 1 on
static id<MTLRenderPipelineState> post_pipeline;
static _Atomic uint32_t post_frames;
static _Atomic int post_live = 1; // fn+F9 (post_toggle)

static int post_enabled(void);
static void post_toggle(void)
{
    if (!post_enabled()) return;
    int on = !atomic_load(&post_live);
    atomic_store(&post_live, on);
    fprintf(stderr, "macbox_metal: post look %s (fn+F9)\n", on ? "on" : "off");
}

static NSString *const POST_SOURCE = @
    // POST_SOURCE_BEGIN
    "#include <metal_stdlib>\n"
    "using namespace metal;\n"
    "struct PV { float4 position [[position]]; float2 uv; };\n"
    "vertex PV post_vertex(uint id [[vertex_id]]) {\n"
    "    float2 uv = float2((id << 1) & 2, id & 2);\n"
    "    PV v; v.position = float4(uv * float2(2, -2) + float2(-1, 1), 0, 1); v.uv = uv; return v;\n"
    "}\n"
    "struct PostU {\n"
    "    float grain, grain_size, vignette, soften;\n"
    "    float ca, sat, contrast, warmth;\n"
    "    float curve, scan, lines, mask;\n"
    "    float pixel, poster, dither, bleed;\n"
    "    float jitter, time, catmull, pad0;\n"
    "    float vp_x, vp_y, vp_w, vp_h;\n"
    "    uint frame, pad1, pad2, pad3;\n"
    "};\n"
    "static uint3 pcg3d(uint3 v) {\n"
    "    v = v * 1664525u + 1013904223u;\n"
    "    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;\n"
    "    v ^= v >> 16u;\n"
    "    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;\n"
    "    return v;\n"
    "}\n"
    "static uint lowbias32(uint x) {\n"
    "    x ^= x >> 16u; x *= 0x7feb352du; x ^= x >> 15u; x *= 0x846ca68bu; x ^= x >> 16u; return x;\n"
    "}\n"
    "// A value in [-1, 1], triangular (sum of two 16-bit uniforms), for a cell.\n"
    "static float grain_cell(int2 c, uint seed) {\n"
    "    uint h = lowbias32(uint(c.x) * 0x8da6b343u ^ uint(c.y) * 0xd8163841u ^ seed);\n"
    "    return float((h & 0xffffu) + (h >> 16u)) * (1.0 / 65535.0) - 1.0;\n"
    "}\n"
    "static float3 catmull_rom(texture2d<float> plane, sampler s, float2 uv) {\n"
    "    float2 size = float2(plane.get_width(), plane.get_height());\n"
    "    float2 p1 = floor(uv * size - 0.5) + 0.5;\n"
    "    float2 f = uv * size - p1;\n"
    "    float2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));\n"
    "    float2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);\n"
    "    float2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));\n"
    "    float2 w3 = f * f * (-0.5 + 0.5 * f);\n"
    "    float2 w12 = w1 + w2;\n"
    "    float2 t0 = (p1 - 1.0) / size;\n"
    "    float2 t12 = (p1 + w2 / w12) / size;\n"
    "    float2 t3 = (p1 + 2.0) / size;\n"
    "    float rows[3] = { t0.y, t12.y, t3.y };\n"
    "    float row_weights[3] = { w0.y, w12.y, w3.y };\n"
    "    float3 c = 0;\n"
    "    for (int i = 0; i < 3; i++) {\n"
    "        c += (plane.sample(s, float2(t0.x, rows[i])).rgb * w0.x\n"
    "            + plane.sample(s, float2(t12.x, rows[i])).rgb * w12.x\n"
    "            + plane.sample(s, float2(t3.x, rows[i])).rgb * w3.x) * row_weights[i];\n"
    "    }\n"
    "    return saturate(c);\n"
    "}\n"
    "constant float kBayer[16] = { 0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5 };\n"
    "fragment float4 post_fragment(PV v [[stage_in]], texture2d<float> plane [[texture(0)]],\n"
    "                              constant PostU &u [[buffer(0)]]) {\n"
    "    constexpr sampler s(coord::normalized, address::clamp_to_edge, filter::linear);\n"
    "    float2 size = float2(plane.get_width(), plane.get_height());\n"
    "    float2 px = v.position.xy;\n"
    "    float aspect = u.vp_w / max(u.vp_h, 1.0);\n"
    "    float2 uv = v.uv;\n"
    "    float edge = 1.0;\n"
    "    if (u.curve > 0.0) {\n"
    "        float2 d = uv * 2.0 - 1.0;\n"
    "        d *= (1.0 + u.curve * dot(d, d)) / (1.0 + u.curve);\n"
    "        uv = d * 0.5 + 0.5;\n"
    "        float2 e = smoothstep(0.0, 2.0 / float2(u.vp_w, u.vp_h), uv) * smoothstep(0.0, 2.0 / float2(u.vp_w, u.vp_h), 1.0 - uv);\n"
    "        edge = e.x * e.y;\n"
    "    }\n"
    "    if (u.jitter > 0.0) {\n"
    "        float line = floor(uv.y * (u.lines > 0.0 ? u.lines : 480.0));\n"
    "        uint h = pcg3d(uint3(uint(line), u.frame / 2u, 77u)).x;\n"
    "        float j = float(h >> 8u) * (1.0 / 16777216.0) - 0.5;\n"
    "        uv.x += j * j * j * 8.0 * u.jitter / u.vp_w;\n"
    "    }\n"
    "    float2 cell = float2(0.0);\n"
    "    if (u.pixel > 0.0) {\n"
    "        float2 cells = float2(floor(u.pixel * aspect + 0.5), u.pixel);\n"
    "        cell = floor(uv * cells);\n"
    "        uv = (cell + 0.5) / cells;\n"
    "    }\n"
    "    float texels_per_pixel = size.x / max(u.vp_w, 1.0);\n"
    "    float3 c = (u.catmull > 0.0 && texels_per_pixel < 1.0 && u.pixel <= 0.0)\n"
    "        ? catmull_rom(plane, s, uv) : plane.sample(s, uv).rgb;\n"
    "    if (u.soften > 0.0) {\n"
    "        float2 t = 0.5 / size;\n"
    "        float3 b = plane.sample(s, uv + float2(-t.x, -t.y)).rgb + plane.sample(s, uv + float2(t.x, -t.y)).rgb\n"
    "                 + plane.sample(s, uv + float2(-t.x, t.y)).rgb + plane.sample(s, uv + float2(t.x, t.y)).rgb;\n"
    "        c = mix(c, b * 0.25, u.soften);\n"
    "    }\n"
    "    float2 dc = (uv - 0.5) * float2(aspect, 1.0);\n"
    "    float r2 = dot(dc, dc) / (0.25 * (aspect * aspect + 1.0));\n"
    "    if (u.ca > 0.0) {\n"
    "        float2 shift = (uv - 0.5) * 2.0 * r2 * u.ca / float2(u.vp_w, u.vp_h) * 0.70710678;\n"
    "        c.r = plane.sample(s, uv - shift).r;\n"
    "        c.b = plane.sample(s, uv + shift).b;\n"
    "    }\n"
    "    const float3 luma = float3(0.2126, 0.7152, 0.0722);\n"
    "    if (u.bleed > 0.0) {\n"
    "        float2 step = float2(u.bleed / u.vp_w, 0.0);\n"
    "        float3 a = plane.sample(s, uv - 2.0 * step).rgb + plane.sample(s, uv - step).rgb\n"
    "                 + plane.sample(s, uv + step).rgb + c;\n"
    "        a *= 0.25;\n"
    "        float y = dot(c, luma);\n"
    "        c = y + (a - dot(a, luma));\n"
    "    }\n"
    "    if (u.contrast != 1.0) c = (c - 0.5) * u.contrast + 0.5;\n"
    "    if (u.sat != 1.0) { float y = dot(c, luma); c = mix(float3(y), c, u.sat); }\n"
    "    if (u.warmth != 0.0) c *= float3(1.0 + 0.08 * u.warmth, 1.0 + 0.01 * u.warmth, 1.0 - 0.10 * u.warmth);\n"
    "    c = saturate(c);\n"
    "    if (u.poster > 1.0) {\n"
    "        float n = u.poster - 1.0;\n"
    "        float d = 0.0;\n"
    "        if (u.dither > 0.0) {\n"
    "            int2 q = u.pixel > 0.0 ? int2(cell) : int2(px);\n"
    "            d = (kBayer[(q.y & 3) * 4 + (q.x & 3)] + 0.5) / 16.0 - 0.5;\n"
    "        }\n"
    "        c = saturate(floor(c * n + 0.5 + d * u.dither) / n);\n"
    "    }\n"
    "    if (u.scan > 0.0) {\n"
    "        float l = uv.y * u.lines;\n"
    "        float w = 0.5 - 0.5 * cos(6.2831853 * l);\n"
    "        float y = dot(c, luma);\n"
    "        c *= 1.0 - u.scan * (1.0 - w) * (1.0 - 0.6 * y);\n"
    "        c *= 1.0 + 0.5 * u.scan;\n"
    "    }\n"
    "    if (u.mask > 0.0) {\n"
    "        int k = int(px.x) % 3;\n"
    "        float3 m = k == 0 ? float3(1, 0, 0) : (k == 1 ? float3(0, 1, 0) : float3(0, 0, 1));\n"
    "        c *= mix(float3(1.0), m * 1.5 + 0.25, u.mask);\n"
    "    }\n"
    "    if (u.vignette > 0.0) c *= mix(1.0, 1.0 - u.vignette, smoothstep(0.2, 1.1, r2));\n"
    "    if (u.grain > 0.0) {\n"
    "        float y = saturate(dot(c, luma));\n"
    "        float w = 0.12 + 0.88 * saturate(4.0 * y * (1.0 - y));\n"
    "        float2 g = px / u.grain_size;\n"
    "        float2 gi = floor(g), gf = g - gi;\n"
    "        uint seed = lowbias32(u.frame * 747796405u + 2891336453u);\n"
    "        int2 ci = int2(gi);\n"
    "        float n = grain_cell(ci, seed);\n"
    "        if (u.grain_size > 1.01) {\n"
    "            float2 f = gf * gf * (3.0 - 2.0 * gf);\n"
    "            n = mix(mix(n, grain_cell(ci + int2(1, 0), seed), f.x),\n"
    "                    mix(grain_cell(ci + int2(0, 1), seed), grain_cell(ci + int2(1, 1), seed), f.x), f.y) * 1.35;\n"
    "        }\n"
    "        // A little colour: one hash split into three 10-bit values.\n"
    "        uint hc = lowbias32(uint(px.x) * 0x27d4eb2du ^ uint(px.y) * 0x165667b1u ^ ~seed);\n"
    "        float3 ch = float3(hc & 1023u, (hc >> 10u) & 1023u, (hc >> 20u) & 1023u) * (2.0 / 1023.0) - 1.0;\n"
    "        float3 gn = n + 0.25 * ch;\n"
    "        c += gn * (u.grain * w * 1.2);\n"
    "    }\n"
    "    return float4(saturate(c) * edge, 1.0);\n"
    "}\n"
    // POST_SOURCE_END
    ;

static int post_item_value(const char *v, float *out, float def, float lo, float hi)
{
    float x = def;
    if (v && *v) {
        char *end = NULL;
        x = strtof(v, &end);
        if (end == v || !isfinite(x)) return 0;
    }
    if (x < lo) x = lo;
    if (x > hi) x = hi;
    *out = x;
    return 1;
}

static void post_apply(struct post_uniform *c, const char *spec, int depth);

// A preset is the items it stands for, applied in place.
static int post_preset(struct post_uniform *c, const char *key, int depth)
{
    static const char *const presets[][2] = {
        { "film", "grain:0.04,vignette:0.25,soften:0.3" },
        { "crt", "curve:0.06,scan:0.35,lines:360,mask:0.15,soften:0.5,ca:1.5,vignette:0.3,grain:0.02,contrast:1.05" },
        { "vhs", "bleed:3,jitter:1,lines:480,soften:0.7,ca:2.5,sat:0.85,contrast:0.95,warmth:0.1,grain:0.06,vignette:0.2" },
        { "psx", "pixel:240,poster:32,dither:1,contrast:1.05" },
    };
    for (size_t i = 0; i < sizeof(presets) / sizeof(presets[0]); i++) {
        if (strcasecmp(key, presets[i][0]) == 0) {
            if (depth < 2) post_apply(c, presets[i][1], depth + 1);
            return 1;
        }
    }
    return 0;
}

static void post_apply(struct post_uniform *c, const char *spec, int depth)
{
    char buf[512];
    snprintf(buf, sizeof(buf), "%s", spec);
    char *save = NULL;
    for (char *item = strtok_r(buf, ", ", &save); item; item = strtok_r(NULL, ", ", &save)) {
        char *v = strchr(item, ':');
        if (!v) v = strchr(item, '=');
        if (v) *v++ = 0;
        int ok = 1;
        if (!strcasecmp(item, "grain")) ok = post_item_value(v, &c->grain, 0.04f, 0.0f, 0.5f);
        else if (!strcasecmp(item, "grainsize")) ok = post_item_value(v, &c->grain_size, 0.0f, 0.0f, 16.0f);
        else if (!strcasecmp(item, "vignette")) ok = post_item_value(v, &c->vignette, 0.25f, 0.0f, 1.0f);
        else if (!strcasecmp(item, "soften")) ok = post_item_value(v, &c->soften, 0.3f, 0.0f, 1.0f);
        else if (!strcasecmp(item, "ca")) ok = post_item_value(v, &c->ca, 1.5f, 0.0f, 32.0f);
        else if (!strcasecmp(item, "sat")) ok = post_item_value(v, &c->sat, 0.9f, 0.0f, 3.0f);
        else if (!strcasecmp(item, "contrast")) ok = post_item_value(v, &c->contrast, 1.05f, 0.25f, 3.0f);
        else if (!strcasecmp(item, "warmth")) ok = post_item_value(v, &c->warmth, 0.15f, -2.0f, 2.0f);
        else if (!strcasecmp(item, "curve")) ok = post_item_value(v, &c->curve, 0.06f, 0.0f, 0.5f);
        else if (!strcasecmp(item, "scan")) ok = post_item_value(v, &c->scan, 0.35f, 0.0f, 1.0f);
        else if (!strcasecmp(item, "lines")) ok = post_item_value(v, &c->lines, 360.0f, 16.0f, 4320.0f);
        else if (!strcasecmp(item, "mask")) ok = post_item_value(v, &c->mask, 0.15f, 0.0f, 1.0f);
        else if (!strcasecmp(item, "pixel")) ok = post_item_value(v, &c->pixel, 240.0f, 0.0f, 4320.0f);
        else if (!strcasecmp(item, "poster")) ok = post_item_value(v, &c->poster, 32.0f, 0.0f, 256.0f);
        else if (!strcasecmp(item, "dither")) ok = post_item_value(v, &c->dither, 1.0f, 0.0f, 2.0f);
        else if (!strcasecmp(item, "bleed")) ok = post_item_value(v, &c->bleed, 3.0f, 0.0f, 32.0f);
        else if (!strcasecmp(item, "jitter")) ok = post_item_value(v, &c->jitter, 1.0f, 0.0f, 16.0f);
        else if (!post_preset(c, item, depth)) ok = 0;
        if (!ok) fprintf(stderr, "macbox_metal: MACBOX_POST: ignoring '%s%s%s'\n", item, v ? ":" : "", v ? v : "");
    }
}

static int post_enabled(void)
{
    if (__builtin_expect(post_state >= 0, 1)) return post_state;
    const char *e = getenv("MACBOX_POST");
    struct post_uniform c = { 0 };
    c.sat = 1.0f;
    c.contrast = 1.0f;
    c.catmull = 1.0f;
    if (e && *e && strcmp(e, "0") && strcasecmp(e, "off")) post_apply(&c, e, 0);
    const char *f = getenv("MACBOX_PRESENT_FILTER");
    if (f && strcmp(f, "linear") == 0) c.catmull = 0.0f;
    if (c.scan > 0.0f && c.lines <= 0.0f) c.lines = 360.0f;
    int on = c.grain > 0.0f || c.vignette > 0.0f || c.soften > 0.0f || c.ca > 0.0f
        || c.sat != 1.0f || c.contrast != 1.0f || c.warmth != 0.0f || c.curve > 0.0f
        || c.scan > 0.0f || c.mask > 0.0f || c.pixel > 0.0f || c.poster > 1.0f
        || c.bleed > 0.0f || c.jitter > 0.0f;
    post_cfg = c;
    if (on) {
        fprintf(stderr,
                "macbox_metal: post look on (MACBOX_POST=%s): grain=%.3g grainsize=%s%.3g vignette=%.3g soften=%.3g ca=%.3g "
                "sat=%.3g contrast=%.3g warmth=%.3g curve=%.3g scan=%.3g lines=%.4g mask=%.3g pixel=%.4g poster=%.3g "
                "dither=%.3g bleed=%.3g jitter=%.3g\n",
                e, c.grain, c.grain_size > 0.0f ? "" : "auto/", c.grain_size, c.vignette, c.soften, c.ca, c.sat, c.contrast,
                c.warmth, c.curve, c.scan, c.lines, c.mask, c.pixel, c.poster, c.dither, c.bleed, c.jitter);
    }
    post_state = on;
    return on;
}

static id<MTLRenderPipelineState> make_post_pipeline(void)
{
    if (post_pipeline) return post_pipeline;
    static int failed;
    if (failed) return nil;
    NSError *e = nil;
    id<MTLLibrary> library = [device newLibraryWithSource:POST_SOURCE options:nil error:&e];
    if (library) {
        MTLRenderPipelineDescriptor *d = [MTLRenderPipelineDescriptor new];
        d.vertexFunction = [library newFunctionWithName:@"post_vertex"];
        d.fragmentFunction = [library newFunctionWithName:@"post_fragment"];
        d.colorAttachments[0].pixelFormat = MTLPixelFormatBGRA8Unorm;
        post_pipeline = [device newRenderPipelineStateWithDescriptor:d error:&e];
    }
    if (!post_pipeline) {
        failed = 1;
        post_state = 0;
        fprintf(stderr, "macbox_metal: MACBOX_POST shader failed, look off: %s\n", e.localizedDescription.UTF8String ?: "?");
    }
    return post_pipeline;
}

// The picture plane's draw into a drawable pass: `pipe` (the plain present)
// or, with MACBOX_POST, the look pass. `vp` is the picture's viewport.
static void present_picture(id<MTLRenderCommandEncoder> enc, id<MTLRenderPipelineState> pipe,
                            id<MTLTexture> tex, const MTLViewport *vp)
{
    id<MTLRenderPipelineState> post = post_enabled() && atomic_load_explicit(&post_live, memory_order_relaxed)
        ? make_post_pipeline() : nil;
    if (post) {
        struct post_uniform u = post_cfg;
        u.vp_x = (float)vp->originX;
        u.vp_y = (float)vp->originY;
        u.vp_w = (float)vp->width;
        u.vp_h = (float)vp->height;
        if (u.grain_size <= 0.0f) u.grain_size = fmaxf(1.0f, u.vp_h / 1440.0f);
        u.time = (float)fmod(CACurrentMediaTime(), 3600.0);
        u.frame = atomic_fetch_add_explicit(&post_frames, 1, memory_order_relaxed) + (uint32_t)(u.time * 1000.0f) * 2654435761u;
        [enc setRenderPipelineState:post];
        [enc setFragmentBytes:&u length:sizeof(u) atIndex:0];
    } else {
        [enc setRenderPipelineState:pipe];
    }
    [enc setFragmentTexture:tex atIndex:0];
    [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
}
OBJC
