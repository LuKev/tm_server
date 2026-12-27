"""Learn a cheap, position-only logit correction from searched siblings.

Run in a fresh directory. No action features enter the model. Values are
oriented to the actual decision owner, not the number of plies.
"""

import argparse
import json
from pathlib import Path

import numpy as np
import torch
from study_io import read, sha, write
from torch import nn

SOURCES = ("swa8-121201", "swa8-121202")
SEEDS = (41, 42)
# Index 0 in the model input is the original logit; then 308 state
# features (with bias), 256 first-layer and 256 second-layer outputs.
WIDTH = 821
FAMILIES = ("linear", "late", "all")
METHODS = ("mixed", "paired", "distill")


def decode(bits):
    return np.asarray(bits, dtype="<u4").view("<f4")


def validate(base, digest):
    if not __debug__ or sha(base / "plan.json") != digest:
        raise ValueError("require assertions and pinned plan")
    plan = read(base / "plan.json")
    assert plan["draws"] == 4096 and plan["step"] == 8 and plan["split"] == [3072, 512, 512]
    assert all(sha(base / k) == v for k, v in plan["inputs"].items())
    trial = (base / "trial.log").read_text().splitlines()
    assert trial[-1] == "complete" and trial.count("verified " + sha(base / "results.json")) == 2
    results = read(base / "results.json")
    assert results["plan"] == digest and len(results["blocks"]) == 1024
    assert len(list(base.glob("*.receipt"))) == 1024
    return plan, results


def games(base, plan, results, source, split):
    if split == "test":
        freeze = read("selection.json")
        assert freeze["parent"] == sha(base / "results.json")
        assert all(sha(k) == v for k, v in freeze["artifacts"].items())
    lo, hi = {"fit": (0, 3072), "validation": (3072, 3584), "test": (3584, 4096)}[split]
    for i in range(lo, hi, 8):
        key = plan["first"] + i
        f = base / f"{source}-{split}-{key}.jsonl"
        rc = f.with_suffix(".receipt")
        assert sha(rc) == results["blocks"][f.name]
        assert read(rc) == dict(
            plan=results["plan"],
            sha=sha(f),
            frame=plan["models"][source][1],
            split=split,
            games=8,
            start=key,
        )
        block = list(map(json.loads, f.read_bytes().splitlines()))
        assert [g["seed"] for g in block] == list(range(key, key + 8))
        yield from block


class Pairs:
    def __init__(self, records):
        x = []
        labels = []
        ids = []
        meta = []
        for g in records:
            ids.append(g["seed"])
            for site in g["sites"]:
                assert len(site["rows"]) == 2
                meta.append(
                    [
                        len(ids) - 1,
                        len(site["path"]),
                        site["owner"] != site["from"],
                        site["round"],
                    ]
                )
                for row in site["rows"]:
                    owner = row["owner"]
                    sign = 1 if owner == site["owner"] else -1
                    vp = row["line"]["result"]["vp"]
                    gap = vp[owner] - vp[1 - owner]
                    end = "terminal" in row
                    if end:
                        assert row["terminal"] == np.sign(gap)
                        features = np.zeros(WIDTH, np.float32)
                        raw = q = best = student = row["terminal"]
                    else:
                        data = decode(row["x"])
                        assert data.shape == (822,)
                        raw, features = data[0], data[1:]
                        assert abs(np.tanh(features[0]) - raw) < 3e-6
                        q, best, student = decode([row["q"], row["best"], row["student"][0]])
                    x.append(features)
                    labels.append([sign, end, gap, raw, q, best, student])
        self.ids = np.asarray(ids, np.int64)
        assert len(set(ids)) == len(ids)
        self.meta = np.asarray(meta, np.int64)
        self.x = torch.from_numpy(np.asarray(x, np.float32))
        self.h = torch.from_numpy(np.asarray(labels, np.float32)).reshape(-1, 2, 7)
        assert len(self.meta) == len(self.h) and self.x.shape == (
            2 * len(self.meta),
            WIDTH,
        )
        assert torch.isfinite(self.x).all() and torch.isfinite(self.h).all()
        self.sign, self.end, self.vp, self.raw, self.q, self.best, self.student = self.h.unbind(2)
        assert torch.all(self.h[:, :, 3:].abs() <= 1)
        self.outcome = self.vp.sign()
        self.live = ~self.end.bool()

    def diff(self, y):
        a, b = (self.sign * y).unbind(1)
        return a - b

    def stats(self, y):
        e = y - self.outcome
        return dict(
            brier=float((e[self.live] ** 2).double().mean() / 4),
            gap=float((self.diff(e) ** 2).double().mean() / 4),
        )


