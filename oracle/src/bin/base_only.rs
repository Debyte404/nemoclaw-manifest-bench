// SPDX-License-Identifier: Apache-2.0
//! Measure the merge-base validation on the same 4 MiB single-path manifest
//! that `decode_stress` feeds to the patched implementation.

use nemoclaw_runtime::snapshot::{File, Manifest};
use regex::Regex;
use std::collections::BTreeSet;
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

fn main() {
    let segments: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(2_000_000);
    let name = deep_name(segments);
    let m = Manifest {
        repository: "owner/model".into(),
        revision: "a".repeat(40),
        files: vec![File {
            name,
            size: 1,
            sha256: "0".repeat(64),
        }],
    };
    let start = Instant::now();
    let verdict = base_validate(&m);
    println!(
        "segments={segments} base_ok={} elapsed={:.3}s",
        verdict.is_ok(),
        start.elapsed().as_secs_f64()
    );
}
