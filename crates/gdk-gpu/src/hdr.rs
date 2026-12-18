//! HDR10 output (`MACBOX_HDR=1`, native Metal only, off by default). The title
//! is told the display's luminance (`XDisplayTryEnableHdrMode`) and then gives
//! its scene as HDR10 (BT.2020 in PQ) and its UI as a plane in sRGB, which the
//! present pass puts into HDR10 (`tools/macos/metal-bridge.sh`).

/// `DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020`, the colour space of a plane
/// that is HDR10.
#[cfg(any(windows, test))]
const HDR10: u32 = 12;

/// The luminance the title maps its picture to, in nits: least, most, and most
/// over the whole screen. `None` for SDR. Found once, so that the title gets
/// the same answer each time. `MACBOX_HDR_MAX_NITS` replaces the most.
pub fn display_info() -> Option<[f32; 3]> {
    #[cfg(windows)]
    {
        static INFO: std::sync::OnceLock<Option<[f32; 3]>> = std::sync::OnceLock::new();
        *INFO.get_or_init(|| {
            if !crate::switch::on("MACBOX_HDR") {
                return None;
            }
            let Some(d) = crate::metal::on()
                .then(crate::metal::hdr_display)
                .flatten()
                .filter(|d| d.on != 0)
            else {
                tracing::warn!(
                    "MACBOX_HDR=1: no screen with HDR, or not native Metal; staying in SDR"
                );
                return None;
            };
            let asked = std::env::var("MACBOX_HDR_MAX_NITS").ok();
            let info = luminance(d.max_nits as f32, asked.as_deref());
            tracing::info!(
                min = info[0],
                max = info[1],
                paper_white = d.paper_white,
                "HDR10 output on, in nits"
            );
            Some(info)
        })
    }
    #[cfg(not(windows))]
    None
}

// shortcut: macOS does not tell how bright the whole screen can be at once, so
// the title is told the most any part can be.
#[cfg(any(windows, test))]
fn luminance(display: f32, asked: Option<&str>) -> [f32; 3] {
    let max = asked
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|n| n.is_finite())
        .map_or(display, |n| n.clamp(200.0, 10_000.0));
    [0.001, max, max]
}

/// Which of the presented planes is the HDR10 scene. With HDR on the title gives
/// its UI plane first, so the order does not tell.
#[cfg(any(windows, test))]
pub(crate) fn scene_plane(colour_spaces: &[u32]) -> Option<usize> {
    colour_spaces.iter().position(|&c| c == HDR10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scene_is_the_hdr10_plane_wherever_it_is() {
        assert_eq!(scene_plane(&[0, HDR10]), Some(1));
        assert_eq!(scene_plane(&[HDR10, 0]), Some(0));
        assert_eq!(scene_plane(&[0, 0]), None);
        assert_eq!(scene_plane(&[]), None);
    }

    #[test]
    fn the_asked_luminance_is_held_to_what_hdr10_has() {
        assert_eq!(luminance(1015.0, None), [0.001, 1015.0, 1015.0]);
        assert_eq!(luminance(1015.0, Some("600"))[1], 600.0);
        assert_eq!(luminance(1015.0, Some("5"))[1], 200.0);
        assert_eq!(luminance(1015.0, Some("99999"))[1], 10_000.0);
        assert_eq!(luminance(1015.0, Some("bright"))[1], 1015.0);
        assert_eq!(luminance(1015.0, Some("NaN"))[1], 1015.0);
    }

    /// The present pass's own MSL against SMPTE ST 2084 and BT.2020, worked out
    /// here in double precision, as 10-bit codes.
    #[cfg(windows)]
    #[test]
    fn an_sdr_colour_becomes_hdr10_on_metal() {
        const WHITE: f64 = 203.0;
        const COLOURS: [[f32; 3]; 8] = [
            [1.0, 1.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.5, 0.5, 0.5],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.25, 0.5, 0.75],
            [2.0, -1.0, 1.0],
        ];
        let Some((m, d)) = crate::metal::metal().zip(crate::metal::hdr_display()) else {
            println!("SKIPPED an_sdr_colour_becomes_hdr10_on_metal: no Metal bridge");
            return;
        };
        // SAFETY: a string constant of the bridge, which stays loaded.
        let source = unsafe { std::ffi::CStr::from_ptr(d.source as *const std::ffi::c_char) };
        let kernel = format!(
            "#define HDR_OUT 1\n#define PAPER_WHITE {WHITE:.1}f\n{}
            struct HeapEntry {{ ulong gpu; ulong view; ulong metadata; }};
            kernel void main_cs(const device HeapEntry *heap [[buffer(0)]], uint3 at [[thread_position_in_grid]]) {{
                if (at.x >= {}u) {{ return; }}
                device packed_float3 *c = reinterpret_cast<device packed_float3 *>(heap[0].gpu);
                c[at.x] = out_colour(float3(c[at.x]));
            }}",
            source.to_str().expect("MSL is ASCII"),
            COLOURS.len(),
        );
        let pipeline = m
            .compute_pipeline_msl(&kernel, [8, 1, 1])
            .expect("the conversion must compile");
        let colours = m.new_buffer(256).expect("colours");
        let heap = m.new_buffer(64).expect("heap");
        // SAFETY: the buffers hold 256 and 64 bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(
                COLOURS.as_ptr(),
                colours.cpu as *mut [f32; 3],
                COLOURS.len(),
            );
            std::ptr::copy_nonoverlapping([colours.gpu, 0, 256].as_ptr(), heap.cpu as *mut u64, 3);
        }
        let mut stream = crate::metal::Stream::default();
        stream.dispatch(
            pipeline.handle,
            pipeline.threads,
            (heap.handle, 0),
            &[],
            [1, 1, 1],
        );
        let serial = m.submit(&mut stream).expect("submit");
        assert!(
            m.wait(serial, std::time::Duration::from_secs(30)) >= serial,
            "the conversion did not finish"
        );
        // SAFETY: as above, and the GPU is done with it.
        let got =
            unsafe { std::slice::from_raw_parts(colours.cpu as *const [f32; 3], COLOURS.len()) }
                .to_vec();
        m.release(colours.handle);
        m.release(heap.handle);

        let pq = |nits: f64| {
            let p = (nits / 10_000.0).powf(2610.0 / 16384.0);
            ((3424.0 / 4096.0 + 2413.0 / 128.0 * p) / (1.0 + 2392.0 / 128.0 * p))
                .powf(2523.0 / 32.0)
        };
        let to_2020 = [
            [0.627_403_9, 0.329_283_0, 0.043_313_1],
            [0.069_097_3, 0.919_540_4, 0.011_362_3],
            [0.016_391_4, 0.088_013_3, 0.895_595_3],
        ];
        for (colour, got) in COLOURS.iter().zip(&got) {
            let linear = colour.map(|c| f64::from(c.clamp(0.0, 1.0)).powf(2.2));
            for (row, &got) in to_2020.iter().zip(got) {
                let l: f64 = row.iter().zip(linear).map(|(a, b)| a * b).sum();
                let (want, got) = (pq(l * WHITE) * 1023.0, f64::from(got) * 1023.0);
                assert!(
                    (want - got).abs() < 0.5,
                    "{colour:?}: {got} instead of {want}"
                );
            }
        }
        // ST 2084's code for 203 nits.
        assert_eq!((got[0][0] * 1023.0).round(), 594.0);
    }
}
