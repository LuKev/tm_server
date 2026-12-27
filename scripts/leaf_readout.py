"""Matched value distillation at played roots vs actual MCTS leaf positions.

Only the played root has an outcome. Each search target is measured
from its own decision owner's perspective with an independent fresh tree.
"""

import argparse
import json
import struct
import subprocess
from pathlib import Path
from typing import NamedTuple

import deep_readout as dr
import frontier_value as fv
import numpy as np
import study_io
import torch
from torch import nn


class Examples(NamedTuple):
    setup: np.ndarray
    x: np.ndarray
    raw: np.ndarray
    outcome: np.ndarray
    q: np.ndarray
    leaf: np.ndarray
    leaf_q: np.ndarray


def scalar(bits):
    return struct.unpack("<f", struct.pack("<I", bits))[0]


def target(record, logit):
    raw, _, edges = record["data"]
    assert abs(np.tanh(logit) - scalar(raw)) < 3e-6
    assert [e[0] for e in edges] == sorted(set(e[0] for e in edges))
    assert sum(e[1] for e in edges) == 512
    total = 0.0
    for _, visits, q, prior in edges:
        v = scalar(q)
        assert visits > 0 and abs(v) <= 1 and 0 <= scalar(prior) <= 1
        total += visits * v
    return scalar(raw), total / 512


def unpack(games, data):
    # The extractor emits every searched root, including those for which
    # the search did not expand a nonterminal leaf. Only train on pairs.
    x = np.frombuffer(data, "<f4").reshape(-1, 257)
    assert __debug__ and np.isfinite(x).all()
    rows = []
    paired = []
    cursor = 0
    for g in games:
        vp = g["vp"]
        for owner, moves, credit, fresh, root, leaf, key in g["rows"]:
            assert owner in (0, 1) and moves and credit >= 0
            if root is None:
                assert leaf is None and credit == fresh == 0
                continue
            assert root["owner"] == owner and root["key"] == key and fresh == 256
            raw, root_q = target(root, x[cursor, 0])
            cursor += 1
            if leaf is None:
                continue
            child = leaf["label"]
            assert child["owner"] in (0, 1) and leaf["path"]
            assert child["data"][0] == leaf["raw"] and 1 <= leaf["eligible"] <= fresh
            _, leaf_q = target(child, x[cursor, 0])
            paired.append(cursor - 1)
            cursor += 1
            outcome = np.sign(vp[owner] - vp[1 - owner])
            rows.append((g["seed"], raw, outcome, root_q, leaf_q))
    assert cursor == len(x) and rows
    ids, raw, z, q, other = np.asarray(rows).T
    return Examples(
        ids.astype(np.int64),
        x[paired],
        raw.astype(np.float32),
        z.astype(np.float32),
        q.astype(np.float32),
        x[np.asarray(paired) + 1],
        other.astype(np.float32),
    )


def load(base, digest, source, split):
    if not __debug__ or study_io.sha(base / "plan.json") != digest:
        raise ValueError("need verified parent and assertions")
    lo, hi = {"fit": (0, 4096), "val": (4096, 4608)}[split]
    plan = study_io.read(base / "plan.json")
    assert (plan["pairs"], plan["fresh"], plan["label"]) == (5120, 256, 512)
    assert all(study_io.sha(base / k) == v for k, v in plan["inputs"].items())
    logs = (base / "trial.log").read_text().splitlines()
    assert (
        logs[-1] == "complete"
        and logs.count("verified " + study_io.sha(base / "results.json")) == 2
    )
    report = study_io.read(base / "results.json")
    assert report["plan"] == digest and len(report["receipts"]) == 1280
    parts = []
    for off in range(lo, hi, 8):
        start = plan["first"] + off
        path = base / f"{source}-{split}-{start}.jsonl"
        receipt = path.with_suffix(".receipt")
        assert study_io.sha(receipt) == report["receipts"][path.name]
        rc = study_io.read(receipt)
        assert rc["plan"] == digest and rc["sha"] == study_io.sha(path)
        assert (rc["source"], rc["split"], rc["start"]) == (source, split, start)
        raw = path.read_bytes()
        games = list(map(json.loads, raw.splitlines()))
        assert [g["seed"] for g in games] == list(range(start, start + 8))
        data = subprocess.check_output(
            ["./leaf", "extract", *plan["models"][source]], cwd=base, input=raw, timeout=180
        )
        batch = unpack(games, data)
        assert len(batch.x) == rc["counts"][3]
        parts.append(batch)
    result = Examples(*(np.concatenate(x) for x in zip(*parts)))
    assert np.array_equal(np.unique(result.setup), np.arange(lo, hi) + plan["first"])
    return result


def predict(net, x):
    return torch.tanh(x[:, 0] + net(x).flatten())


