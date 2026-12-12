// SPDX-License-Identifier: Apache-2.0
//! Time the rejected ancestor scan on one long path.
//!
//! The first submitted patch checked every prefix of every name against the
//! set. A `BTreeSet` comparison scans the prefix, so one path with many
//! separators is quadratic. This probe preserves that implementation so the
//! rejected alternative has a raw log, separately from the final range check.

use std::collections::BTreeSet;
use std::time::Instant;

fn main() {
    let segments: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(2_000_000);
    let mut name = String::with_capacity(segments * 2);
    for i in 0..segments {
        if i > 0 {
            name.push('/');
        }
        name.push('a');
    }
    let seen: BTreeSet<&str> = [name.as_str()].into_iter().collect();
    let start = Instant::now();
    let conflict = seen.iter().any(|name| {
        name.match_indices('/')
            .any(|(index, _)| seen.contains(&name[..index]))
    });
    println!(
        "segments={segments} ancestor_conflict={conflict} elapsed={:.3}s",
        start.elapsed().as_secs_f64()
    );
}
