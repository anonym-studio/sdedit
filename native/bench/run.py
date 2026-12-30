"""今の版（xterm.js）と `native/`（GPUI）で、大量の出力を流し切る時間と CPU を比べる。

使い方: python3 -I run.py <作業フォルダー> <繰り返し回数>

作業フォルダーの `bin/sdedit-bench` と `bin/wsctl`（今の版のリリースビルド）と `activate`
（`swiftc activate.swift -o activate`）を使う。`native/` は、次でビルドしておく。

    cargo build --release --manifest-path native/Cargo.toml
    cargo build --release --manifest-path cli/Cargo.toml --target-dir native/target

`BENCH_WINDOWS='{"1": "幅x高さ", "4": "幅x高さ"}'` で、`native/` の端末の大きさを今の版にそろえる。
両方のウィンドウが画面に出るため、計測中は Mac を操作しない。
"""

import json, os, pathlib, random, shutil, signal, statistics, subprocess, sys, tempfile, time

HERE = pathlib.Path(__file__).resolve().parent
WORK = pathlib.Path(sys.argv[1]).resolve()
NATIVE = HERE.parent / "target/release/sdedit-native"
CURRENT = WORK / "bin/sdedit-bench"
SIZE = 50 * 1024 * 1024
HOME = pathlib.Path.home()
# 試験用の名前の分だけを消す。利用者の版の保存先は別。
STATE = [
    HOME / "Library/WebKit/sdedit-bench",
    HOME / "Library/Caches/sdedit-bench",
    HOME / "Library/Application Support/studio.anonym.sdedit.bench",
]


