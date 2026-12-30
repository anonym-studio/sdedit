"""今の版で、大量の出力のどの段階に時間がかかるかを調べる（TV1）。

使い方: python3 -I tv1.py <作業フォルダー> <繰り返し回数>

`bin/sdedit-bench` は、段階を `TV1_MODE` で切り替える計測用のコピー（本体には入れない）。
  nosend   Rust で PTY を読むだけで、WebView に送らない
  nowrite  WebView に送るが、xterm.js に書かずに受信確認を返す
  norender xterm.js に書くが、端末を画面の外に置いて描画を止める
  normal   変更なし
  window1m 受信確認を待たずに送る量を 256 KiB から 1 MiB にする
"""

import json, os, pathlib, runpy, statistics, sys

HERE = pathlib.Path(__file__).resolve().parent
work = pathlib.Path(sys.argv[1]).resolve()
repeats = int(sys.argv[2])
sys.argv = ["run.py", str(work), "0"]
run = runpy.run_path(str(HERE / "run.py"))["run"]
MODES = ["nosend", "nowrite", "norender", "normal", "window1m"]
results = []
os.environ["BENCH_TAIL"] = "2.5"
with open(work / "tv1.jsonl", "a") as out:
    for repeat in range(repeats):
        for dataset in ("ascii", "mixed"):
            for panes in (1, 4):
                for mode in MODES if repeat % 2 == 0 else MODES[::-1]:
                    log = work / "tv1.log"
                    os.environ.update(TV1_MODE=mode, TV1_LOG=str(log))
                    expected = "33 110" if panes == 1 else "14 53"
                    # ウィンドウの大きさが変わった回や、端末が開かなかった回はやり直す。
                    for attempt in range(3):
                        log.unlink(missing_ok=True)
                        try:
                            result = run("current", panes, dataset)
                        except RuntimeError as error:
                            print("retry", mode, dataset, panes, error, flush=True)
                            continue
                        if set(result["sizes"]) == {expected}:
                            break
                        print("retry", mode, dataset, panes, result["sizes"], flush=True)
                    else:
                        raise SystemExit("could not get a valid run")
                    result["mode"] = mode
                    result["log"] = log.read_text().splitlines() if log.exists() else []
                    results.append(result)
                    out.write(json.dumps(result) + "\n")
                    out.flush()
                    print(mode, dataset, panes, f"{result['seconds']:.2f}", flush=True)
for dataset in ("ascii", "mixed"):
    for panes in (1, 4):
        for mode in MODES:
            group = [r for r in results if (r["data"], r["panes"], r["mode"]) == (dataset, panes, mode)]
            roles = {role: statistics.median(r["cpu_by"].get(role, 0) for r in group) for role in ("app", "WebContent", "GPU")}
            print(dataset, panes, mode, f"seconds={statistics.median(r['seconds'] for r in group):.2f}",
                  f"cpu={statistics.median(r['cpu'] for r in group):.2f}",
                  *(f"{k}={v:.2f}" for k, v in roles.items()))
