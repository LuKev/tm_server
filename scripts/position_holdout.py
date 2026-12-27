"""Evaluate a sealed position-readout comparison. No optimization or selection.

The two collection methods have different auxiliary targets. Compare losses
within each collection, averaging within setup before resampling setups.
"""

import argparse
import json
import subprocess
from pathlib import Path

import frontier_value as fv
import leaf_readout as leaf
import numpy as np
import study_io
import tree_trajectory as tree

ARMS = {"tree": ("mixed", "paired"), "leaf": ("root", "leaf")}


def verify(kind, data, data_id, fit, fit_id):
    if (
        not __debug__
        or study_io.sha(data / "plan.json") != data_id
        or study_io.sha(fit / "spec.json") != fit_id
    ):
        raise ValueError("expected pinned data and fit with assertions enabled")
    plan = study_io.read(data / "plan.json")
    training = study_io.read(fit / "plan.json")
    assert training["inputs"]["spec.json"] == fit_id
    for base, manifest in ((data, plan), (fit, training)):
        assert all(study_io.sha(base / k) == v for k, v in manifest["inputs"].items())
    logs = (data / "trial.log").read_text().splitlines()
    parent = study_io.sha(data / "results.json")
    assert logs[-1] == "complete" and logs.count("verified " + parent) == 2
    report = study_io.read(data / "results.json")
    assert report["plan"] == data_id and len(report["receipts"]) == 1280
    assert plan["pairs"] == 5120 and plan["fresh"] == (2048 if kind == "tree" else 256)
    assert set(plan["models"]) == set(fv.SOURCES)
    logs = (fit / "fit.log").read_text().splitlines()
    selection = study_io.sha(fit / "selection.json")
    assert logs.count("released " + study_io.sha(fit / "plan.json")) == 1
    assert logs[-1] == "complete " + selection + " " + study_io.sha(fit / "parity.json")
    info, parity = study_io.read(fit / "selection.json"), study_io.read(fit / "parity.json")
    assert info["code"] == study_io.sha(fit / (kind + "_readout.py"))
    assert info["plan"] == data_id and info["parent"] == parent
    assert set(info["models"]) == set(ARMS[kind]) and len(info["artifacts"]) == 16
    assert all(study_io.sha(fit / k) == h for k, h in info["artifacts"].items())
    assert parity["selection"] == selection and parity["check"] == study_io.sha(fit / "check")
    for arm in ARMS[kind]:
        for source in fv.SOURCES:
            prefix = arm + "-" + source
            assert prefix + ".head" in info["artifacts"]
            for field, ext in (
                ("played", "played"),
                ("branch", "validation"),
                ("pair", "child") if kind == "tree" else ("leaf", "leaf"),
            ):
                row = parity["error"][prefix][field]
                assert 0 <= row["maxerr"] <= 2e-5 and row["count"] > 0
                assert (fit / (prefix + "." + ext)).stat().st_size == row["count"] * 4
    return plan, report, selection


def block(kind, data, fit, source, model, raw, heads):
    games = list(map(json.loads, raw.splitlines()))
    sibling = kind == "tree"
    if sibling:
        cmd = [(fit / "trajectory").resolve(), "extract", *model, "2048"]
    else:
        cmd = ["./leaf", "extract", *model]
    features = subprocess.check_output(cmd, input=raw, cwd=data, timeout=180)
    examples = (tree if sibling else leaf).unpack(games, features)
    root = [examples.raw]
    aux = [np.tanh(examples.child[:, :, 0] if sibling else examples.leaf[:, 0])]
    for arm in ARMS[kind]:
        head = heads / (arm + "-" + source + ".head")
        out = subprocess.check_output(
            ["./check", (data / model[0]).resolve(), head.resolve()],
            input=raw,
            cwd=fit,
            timeout=180,
        )
        y = np.frombuffer(out, "<f4").reshape(-1, 4 if sibling else 2)
        assert np.isfinite(y).all() and np.abs(y).max() <= 1
        root.append(y[:, 0])
        if sibling:
            assert np.array_equal(y[:, 1], examples.paired)
            aux.append(y[examples.paired, 2:])
        else:
            aux.append(y[:, 1])
    roots = np.stack(root, 1).astype(np.float64)
    secondary = np.stack(aux, 1).astype(np.float64)
    brier = ((roots - examples.outcome[:, None]) / 2) ** 2
    ids = examples.setup
    if sibling:
        error = secondary * examples.sign[:, None, :] - examples.deeper[:, None, :]
        loss = ((error[:, :, 0] - error[:, :, 1]) / 2) ** 2
        other = ids[examples.paired]
    else:
        loss = (secondary - examples.leaf_q[:, None]) ** 2
        other = ids
    return np.column_stack((ids, brier)), np.column_stack((other, loss))


def summarize(rows, arms):
    assert np.isfinite(rows).all() and rows.shape[1] == 4
    ids, group, n = np.unique(rows[:, 0], return_inverse=True, return_counts=True)
    values = np.stack([np.bincount(group, y) / n for y in rows[:, 1:].T], axis=1)
    labels = ("original", *arms)
    rng = np.random.default_rng(20261225)
    draws = rng.integers(len(ids), size=(10000, len(ids)), dtype=np.int32)
    changes = {}
    for i, j in ((1, 0), (2, 0), (2, 1)):
        delta = values[:, i] - values[:, j]
        boot = delta[draws].mean(axis=1)
        changes[labels[i] + "_minus_" + labels[j]] = [
            float(delta.mean()),
            *np.quantile(boot, (0.025, 0.975)).tolist(),
        ]
    return dict(
        setups=len(ids),
        rows=len(rows),
        loss=dict(zip(labels, values.mean(0).tolist())),
        changes=changes,
    )


def evaluate(kind, data, data_id, fit, fit_id):
    plan, report, selection = verify(kind, data, data_id, fit, fit_id)
    sources = {}
    for source, model in sorted(plan["models"].items()):
        batches = []
        for start in range(plan["first"] + 4608, plan["first"] + 5120, 8):
            path = data / f"{source}-test-{start}.jsonl"
            receipt = path.with_suffix(".receipt")
            assert report["receipts"][path.name] == study_io.sha(receipt)
            rc = study_io.read(receipt)
            assert rc["plan"] == data_id and rc["sha"] == study_io.sha(path)
            assert (rc["source"], rc["split"], rc["start"]) == (source, "test", start)
            raw = path.read_bytes()
            assert [json.loads(g)["seed"] for g in raw.splitlines()] == list(
                range(start, start + 8)
            )
            batch = block(kind, data, fit, source, model, raw, fit)
            assert len(batch[0]) == rc["counts"][2 if kind == "tree" else 3]
            batches.append(batch)
        root, aux = (summarize(np.concatenate(parts), ARMS[kind]) for parts in zip(*batches))
        assert root["setups"] == 512
        metric = "sibling_gap" if kind == "tree" else "leaf_mse"
        sources[source] = {"brier": root, metric: aux}
    assert verify(kind, data, data_id, fit, fit_id)[2] == selection
    return dict(
        kind=kind, selection=selection, data=data_id, sources=sources, code=study_io.sha(__file__)
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("kind", choices=ARMS)
    parser.add_argument("data", type=Path)
    parser.add_argument("data_id")
    parser.add_argument("fit", type=Path)
    parser.add_argument("fit_id")
    args = vars(parser.parse_args())
    fv.configure()
    result = evaluate(**args)
    assert result == evaluate(**args)
    study_io.write("report.json", result)
    print("verified", study_io.sha("report.json"))