def configure():
    torch.set_num_threads(1)
    torch.set_num_interop_threads(1)
    torch.use_deterministic_algorithms(True)


def dimensions(kind):
    return 257 if kind == "late" else WIDTH


def inputs(x, kind):
    return torch.cat([x[:, :1], x[:, -256:]], 1) if kind == "late" else x


def make_net(kind):
    n = dimensions(kind)
    net = (
        nn.Sequential(nn.Linear(n, 1))
        if kind == "linear"
        else nn.Sequential(nn.Linear(n, 32), nn.Tanh(), nn.Linear(32, 1))
    )
    nn.init.zeros_(net[-1].weight)
    nn.init.zeros_(net[-1].bias)
    return net


def predict(net, x, h):
    y = torch.tanh(x[:, 0] + net(x).flatten()).reshape(-1, 2)
    return torch.where(h[:, :, 1].bool(), h[:, :, 2].sign(), y)


def fit(train, dev, teacher, kind, method, seed):
    torch.manual_seed(seed)
    rng = np.random.default_rng(seed)
    net = make_net(kind)
    opt = torch.optim.AdamW(net.parameters(), lr=0.001)
    target = teacher if method == "distill" else (teacher + train.outcome) * 0.5
    x = inputs(train.x, kind).reshape(len(train.h), 2, -1)
    vx = inputs(dev.x, kind)
    epochs = []
    for epoch in range(16):
        net.train()
        ids = rng.permutation(len(train.h))
        for k in range(0, len(ids), 256):
            ix = torch.from_numpy(ids[k : k + 256])
            h = train.h[ix]
            y = predict(net, x[ix].flatten(0, 1), h)
            err = y - target[ix]
            loss = err.square().mean()
            if method != "mixed":
                a, b = (err * h[:, :, 0]).unbind(1)
                loss = loss + (a - b).square().mean()
            opt.zero_grad(set_to_none=True)
            loss.backward()
            opt.step()
        with torch.no_grad():
            net.eval()
            y = predict(net, vx, dev.h)
            assert torch.isfinite(y).all()
            params = np.concatenate([p.numpy().ravel() for p in net.parameters()])
            epochs.append((y, params))
    return epochs


def summarize(p, y):
    # Higher scores mean the first continuation is preferred. Split ties.
    diff = p.diff(y)
    choice = (diff.sign() + 1) / 2
    change = choice - (p.diff(p.raw).sign() + 1) / 2
    points = p.diff(p.outcome) / 2
    return dict(
        **p.stats(y),
        teacher_gap=float((p.diff(y - p.q) ** 2).double().mean()),
        changed=int((change != 0).sum()),
        points_vs_raw=float((change * points).double().mean()),
        vp_vs_raw=float((change * p.diff(p.vp)).double().mean()),
        points_vs_most_visited=float(((choice - 1) * points).double().mean()),
    )


def diagnose(p):
    return dict(
        setups=len(p.ids),
        pairs=len(p.meta),
        inner=int((p.meta[:, 1] > 0).sum()),
        opponent=int(p.meta[:, 2].sum()),
        terminal=int(p.end.sum()),
        same_owner_children=int((p.sign > 0).sum()),
        different_wdl=int((p.diff(p.outcome) != 0).sum()),
        models={k: summarize(p, getattr(p, k)) for k in ("raw", "q", "best", "student")},
    )


