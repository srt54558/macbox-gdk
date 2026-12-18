# Metal 3 and Metal 4 support

**Goal:** run everything on Metal 4 when the Mac and its macOS support it, and on Metal 3 otherwise. MacBox is not there yet: today Metal 4 compiles the pipelines by default, and Metal 3 sends the GPU work.

Metal 4 is not a separate framework. It is a newer set of types (`MTL4…`) inside Apple's Metal and MetalFX frameworks, and one process can use both.

## Requirements

| | Metal 3 | Metal 4 |
|---|---|---|
| macOS | [13](https://developer.apple.com/documentation/metal/mtlgpufamily/metal3) for Apple, **15** for MacBox | [**26**](https://developer.apple.com/documentation/metal/mtlgpufamily/metal4) |
| Mac | Any with Apple silicon (M1 or later) | Any with Apple silicon (M1 or later) |
| Building the bridge | Any SDK that MacBox supports | An SDK with the Metal 4 headers (macOS 26 or later). Without them the Metal 4 code is left out |
| Check at run time | `supportsFamily` with `MTLGPUFamilyMetal3` | `supportsFamily` with `MTLGPUFamilyMetal4` |

So every Mac that MacBox supports can use Metal 4 once it runs macOS 26. Single features can need a newer GPU:

| Chip | Apple GPU family | Metal 4 | Metal 4 ray tracing builds |
|---|---|---|---|
| M1 | Apple7 | Yes | No |
| M2 | Apple8 | Yes | No |
| M3, M4 | Apple9 | Yes | Yes |
| M5 | Apple10 | Yes | Yes |
| M6 | Apple11 | Yes | Yes |

## What runs where

The requirements are Apple's. "Now" is what MacBox does.

| Part | Metal 3 needs | Metal 4 needs | Now |
|---|---|---|---|
| Compiling and caching pipelines | macOS 11, M1 | macOS 26, M1 | Metal 4 where available. `MACBOX_METAL_MTL4_COMPILER=0` selects Metal 3 |
| Drawing, compute and copies | macOS 13, M1 | macOS 26, M1 | Metal 3. `MACBOX_METAL4_CMD=1` selects Metal 4 |
| MetalFX upscaling, temporal and spatial | macOS 13, M1 | macOS 26, M1 | Same as drawing |
| MetalFX frame generation | macOS 26, M1 | macOS 26, M1 | Metal 3 always. Off unless `MACBOX_METALFX_FG=1` or a preset turns it on |
| Building ray tracing structures | macOS 11, M1 | macOS 26, **M3** | Metal 3 always. Experimental, off unless `MACBOX_METAL_HW_RT=1` |
| Tracing rays in shaders | macOS 11, M1 | macOS 26, M1 | Runs as compute, so same as drawing. Needs `MACBOX_METAL_HW_RT_SHADERS=1` as well |
| Showing the frame in the window | macOS 13, M1 | macOS 26, M1 | Metal 3 always |

Notes:

- With `MACBOX_METAL4_CMD=1`, the parts marked "Metal 3 always" keep working. They go through Metal 3 queues that wait for the Metal 4 ones.
- If Metal 4 cannot be set up, MacBox falls back to Metal 3 and says so in the log.
- Apple's Metal 4 ray tracing builds take their input as GPU addresses, which its feature table lists for Apple9 and later ("Address-driven acceleration structure builds").
- The same table lists indirect mesh draws for Apple9 and later, with Metal 3 as well as Metal 4.
- Temporal upscaling also needs Wine's loader to have a valid code signature; see [macos.md](macos.md).

## Still to do for the goal

1. Test `MACBOX_METAL4_CMD=1` on more Macs and titles, compare its speed, then make it the default where Metal 4 is available.
2. Show the frame through the Metal 4 queue ([`waitForDrawable`](https://developer.apple.com/documentation/metal/mtl4commandqueue/waitfordrawable(_:)), [`signalDrawable`](https://developer.apple.com/documentation/metal/mtl4commandqueue/signaldrawable(_:))).
3. Move frame generation to [`MTL4FXFrameInterpolator`](https://developer.apple.com/documentation/metalfx/mtl4fxframeinterpolator).
4. Build ray tracing structures with [Metal 4](https://developer.apple.com/documentation/metal/mtl4computecommandencoder/build(destinationaccelerationstructure:descriptor:scratchbuffer:)) on M3 and later.

Metal 3 does not go away: macOS 15 needs it, and so do ray tracing builds on M1 and M2. Starting and stopping the GPU therefore always has to cover both; see [gpu-lifecycle.md](gpu-lifecycle.md).

## Sources

Apple's [Metal feature set tables](https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf) (October 23, 2026) for chips and features, the availability given on Apple's pages for each type, and the bridge sources in `tools/macos` for what MacBox does. Update this page when either changes.
