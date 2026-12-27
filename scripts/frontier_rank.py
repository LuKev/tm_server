"""Compare pointwise and pairwise value training on self-play search forks.

Only fit and validation are read. Reuse the frontier export format, so the
engine and the cost of scoring a leaf are independent of the training loss.
"""

import argparse
from pathlib import Path

import frontier_value as fv
import numpy as np
import study_io
import torch
from torch.nn.functional import binary_cross_entropy_with_logits as bce


def loss(log_odds, target, owner, live, result=None):
    """Owner-relative level target; parent-relative pair preference."""
    terms = bce(log_odds, target, reduction="none")
    level = (terms * live).sum() / live.sum().clamp_min(1)
    if result is None:
        return level
    left, right = (log_odds * owner).unbind(1)
    a, b = (result * owner).unbind(1)
    preference = ((a - b).sign() + 1) / 2
    valid = live.all(1)
    pair = bce(left - right, preference, reduction="none")
    return level + (pair * valid).sum() / valid.sum().clamp_min(1)


def train(data, dev, teacher, method, seed):
    torch.manual_seed(seed)
    rng = np.random.default_rng(seed)
    model = fv.make_net("late")
    opt = torch.optim.AdamW(model.parameters(), lr=0.001)
    x = fv.inputs(data.x, "late").reshape(len(data.h), 2, -1)
    val = fv.inputs(dev.x, "late")
    target = 0.5 + (data.outcome + getattr(data, teacher)) / 4
    rank = {"level": None, "wdl": data.outcome, "vp": data.vp}[method]
    for _ in range(16):
        ids = rng.permutation(len(data.h))
        for start in range(0, len(ids), 256):
            at = torch.from_numpy(ids[start : start + 256])
            features = x[at]
            # sigmoid(2z) = (1 + tanh(z)) / 2, as in the signed Rust readout.
            odds = 2 * (features[:, :, 0] + model(features).squeeze(2))
            objective = loss(
                odds,
                target[at],
                data.sign[at],
                data.live[at],
                None if rank is None else rank[at],
            )
            opt.zero_grad(set_to_none=True)
            objective.backward()
            opt.step()
        with torch.no_grad():
            prediction = fv.predict(model, val, dev.h)
            params = torch.nn.utils.parameters_to_vector(model.parameters()).numpy()
            assert torch.isfinite(prediction).all() and np.isfinite(params).all()
        yield prediction, params


def develop(data, meta, plan):
    diagnostics, candidates = {}, {}
    for name, (fit, val) in data.items():
        teacher = meta["diagnostics"][name]["teacher"]
        assert teacher in ("q", "best")
        both = fit.live.all(1)
        diff = fit.diff(fit.vp) != 0
        decisive = fit.diff(fit.outcome) != 0
        diagnostics[name] = dict(
            pairs=len(fit.h),
            both_live=int(both.sum()),
            decisive=int((both & decisive).sum()),
            same_wdl_different_vp=int((both & ~decisive & diff).sum()),
            teacher=teacher,
            validation_raw=fv.summarize(val, val.raw),
        )
        ref = val.stats(val.raw)
        for method in ("level", "wdl", "vp"):
            members = [train(fit, val, teacher, method, s) for s in fv.SEEDS]
            for epoch, parts in enumerate(zip(*members), 1):
                y = sum(a for a, _ in parts) / len(parts)
                scores = val.stats(y)
                criterion = sum(scores[k] / ref[k] for k in ref) / len(ref)
                candidates.setdefault((method, epoch), {})[name] = (
                    criterion,
                    parts,
                    y,
                )

    def score(key):
        return sum(candidates[key][s][0] for s in data) / len(data)

    summary, exports = {}, {}
    for method in ("level", "wdl", "vp"):
        key = min((k for k in candidates if k[0] == method), key=score)
        summary[method] = dict(epoch=key[1], objective=score(key), sources={})
        for name, (_, parts, y) in candidates[key].items():
            summary[method]["sources"][name] = fv.summarize(data[name][1], y)
            if method == "vp":
                frame = plan["models"][name][1]
                exports[name + ".head"] = fv.encode("late", [p[1] for p in parts], frame)
                exports[name + ".validation"] = y.numpy().astype("<f4").tobytes()
    return dict(methods=summary, diagnostics=diagnostics), exports


def freeze(base, digest, parent):
    plan, res = fv.validate(base, digest)
    meta = study_io.read(parent / "selection.json")
    assert meta["code"] == study_io.sha(fv.__file__)
    assert meta["parent"] == study_io.sha(base / "results.json") and meta["plan"] == digest
    data = {
        n: tuple(fv.Pairs(fv.games(base, plan, res, n, k)) for k in ("fit", "validation"))
        for n in fv.SOURCES
    }
    for a, b in zip(*data.values()):
        assert np.array_equal(a.ids, b.ids)
    for fit, val in data.values():
        assert not np.intersect1d(fit.ids, val.ids).size
    results, blobs = develop(data, meta, plan)
    assert (results, blobs) == develop(data, meta, plan)
    for name, (_, val) in data.items():
        frame = plan["models"][name][1]
        pred = fv.evaluate(blobs[name + ".head"], frame, val)
        assert pred.numpy().astype("<f4").tobytes() == blobs[name + ".validation"]
        original = parent / (name + ".head")
        assert study_io.sha(original) == meta["artifacts"][original.name]
        earlier = fv.evaluate(original.read_bytes(), frame, val)
        results["diagnostics"][name]["validation_frontier"] = fv.summarize(val, earlier)
    fv.validate(base, digest)
    for filename, b in blobs.items():
        with open(filename, "xb") as stream:
            stream.write(b)
    results.update(
        artifacts={name: study_io.sha(name) for name in blobs},
        parent=study_io.sha(base / "results.json"),
        plan=digest,
        code=study_io.sha(__file__),
        original=study_io.sha(parent / "selection.json"),
    )
    study_io.write("selection.json", results)
    print("frozen", study_io.sha("selection.json"), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("base", type=Path)
    parser.add_argument("digest")
    parser.add_argument("parent", type=Path)
    args = parser.parse_args()
    fv.configure()
    freeze(args.base, args.digest, args.parent)