def train(data, val, forks, location, seed):
    torch.manual_seed(seed)
    rng = np.random.default_rng(seed)
    net = fv.make_net("late")
    opt = torch.optim.AdamW(net.parameters(), lr=0.001)
    roots = torch.from_numpy(data.x)
    outcome = torch.from_numpy(data.outcome)
    if location == "leaf":
        positions = torch.from_numpy(data.leaf)
        search = torch.from_numpy(data.leaf_q)
    elif location == "root":
        positions = roots
        search = torch.from_numpy(data.q)
    else:
        raise ValueError(location)
    dev = torch.from_numpy(val.x)
    fx = fv.inputs(forks.x, "late")
    results = []
    for _ in range(16):
        net.train()
        perm = rng.permutation(len(roots))
        for start in range(0, len(roots), 512):
            ids = torch.from_numpy(perm[start : start + 512])
            # Match batch shape and gradient scale in both arms.
            batch = torch.cat([roots[ids], positions[ids]])
            y = torch.cat([outcome[ids], search[ids]])
            loss = (predict(net, batch) - y).square().mean()
            if not torch.isfinite(loss):
                raise ValueError("non-finite loss")
            opt.zero_grad(set_to_none=True)
            loss.backward()
            opt.step()
        net.eval()
        with torch.no_grad():
            played = predict(net, dev)
            branch = fv.predict(net, fx, forks.h)
            weights = nn.utils.parameters_to_vector(net.parameters()).numpy().copy()
            results.append((played, branch, weights))
    return results


def leaf_scores(members, val):
    predictions = []
    with torch.no_grad():
        for _, _, params in members:
            net = fv.make_net("late")
            nn.utils.vector_to_parameters(torch.from_numpy(params), net.parameters())
            predictions.append(predict(net, torch.from_numpy(val.leaf)))
    return sum(predictions) / len(predictions)


def develop(samples, frames):
    report, export = {}, {}
    for arm in ("root", "leaf"):
        runs = {}
        for name, (data, val, forks) in samples.items():
            runs[name] = [train(data, val, forks, arm, seed) for seed in fv.SEEDS]
        # Keep the earlier criterion: outcome error per setup and realized
        # sibling-gap error on independent forks. Never select on teacher fit.
        best = float("inf")
        for epoch in range(16):
            results, obj = {}, 0.0
            for name, (_, val, forks) in samples.items():
                (left, a, _), (right, b, _) = [s[epoch] for s in runs[name]]
                pred, branch = (left + right) / 2, (a + b) / 2
                weight = dr.by_game(val)
                outcome = torch.from_numpy(val.outcome)

                def brier(y):
                    return float(torch.sum(weight * (y - outcome).square()) / 4)

                ref = brier(torch.from_numpy(val.raw))
                gap = forks.stats(forks.raw)["gap"]
                metrics = fv.summarize(forks, branch)
                loss = brier(pred)
                obj += (loss / ref + metrics["gap"] / gap) / (2 * len(samples))
                results[name] = dict(
                    brier=loss, original=ref, original_gap=gap, alternative=metrics
                )
            if not np.isfinite(obj):
                raise ValueError("bad location validation")
            if obj < best:
                best = obj
                report[arm] = dict(epoch=epoch + 1, objective=obj, sources=results)
        print(arm, report[arm]["epoch"], best, flush=True)
        epoch = report[arm]["epoch"] - 1
        for name, members in runs.items():
            _, val, forks = samples[name]
            selected = [m[epoch] for m in members]
            (y, a, w), (z, b, v) = selected
            blob = fv.encode("late", [w, v], frames[name])
            assert torch.equal(fv.evaluate(blob, frames[name], forks), (a + b) / 2)
            raw = torch.tanh(torch.from_numpy(val.leaf[:, 0]))
            leaf = leaf_scores(selected, val)
            q = torch.from_numpy(val.leaf_q)
            report[arm]["sources"][name].update(
                leaf_mse=float((leaf - q).square().mean()),
                original_leaf_mse=float((raw - q).square().mean()),
            )
            prefix = arm + "-" + name
            export[prefix + ".head"] = blob
            for key, scores in (
                ("validation", (a + b) / 2),
                ("played", (y + z) / 2),
                ("leaf", leaf),
            ):
                assert torch.isfinite(scores).all()
                export[prefix + "." + key] = scores.numpy().astype("<f4").tobytes()
    return report, export


def freeze(root, digest, frontier, fd):
    plan, res = fv.validate(frontier, fd)
    assert study_io.read(root / "plan.json")["models"] == plan["models"]
    samples, counts = {}, {}
    for name in fv.SOURCES:
        fit = load(root, digest, name, "fit")
        val = load(root, digest, name, "val")
        forks = fv.Pairs(fv.games(frontier, plan, res, name, "validation"))
        assert not np.intersect1d(fit.setup, val.setup).size
        assert not np.intersect1d(np.r_[fit.setup, val.setup], forks.ids).size
        samples[name] = fit, val, forks
        counts[name] = [len(z.x) for z in (fit, val)]
        print(name, counts[name], flush=True)
    for left, right in zip(*samples.values()):
        if isinstance(left, Examples):
            assert np.array_equal(np.unique(left.setup), np.unique(right.setup))
        else:
            assert np.array_equal(left.ids, right.ids)
    frames = {n: plan["models"][n][1] for n in samples}
    report, blobs = develop(samples, frames)
    assert (report, blobs) == develop(samples, frames)
    fv.validate(frontier, fd)
    assert study_io.sha(root / "plan.json") == digest
    for k, v in blobs.items():
        with open(k, "xb") as stream:
            stream.write(v)
    study_io.write(
        "selection.json",
        dict(
            models=report,
            counts=counts,
            code=study_io.sha(__file__),
            parent=study_io.sha(root / "results.json"),
            frontier=fd,
            plan=digest,
            artifacts={k: study_io.sha(k) for k in blobs},
        ),
    )
    print("frozen", study_io.sha("selection.json"), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("root", type=Path)
    parser.add_argument("digest")
    parser.add_argument("frontier", type=Path)
    parser.add_argument("fd")
    fv.configure()
    freeze(**vars(parser.parse_args()))
