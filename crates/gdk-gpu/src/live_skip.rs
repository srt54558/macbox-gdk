//! Live pipeline bisecting (`MACBOX_LIVE_DIR=<dir>`, a `Z:\...` path under
//! Wine; off when unset). About every 2 s writes `<dir>/used.txt`: each
//! graphics pipeline drawn since the last write, as its stage hashes with a
//! draw count, busiest first. Reads `<dir>/skip.txt` (hex hash prefixes, one
//! per line or separated by spaces or commas; `#` starts a comment line)
//! whenever it changes; draws whose pipeline has a stage hash starting with
//! any of them are skipped. Unlike `MACBOX_SKIP_PIPELINES`, which is read
//! once at start, the list can be edited while the title runs, so a visual
//! glitch can be bisected down to its pipeline without restarts.
use crate::object::This;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime};

struct State {
    names: HashMap<usize, (String, Vec<String>)>,
    counts: HashMap<usize, u64>,
    skip: Vec<String>,
    skip_mtime: Option<SystemTime>,
    last: Instant,
}

fn dir() -> Option<&'static PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| std::env::var_os("MACBOX_LIVE_DIR").filter(|v| !v.is_empty()).map(PathBuf::from)).as_ref()
}

fn state() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(|| {
        Mutex::new(State {
            names: HashMap::new(),
            counts: HashMap::new(),
            skip: Vec::new(),
            skip_mtime: None,
            last: Instant::now(),
        })
    })
}

/// The hash prefixes of a `skip.txt`: hex tokens separated by whitespace or
/// commas, lowercased; anything else (comments, words) is ignored.
fn parse_skip(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .flat_map(|l| l.split(|c: char| c.is_whitespace() || c == ','))
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_hexdigit()))
        .collect()
}

/// `used.txt`: one line per pipeline, its draw count and its name, busiest
/// first (ties by name).
fn used_text<'a>(rows: impl IntoIterator<Item = (u64, &'a str)>) -> String {
    let mut rows: Vec<(u64, &str)> = rows.into_iter().collect();
    rows.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    rows.iter().map(|(c, n)| format!("{c:8} {n}\n")).collect()
}

/// Whether a pipeline with stage hashes `hexes` matches a prefix in `skip`.
fn matches(hexes: &[String], skip: &[String]) -> bool {
    hexes.iter().any(|h| skip.iter().any(|p| h.starts_with(p.as_str())))
}

fn flush(s: &mut State, dir: &Path) {
    s.last = Instant::now();
    let out = used_text(s.counts.iter().filter_map(|(k, &c)| s.names.get(k).map(|(n, _)| (c, n.as_str()))));
    let _ = std::fs::write(dir.join("used.tmp"), out);
    let _ = std::fs::rename(dir.join("used.tmp"), dir.join("used.txt"));
    s.counts.clear();
    let path = dir.join("skip.txt");
    let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    if mtime != s.skip_mtime {
        s.skip_mtime = mtime;
        s.skip = parse_skip(&std::fs::read_to_string(&path).unwrap_or_default());
        tracing::warn!(n = s.skip.len(), "live skip list reloaded (MACBOX_LIVE_DIR)");
    }
}

/// Counts a draw of `pipeline` and says whether to skip it.
pub(crate) fn skip(pipeline: This) -> bool {
    let Some(dir) = dir() else { return false };
    if pipeline.is_null() {
        return false;
    }
    let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
    let key = pipeline as usize;
    s.names.entry(key).or_insert_with(|| {
        let stages = crate::pipeline::all_stage_hashes(pipeline);
        let name = stages.iter().map(|(st, h)| format!("{st}:{h:016x}")).collect::<Vec<_>>().join(" ");
        let hexes = stages.iter().map(|(_, h)| format!("{h:016x}")).collect();
        (name, hexes)
    });
    *s.counts.entry(key).or_insert(0) += 1;
    if s.last.elapsed().as_millis() >= 2000 {
        flush(&mut s, dir);
    }
    !s.skip.is_empty() && matches(&s.names[&key].1, &s.skip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_skip_list_takes_hex_prefixes() {
        let got = parse_skip("# bisect\nABCD12, 0f\n  dead beef\nnot-hex 12zz\n#ff\n");
        assert_eq!(got, ["abcd12", "0f", "dead", "beef"]);
        assert!(parse_skip("").is_empty());
    }

    #[test]
    fn a_pipeline_is_skipped_by_any_stage_hash_prefix() {
        let hexes = ["00112233aabbccdd".to_string(), "ffeeddcc00000000".to_string()];
        assert!(matches(&hexes, &parse_skip("ffee")));
        assert!(matches(&hexes, &parse_skip("0011 9999")));
        assert!(!matches(&hexes, &parse_skip("1122")), "a prefix, not a substring");
        assert!(!matches(&hexes, &[]));
    }

    #[test]
    fn used_lists_the_busiest_first() {
        let text = used_text([(3, "ps:b"), (10, "ms:a"), (3, "ps:a")]);
        assert_eq!(text, "      10 ms:a\n       3 ps:a\n       3 ps:b\n");
    }
}
