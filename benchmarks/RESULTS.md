# Veysh v0.3.0 — Real Benchmark Results

All numbers below were measured directly on this host using `python3 benchmarks/bench.py` against the optimized `target/release/veysh` binary (no synthetic or estimated figures).

## Environment

- **OS / Kernel:** `Linux localhost 4.19.191+ #1 SMP PREEMPT Fri Apr 17 22:01:16 CST 2026 aarch64 Android` (Android 13, Termux)
- **Rust toolchain:** `rustc 1.100.1 (20ddd0171 2026-11-25)`
- **Veysh binary size:** `2,307,440 bytes` (`2.20 MiB`)
- **Bash:** `GNU bash, version 5.3.20(1)-release (aarch64-unknown-linux-android)`
- **Nushell (`nu`):** Not installed on this host — **not measured** (no placeholder values recorded).

## Wall-Clock Latency

| Workload | Median | Min | Max | Runs |
| --- | ---: | ---: | ---: | ---: |
| Startup: `veysh -c "say ok"` | 10.38 ms | 7.59 ms | 19.41 ms | 30 |
| Startup: `bash -c "echo ok"` | 12.44 ms | 10.27 ms | 17.75 ms | 30 |
| Loop 1..1000: Veysh | 11.70 ms | 9.94 ms | 13.57 ms | 10 |
| Loop 1..1000: Bash | 19.92 ms | 19.28 ms | 20.26 ms | 10 |
| File ops (50x create/find/copy/remove): Veysh | 34.40 ms | 33.11 ms | 35.11 ms | 5 |
| File ops (50x create/find/copy/remove): Bash | 1399.03 ms | 1387.12 ms | 1433.26 ms | 5 |
| Search+count (5,000 lines): Veysh | 11.66 ms | 11.10 ms | 15.17 ms | 15 |
| Search+count (5,000 lines): Bash (`grep -c`) | 19.20 ms | 16.90 ms | 20.98 ms | 15 |

## Memory Footprint (True Per-Process `/proc/self/status`)

Measured directly from each shell's own `/proc/self/status` without spawning helper subprocesses (earlier `wait4()` `ru_maxrss` checks reflected the parent Python process's `16.6 MiB` high-water mark inherited across `fork()` and were discarded in favor of true per-process `VmHWM` / `VmRSS`).

| Shell | `VmHWM` (Peak RSS) | `VmRSS` |
| --- | ---: | ---: |
| Veysh (`read /proc/self/status \| search "Vm"`) | `2,948 kB` (2.88 MiB) | `2,948 kB` (2.88 MiB) |
| Bash (builtin `while read` over `/proc/self/status`) | `3,360 kB` (3.28 MiB) | `3,360 kB` (3.28 MiB) |

## Caveats & Interpretation

- File operations are substantially faster in Veysh than Bash here because Veysh executes `create file`, `find files`, `copy`, and `remove file` in-process via native syscalls, whereas the Bash script forks external `seq`, `find`, `cp`, and `rm` processes.
- Results are single-host Android/aarch64 measurements; desktop Linux, macOS, and Windows timings will differ (Windows process-spawn overhead typically amplifies the gap on multi-process Bash/Git Bash loops).
- Reproduce on any Unix host with: `cargo build --release && python3 benchmarks/bench.py`
