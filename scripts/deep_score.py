"""Score the frozen mixed readout once on untouched self-play games.

Use the Rust scorer, not a retrained approximation. Report predictions, never
a playing-strength rating. A setup receives one vote regardless of game length.
"""

import argparse
import json
import subprocess
from pathlib import Path

import numpy as np
from study_io import read, sha


def verify(data, fit, data_id, fit_id):
    if not __debug__ or sha(data / "plan.json") != data_id or sha(fit / "spec.json") != fit_id:
        raise ValueError("expected frozen data and fit identities with checks enabled")
    plan = read(data / "plan.json")
    training = read(fit / "plan.json")
    for base, spec in ((fit, training), (data, plan)):
        assert all(sha(base / name) == digest for name, digest in spec["inputs"].items())
    assert training["inputs"]["spec.json"] == fit_id
    log = (data / "trial.log").read_text().splitlines()
    results = read(data / "results.json")
    parent = sha(data / "results.json")
    assert log[-1] == "complete" and log.count("verified " + parent) == 2
    assert results["plan"] == data_id and len(results["receipts"]) == 1280
    assert plan["pairs"] == 5120 and plan["fresh"] == 512
    log = (fit / "fit.log").read_text().splitlines()
    assert log.count("released " + sha(fit / "plan.json")) == 1
    selection = sha(fit / "selection.json")
    assert log[-1] == "complete " + selection + " " + sha(fit / "parity.json")
    info, parity = read(fit / "selection.json"), read(fit / "parity.json")
    assert info["code"] == sha(fit / "deep_readout.py")
    assert info["plan"] == data_id and info["parent"] == parent
    assert len(info["artifacts"]) == 6
    assert all(sha(fit / k) == v for k, v in info["artifacts"].items())
    assert parity["selection"] == selection and parity["check"] == sha(fit / "check")
    assert set(plan["models"]) == set(info["models"]["mixed"]["sources"]) == set(parity["error"])
    for name, scores in parity["error"].items():
        for kind, suffix in (("branch", ".validation"), ("played", ".played")):
            row = scores[kind]
            assert 0 <= row["maxerr"] <= 2e-5 and row["count"] > 0
            assert (fit / (name + suffix)).stat().st_size == 4 * row["count"]
    return plan, results, selection


def score_games(games, values):
    rows = []
    index = 0
    for game in games:
        a, b = game["vp"]
        start = index
        for owner, _, credit, fresh, label, phase, _ in game["rows"]:
            if label is None:
                assert fresh == credit == 0
                continue
            assert owner in (0, 1) and 0 <= phase <= 6
            assert fresh == 512 and 0 < label[3] <= credit + fresh
            raw, search, leading = np.asarray(label[:3], dtype="<u4").view("<f4")
            outcome = np.sign(a - b) * (1 if owner == 0 else -1)
            rows.append((game["seed"], phase, outcome, raw, values[index], search, leading))
            index += 1
        assert index > start
    assert index == len(values)
    arr = np.array(rows, dtype=np.float64)
    assert np.isfinite(arr).all() and np.abs(arr[:, 2:]).max() <= 1
    return arr


def block(data, fit, name, start, plan, result):
    path = data / f"{name}-test-{start}.jsonl"
    receipt = path.with_suffix(".receipt")
    assert sha(receipt) == result["receipts"][path.name]
    rc = read(receipt)
    assert (rc["plan"], rc["source"], rc["start"], rc["split"]) == (
        result["plan"],
        name,
        start,
        "test",
    )
    assert rc["sha"] == sha(path)
    raw = path.read_bytes()
    games = list(map(json.loads, raw.splitlines()))
    assert [g["seed"] for g in games] == list(range(start, start + 8))
    assert all(g["depth"] == 512 for g in games)
    scored = subprocess.check_output(
        ["./check", plan["models"][name][0], name + ".head"],
        cwd=fit,
        input=raw,
        timeout=120,
    )
    rows = score_games(games, np.frombuffer(scored, "<f4"))
    assert len(rows) == rc["counts"][2]
    return rows


def summarize(rows):
    ids, group, n = np.unique(rows[:, 0], return_inverse=True, return_counts=True)
    loss = ((rows[:, 3:] - rows[:, 2:3]) * 0.5) ** 2
    means = np.stack([np.bincount(group, w) / n for w in loss.T], axis=1)
    diff = means[:, 1] - means[:, 0]
    rng = np.random.default_rng(20261225)
    boot = rng.choice(diff, size=(10000, len(ids))).mean(axis=1)
    return dict(
        setups=len(ids),
        decisions=len(rows),
        brier=dict(zip(("raw", "mixed", "q", "leading"), means.mean(axis=0).tolist())),
        mixed_minus_raw=[
            float(diff.mean()),
            *np.quantile(boot, [0.025, 0.975]).tolist(),
        ],
    )


def evaluate(data, fit, data_id, fit_id):
    plan, results, selection = verify(data, fit, data_id, fit_id)
    sources = {}
    for name in sorted(plan["models"]):
        rows = np.concatenate(
            [
                block(data, fit, name, plan["first"] + off, plan, results)
                for off in range(4608, 5120, 8)
            ]
        )
        assert len(rows) == results["stats"][name + "-test"]["counts"][2]
        total = summarize(rows)
        assert total["setups"] == 512
        sources[name] = dict(
            total=total,
            phase={
                str(i): summarize(rows[rows[:, 1] == i])
                for i in range(7)
                if np.any(rows[:, 1] == i)
            },
        )
    assert verify(data, fit, data_id, fit_id)[2] == selection
    return dict(selection=selection, code=sha(Path(__file__)), data=data_id, sources=sources)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("data", type=Path)
    parser.add_argument("fit", type=Path)
    parser.add_argument("data_id")
    parser.add_argument("fit_id")
    args = vars(parser.parse_args())
    report = evaluate(**args)
    assert report == evaluate(**args)
    with Path("report.json").open("x") as stream:
        json.dump(report, stream, sort_keys=True, allow_nan=False)
    print("complete", sha(Path("report.json")))
