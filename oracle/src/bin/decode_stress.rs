// SPDX-License-Identifier: Apache-2.0
//! Measure the actual local-manifest path (`ModelManifest::decode`) on a
//! single valid path with many separators, near the 4 MiB decode limit.

use nemoclaw_runtime::snapshot::ModelManifest;
use std::time::Instant;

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
        .unwrap_or(1_048_576);
    let name = deep_name(segments);
    let manifest = serde_json::json!({
        "version": 1,
        "repository": "owner/model",
        "revision": "a".repeat(40),
        "files": [{
            "name": name,
            "size": 1,
            "sha256": "0".repeat(64),
        }],
    });
    let bytes = serde_json::to_vec(&manifest).unwrap();
    println!(
        "segments={segments} name_bytes={} manifest_bytes={} limit={}",
        name.len(),
        bytes.len(),
        4 << 20
    );
    let start = Instant::now();
    let decoded = ModelManifest::decode(&bytes);
    let elapsed = start.elapsed().as_secs_f64();
    println!(
        "decode_ok={} elapsed={elapsed:.3}s",
        decoded.is_ok()
    );
    if let Err(error) = decoded {
        println!("error: {error}");
    }
}