def encode(kind, weights, frame):
    # TMFL0001, source frame, feature selection, member count, float32
    # row-major layers: W1,b1[,W2,b2]. No optimizer or policy parameters.
    assert len(weights) == 2
    data = np.stack(weights).astype("<f4")
    assert np.isfinite(data).all() and len(frame) == 64
    return (
        b"TMFL0001"
        + bytes.fromhex(frame)
        + bytes((FAMILIES.index(kind), len(weights)))
        + data.tobytes()
    )


def develop(data, frames):
    diagnostics = {}
    # One recipe and epoch for A/B. The two independent representations
    # require separate readouts. Never pool the test setups as independent.
    candidates = {}
    for name, (train, dev) in data.items():
        diag = diagnose(train)
        teacher = min(("q", "best"), key=lambda k: diag["models"][k]["gap"])
        diagnostics[name] = dict(fit=diag, teacher=teacher, validation=diagnose(dev))
        ref = dev.stats(dev.raw)
        assert min(ref.values()) > 0
        for kind in FAMILIES:
            for method in METHODS:
                runs = [fit(train, dev, getattr(train, teacher), kind, method, s) for s in SEEDS]
                for epoch, parts in enumerate(zip(*runs), 1):
                    y = sum(p[0] for p in parts) / len(parts)
                    metrics = dev.stats(y)
                    objective = sum(metrics[k] / ref[k] for k in ref) / len(ref)
                    key = (kind, method, epoch)
                    candidates.setdefault(key, {})[name] = (objective, metrics, parts)

    def score(key):
        return sum(v[0] for v in candidates[key].values()) / len(data)

    keys = [k for k in candidates if k[1] != "distill"]
    winner = min(keys, key=score)
    validation = {}
    for kind in FAMILIES:
        for method in METHODS:
            k = min((k for k in candidates if k[:2] == (kind, method)), key=score)
            validation[kind + "-" + method] = dict(
                epoch=k[2],
                loss=score(k),
                metrics={n: v[1] for n, v in candidates[k].items()},
            )
    exports = {}
    for name, (_, _, parts) in candidates[winner].items():
        y = sum(p[0] for p in parts) / len(parts)
        exports[name + ".head"] = encode(winner[0], [p[1] for p in parts], frames[name])
        exports[name + ".validation"] = y.numpy().astype("<f4").tobytes()
    return dict(
        chosen=list(winner),
        loss=score(winner),
        diagnostics=diagnostics,
        validation=validation,
    ), exports


def evaluate(blob, frame, p):
    assert blob[:40] == b"TMFL0001" + bytes.fromhex(frame) and blob[41] == 2
    kind = FAMILIES[blob[40]]
    params = torch.from_numpy(np.frombuffer(blob[42:], "<f4").copy()).reshape(2, -1)
    x = inputs(p.x, kind)
    values = []
    with torch.no_grad():
        for part in params:
            net = make_net(kind)
            assert sum(r.numel() for r in net.parameters()) == part.numel()
            nn.utils.vector_to_parameters(part, net.parameters())
            values.append(predict(net, x, p.h))
    return sum(values) / len(values)


def freeze(base, digest):
    plan, res = validate(base, digest)
    data = {
        n: tuple(Pairs(games(base, plan, res, n, k)) for k in ("fit", "validation"))
        for n in SOURCES
    }
    for a, b in zip(*data.values()):
        assert np.array_equal(a.ids, b.ids)
    for a, b in data.values():
        assert not np.intersect1d(a.ids, b.ids).size
    frames = {n: plan["models"][n][1] for n in data}
    results, exports = develop(data, frames)
    print("first", results["chosen"], results["loss"], flush=True)
    assert (results, exports) == develop(data, frames)
    for n, (_, p) in data.items():
        y = evaluate(exports[n + ".head"], frames[n], p)
        assert y.numpy().astype("<f4").tobytes() == exports[n + ".validation"]
    validate(base, digest)
    for name, obj in exports.items():
        with open(name, "xb") as f:
            f.write(obj)
    results.update(
        artifacts={name: sha(name) for name in exports},
        parent=sha(base / "results.json"),
        code=sha(__file__),
        plan=digest,
    )
    write("selection.json", results)
    print("frozen", sha("selection.json"), flush=True)


