// SPDX-License-Identifier: Apache-2.0
//! Independent oracle for the snapshot file/directory conflict check.
//!
//! Three implementations are compared on the exact error string:
//!   1. `base_validate`: the merge-base (`v1`) implementation, copied verbatim.
//!   2. `Manifest::validate`: the patched implementation from the target crate.
//!   3. `semantic_validate`: a from-scratch O(n^2) segment-prefix oracle.
//!
//! The target repository is only read as a path dependency.

use nemoclaw_runtime::snapshot::{File, Manifest};
use regex::Regex;
use std::collections::BTreeSet;
use std::path::{Component, Path};

const IDENTITY: &str = "model manifest lacks immutable identity";
const INVALID: &str = "model manifest has invalid or duplicate files";
const OVERFLOW: &str = "model snapshot size overflow";
const CONFLICT: &str = "model file conflicts with a directory";

// ---------------------------------------------------------------------------
// Merge-base implementation, copied verbatim from 314b5e22.
// ---------------------------------------------------------------------------

fn base_validate(m: &Manifest) -> Result<(), &'static str> {
    if !Regex::new(r"^[a-zA-Z0-9._-]+/[a-zA-Z0-9._-]+$")
        .unwrap()
        .is_match(&m.repository)
        || m.repository
            .split('/')
            .any(|part| part == "." || part == "..")
        || !Regex::new(r"^(?:[a-f0-9]{40}|[a-f0-9]{64})$")
            .unwrap()
            .is_match(&m.revision)
        || m.files.is_empty()
    {
        return Err(IDENTITY);
    }
    let mut seen = BTreeSet::new();
    let mut size = 0_u64;
    let sha256 = Regex::new(r"^[a-f0-9]{64}$").unwrap();
    for file in &m.files {
        if file.name.is_empty()
            || file.name.contains(['\\', '\0'])
            || file.name.split('/').any(|part| {
                part.is_empty()
                    || part == "."
                    || part == ".."
                    || part.starts_with(".nemoclaw")
                    || part.contains(".nemoclaw-")
            })
            || Path::new(&file.name)
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
            || file.size == 0
            || !sha256.is_match(&file.sha256)
            || !seen.insert(&file.name)
        {
            return Err(INVALID);
        }
        size = size.checked_add(file.size).ok_or(OVERFLOW)?;
    }
    for name in &seen {
        if seen
            .iter()
            .any(|other| other.starts_with(&format!("{name}/")))
        {
            return Err(CONFLICT);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Independent semantic oracle: split into segments, compare every ordered pair.
// ---------------------------------------------------------------------------

fn name_is_valid(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['\\', '\0'])
        && !name.split('/').any(|part| {
            part.is_empty()
                || part == "."
                || part == ".."
                || part.starts_with(".nemoclaw")
                || part.contains(".nemoclaw-")
        })
        && Path::new(name)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn segment_conflict(names: &[String]) -> bool {
    let segments: Vec<Vec<&str>> = names.iter().map(|n| n.split('/').collect()).collect();
    for a in &segments {
        for b in &segments {
            if a.len() < b.len() && b[..a.len()] == a[..] {
                return true;
            }
        }
    }
    false
}

fn semantic_validate(m: &Manifest) -> Result<(), &'static str> {
    if !Regex::new(r"^[a-zA-Z0-9._-]+/[a-zA-Z0-9._-]+$")
        .unwrap()
        .is_match(&m.repository)
        || m.repository
            .split('/')
            .any(|part| part == "." || part == "..")
        || !Regex::new(r"^(?:[a-f0-9]{40}|[a-f0-9]{64})$")
            .unwrap()
            .is_match(&m.revision)
        || m.files.is_empty()
    {
        return Err(IDENTITY);
    }
    let sha256 = Regex::new(r"^[a-f0-9]{64}$").unwrap();
    let mut seen = BTreeSet::new();
    let mut size = 0_u64;
    for file in &m.files {
        if !name_is_valid(&file.name)
            || file.size == 0
            || !sha256.is_match(&file.sha256)
            || !seen.insert(&file.name)
        {
            return Err(INVALID);
        }
        size = size.checked_add(file.size).ok_or(OVERFLOW)?;
    }
    if segment_conflict(&m.files.iter().map(|f| f.name.clone()).collect::<Vec<_>>()) {
        return Err(CONFLICT);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Random generator.
// ---------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}

const SEGMENTS: &[&str] = &[
    "a", "b", "c", "ab", "a-b", "a.", "A", "Z", "0", "01", "x_y", ".hidden", "file.name",
    "a..b", "-x", "_y", "données", "模型", "é", "Ω", "ß", "emoji😀", "a\u{301}", "a_b", "b0",
];
const INVALID_NAMES: &[&str] = &[
    "",
    "/",
    "//",
    "a//b",
    "/a",
    "a/",
    ".",
    "..",
    "a/.",
    "a/..",
    "./a",
    "../a",
    "a/./b",
    "a/../b",
    "a\\b",
    "a/\\b",
    "a\0b",
    ".nemoclaw",
    ".nemoclaw-manifest.json",
    "x/.nemoclaw-partial",
    "x.nemoclaw-y",
    "a/.nemoclaw-",
    "a//b//c",
    "/a/",
    "a\\",
    "\\\\server\\share",
    "a/\0/b",
    "a\u{0000}b",
    "x/.nemoclaw",
];

fn valid_name(rng: &mut Rng, max_depth: usize) -> String {
    let depth = 1 + rng.below(max_depth);
    (0..depth)
        .map(|_| SEGMENTS[rng.below(SEGMENTS.len())])
        .collect::<Vec<_>>()
        .join("/")
}

fn file(name: String, size: u64, sha256: String) -> File {
    File {
        name,
        size,
        sha256,
    }
}

fn random_sha(rng: &mut Rng) -> String {
    if rng.one_in(20) {
        match rng.below(5) {
            0 => String::new(),
            1 => "A".repeat(64),
            2 => "g".repeat(64),
            3 => "a".repeat(63),
            _ => "a".repeat(65),
        }
    } else {
        let hex = |rng: &mut Rng| format!("{:x}", rng.next() & 0xf);
        (0..64).map(|_| hex(rng)).collect()
    }
}

fn random_manifest(rng: &mut Rng) -> Manifest {
    let repository = if rng.one_in(30) {
        [
            String::new(),
            "owner".into(),
            "owner/model/extra".into(),
            "owner//model".into(),
            "../model".into(),
            "owner/.".into(),
            "owner/..".into(),
            "Own Er/model".into(),
            "données/model".into(),
            "owner/model\n".into(),
        ][rng.below(10)]
            .clone()
    } else {
        "owner/model".into()
    };
    let revision = if rng.one_in(30) {
        [
            String::new(),
            "a".repeat(39),
            "a".repeat(41),
            "A".repeat(40),
            "g".repeat(40),
            "z".repeat(64),
        ][rng.below(6)]
            .clone()
    } else if rng.one_in(5) {
        "a".repeat(64)
    } else {
        "a".repeat(40)
    };
    let mode = rng.below(4);
    let count = if rng.one_in(50) { 0 } else { rng.below(9) };
    let mut names: Vec<String> = Vec::new();
    let mut files = Vec::new();
    for _ in 0..count {
        let name = if mode == 0 {
            // Valid names only, deliberately seeded with ancestor/descendant pairs.
            if !names.is_empty() && rng.below(100) < 60 {
                let base = names[rng.below(names.len())].clone();
                let depth = base.split('/').count();
                if depth > 1 && rng.below(2) == 0 {
                    let keep = 1 + rng.below(depth - 1);
                    base.split('/').take(keep).collect::<Vec<_>>().join("/")
                } else {
                    format!("{base}/{}", valid_name(rng, 2))
                }
            } else {
                valid_name(rng, 5)
            }
        } else if mode == 1 {
            // Valid names plus duplicates.
            if !names.is_empty() && rng.below(100) < 30 {
                names[rng.below(names.len())].clone()
            } else {
                valid_name(rng, 5)
            }
        } else if mode == 2 {
            // Mixed valid and invalid names; invalid may preempt the conflict scan.
            if rng.below(100) < 35 {
                INVALID_NAMES[rng.below(INVALID_NAMES.len())].into()
            } else if !names.is_empty() && rng.below(100) < 40 {
                let base = names[rng.below(names.len())].clone();
                format!("{base}/{}", valid_name(rng, 2))
            } else {
                valid_name(rng, 5)
            }
        } else {
            // Valid names, sometimes ordinal-heavy and unrelated.
            valid_name(rng, 5)
        };
        let size = if rng.one_in(50) {
            0
        } else if rng.one_in(200) {
            u64::MAX
        } else {
            1 + rng.below(1 << 20) as u64
        };
        files.push(file(name.clone(), size, random_sha(rng)));
        names.push(name);
    }
    // Rare overflow: two maximal sizes after otherwise valid entries.
    if mode == 1 && rng.one_in(100) {
        files.push(file(valid_name(rng, 2), u64::MAX, random_sha(rng)));
    }
    Manifest {
        repository,
        revision,
        files,
    }
}

// ---------------------------------------------------------------------------
// Checks and reporting.
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Counts {
    ok: u64,
    identity: u64,
    invalid: u64,
    overflow: u64,
    conflict: u64,
}

fn tally(counts: &mut Counts, verdict: &Result<(), &'static str>) {
    match verdict {
        Ok(()) => counts.ok += 1,
        Err(IDENTITY) => counts.identity += 1,
        Err(INVALID) => counts.invalid += 1,
        Err(OVERFLOW) => counts.overflow += 1,
        Err(CONFLICT) => counts.conflict += 1,
        Err(other) => panic!("unknown base error {other}"),
    }
}

fn check(m: &Manifest, label: &str, counts: &mut Counts) {
    let base = base_validate(m);
    let semantic = semantic_validate(m);
    let patched = m.validate().map_err(|e| e.to_string());
    let base_string = base.map_err(str::to_string);
    tally(counts, &base);
    if base_string != patched {
        eprintln!("MISMATCH base vs patched ({label})");
        eprintln!("base:    {base_string:?}");
        eprintln!("patched: {patched:?}");
        eprintln!("manifest: {}", serde_json::to_string(m).unwrap());
        std::process::exit(1);
    }
    let semantic_string = semantic.map_err(str::to_string);
    if semantic_string != patched {
        eprintln!("MISMATCH semantic vs patched ({label})");
        eprintln!("semantic: {semantic_string:?}");
        eprintln!("patched:  {patched:?}");
        eprintln!("manifest: {}", serde_json::to_string(m).unwrap());
        std::process::exit(1);
    }
}

fn main() {
    let mut counts = Counts::default();
    let mut checked = 0_u64;

    // Explicit singleton and empty cases.
    for repository in ["owner/model", "", "owner", "owner//model", "../model"] {
        for revision in [
            "a".repeat(40),
            "a".repeat(64),
            "a".repeat(39),
            "A".repeat(40),
            String::new(),
        ] {
            let mut m = Manifest {
                repository: repository.into(),
                revision,
                files: Vec::new(),
            };
            check(&m, "empty files", &mut counts);
            checked += 1;
            for name in [
                "a",
                "a.",
                "données.bin",
                "模型/文件",
                "a/b",
                "",
                "/a",
                "a/",
                "a//b",
                "a/../b",
                "a\\b",
                ".nemoclaw",
            ] {
                m.files = vec![file(name.into(), 1, "0".repeat(64))];
                check(&m, "singleton", &mut counts);
                checked += 1;
            }
            m.files = vec![
                file("a".into(), 1, "0".repeat(64)),
                file("a/b".into(), 1, "0".repeat(64)),
            ];
            check(&m, "two-file conflict", &mut counts);
            checked += 1;
            m.files = vec![
                file("a/b".into(), 1, "0".repeat(64)),
                file("a".into(), 1, "0".repeat(64)),
            ];
            check(&m, "two-file conflict reversed", &mut counts);
            checked += 1;
            m.files = vec![
                file("a".into(), 1, "0".repeat(64)),
                file("a.".into(), 1, "0".repeat(64)),
                file("a./b".into(), 1, "0".repeat(64)),
            ];
            check(&m, "separator boundary", &mut counts);
            checked += 1;
            m.files = vec![
                file("a".into(), 1, "0".repeat(64)),
                file("a".into(), 1, "0".repeat(64)),
            ];
            check(&m, "duplicate", &mut counts);
            checked += 1;
        }
    }

    // Explicit edge cases: empty/duplicate names, separators, traversal,
    // backslash/NUL, dot segments, case, Unicode, and prefix-without-separator.
    let edge_cases: Vec<Vec<&str>> = vec![
        vec![],
        vec!["a"],
        vec!["a", "a"],
        vec!["", "a"],
        vec!["a//b"],
        vec!["/a"],
        vec!["a/"],
        vec!["a\\b"],
        vec!["a\0b"],
        vec![".", "a"],
        vec!["..", "a"],
        vec!["a.", "a"],
        vec!["a.", "a./b"],
        vec!["a", "a./b"],
        vec!["a", "ab/c"],
        vec!["a", "a/b"],
        vec!["a/b", "a"],
        vec!["a/b/c/d", "a/b"],
        vec!["A", "a/b"],
        vec!["données", "données/model.bin"],
        vec!["模型", "模型/文件"],
        vec!["a/é", "a/é/b"],
        vec!["a/é", "a/é/b/c"],
        vec!["a", "a0", "a/b"],
        vec!["a", "a0"],
        vec!["a", "a-b", "a/b"],
        vec!["a", "a.", "a/b"],
        vec!["a", "a.", "a0"],
        vec!["a", "a0", "a/b", "a."],
        vec!["a", "a/b", "a0", "a-b"],
        vec!["données", "données0", "données/f"],
        vec!["données", "données0"],
    ];
    for names in edge_cases {
        let m = Manifest {
            repository: "owner/model".into(),
            revision: "a".repeat(40),
            files: names
                .iter()
                .map(|name| file((*name).into(), 1, "0".repeat(64)))
                .collect(),
        };
        check(&m, &format!("edge case {names:?}"), &mut counts);
        checked += 1;
    }

    // Exhaustive pairs over valid and invalid names.
    let mut universe: Vec<String> = INVALID_NAMES.iter().map(|s| s.to_string()).collect();
    for a in ["a", "b", "ab", "a.", "A", "é"] {
        universe.push(a.into());
        for b in ["a", "b", "ab", "a.", "A", "é"] {
            universe.push(format!("{a}/{b}"));
        }
    }
    for a in &universe {
        for b in &universe {
            let m = Manifest {
                repository: "owner/model".into(),
                revision: "a".repeat(40),
                files: vec![
                    file(a.clone(), 1, "0".repeat(64)),
                    file(b.clone(), 1, "0".repeat(64)),
                ],
            };
            check(&m, "exhaustive pair", &mut counts);
            checked += 1;
        }
    }

    // Exhaustive triples over a smaller valid universe.
    let mut small: Vec<String> = Vec::new();
    for a in ["a", "b", "ab", "a.", "A"] {
        small.push(a.into());
        for b in ["a", "b", "ab", "a.", "A"] {
            small.push(format!("{a}/{b}"));
        }
    }
    for a in &small {
        for b in &small {
            for c in &small {
                let m = Manifest {
                    repository: "owner/model".into(),
                    revision: "a".repeat(40),
                    files: vec![
                        file(a.clone(), 1, "0".repeat(64)),
                        file(b.clone(), 1, "0".repeat(64)),
                        file(c.clone(), 1, "0".repeat(64)),
                    ],
                };
                check(&m, "exhaustive triple", &mut counts);
                checked += 1;
            }
        }
    }

    // Randomized manifests.
    const RANDOM_CASES: u64 = 300_000;
    let mut rng = Rng::new(0x9e3779b97f4a7c15);
    for case in 0..RANDOM_CASES {
        let m = random_manifest(&mut rng);
        check(&m, &format!("random case {case}"), &mut counts);
        checked += 1;
    }

    println!(
        "checked {checked} manifests: ok={} identity={} invalid={} overflow={} conflict={}",
        counts.ok, counts.identity, counts.invalid, counts.overflow, counts.conflict
    );
    for (name, value) in [
        ("ok", counts.ok),
        ("identity", counts.identity),
        ("invalid", counts.invalid),
        ("overflow", counts.overflow),
        ("conflict", counts.conflict),
    ] {
        assert!(value > 0, "generator never produced a {name} verdict");
    }
    println!("PASS: base, patched, and semantic oracles agree on every exact error");
}
