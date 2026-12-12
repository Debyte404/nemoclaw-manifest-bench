# NemoClaw manifest conflict-check reproduction

This repository reproduces the measurements and the exact-error comparison for
[NVIDIA/NemoClaw PR #15295](https://github.com/NVIDIA/NemoClaw/pull/15295). It is not part of the
pull request.

## What it contains

- `bench`: compares the real `Manifest::validate` from the NemoClaw checkout with a verbatim copy
  of the base function from `v1`, interleaved in one process, on synthetic flat and depth-3
  inventories.
- `oracle`: an exact-error differential check over 332,498 manifests (base copy, patched function,
  and an independent semantic oracle), plus the local decode and deep-path probes.
- `results/`: the raw logs from the run quoted in the pull request.

## Layout

The Cargo manifests use `../../NemoClaw/crates/nemoclaw-runtime`, so the NemoClaw checkout must be
a sibling of this repository:

```
work/
  NemoClaw/                       # the PR head
  nemoclaw-manifest-bench/
    bench/
    oracle/
    results/
```

## Prepare

```sh
mkdir work && cd work
git clone --branch perf/manifest-range-check https://github.com/Debyte404/NemoClaw NemoClaw
git clone https://github.com/Debyte404/nemoclaw-manifest-bench
cd nemoclaw-manifest-bench
```

The NemoClaw checkout must be the PR head. If it is `v1`, both sides are the base function and the
benchmark shows no difference.

The pinned toolchain is Rust 1.100.0 (`rust-toolchain.toml`).

## Run

The full harness takes about five minutes on the reported host; the 40,000-entry base rows dominate.

```sh
cargo run --release -p manifest-bench
cargo run --release -p manifest-bench --bin decode
cargo run --release -p manifest-oracle --bin manifest-oracle
cargo run --release -p manifest-oracle --bin decode_base -- 35000
cargo run --release -p manifest-oracle --bin decode_stress -- 2000000
```

The optional probes are `ancestor_stress`, `base_only`, `flat_stress`, `sizes`, and `stress` in
the `manifest-oracle` package. `ancestor_stress` times the rejected ancestor scan on one long path;
`stress` prints the ancestor check next to the final check for one deep path; `flat_stress` prints
the same comparison for flat and nested names.

If possible, pin one P-core. The reported run used logical CPU 0 on the Intel Core i7-14650HX.

## Expected results

Final run, release with thin LTO, Windows 11, Intel Core i7-14650HX, pinned to one P-core. Base and
patched ran interleaved in one process; medians of 5 rounds at 1,000 and 5,000 entries, 3 rounds at
10,000, and one round at 20,000 and 40,000.

| Files | Base, flat | Patched, flat | Base, nested | Patched, nested |
|---|---|---|---|---|
| 1,000 | 76.81 ms | 0.525 ms | 78.11 ms | 0.571 ms |
| 5,000 | 2.05 s | 2.273 ms | 1.97 s | 2.388 ms |
| 10,000 | 7.79 s | 4.238 ms | 7.79 s | 5.185 ms |
| 20,000 | 31.3 s | 8.885 ms | 31.9 s | 10.891 ms |
| 40,000 | 126.2 s | 25.972 ms | 130.5 s | 21.547 ms |

The nested case mixes one third flat names and five-segment paths
(`metadata/part-…/sub0/sub1/file-…`), matching the generator's `depth=3` setting.

The 20,000- and 40,000-entry rows are scaling proxies above the Hugging Face cap of 10,000 entries;
the 40,000-entry rows are also above the 4 MiB cap at these names.

Local decode and deep-path probes:

- `decode_base -- 35000`: 54.772 s for one base validation of the exact 35,000-entry document
  (4,165,104 bytes, under the 4 MiB cap). A start validates the same manifest up to six times
  (three decodes), so a replaced but still valid manifest can delay startup by several minutes.
- `decode` (patched): 29.50 ms for the same document, including JSON parse.
- `decode_stress -- 2000000`: 17 ms full decode for a valid 4 MiB path with 2,000,000 segments.
- `ancestor_stress -- 2000000`: the rejected ancestor scan on the same path. It took 129.089 s on
  the reported host; reviewer runs measured 93 to 133 s. The final decode of the same path is 17 ms.
- `manifest-oracle`: `checked 332498 manifests ... PASS`.

The raw logs are in `results/`.

## Protocol and limits

- The base function is a verbatim copy of the `v1` implementation; the patched side is the
  NemoClaw checkout.
- The harness asserts that both validators accept the timed manifest. `black_box` wraps both timed
  results. A control at 10,000 entries measured 4.10 ms with `black_box` and 4.14 ms without.
- The host is a hybrid Intel Core i7-14650HX; core placement changes absolute times. The reported
  run is pinned to one P-core.
- The benchmark uses synthetic names. The runtime executes on Linux; these timings are from
  Windows 11.
- The 20,000- and 40,000-entry timings are single samples.
- The production workspace release profile differs from the harness profile (the harness uses thin
  LTO for both sides).

## Tests in the pull request

The unit tests are in `crates/nemoclaw-runtime/src/snapshot/tests.rs` in the pull request. Run:

```sh
cargo test -p nemoclaw-runtime --lib
```

## License

Apache-2.0. Copyright (c) 2026 Debyte404. The NemoClaw code it refers to is
Copyright (c) 2026 NVIDIA CORPORATION & AFFILIATES and licensed under Apache-2.0.
