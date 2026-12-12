// SPDX-License-Identifier: Apache-2.0
//! Compare `Manifest::validate` before and after the ancestor-check change.
//!
//! The base implementation is copied verbatim from the merge base
//! (`git show v1:crates/nemoclaw-runtime/src/snapshot/mod.rs`) so the two run
//! in the same process, interleaved, over identical inputs.

use nemoclaw_runtime::snapshot::{File, Manifest};
use regex::Regex;
use std::collections::BTreeSet;
use std::hint::black_box;
use std::path::{Component, Path};
use std::time::Instant;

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
        return Err("model manifest lacks immutable identity");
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
            return Err("model manifest has invalid or duplicate files");
        }
        size = size
            .checked_add(file.size)
            .ok_or("model snapshot size overflow")?;
    }
    for name in &seen {
        if seen
            .iter()
            .any(|other| other.starts_with(&format!("{name}/")))
        {
            return Err("model file conflicts with a directory");
        }
    }
    let _ = size;
    Ok(())
}

fn file(name: String) -> File {
    File {
        name,
        size: 1,
        sha256: "0".repeat(64),
    }
}

fn manifest(files: Vec<File>) -> Manifest {
    Manifest {
        repository: "owner/model".into(),
        revision: "a".repeat(40),
        files,
    }
}

fn names(n: usize, depth: usize) -> Vec<String> {
    (0..n)
        .map(|i| {
            if depth == 0 || i % 3 == 0 {
                format!("model-{i:05}-of-{n:05}.safetensors")
            } else {
                let mut s = format!("metadata/part-{i:05}");
                for d in 0..depth.saturating_sub(1) {
                    s.push_str(&format!("/sub{d}"));
                }
                s.push_str(&format!("/file-{i:05}.json"));
                s
            }
        })
        .collect()
}

fn time<T>(f: impl FnOnce() -> T) -> (f64, T) {
    let start = Instant::now();
    let value = f();
    (start.elapsed().as_secs_f64() * 1e3, value)
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

fn main() {
    // Equivalence on adversarial and randomized inputs.
    let cases: Vec<Vec<String>> = vec![
        vec!["a".into(), "a/b".into()],
        vec!["a/b".into(), "a".into()],
        vec!["a/b/c/d".into(), "a/b".into()],
        vec!["a".into(), "ab/c".into()],
        vec!["x/y".into(), "x/yz".into()],
        vec!["a-b".into(), "a-bc/d".into()],
        vec!["a".into(), "a".into()],
        vec!["a/".into()],
        vec!["/a".into()],
        vec!["a//b".into()],
    ];
    for case in &cases {
        let m = manifest(case.iter().cloned().map(file).collect());
        assert_eq!(
            base_validate(&m).is_err(),
            m.validate().is_err(),
            "equivalence on {case:?}"
        );
    }
    let mut seed = 0x2f6e2b1_u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let segments = ["a", "b", "c", "ab", "a-b", "x"];
    for _ in 0..200_000 {
        let count = (next() % 8) as usize;
        let mut files = Vec::new();
        for _ in 0..count {
            let depth = 1 + (next() % 4) as usize;
            let name = (0..depth)
                .map(|_| segments[(next() as usize) % segments.len()])
                .collect::<Vec<_>>()
                .join("/");
            files.push(file(name));
        }
        let m = manifest(files);
        assert_eq!(
            base_validate(&m).is_err(),
            m.validate().is_err(),
            "random equivalence on {:?}",
            m.files.iter().map(|f| &f.name).collect::<Vec<_>>()
        );
    }
    println!("equivalence: adversarial cases and 200000 random manifests agree");

    for depth in [0usize, 3] {
        println!("depth={depth}");
        for n in [1_000usize, 5_000, 10_000, 20_000, 40_000] {
            let m = manifest(names(n, depth).into_iter().map(file).collect());
            let rounds = match n {
                1_000 | 5_000 => 5,
                10_000 => 3,
                _ => 1,
            };
            assert!(
                base_validate(&m).is_ok(),
                "the base validation rejected the timed manifest"
            );
            assert!(
                m.validate().is_ok(),
                "the patched validation rejected the timed manifest"
            );
            // Warm up both paths and keep the tree hot.
            let _ = black_box(base_validate(black_box(&m)));
            let _ = black_box(m.validate());
            let mut base_times = Vec::new();
            let mut new_times = Vec::new();
            for _ in 0..rounds {
                let (b, _) = time(|| black_box(base_validate(black_box(&m))));
                let (v, _) = time(|| black_box(m.validate()));
                base_times.push(b);
                new_times.push(v);
            }
            let (base, new) = (median(base_times), median(new_times));
            println!(
                "  n={n:6} base={base:>10.2}ms new={new:>8.3}ms speedup={:>9.0}x rounds={rounds}",
                base / new
            );
        }
    }
}
