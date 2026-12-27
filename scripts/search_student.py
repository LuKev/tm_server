"""Train from frozen competitive tree_trajectory games. Never open the test split."""

import json
import math
import random
import statistics
import subprocess
import sys
import time
from pathlib import Path

from study_io import read, sha


def corpus(base, expected):
    assert sha(base / "plan.json") == expected
    plan = read(base / "plan.json")
    assert (plan["pairs"], plan["fresh"]) in ((5120, 2048), (4608, 512), (4608, 2048))
    assert all(sha(base / k) == v for k, v in plan["inputs"].items())
    log = (base / "trial.log").read_text().splitlines()
    result = base / "results.json"
    assert log[-1] == "complete" and log.count("verified " + sha(result)) == 2
    report = read(result)
    assert report["plan"] == expected
    assert len(report["receipts"]) == len(plan["models"]) * plan["pairs"] // 8
    files = {}
    for source in plan["models"]:
        for split, lo, hi in (("fit", 0, 4096), ("val", 4096, 4608)):
            shards = []
            for offset in range(lo, hi, 8):
                start = plan["first"] + offset
                path = base / f"{source}-{split}-{start}.jsonl"
                receipt = path.with_suffix(".receipt")
                assert report["receipts"][path.name] == sha(receipt)
                rc = read(receipt)
                assert rc["plan"] == expected and rc["sha"] == sha(path)
                assert (rc["source"], rc["split"], rc["start"]) == (source, split, start)
                assert rc["counts"][0] == 8
                shards.append((path, start, rc["counts"][2]))
            assert sum(s[2] for s in shards) == report["stats"][source + "-" + split]["counts"][2]
            files[source, split] = shards
    return plan["models"], files


def batch(proc, shards, mode):
    games = []
    for path, start, roots in shards:
        print(mode, path, file=proc.stdin, flush=True)
        rows = json.loads(proc.stdout.readline())
        assert [row[0] for row in rows] == list(range(start, start + 8))
        assert sum(row[1] for row in rows) == roots
        for _, n, k, m, a in rows:
            assert n > 0 and all(math.isfinite(x) for x in (k, m, a))
            assert k >= -1e-6 and 0 <= m <= 4 * n and 0 <= a <= n
        games.extend(rows)
    return games


def metrics(rows):
    kl, mse, agree = [statistics.mean(row[i] / row[1] for row in rows) for i in (2, 3, 4)]
    return dict(
        games=len(rows),
        roots=sum(row[1] for row in rows),
        kl=kl,
        mse=mse,
        agree=agree,
        joint=kl + mse,
    )


def start_student(plan, model, seed, digest, fraction=0):
    args = [plan["student"], *model, str(seed), str(plan["rate"]), digest]
    if fraction:
        args.append(str(fraction))
    return subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)


def finish(proc):
    proc.stdin.close()
    assert not proc.stdout.read() and proc.wait(timeout=60) == 0


def fit(plan, digest, source, model, seed, files, arm, outputs):
    t = time.monotonic()
    run = source + "-" + arm
    print("start", run, time.ctime())
    rng = random.Random(seed)
    fraction = {"warm": 0, "cold": 0, "mixed": 0.5, "search": 1}[arm]
    parent = ["-", "-"] if arm == "cold" else model
    proc = start_student(plan, parent, seed, digest, fraction)
    val = files[source, "val"]
    epochs = []
    for epoch in range(plan["epochs"] + 1):
        record = dict(epoch=epoch)
        if epoch:
            shards = files[source, "fit"].copy()
            rng.shuffle(shards)
            record["online"] = metrics(batch(proc, shards, "fit"))
        predictions = batch(proc, val, "val")
        record["val"] = metrics(predictions)
        if epoch:
            path = f"{run}-{epoch}.play"
            print("save", path, file=proc.stdin, flush=True)
            frame = proc.stdout.readline().strip()
            assert len(bytes.fromhex(frame)) == 32
            outputs[path] = sha(path)
            record["model"] = [path, frame]
            verify = start_student(plan, record["model"], seed, digest)
            assert batch(verify, val, "val") == predictions
            finish(verify)
        record["elapsed"] = time.monotonic() - t
        print(run, json.dumps(record))
        epochs.append(record)
    finish(proc)
    best = min(epochs[1:], key=lambda e: e["val"]["joint"])
    return dict(epochs=epochs, pick=best["epoch"])


def main(digest):
    if not __debug__ or sha("plan.json") != digest:
        raise ValueError("require pinned plan and assertions")
    plan = read("plan.json")
    base = Path(plan["teacher"])
    models, files = corpus(base, plan["teacher_sha"])
    result = dict(plan=digest, runs={}, outputs={})
    for arm in plan.get("arms", ("warm", "cold")):
        for i, (source, model) in enumerate(sorted(models.items())):
            result["runs"][source + "-" + arm] = fit(
                plan, digest, source, model, plan["seeds"][i], files, arm, result["outputs"]
            )
    assert corpus(base, plan["teacher_sha"]) == (models, files)
    with open("results.json", "x") as out:
        json.dump(result, out, indent=2)


if __name__ == "__main__":
    main(sys.argv[1])
