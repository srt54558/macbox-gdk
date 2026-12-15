#!/bin/sh
# Offline regression test. Compile only the relevant hunks of the local Wine
# patch against mocks. No Wine tree, CoreAudio frameworks or devices required.
set -eu
export LC_ALL=C
here=$(CDPATH='' cd "$(dirname "$0")" && pwd)
patch=$here/../patches/coreaudio-render-gain.patch


tmp=$(mktemp -d "${TMPDIR:-/tmp}/coreaudio-render-gain.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM

# Read the new side of the diff, including context (the setter reuses the
# original return and closing brace). Never join fragments across hunks.
(
    cd "$tmp" || exit 1
    awk '
        /^@@ |^diff --git / && part { exit 1 }
        /^diff --git / { core = 0 }
        /^\+\+\+ / { core = ($2 == "b/dlls/winecoreaudio.drv/coreaudio.c"); next }
        !core || !/^[+ ]/ { next }
        /^\+static BYTE scale_g711\(/ { part = "gain.inc"; codecs++ }
        /^\+static float render_level\(/ { part = "gain.inc"; level++ }
        /^\+static void scale_render_buffer\(/ { part = "gain.inc"; scaler++ }
        /^\+static NTSTATUS unix_set_volumes\(/ { part = "gain.inc"; setter++ }
        /^\+static NTSTATUS unix_set_capture_volumes\(/ { capture++ }
        /^ +memcpy\(data->mBuffers.*lcl_offs_bytes, to_copy_bytes\);/ { part = "copy.inc"; copy++ }
        /^\+static BOOL force_default_output\(EDataFlow flow\)$/ { part = "route.inc"; route++ }
        /^\+    if \(force_default_output\(dataflow\)\) follow_default = TRUE;/ { use++ }
        /^\+    if \(force_default_output\(stream->flow\)\) stream->follow_default = TRUE;/ { metadata++ }
        part {
            line = substr($0, 2)
            print line > part
            if (line == "}" || line ~ /^ +stream->lcl_offs_frames \+=/) part = ""
        }
        END { if (part || scaler != 1 || setter != 1 || capture != 1 || copy != 1 || route != 1 ||
                  codecs != 1 || level != 1 || use != 1 || metadata != 1) exit 1 }
    ' "$patch"
) || { echo "Cannot extract CoreAudio gain, callback and routing hunks from $patch" >&2; exit 1; }

cat > "$tmp/check.c" <<'C'
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(expr) do { if (!(expr)) { \
    fprintf(stderr, "%s:%d: %s failed\n", __func__, __LINE__, #expr); exit(1); \
} } while (0)

typedef uint8_t BYTE;
typedef int32_t INT32, NTSTATUS;
typedef uint32_t UINT32, AudioDeviceID;
typedef int BOOL, EDataFlow;
enum { FALSE = 0, TRUE = 1, STATUS_SUCCESS = 0, eRender = 0, eCapture = 1,
       kAudioFormatLinearPCM = 0x6c70636d, kAudioFormatFlagIsFloat = 1,
       kAudioFormatFlagIsSignedInteger = 4, kAudioFormatALaw = 2, kAudioFormatULaw = 3 };
typedef struct { UINT32 mFormatID, mFormatFlags, mBitsPerChannel; } AudioStreamBasicDescription;
typedef struct { uint16_t nChannels, nBlockAlign; } WAVEFORMATEX;
struct coreaudio_stream {
    int flow, lock;
    AudioDeviceID dev_id;
    AudioStreamBasicDescription dev_desc;
    WAVEFORMATEX *fmt;
    BYTE *local_buffer;
    UINT32 lcl_offs_frames;
    BOOL scale_render;
    float render_gain[];
};
struct set_volumes_params {
    struct coreaudio_stream *stream;
    float master_volume;
    const float *session_volumes, *volumes;
};

static unsigned locks, writes, captures;
static void *capture_args;
#define handle_get_stream(handle) (handle)
#define AudioObjectSetPropertyData(...) (++writes)
static void os_unfair_lock_lock(int *lock) { CHECK(!*lock); *lock = 1; ++locks; }
static void os_unfair_lock_unlock(int *lock) { CHECK(*lock); *lock = 0; }
/* The patch omits most of the unchanged capture body. Check exact delegation. */
static NTSTATUS unix_set_capture_volumes(void *args)
{
    ++captures;
    capture_args = args;
    return 17;
}
#include "gain.inc"

static struct coreaudio_stream *new_stream(WAVEFORMATEX *fmt, UINT32 bits, BOOL fp)
{
    struct coreaudio_stream *s = calloc(1, sizeof(*s) + fmt->nChannels * sizeof(float));
    CHECK(s);
    s->flow = eRender;
    s->fmt = fmt;
    UINT32 flags = fp ? kAudioFormatFlagIsFloat : (bits > 8 ? kAudioFormatFlagIsSignedInteger : 0);
    s->dev_desc = (AudioStreamBasicDescription){kAudioFormatLinearPCM, flags, bits};
    return s;
}

static void set_gain(struct coreaudio_stream *s, float master, const float *session, const float *channels)
{
    unsigned before = locks;
    struct set_volumes_params p = {s, master, session, channels};
    CHECK(unix_set_volumes(&p) == STATUS_SUCCESS);
    CHECK(locks == before + 1 && !s->lock && !captures && !writes);
}

/* Execute the contiguous copy and the actual callback hook. Offset the output
 * by one byte to catch alignment assumptions, and guard both ends. */
static void render(struct coreaudio_stream *stream, UINT32 to_copy_frames, const void *input, const void *expected)
{
    BYTE ring[64], output[66];
    UINT32 lcl_offs_bytes = 0, to_copy_bytes = to_copy_frames * stream->fmt->nBlockAlign;
    struct { struct { void *mData; } mBuffers[1]; } list, *data = &list;
    CHECK(to_copy_bytes <= sizeof(ring));
    memcpy(ring, input, to_copy_bytes);
    memset(output, 0xa5, sizeof(output));
    list.mBuffers[0].mData = output + 1;
    stream->local_buffer = ring;
    stream->lcl_offs_frames = 0;
    os_unfair_lock_lock(&stream->lock);
#include "copy.inc"
    os_unfair_lock_unlock(&stream->lock);
    CHECK(stream->lcl_offs_frames == to_copy_frames);
    CHECK(!memcmp(ring, input, to_copy_bytes));
    CHECK(output[0] == 0xa5 && output[to_copy_bytes + 1] == 0xa5);
    for (UINT32 i = 0; i < to_copy_bytes; i++) {
        BYTE want = ((const BYTE *)expected)[i];
        if (output[i + 1] != want) {
            fprintf(stderr, "%u-bit %s, %u channels, byte %u: got %02x, expected %02x\n",
                    stream->dev_desc.mBitsPerChannel,
                    stream->dev_desc.mFormatFlags & kAudioFormatFlagIsFloat ? "float" : "PCM",
                    stream->fmt->nChannels, i, output[i + 1], want);
            exit(1);
        }
    }
    CHECK(!writes && !captures);
    stream->local_buffer = NULL;
}

static void stereo(UINT32 bits, BOOL fp, const void *input, const void *scaled)
{
    WAVEFORMATEX fmt = {2, 2 * bits / 8};
    struct coreaudio_stream *s = new_stream(&fmt, bits, fp);
    const float unity[] = {1, 1}, half_right[] = {1, 0.5f};
    BYTE silence[32];
    memset(silence, bits == 8 ? 128 : 0, sizeof(silence));
    render(s, 2, input, input); /* Before the first volume update. */
    set_gain(s, 0.5f, half_right, half_right);
    CHECK(s->scale_render && s->render_gain[0] == 0.5f && s->render_gain[1] == 0.125f);
    render(s, 2, input, scaled);
    render(s, 2, silence, silence);
    render(s, 0, input, input);
    set_gain(s, 0, unity, unity);
    render(s, 2, input, silence);
    set_gain(s, 1, unity, unity);
    CHECK(!s->scale_render && s->render_gain[0] == 1 && s->render_gain[1] == 1);
    render(s, 2, input, input);
    free(s);
}

static void multichannel(void)
{
    WAVEFORMATEX fmt = {6, 24};
    struct coreaudio_stream *s = new_stream(&fmt, 32, TRUE);
    const float unity[] = {1, 1, 1, 1, 1, 1};
    const float session[] = {1, 0.5f, 1, 0.5f, 0, 1};
    const float channels[] = {1, 1, 0.25f, 0.25f, 1, 0};
    const float input[] = {-0.0f, 1, -1, 2, NAN, INFINITY};
    set_gain(s, 1, session, channels);
    render(s, 1, input, (float[]){-0.0f, 0.5f, -0.25f, 0.25f, 0, 0});
    set_gain(s, 1, unity, unity);
    render(s, 1, input, input);

    /* An out-of-range channel must never override master attenuation. */
    set_gain(s, 1, (float[]){NAN, -1, -INFINITY, 2, INFINITY, 1}, unity);
    render(s, 1, unity, (float[]){0, 0, 0, 1, 1, 1});
    set_gain(s, 0.25f, (float[]){2, 8, INFINITY, -1, 0, NAN}, (float[]){2, 1, 2, -1, 1, 1});
    render(s, 1, unity, (float[]){0.25f, 0.25f, 0.25f, 0, 0, 0});
    set_gain(s, NAN, unity, unity);
    render(s, 1, input, (float[6]){0});
    free(s);
}

static void stream_isolation(void)
{
    WAVEFORMATEX fmt = {2, 4};
    struct coreaudio_stream *s = new_stream(&fmt, 16, FALSE);
    struct coreaudio_stream *other = new_stream(&fmt, 16, FALSE);
    const float session[] = {1, 0.5f}, channels[] = {0.25f, 1};
    struct set_volumes_params p = {other, 0.5f, session, channels};
    const int16_t input[] = {-1234, 5678};
    set_gain(s, 0.5f, session, channels);
    set_gain(other, 0, session, channels);
    render(s, 1, input, (int16_t[]){-154, 1419});
    render(other, 1, input, (int16_t[]){0, 0});

    s->dev_desc.mFormatID = 0;
    render(s, 1, input, input);
    s->dev_desc.mFormatID = kAudioFormatLinearPCM;
    s->dev_desc.mBitsPerChannel = 24; /* Inconsistent with block alignment. */
    render(s, 1, input, input);

    other->flow = eCapture;
    unsigned before = locks;
    CHECK(unix_set_volumes(&p) == 17);
    CHECK(captures == 1 && capture_args == &p && locks == before && !writes);
    CHECK(other->scale_render && other->render_gain[0] == 0 && other->render_gain[1] == 0);
    free(other);
    free(s);
}

static void companded(void)
{
    WAVEFORMATEX fmt = {2, 2};
    struct coreaudio_stream *s = new_stream(&fmt, 8, FALSE);
    const float unity[] = {1, 1}, half_right[] = {1, 0.5f};
    const BYTE a[] = {170, 42, 42, 170}, u[] = {128, 0, 0, 128};
    set_gain(s, 0.5f, half_right, half_right);
    s->dev_desc.mFormatID = kAudioFormatALaw;
    render(s, 2, a, (BYTE[]){186, 26, 58, 154});
    s->dev_desc.mFormatID = kAudioFormatULaw;
    render(s, 2, u, (BYTE[]){144, 47, 16, 175});
    set_gain(s, 0, unity, unity);
    render(s, 2, u, (BYTE[]){255, 255, 255, 255});
    s->dev_desc.mFormatID = kAudioFormatALaw;
    render(s, 2, a, (BYTE[]){213, 213, 213, 213});
    free(s);
}

static BOOL follow;
static const char *setting;
#define follow_default_output() (follow)
#define getenv(key) (!strcmp(key, "MACBOX_AUDIO_DEFAULT_ONLY") ? setting : NULL)
#include "route.inc"
#undef getenv
#undef follow_default_output

int main(void)
{
    stereo(8, FALSE, (BYTE[]){0, 255, 255, 0}, (BYTE[]){64, 143, 191, 112});
    stereo(16, FALSE, (int16_t[]){INT16_MIN, INT16_MAX, -3, -9},
                      (int16_t[]){-16384, 4095, -1, -1});
    stereo(24, FALSE, (BYTE[]){0,0,128, 255,255,127, 253,255,255, 0,0,128},
                      (BYTE[]){0,0,192, 255,255,15,  255,255,255, 0,0,240});
    stereo(32, FALSE, (int32_t[]){INT32_MIN, INT32_MAX, INT32_MAX, INT32_MIN},
                      (int32_t[]){-1073741824, 268435455, 1073741823, -268435456});
    stereo(32, TRUE, (float[]){-1, 1, 0.5f, -0.5f}, (float[]){-0.5f, 0.125f, 0.25f, -0.0625f});
    stereo(64, TRUE, (double[]){-1, 1, 0x1.0000000000001p-1, -0.5},
                     (double[]){-0.5, 0.125, 0x1.0000000000001p-2, -0.0625});
    multichannel();
    companded();
    stream_isolation();
    follow = TRUE;
    CHECK(!force_default_output(eRender));
    setting = "0";
    CHECK(!force_default_output(eRender));
    setting = "10";
    CHECK(!force_default_output(eRender));
    setting = "1";
    CHECK(force_default_output(eRender));
    CHECK(!force_default_output(eCapture));
    follow = FALSE;
    CHECK(!force_default_output(eRender));
    CHECK(!writes);
    puts("PASS: PCM 8/16/24/32, float 32/64, G.711, gain, mute, unity, invalid inputs, capture dispatch, no render writes, route override");
    return 0;
}
C
"${CC:-cc}" -std=c11 -Wall -Wextra -Werror -O2 "$tmp/check.c" -o "$tmp/check"
"$tmp/check"
