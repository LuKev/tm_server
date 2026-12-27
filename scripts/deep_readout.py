"""Does a dense stream of self-play search scores transfer to competing moves?"""

import argparse
from pathlib import Path

import deep_trajectory as dt
import frontier_value as fv
import numpy as np
import study_io
import torch
from torch import nn


def by_game(sample):
    # Each setup, not each decision, has the same validation weight.
    ids, inverse, counts = np.unique(sample.setup, return_counts=True, return_inverse=True)
    return torch.from_numpy(1.0 / (len(ids) * counts[inverse]))


def transitions(data):
    """Link consecutive searched decisions, not different games or alternating plies."""
    if np.any(data.setup[1:] < data.setup[:-1]) or not np.isin(data.owner, (0, 1)).all():
        raise ValueError("invalid setup ordering or owner")
    same_game = data.setup[:-1] == data.setup[1:]
    sign = np.where(data.owner[:-1] == data.owner[1:], 1, -1).astype(np.float32)
    if not np.array_equal(data.outcome[:-1][same_game], (sign * data.outcome[1:])[same_game]):
        raise ValueError("inconsistent outcome perspective")
    # A sentinel for the final searched decision of each game, including the last.
    return torch.from_numpy(np.r_[sign * same_game, np.float32(0)])


def train(data, val, forks, target, seed, *, delta=False):
    torch.manual_seed(seed)
    rng = np.random.default_rng(seed)
    net = fv.make_net("late")
    opt = torch.optim.AdamW(net.parameters(), lr=0.001)
    x = torch.from_numpy(data.x)
    if delta:
        signs = transitions(data)
        q = torch.from_numpy(data.q)
    vx = torch.from_numpy(val.x)
    fx = fv.inputs(forks.x, "late")
    results = []
    for _ in range(16):
        net.train()
        perm = rng.permutation(len(x))
        for start in range(0, len(x), 512):
            ids = torch.from_numpy(perm[start : start + 512])
            batch = x[ids]
            y = torch.tanh(batch[:, 0] + net(batch).flatten())
            loss = (y - target[ids]).square().mean()
            if delta:
                valid = signs[ids] != 0
                current = ids[valid]
                if len(current):
                    following = x[current + 1]
                    z = torch.tanh(following[:, 0] + net(following).flatten())
                    # Fit the change in search value with gradients through both states.
                    diff = (y[valid] - q[current]) - signs[current] * (z - q[current + 1])
                    loss = loss + diff.square().mean()
            if not torch.isfinite(loss):
                raise ValueError("non-finite trajectory loss")
            opt.zero_grad(set_to_none=True)
            loss.backward()
            opt.step()
        net.eval()
        with torch.no_grad():
            y = torch.tanh(vx[:, 0] + net(vx).flatten())
            f = fv.predict(net, fx, forks.h)
            w = nn.utils.parameters_to_vector(net.parameters()).numpy().copy()
            results.append((y, f, w))
    return results


def temporal_target(data, decay):
    """Undiscounted forward return ending at the game's actual result."""
    if not 0 <= decay <= 1:
        raise ValueError("invalid trace decay")
    if not np.all(data.setup[1:] >= data.setup[:-1]):
        raise ValueError("expected complete games in setup order")
    # Work in first-seat coordinates. Several consecutive decisions can
    # belong to the same player; the last forced moves have no search Q.
    sign = 1.0 - 2.0 * data.owner
    q = sign * data.q
    z = sign * data.outcome
    same = data.setup[1:] == data.setup[:-1]
    if not np.all(z[1:][same] == z[:-1][same]):
        raise ValueError("contradictory game results")
    result = z.copy()
    for i in range(len(same) - 1, -1, -1):
        if same[i]:
            result[i] = (1 - decay) * q[i + 1] + decay * result[i + 1]
    return (sign * result).astype(np.float32)


def training_target(data, arm):
    if arm == "next":
        return temporal_target(data, 0)
    if arm == "round":
        # Set the expected horizon to one typical round, fit data only.
        decisions = np.count_nonzero(data.phase > 0)
        rounds = 6 * len(np.unique(data.setup))
        return temporal_target(data, 1 - rounds / decisions)
    return {
        "outcome": data.outcome,
        "search": data.q,
        "mixed": (data.q + data.outcome) * 0.5,
    }[arm]


