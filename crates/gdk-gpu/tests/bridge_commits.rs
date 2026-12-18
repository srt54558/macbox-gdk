//! All GPU work is committed at one place in the Metal bridge, so the stop can
//! refuse and count it (docs/gpu-lifecycle.md).

use std::path::Path;

const BEGIN: &str = "// gpu-commit-begin";
const END: &str = "// gpu-commit-end";

/// Residency sets have a `commit` too, which sends no work.
const RESIDENCY_SETS: &[&str] =
    &["residency", "residency_wraps", "residency_recent", "residency_rt", "sets[si]", "detile_overflow", "_detile_overflow", "_sub_ovf"];

/// The lines of `source` that commit a command buffer outside the one place.
fn stray_commits(source: &str) -> Vec<(usize, &str)> {
    let mut inside = false;
    let mut found = Vec::new();
    for (i, line) in source.lines().enumerate() {
        if line.contains(BEGIN) {
            inside = true;
        } else if line.contains(END) {
            inside = false;
        }
        let code = line.split("//").next().unwrap_or_default();
        if inside {
            continue;
        }
        let commits = code.match_indices(" commit]").any(|(at, _)| {
            let receiver = code[..at].rsplit('[').next().unwrap_or_default();
            // `[sets[si] commit]`: the receiver has a bracket of its own.
            !RESIDENCY_SETS.contains(&receiver) && !RESIDENCY_SETS.iter().any(|set| code[..at].ends_with(&format!("[{set}")))
        });
        // Metal 4's, and a commit by its selector.
        if commits || code.contains(" commit:") || code.contains("selector(commit") {
            found.push((i + 1, line));
        }
    }
    found
}

#[test]
fn the_bridge_commits_gpu_work_at_one_place() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/macos");
    let mut places = 0;
    let mut stray = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.starts_with("metal-bridge") || path.extension().is_none_or(|e| e != "sh") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        places += source.matches(BEGIN).count();
        stray.extend(stray_commits(&source).into_iter().map(|(line, text)| format!("{name}:{line}: {}", text.trim())));
    }
    assert_eq!(places, 1, "one place commits GPU work");
    assert!(stray.is_empty(), "GPU work committed outside commit_counted and commit_tracked4:\n{}", stray.join("\n"));
}

#[test]
fn a_stray_commit_is_found() {
    let bad = "[cb commit];\n[residency commit];\n[q4 commit:&cb4 count:1 options:o];\n[sets[si] commit];\n[cbs[0] commit];\n// [cb commit]\n";
    assert_eq!(stray_commits(bad).iter().map(|(line, _)| *line).collect::<Vec<_>>(), [1, 3, 5]);
    let good = format!("{BEGIN}\n[cb commit];\n{END}\n");
    assert!(stray_commits(&good).is_empty());
}
