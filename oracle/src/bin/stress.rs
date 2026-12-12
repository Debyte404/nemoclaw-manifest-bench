// SPDX-License-Identifier: Apache-2.0
//! Regression probe: one valid path with many separators.
//!
//! The old check formats and compares the path once per outer name. The new
//! check performs one BTreeSet lookup per separator. A BTreeSet<&str> lookup
//! compares the borrowed prefix against stored strings byte by byte, so for a
//! single long path whose prefixes match that path, the lookup cost grows with
//! the prefix length and the total grows quadratically.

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

fn conflict_base(names: &[String]) -> bool {
    let seen: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    for name in &seen {
        if seen
            .iter()
            .any(|other| other.starts_with(&format!("{name}/")))
        {
            return true;
        }
    }
    false
}

fn conflict_ancestor(names: &[String]) -> bool {
    let seen: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    for name in &seen {
        if name
            .match_indices('/')
            .any(|(index, _)| seen.contains(&name[..index]))
        {
            return true;
        }
    }
    false
}

fn conflict_range(names: &[String]) -> bool {
    let seen: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    for name in &seen {
        let prefix = format!("{name}/");
        if seen
            .range(prefix.as_str()..)
            .next()
            .is_some_and(|other| other.starts_with(prefix.as_str()))
        {
            return true;
        }
    }
    false
}

fn deep_name(segments: usize) -> String {
    let mut s = String::with_capacity(segments * 2);
    for i in 0..segments {
        if i > 0 {
            s.push('/');
        }
        s.push('a');
    }
    s
}

fn manifest(name: String) -> Manifest {
    Manifest {
        repository: "owner/model".into(),
        revision: "a".repeat(40),
        files: vec![File {
            name,
            size: 1,
            sha256: "0".repeat(64),
        }],
    }
}

fn main() {
    println!("segments\tprefix_bytes\tconflict_base_ms\tconflict_ancestor_ms\tconflict_range_ms\tvalidate_base_ms\tvalidate_range_ms");
    for segments in [
        1_000usize, 2_000, 4_000, 8_000, 16_000, 32_000, 64_000, 128_000, 256_000, 512_000,
        1_000_000,
    ] {
        let name = deep_name(segments);
        let name_len = name.len();
        let m = manifest(name.clone());
        let names = vec![name];

        let start = Instant::now();
        let base_conflict = black_box(conflict_base(black_box(&names)));
        let base_conflict_ms = start.elapsed().as_secs_f64() * 1e3;

        let start = Instant::now();
        let ancestor_conflict = black_box(conflict_ancestor(black_box(&names)));
        let ancestor_conflict_ms = start.elapsed().as_secs_f64() * 1e3;

        let start = Instant::now();
        let range_conflict = black_box(conflict_range(black_box(&names)));
        let range_conflict_ms = start.elapsed().as_secs_f64() * 1e3;

        let start = Instant::now();
        let base = black_box(base_validate(black_box(&m)));
        let base_ms = start.elapsed().as_secs_f64() * 1e3;

        let start = Instant::now();
        let range = black_box(m.validate());
        let range_ms = start.elapsed().as_secs_f64() * 1e3;

        assert_eq!(base_conflict, ancestor_conflict, "predicate disagreement");
        assert_eq!(base_conflict, range_conflict, "predicate disagreement");
        assert!(base.is_err() == false && range.is_ok(), "expected valid manifest");
        println!(
            "{segments}\t{name_len}\t{base_conflict_ms:.3}\t{ancestor_conflict_ms:.3}\t{range_conflict_ms:.3}\t{base_ms:.3}\t{range_ms:.3}"
        );
    }
}
