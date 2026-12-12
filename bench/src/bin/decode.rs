// SPDX-License-Identifier: Apache-2.0
//! End-to-end `ModelManifest::decode` on a manifest near the 4 MiB limit.
//!
//! `decode` parses the JSON and then calls the conflict validation.  The base
//! parse time is the same; the base validation time is the 35,000-entry row of
//! `manifest-bench`.

use nemoclaw_runtime::snapshot::ModelManifest;
use std::time::Instant;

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
    for n in [1_000usize, 5_000, 10_000, 20_000, 35_000] {
        let text = document(n);
        let bytes = text.as_bytes();
        assert!(bytes.len() <= 4 << 20, "n={n} is over the limit");
        let start = Instant::now();
        let parsed: ModelManifest = serde_json::from_slice(bytes).unwrap();
        let parse = start.elapsed();
        let start = Instant::now();
        let decoded = ModelManifest::decode(bytes).unwrap();
        let decode = start.elapsed();
        assert_eq!(parsed.files.len(), n);
        assert_eq!(decoded.files.len(), n);
        println!(
            "n={n:6} bytes={:8} parse={:8.2}ms decode(patched)={:8.2}ms",
            bytes.len(),
            parse.as_secs_f64() * 1e3,
            decode.as_secs_f64() * 1e3
        );
    }
}