def develop(samples, frames, temporal=False, delta=False):
    # Train the models independently. Hyperparameter selection uses both
    # validation sources; their overlapping setups are not replications.
    report, export = {}, {}
    arms = ("mixed", "next", "round") if temporal else ("outcome", "search", "mixed")
    if delta:
        arms = ("mixed", "delta")
    for arm in arms:
        runs = {}
        for name, (data, val, forks) in samples.items():
            target = training_target(data, "mixed" if arm == "delta" else arm)
            runs[name] = [
                train(data, val, forks, torch.from_numpy(target), seed, delta=arm == "delta")
                for seed in fv.SEEDS
            ]
        best = float("inf")
        for epoch in range(16):
            result = {}
            obj = 0.0
            for name, (_, val, forks) in samples.items():
                (left, a, _), (right, b, _) = [s[epoch] for s in runs[name]]
                pred, branch = (left + right) / 2, (a + b) / 2
                weight = by_game(val)

                def brier(y):
                    return float(
                        torch.sum(weight * (y - torch.from_numpy(val.outcome)).square()) / 4
                    )

                ref = brier(torch.from_numpy(val.raw))
                gap = forks.stats(forks.raw)["gap"]
                metrics = fv.summarize(forks, branch)
                loss = brier(pred)
                obj += (loss / ref + metrics["gap"] / gap) / (2 * len(samples))
                result[name] = dict(brier=loss, original=ref, original_gap=gap, alternative=metrics)
            if not np.isfinite(obj):
                raise ValueError("bad validation")
            if obj < best:
                best = obj
                report[arm] = dict(epoch=epoch + 1, objective=obj, sources=result)
        print(arm, report[arm]["epoch"], best, flush=True)
        if delta:
            export_arm = "delta"
        elif temporal:
            export_arm = min(report, key=lambda k: report[k]["objective"])
        else:
            export_arm = "mixed"
        if arm == export_arm:
            for name, members in runs.items():
                epoch = report[arm]["epoch"] - 1
                (y, a, w), (z, b, v) = [m[epoch] for m in members]
                blob = fv.encode("late", [w, v], frames[name])
                assert torch.equal(fv.evaluate(blob, frames[name], samples[name][2]), (a + b) / 2)
                export[name + ".head"] = blob
                export[name + ".validation"] = ((a + b) / 2).numpy().astype("<f4").tobytes()
                export[name + ".played"] = ((y + z) / 2).numpy().astype("<f4").tobytes()
    return report, export


def freeze(root, digest, frontier, fd, temporal=False, delta=False):
    plan, res = fv.validate(frontier, fd)
    parent = study_io.read(root / "plan.json")
    assert parent["models"] == plan["models"]
    samples = {}
    for name in fv.SOURCES:
        fit = dt.load(root, digest, name, "fit")
        val = dt.load(root, digest, name, "val")
        forks = fv.Pairs(fv.games(frontier, plan, res, name, "validation"))
        assert not np.intersect1d(fit.setup, val.setup).size
        assert not np.intersect1d(fit.setup, forks.ids).size
        samples[name] = (fit, val, forks)
    for left, right in zip(*samples.values()):
        if isinstance(left, dt.Decisions):
            assert np.array_equal(np.unique(left.setup), np.unique(right.setup))
        else:
            assert np.array_equal(left.ids, right.ids)
    frames = {name: plan["models"][name][1] for name in samples}
    report, blobs = develop(samples, frames, temporal, delta)
    assert (report, blobs) == develop(samples, frames, temporal, delta)
    selected = min(report, key=lambda k: report[k]["objective"]) if temporal else "mixed"
    if delta:
        selected = "delta"
    fv.validate(frontier, fd)
    assert study_io.sha(root / "plan.json") == digest
    for k, v in blobs.items():
        with open(k, "xb") as stream:
            stream.write(v)
    study_io.write(
        "selection.json",
        dict(
            models=report,
            selected=selected,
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
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--temporal", action="store_true")
    modes.add_argument("--delta", action="store_true")
    args = parser.parse_args()
    fv.configure()
    freeze(**vars(args))