def data(name):
    path = WORK / f"{name}.txt"
    if path.exists():
        return path
    random.seed(1)
    if name == "ascii":
        words = "cargo build finished warning unused variable src main rs test result ok".split()
        lines = [" ".join(random.choice(words) for _ in range(12)) for _ in range(500)]
    else:
        parts = ["\x1b[32m成功\x1b[0m", "\x1b[1;31merror\x1b[0m", "テストを実行しています", "src/main.rs:10", "─── 結果 ───", "\x1b[38;2;255;128;0m警告\x1b[0m", "ok"]
        lines = [" ".join(random.choice(parts) for _ in range(7)) for _ in range(500)]
    block = ("\n".join(lines) + "\n").encode()
    path.write_bytes(block * (SIZE // len(block)))
    return path


def table():
    out = subprocess.run(["ps", "-axo", "pid=,ppid=,rss=,time=,command="], capture_output=True, text=True).stdout
    rows = {}
    for line in out.splitlines():
        pid, ppid, rss, cpu, command = line.split(None, 4)
        seconds = 0.0
        for part in cpu.replace("-", ":").split(":"):
            seconds = seconds * 60 + float(part)
        rows[int(pid)] = (int(ppid), int(rss), seconds, command)
    return rows


def webkit(rows):
    return {pid for pid, row in rows.items() if "/com.apple.WebKit." in row[3]}


def wait(condition, what, seconds=60):
    end = time.monotonic() + seconds
    while not condition():
        if time.monotonic() > end:
            raise RuntimeError(f"timed out: {what}")
        time.sleep(0.02)


def run(app, panes, dataset, window=None):
    for path in STATE:
        shutil.rmtree(path, ignore_errors=True)
    root = pathlib.Path(tempfile.mkdtemp(dir=WORK, prefix="run."))
    bench, tmp, folder, zdot = (root / name for name in ("bench", "tmp", "folder", "zdot"))
    for path in (bench, tmp, folder, zdot):
        path.mkdir()
    shutil.copy(HERE / "zshrc", zdot / ".zshrc")
    env = {k: v for k, v in os.environ.items() if not k.startswith(("APP_", "SDEDIT_", "BENCH_"))}
    env.update(TMPDIR=str(tmp), ZDOTDIR=str(zdot), SHELL="/bin/zsh", BENCH_DIR=str(bench),
               BENCH_PANES=str(panes), BENCH_DATA=str(data(dataset)))
    if app == "current":
        env["BENCH_WSCTL"] = str(WORK / "bin/wsctl")
        command = [str(CURRENT), str(folder)]
    else:
        # 配置の保存先を、利用者のものと分ける。
        env.update(HOME=str(root / "home"), BENCH_WSCTL=str(NATIVE.parent / "wsctl"))
        if window:
            env["SDEDIT_WINDOW_SIZE"] = window
        command = [str(NATIVE), str(folder)]
    before = webkit(table())
    process = subprocess.Popen(command, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        activate = [str(WORK / "activate"), str(process.pid)]
        time.sleep(1)
        subprocess.run(activate, check=True)
        try:
            wait(lambda: all((bench / f"role.{n}").exists() for n in range(1, panes + 1)), "terminals", 30)
        except RuntimeError:
            if os.environ.get("BENCH_DEBUG"):
                subprocess.run(["screencapture", "-x", os.environ["BENCH_DEBUG"]])
                print(sorted(path.name for path in bench.iterdir()), process.poll())
            raise
        time.sleep(3 if panes == 1 else 6)
        subprocess.run(activate, check=True)
        time.sleep(1)

        def mine():
            rows = table()
            pids = {process.pid} | (webkit(rows) - before)
            return rows, [pid for pid in pids if pid in rows]

        rows, pids = mine()
        cpu = sum(rows[pid][2] for pid in pids)
        start_cpu = {pid: rows[pid][2] for pid in pids}
        (bench / "go").touch()
        done = [bench / f"done.{n}" for n in range(1, panes + 1)]
        peak = 0
        end = time.monotonic() + 600
        while not all(path.exists() and path.read_text().endswith("\n") for path in done):
            if time.monotonic() > end or process.poll() is not None:
                raise RuntimeError(f"{app} did not finish")
            rows, pids = mine()
            peak = max(peak, sum(rows[pid][1] for pid in pids))
            time.sleep(0.2)
        time.sleep(float(os.environ.get("BENCH_TAIL", 1)))  # 残りの描画
        rows, pids = mine()
        cpu_by = {}
        for pid in pids:
            role = "app" if pid == process.pid else rows[pid][3].split("com.apple.WebKit.")[-1].split(".")[0].split("/")[0]
            cpu_by[role] = cpu_by.get(role, 0) + rows[pid][2] - start_cpu.get(pid, 0)
        times = [tuple(map(float, path.read_text().split())) for path in done]
        return {
            "app": app, "panes": panes, "data": dataset,
            "seconds": max(t[1] for t in times) - min(t[0] for t in times),
            "cpu": sum(rows[pid][2] for pid in pids) - cpu,
            "peak_rss_mb": peak / 1024,
            "cpu_by": cpu_by,
            "sizes": [(bench / f"size.{n}").read_text().strip() for n in range(1, panes + 1)],
        }
    finally:
        process.send_signal(signal.SIGTERM)
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
        wait(lambda: not (webkit(table()) - before), "webview processes", 20)
        shutil.rmtree(root, ignore_errors=True)


def main():
    repeats = int(sys.argv[2])
    windows = json.loads(os.environ.get("BENCH_WINDOWS", "{}"))
    results = []
    with open(WORK / "results.jsonl", "a") as log:
        for repeat in range(repeats):
            for dataset in ("ascii", "mixed"):
                for panes in (1, 4):
                    order = ["current", "native"] if repeat % 2 == 0 else ["native", "current"]
                    for app in order:
                        result = run(app, panes, dataset, windows.get(str(panes)) if app == "native" else None)
                        results.append(result)
                        log.write(json.dumps(result) + "\n")
                        log.flush()
                        print(result, flush=True)
    for dataset in ("ascii", "mixed"):
        for panes in (1, 4):
            for app in ("current", "native"):
                group = [r for r in results if (r["data"], r["panes"], r["app"]) == (dataset, panes, app)]
                print(dataset, panes, app, *(f"{key}={statistics.median(r[key] for r in group):.2f}"
                                             for key in ("seconds", "cpu", "peak_rss_mb")))


if __name__ == "__main__":
    main()
