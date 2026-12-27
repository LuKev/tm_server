"""Can a position evaluator learn to distinguish competing search continuations?"""

import argparse
from pathlib import Path

import deep_readout as dr
import frontier_value as fv
import numpy as np
import study_io
import torch
import tree_trajectory as tt
from torch import nn


def difference(pair):
    return pair[:, 0] - pair[:, 1]


def value(net, x):
    return torch.tanh(x[..., 0] + net(x).squeeze(-1))


def train_paired(data, val, forks, target, seed):
    # Same root batches, optimizer, initialization and budget as deep_readout.train.
    torch.manual_seed(seed)
    rng = np.random.default_rng(seed)
    net = fv.make_net("late")
    opt = torch.optim.AdamW(net.parameters(), lr=0.001)
    roots = torch.from_numpy(data.x)
    child = torch.from_numpy(data.child)
    sign = torch.from_numpy(data.sign)
    gap = difference(torch.from_numpy(data.deeper))
    # Children are stored densely only for eligible parents.
    index = np.full(len(roots), -1, dtype=np.int64)
    index[data.paired] = np.arange(len(child))
    dev = torch.from_numpy(val.x)
    fx = fv.inputs(forks.x, "late")
    results = []
    for _ in range(16):
        net.train()
        perm = rng.permutation(len(roots))
        for start in range(0, len(roots), 512):
            ids = torch.from_numpy(perm[start : start + 512])
            pred = value(net, roots[ids])
            loss = (pred - target[ids]).square().mean()
            pairs = index[perm[start : start + 512]]
            ix = torch.from_numpy(pairs[pairs >= 0])
            if len(ix):
                parent_values = sign[ix] * value(net, child[ix])
                loss = loss + (difference(parent_values) - gap[ix]).square().mean()
            if not torch.isfinite(loss):
                raise ValueError("non-finite paired training loss")
            opt.zero_grad(set_to_none=True)
            loss.backward()
            opt.step()
        net.eval()
        with torch.no_grad():
            y = value(net, dev)
            f = fv.predict(net, fx, forks.h)
            w = nn.utils.parameters_to_vector(net.parameters()).numpy().copy()
            results.append((y, f, w))
    return results


def gap_error(pred, val):
    delta = difference(pred * torch.from_numpy(val.sign) - torch.from_numpy(val.deeper))
    return float(delta.square().double().mean() / 4)


def child_scores(members, val):
    x = torch.from_numpy(val.child)
    predictions = []
    with torch.no_grad():
        for _, _, params in members:
            net = fv.make_net("late")
            nn.utils.vector_to_parameters(torch.from_numpy(params), net.parameters())
            predictions.append(value(net, x))
    return sum(predictions) / len(predictions)


def develop(samples, frames):
    report, export = {}, {}
    for arm, train in (("mixed", dr.train), ("paired", train_paired)):
        runs = {}
        for name, (data, val, forks) in samples.items():
            target = torch.from_numpy(dr.training_target(data, "mixed"))
            runs[name] = [train(data, val, forks, target, seed) for seed in fv.SEEDS]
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
                raise ValueError("bad paired validation")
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
            raw = torch.tanh(torch.from_numpy(val.child[:, :, 0]))
            child = child_scores(selected, val)
            report[arm]["sources"][name].update(
                teacher_gap=gap_error(child, val), original_teacher_gap=gap_error(raw, val)
            )
            prefix = arm + "-" + name
            export[prefix + ".head"] = blob
            for key, scores in (
                ("validation", (a + b) / 2),
                ("played", (y + z) / 2),
                ("child", child),
            ):
                assert torch.isfinite(scores).all()
                export[prefix + "." + key] = scores.numpy().astype("<f4").tobytes()
    return report, export


def freeze(root, digest, frontier, fd, extractor, binary):
    plan, res = fv.validate(frontier, fd)
    assert study_io.read(root / "plan.json")["models"] == plan["models"]
    samples, counts = {}, {}
    for name in fv.SOURCES:
        fit = tt.load(root, digest, name, "fit", extractor, binary)
        val = tt.load(root, digest, name, "val", extractor, binary)
        forks = fv.Pairs(fv.games(frontier, plan, res, name, "validation"))
        assert not np.intersect1d(fit.setup, val.setup).size
        assert not np.intersect1d(np.r_[fit.setup, val.setup], forks.ids).size
        samples[name] = fit, val, forks
        counts[name] = [[len(z.x), len(z.child)] for z in (fit, val)]
        print(name, counts[name], flush=True)
    for left, right in zip(*samples.values()):
        if isinstance(left, tt.Trees):
            assert np.array_equal(np.unique(left.setup), np.unique(right.setup))
        else:
            assert np.array_equal(left.ids, right.ids)
    frames = {n: plan["models"][n][1] for n in samples}
    report, blobs = develop(samples, frames)
    assert (report, blobs) == develop(samples, frames)
    fv.validate(frontier, fd)
    assert study_io.sha(root / "plan.json") == digest and study_io.sha(extractor) == binary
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
            extractor=binary,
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
    parser.add_argument("extractor", type=Path)
    parser.add_argument("binary")
    fv.configure()
    freeze(**vars(parser.parse_args()))
