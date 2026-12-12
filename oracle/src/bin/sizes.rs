// SPDX-License-Identifier: Apache-2.0
//! Check whether the PR's 35,000/40,000-entry local manifests fit the 4 MiB cap.

use nemoclaw_runtime::snapshot::{File, ModelFile, ModelManifest};

fn flat_names(n: usize) -> Vec<String> {
    (0..n)
        .map(|i| format!("model-{i:05}-of-{n:05}.safetensors"))
        .collect()
}

fn depth_names(n: usize, depth: usize) -> Vec<String> {
    (0..n)
        .map(|i| {
            if i % 3 == 0 {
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

fn size(names: Vec<String>, with_modified: bool) -> usize {
    let manifest = ModelManifest {
        version: 1,
        repository: "owner/model".into(),
        revision: "a".repeat(40),
        files: names
            .into_iter()
            .map(|name| ModelFile {
                file: File {
                    name,
                    size: 1,
                    sha256: "0".repeat(64),
                },
                modified: with_modified.then_some(0),
            })
            .collect(),
    };
    serde_json::to_vec(&manifest).unwrap().len()
}

fn main() {
    for n in [35_000usize, 40_000] {
        for (label, names) in [
            ("flat", flat_names(n)),
            ("depth3", depth_names(n, 3)),
        ] {
            for modified in [false, true] {
                println!(
                    "n={n} {label} modified={modified} bytes={} cap={} fits={}",
                    size(names.clone(), modified),
                    4 << 20,
                    size(names.clone(), modified) <= 4 << 20
                );
            }
        }
    }
}