def test_report(p, y):
    draws = np.random.default_rng(2612623).integers(
        len(p.ids), size=(10000, len(p.ids)), dtype=np.int32
    )

    def ci(x, mask=None):
        x = x.double().numpy()
        if mask is None:
            mask = np.ones_like(x, dtype=bool)
        numer = np.bincount(p.meta[:, 0], weights=np.where(mask, x, 0.0), minlength=len(p.ids))
        denom = np.bincount(p.meta[:, 0], weights=mask, minlength=len(p.ids))
        if not denom.sum():
            return None
        a = numer[draws].sum(1)
        b = denom[draws].sum(1)
        return [
            float(numer.sum() / denom.sum()),
            *np.quantile(a[b > 0] / b[b > 0], [0.025, 0.975]).tolist(),
        ]

    def compare(v):
        delta = (p.diff(v).sign() - p.diff(p.raw).sign()) / 2
        score = delta * p.diff(p.outcome) / 2
        change = (p.diff(v - p.outcome).square() - p.diff(p.raw - p.outcome).square()) / 4
        # Brier uses live positions, not complete pairs. Bootstrap their
        # denominator as well as their numerator when a child is terminal.
        diff = ((v - p.outcome).square() - (p.raw - p.outcome).square()).sum(1) / 4
        a = np.bincount(p.meta[:, 0], weights=diff.numpy(), minlength=len(p.ids))
        b = np.bincount(p.meta[:, 0], weights=p.live.sum(1).numpy(), minlength=len(p.ids))
        boot = a[draws].sum(1) / b[draws].sum(1)
        return dict(
            brier=[
                float(a.sum() / b.sum()),
                *np.quantile(boot, [0.025, 0.975]).tolist(),
            ],
            gap=ci(change),
            points=ci(score),
            vp=ci(delta * p.diff(p.vp)),
            below_root=ci(score, p.meta[:, 1] > 0),
            opponent=ci(score, p.meta[:, 2] == 1),
            same_owner=ci(score, (p.sign == 1).any(1).numpy()),
        )

    d = diagnose(p)
    d["models"]["head"] = summarize(p, y)
    d["vs_raw"] = {
        k: compare(v) for k, v in dict(head=y, student=p.student, q=p.q, best=p.best).items()
    }
    return d


def report(base, digest):
    plan, res = validate(base, digest)
    info = read("selection.json")
    assert info["plan"] == digest and info["code"] == sha(__file__)
    parity = read("parity.json")
    assert parity["selection"] == sha("selection.json")
    assert all(0 <= parity["error"][s] <= 2e-5 for s in SOURCES)
    out = {}
    for n in SOURCES:
        p = Pairs(games(base, plan, res, n, "test"))
        assert p.ids.tolist() == list(range(plan["first"] + 3584, plan["first"] + 4096))
        y = evaluate(Path(n + ".head").read_bytes(), plan["models"][n][1], p)
        assert torch.isfinite(y).all() and (y.abs() <= 1).all()
        out[n] = test_report(p, y)
    return dict(selection=sha("selection.json"), parity=sha("parity.json"), sources=out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("stage", choices=("freeze", "report"))
    parser.add_argument("root", type=Path)
    parser.add_argument("digest")
    args = parser.parse_args()
    configure()
    if args.stage == "freeze":
        freeze(args.root, args.digest)
    else:
        data = report(args.root, args.digest)
        assert data == report(args.root, args.digest)
        write("report.json", data)
        print("verified", sha("report.json"))
