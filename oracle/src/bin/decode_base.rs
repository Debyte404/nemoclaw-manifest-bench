// SPDX-License-Identifier: Apache-2.0
//! Measure the merge-base validation on the exact 35,000-entry decode document
//! that `manifest-bench`'s `decode` bin feeds to the patched implementation.

use nemoclaw_runtime::snapshot::ModelManifest;
use regex::Regex;
use std::collections::BTreeSet;
use std::path::{Component, Path};
use std::time::Instant;

const IDENTITY: &str = "model manifest lacks immutable identity";
const INVALID: &str = "model manifest has invalid or duplicate files";
const OVERFLOW: &str = "model snapshot size overflow";
const CONFLICT: &str = "model file conflicts with a directory";

fn base_validate(m: &nemoclaw_runtime::snapshot::Manifest) -> Result<(), &'static str> {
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
    let _ = size;
    Ok(())
}

fn document(n: usize) -> String {
    let mut json = String::from(
        "{\"version\":1,\"repository\":\"owner/model\",\"revision\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"files\":[",
    );
    for i in 0..n {
        if i > 0 {
            json.push(',');
        }
        json.push_str(&format!(
            "{{\"name\":\"f{i:05}\",\"size\":1,\"sha256\":\"{}\",\"modified\":null}}",
            "0".repeat(64)
        ));
    }
    json.push_str("]}");
    json
}

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(35_000);
    let text = document(n);
    let bytes = text.as_bytes();
    assert!(bytes.len() <= 4 << 20, "document is over the 4 MiB cap");
    let parsed: ModelManifest = serde_json::from_slice(bytes).unwrap();
    let manifest = parsed.snapshot();
    let start = Instant::now();
    let verdict = base_validate(&manifest);
    println!(
        "n={n} bytes={} base_ok={} base_validate_seconds={:.3}",
        bytes.len(),
        verdict.is_ok(),
        start.elapsed().as_secs_f64()
    );
}
