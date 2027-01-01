#!/usr/bin/env python3
"""Reproducible local benchmark comparing Veysh release binary vs Bash (and Nushell if installed).
Measures wall-clock latency via time.perf_counter() and true per-process VmHWM/VmRSS
from /proc/self/status on Linux/Android (avoiding fork()-inherited ru_maxrss).
"""

import platform
import shutil
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VEYSH = str(ROOT / "target" / "release" / "veysh")
BASH = shutil.which("bash")
NU = shutil.which("nu")


def run_timed(cmd, cwd=None):
    t0 = time.perf_counter()
    subprocess.run(
        cmd,
        cwd=cwd,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        check=True,
    )
    return (time.perf_counter() - t0) * 1000.0


def bench(cmd, runs=15, warmup=3, cwd=None):
    for _ in range(warmup):
        run_timed(cmd, cwd=cwd)
    times = [run_timed(cmd, cwd=cwd) for _ in range(runs)]
    return {
        "min_ms": min(times),
        "median_ms": statistics.median(times),
        "mean_ms": statistics.mean(times),
        "max_ms": max(times),
        "runs": runs,
    }


def measure_self_rss_kb(cmd):
    if not Path("/proc/self/status").exists():
        return None
    out = subprocess.check_output(cmd, stderr=subprocess.DEVNULL).decode("utf-8", "replace")
    hwm = None
    rss = None
    for line in out.splitlines():
        if line.startswith("VmHWM:"):
            hwm = int(line.split()[1])
        elif line.startswith("VmRSS:"):
            rss = int(line.split()[1])
    return hwm, rss


def fmt_row(name, res):
    return (
        f"| {name} | {res['median_ms']:.2f} ms | {res['min_ms']:.2f} ms | "
        f"{res['max_ms']:.2f} ms | {res['runs']} |"
    )


def main():
    if not Path(VEYSH).exists():
        raise SystemExit(f"Release binary not found: {VEYSH}. Run cargo build --release first.")

    with tempfile.TemporaryDirectory(prefix="veysh-bench-") as tmp:
        tmp_path = Path(tmp)

        log_file = tmp_path / "sample.log"
        with log_file.open("w", encoding="utf-8") as f:
            for i in range(5000):
                level = "ERROR" if i % 10 == 0 else "INFO"
                f.write(f"{level} line {i} payload for portable benchmark\n")

        veysh_loop = tmp_path / "loop.vey"
        veysh_loop.write_text(
            "set total to 0\nfor i in 1 to 1000\n    set total to total + i\nend\nprint total\n",
            encoding="utf-8",
        )
        bash_loop = tmp_path / "loop.sh"
        bash_loop.write_text(
            'total=0\nfor ((i=1; i<=1000; i++)); do\n  total=$((total + i))\ndone\necho "$total"\n',
            encoding="utf-8",
        )

        veysh_fs_lines = ["create folder box"]
        for i in range(50):
            veysh_fs_lines.append(f'create file "box/f{i}.txt" with "hello {i}"')
        veysh_fs_lines.append('find files in "box" ending with ".txt"')
        for i in range(50):
            veysh_fs_lines.append(f'copy "box/f{i}.txt" to "box/c{i}.txt"')
        for i in range(50):
            veysh_fs_lines.append(f'remove file "box/c{i}.txt" --apply')
            veysh_fs_lines.append(f'remove file "box/f{i}.txt" --apply')
        veysh_fs = tmp_path / "fs.vey"
        veysh_fs.write_text("\n".join(veysh_fs_lines) + "\n", encoding="utf-8")

        bash_fs = tmp_path / "fs.sh"
        bash_fs.write_text(
            "mkdir -p box\n"
            'for i in $(seq 0 49); do printf "hello %d" "$i" > "box/f${i}.txt"; done\n'
            'find box -name "*.txt" >/dev/null\n'
            'for i in $(seq 0 49); do cp "box/f${i}.txt" "box/c${i}.txt"; done\n'
            'for i in $(seq 0 49); do rm -f "box/c${i}.txt" "box/f${i}.txt"; done\n',
            encoding="utf-8",
        )

        results = []
        results.append(('Startup: `veysh -c "say ok"`', bench([VEYSH, "-c", "say ok"], runs=30)))
        if BASH:
            results.append(('Startup: `bash -c "echo ok"`', bench([BASH, "-c", "echo ok"], runs=30)))
        if NU:
            results.append(('Startup: `nu -c "echo ok"`', bench([NU, "-c", "echo ok"], runs=30)))

        results.append(("Loop 1..1000: Veysh", bench([VEYSH, str(veysh_loop)], runs=10)))
        if BASH:
            results.append(("Loop 1..1000: Bash", bench([BASH, str(bash_loop)], runs=10)))
        if NU:
            nu_loop = tmp_path / "loop.nu"
            nu_loop.write_text("1..1000 | math sum\n", encoding="utf-8")
            results.append(("Loop 1..1000: Nushell", bench([NU, str(nu_loop)], runs=10)))

        results.append(("File ops (50x): Veysh", bench([VEYSH, str(veysh_fs)], runs=5, warmup=1, cwd=tmp_path)))
        if BASH:
            results.append(("File ops (50x): Bash", bench([BASH, str(bash_fs)], runs=5, warmup=1, cwd=tmp_path)))

        results.append((
            "Search+count (5k lines): Veysh",
            bench([VEYSH, "-c", f'read "{log_file}" | search "ERROR" | count lines'], runs=15),
        ))
        if BASH:
            results.append((
                "Search+count (5k lines): Bash (`grep -c`)",
                bench([BASH, "-c", f'grep -c "ERROR" "{log_file}"'], runs=15),
            ))

        bin_bytes = Path(VEYSH).stat().st_size
        print(f"Platform: {platform.system()} {platform.release()} ({platform.machine()})")
        print(f"Veysh release binary size: {bin_bytes} bytes ({bin_bytes / (1024 * 1024):.2f} MiB)")
        print(f"Bash: {subprocess.check_output([BASH, '--version']).decode().splitlines()[0] if BASH else 'not installed'}")
        print(f"Nushell: {subprocess.check_output([NU, '--version']).decode().strip() if NU else 'not installed'}")
        print()
        print("| Workload | Median | Min | Max | Runs |")
        print("| --- | ---: | ---: | ---: | ---: |")
        for name, res in results:
            print(fmt_row(name, res))

        print()
        print("True per-process memory (`/proc/self/status`):")
        v_mem = measure_self_rss_kb([VEYSH, "-c", 'read /proc/self/status | search "Vm"'])
        if v_mem:
            print(f"  Veysh:   VmHWM={v_mem[0]} kB, VmRSS={v_mem[1]} kB")
        if BASH:
            b_mem = measure_self_rss_kb([
                BASH,
                "-c",
                'while IFS= read -r l; do case "$l" in VmHWM:*|VmRSS:*) echo "$l";; esac; done < /proc/self/status',
            ])
            if b_mem:
                print(f"  Bash:    VmHWM={b_mem[0]} kB, VmRSS={b_mem[1]} kB")


if __name__ == "__main__":
    main()
