"""Run from an isolated directory with the pinned probe, source and plan."""

import json
import math
import os
import statistics
import struct
import subprocess
import sys
import time
from pathlib import Path

from study_io import sha


def require(ok, message):
    if not ok:
        raise ValueError(message)


def publish(path, data):
    with Path(path).open("x") as out:
        json.dump(data, out, indent=2, sort_keys=True, allow_nan=False)
        out.write("\n")


def verify(game, frame, draw, cap):
    require((game["frame"], game["seed"], game["limit"]) == (frame, draw, cap), "identity")
    require(game["terminal"] and game["trace"] and isinstance(game["margin"], int), "trace")
    offsets = [i for i in (1, 2, 3, 5, 8) if i <= game["candidates"]]
    require([r["offset"] for r in game["roots"]] == offsets, "sampling")
    last = math.inf
    for r in game["roots"]:
        require(0 <= r["ply"] < last and r["key"] and r["owner"] in (0, 1), "ordering")
        last = r["ply"]
        require(0 < r["nodes"] <= cap and r["plans"] >= 2, "budget")
        if not r["solved"]:
            require(not {"picked", "native", "bundled", "best"}.intersection(r), "partial")
            continue
        native, plans = r["native"], r["bundled"]
        require(len(native) == r["legal"] and len(plans) == r["plans"], "coverage")
        scores = [s for _, s in native]
        chosen = [v for m, _, v, _, _ in plans if m == r["choice"]]
        require(chosen and all(v == r["picked"] for v in chosen), "choice")
        require(sum(n for _, n, *_ in plans) == 256, "visits")
        require(all(math.isfinite(p) and -1 <= v <= 1 for _, _, _, p, v in plans), "model")
        require(min(scores) == r["worst"] and max(scores) == r["best"], "scores")
        require(r["best"] >= r["offered"] == max(x[2] for x in plans), "offer")


def summarize(rows):
    solved = [r for r in rows if r["solved"]]
    result = dict(
        roots=len(rows),
        solved=len(solved),
        unknown=len(rows) - len(solved),
        brute_verified=sum(r.get("brute_checked", False) for r in solved),
        nodes=sum(r["nodes"] for r in rows),
    )
    for timer in ("solve_us", "search_us", "value_us"):
        times = sorted(r[timer] for r in rows)
        if times:
            result[timer] = [statistics.median(times), times[math.ceil(0.95 * len(times)) - 1]]
    if not solved:
        return result
    result.update(
        vp_choices=sum(r["best"] > r["worst"] for r in solved),
        outcome_choices=sum(
            (r["best"] > 0 >= r["worst"]) or (r["best"] == 0 > r["worst"]) for r in solved
        ),
        can_win=sum(r["best"] > 0 for r in solved),
        filtered=sum(r["best"] > r["offered"] for r in solved),
        unseen=sum(
            r["best"] == r["offered"]
            and not any(n and v == r["best"] for _, n, v, *_ in r["bundled"])
            for r in solved
        ),
    )
    for name, column in [("prior", 3), ("afterstate", 4), ("mcts", None)]:
        missed = lost = regret = suboptimal = tied = 0
        for r in solved:
            best = r["best"]
            values = [r["picked"]]
            if column is not None:
                high = max(a[column] for a in r["bundled"])
                values = [a[2] for a in r["bundled"] if a[column] == high]
            tied += len(values) > 1
            missed += statistics.mean(best > 0 >= v for v in values)
            lost += statistics.mean(best == 0 > v for v in values)
            suboptimal += statistics.mean(v < best for v in values)
            regret += best - statistics.mean(values)
        result[name] = dict(
            missed_win=missed,
            thrown_draw=lost,
            suboptimal=suboptimal,
            ties=tied,
            mean_vp_loss=regret / len(solved),
        )
    return result


def main(digest, mode):
    require(mode in ("run", "check") and sha("plan.json") == digest, "plan")
    plan = json.loads(Path("plan.json").read_text())
    for path, expected in plan["inputs"].items():
        require(sha(path) == expected, path)
    run = mode == "run"
    if run:
        Path("started").touch(exist_ok=False)
    results = {}
    for phase in ("verify", "measure"):
        start, total, block = plan[phase]
        for model, frame in plan["models"].items():
            name = phase + "-" + Path(model).stem
            rows = []
            attempts = []
            wall = 0
            for first in range(start, start + total, block):
                raw = Path(f"{name}-{first}.jsonl")
                receipt = raw.with_suffix(".receipt")
                parent = Path(plan["base"]) / raw if "base" in plan and phase == "measure" else None
                if parent:
                    originals = [json.loads(line) for line in parent.read_text().splitlines()]
                    require(len(originals) == block, "originals")
                if run:
                    begin = time.monotonic()
                    with raw.open("xb") as out:
                        subprocess.run(
                            [
                                "./probe",
                                model,
                                frame,
                                str(first),
                                str(block),
                                str(plan["limit"]),
                                phase,
                                *([str(parent)] if parent else []),
                            ],
                            stdout=out,
                            check=True,
                            env=dict(os.environ, VECLIB_MAXIMUM_THREADS="1"),
                            timeout=1800,
                        )
                    record = dict(seconds=time.monotonic() - begin, plan=digest, sha=sha(raw))
                else:
                    record = json.loads(receipt.read_text())
                require(record["plan"] == digest and record["sha"] == sha(raw), "receipt")
                wall += record["seconds"]
                games = [json.loads(line) for line in raw.read_text().splitlines()]
                require(len(games) == block, "games")
                for i, game in enumerate(games):
                    verify(game, frame, first + i, plan["limit"])
                    if parent:
                        original = originals[i]
                        for field in (
                            "trace",
                            "terminal",
                            "margin",
                            "frame",
                            "seed",
                            "candidates",
                            "factions",
                        ):
                            require(original[field] == game[field], field)
                        require(len(original["roots"]) == len(game["roots"]), "root count")
                        for old, new in zip(original["roots"], game["roots"]):
                            if old["solved"]:
                                # Rust JSON parsing may shift the last f64 digit of f32 fields.
                                for before, after in zip(old["bundled"], new["bundled"]):
                                    require(
                                        struct.pack("ff", *before[3:])
                                        == struct.pack("ff", *after[3:]),
                                        "changed model output",
                                    )
                                    after[3:] = before[3:]
                                require(old == new, "changed proof")
                            else:
                                for field in (
                                    "key",
                                    "ply",
                                    "owner",
                                    "offset",
                                    "choice",
                                    "legal",
                                    "plans",
                                ):
                                    require(old[field] == new[field], field)
                                attempts.append(new)
                    rows.extend(game["roots"])
                if run:
                    publish(receipt, record)
                    print(name, first, block, round(record["seconds"], 2), flush=True)
            stats = summarize(rows)
            if phase == "verify":
                require(stats["brute_verified"] > 0, "no independent verification")
            results[name] = dict(
                games=total,
                seconds=wall,
                all=stats,
                offsets={
                    str(i): summarize([r for r in rows if r["offset"] == i])
                    for i in (1, 2, 3, 5, 8)
                },
            )
            if attempts:
                require(len(attempts) == plan["unknowns"][name], "retry scope")
                results[name]["retries"] = summarize(attempts)
    if run:
        publish("results.json", results)
    require(results == json.loads(Path("results.json").read_text()), "summary")
    print("verified", sha("results.json"))


if __name__ == "__main__":
    main(*sys.argv[1:])
