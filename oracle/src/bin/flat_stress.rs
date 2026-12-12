// SPDX-License-Identifier: Apache-2.0
//! Flat/depth-3 manifest comparison for the range-based conflict check.

use nemoclaw_runtime::snapshot::{File, Manifest};
use regex::Regex;
use std::collections::BTreeSet;
use std::hint::black_box;
use std::path::{Component, Path};
use std::time::Instant;

const IDENTITY: &str = "model manifest lacks immutable identity";
const INVALID: &str = "model manifest has invalid or duplicate files";
const OVERFLOW: &str = "model snapshot size overflow";
const CONFLICT: &str = "model file conflicts with a directory";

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

fn main() {
    println!("depth\tn\tbase_ms\trange_ms\tratio");
    for (depth, n) in [(0usize, 1_000usize), (0, 5_000), (0, 10_000), (3, 10_000)] {
        let m = Manifest {
            repository: "owner/model".into(),
            revision: "a".repeat(40),
            files: names(n, depth)
                .into_iter()
                .map(|name| File {
                    name,
                    size: 1,
                    sha256: "0".repeat(64),
                })
                .collect(),
        };
        let start = Instant::now();
        let base = black_box(base_validate(black_box(&m)));
        let base_ms = start.elapsed().as_secs_f64() * 1e3;
        let start = Instant::now();
        let range = black_box(m.validate());
        let range_ms = start.elapsed().as_secs_f64() * 1e3;
        assert!(base.is_ok() && range.is_ok(), "expected non-conflicting");
        println!("{depth}\t{n}\t{base_ms:.3}\t{range_ms:.3}\t{:.1}", base_ms / range_ms);
    }
}
