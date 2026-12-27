"""Probe information missing from a frozen value network. Fit & validation only.

Each arm starts as the same last-layer residual, with new input weights zero.
Extra features are raw observations, not rewards or choices. Do not deploy the
development outputs: require native parity and fresh games first.
"""

import argparse
from pathlib import Path

import frontier_value as fv
import numpy as np
import study_io
import torch
from torch import nn
from torch.nn import functional as F

CELLS = 9 * 17
ROWS = 42 * CELLS  # exclude the fixed map mask
ARMS = ("late", "income", "ledger", "board")


class Sample:
    def __init__(self, records):
        ids, ledger = [], []

        def collect():
            for game in records:
                for site in game["sites"]:
                    for row in site["rows"]:
                        coords = np.asarray(row.get("active", []), dtype=np.int32) - CELLS
                        if "terminal" not in row:
                            assert len(row["ledger"]) == 24 and len(coords)
                            assert 0 <= coords[0] <= coords[-1] < ROWS
                            assert np.all(coords[1:] > coords[:-1])
                        else:
                            assert "ledger" not in row and not len(coords)
                        ids.append(torch.from_numpy(coords))
                        ledger.append(row.get("ledger", [0] * 24))
                yield game

        p = self.p = fv.Pairs(collect())
        self.base = fv.inputs(p.x, "late")
        self.ledger = torch.tensor(ledger, dtype=torch.float32)
        self.active = nn.utils.rnn.pad_sequence(ids, batch_first=True, padding_value=ROWS)
        count = (self.active != ROWS).sum(1, keepdim=True)
        self.scale = count.float().clamp_min(1).rsqrt()
        assert torch.equal(count.reshape(-1, 2) > 0, p.live)
        assert self.ledger.shape == (self.base.shape[0], 24)
        assert torch.isfinite(self.ledger).all()

    def normalize(self, arm):
        x = self.ledger[self.p.live.flatten()]
        sd, mean = torch.std_mean(x, dim=0, unbiased=False)
        if arm == "income":
            # Wallet VP, next income and passed flags. No hypothetical scoring.
            use = torch.tensor([1, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1] * 2).bool()
        else:
            use = torch.full_like(sd, arm == "ledger", dtype=torch.bool)
        return mean, torch.where((sd > 0) & use, 1 / sd, 0.0)


class Probe(nn.Module):
    def __init__(self, arm, train):
        super().__init__()
        self.net = fv.make_net("late")
        mean, scale = train.normalize(arm)
        self.register_buffer("mean", mean)
        self.register_buffer("scale", scale)
        self.ledger = nn.Parameter(torch.zeros(32, 24)) if arm in ("income", "ledger") else None
        self.table = nn.Parameter(torch.zeros(ROWS + 1, 32)) if arm == "board" else None

    def forward(self, ds, rows):
        x = ds.base[rows]
        a = self.net[0](x)
        if self.ledger is not None:
            a = a + F.linear((ds.ledger[rows] - self.mean) * self.scale, self.ledger)
        if self.table is not None:
            board = F.embedding_bag(ds.active[rows], self.table, mode="sum", padding_idx=ROWS)
            a = a + board * ds.scale[rows]
        z = x[:, 0] + self.net[2](self.net[1](a)).flatten()
        value = z.tanh().reshape(-1, 2)
        h = ds.p.h.reshape(-1, 7)[rows].reshape(-1, 2, 7)
        return torch.where(h[:, :, 1].bool(), h[:, :, 2].sign(), value)

    def export(self):
        # Dense and auxiliary matrices in output-major order; sparse table row-major.
        params = list(self.net.parameters())
        if self.ledger is not None:
            params.extend([self.mean, self.scale, self.ledger])
        if self.table is not None:
            assert torch.count_nonzero(self.table[-1]) == 0
            params.append(self.table[:-1])
        data = torch.cat([p.detach().flatten() for p in params]).numpy()
        assert np.isfinite(data).all()
        return data.astype("<f4").tobytes()


def fit(train, dev, teacher, arm, seed):
    torch.manual_seed(seed)
    rng = np.random.default_rng(seed)
    net = Probe(arm, train)
    opt = torch.optim.AdamW(net.parameters(), lr=0.001)
    p = train.p
    target = (getattr(p, teacher) + p.outcome) / 2
    children = torch.arange(len(p.h) * 2).reshape(-1, 2)
    for _ in range(16):
        ids = rng.permutation(len(p.h))
        for start in range(0, len(ids), 256):
            i = torch.from_numpy(ids[start : start + 256])
            v = net(train, children[i].flatten())
            err = v - target[i]
            a, b = (err * p.sign[i]).unbind(1)
            loss = err.square().mean() + (a - b).square().mean()
            opt.zero_grad(set_to_none=True)
            loss.backward()
            opt.step()
        with torch.no_grad():
            y = net(dev, slice(None))
            assert torch.isfinite(y).all()
        yield net, y


def develop(data, metadata, plan):
    report, exports = {}, {}
    for arm in ARMS:
        runs = {}
        for source, (train, dev) in data.items():
            teacher = metadata["diagnostics"][source]["teacher"]
            assert teacher in ("q", "best")
            runs[source] = [fit(train, dev, teacher, arm, seed) for seed in fv.SEEDS]
        best = float("inf")
        for epoch in range(1, 17):
            scores, predictions, members = [], {}, {}
            for name, streams in runs.items():
                p = data[name][1].p
                members[name] = [next(s) for s in streams]
                y = sum(pred for _, pred in members[name]) / len(streams)
                predictions[name] = y
                ref, metrics = p.stats(p.raw), p.stats(y)
                scores.extend(metrics[k] / ref[k] for k in ref)
            score = sum(scores) / len(scores)
            if score >= best:
                continue
            best = score
            info = report[arm] = dict(epoch=epoch, objective=score, sources={})
            for name, y in predictions.items():
                p = data[name][1].p
                source = info["sources"][name] = fv.summarize(p, y)
                source["by_sampling_phase"] = {}
                for phase in np.unique(p.meta[:, 3]):
                    mask = torch.from_numpy(p.meta[:, 3] == phase)
                    live = p.live & mask[:, None]
                    if live.any():
                        source["by_sampling_phase"][str(phase)] = dict(
                            pairs=int(mask.sum()),
                            brier=float(((y - p.outcome)[live] ** 2).double().mean() / 4),
                            gap=float((p.diff(y - p.outcome)[mask] ** 2).double().mean() / 4),
                        )
                key = name + "-" + arm
                exports[key + ".validation"] = y.numpy().astype("<f4").tobytes()
                raw = b"".join(net.export() for net, _ in members[name])
                frame = bytes.fromhex(plan["models"][name][1])
                exports[key + ".probe"] = b"TMPR0001" + frame + bytes([ARMS.index(arm), 2]) + raw
        print(arm, report[arm]["epoch"], best, flush=True)
    return report, exports


def main(root, digest, original):
    plan, results = fv.validate(root, digest)
    meta = study_io.read(original / "selection.json")
    assert meta["plan"] == digest and meta["code"] == study_io.sha(fv.__file__)
    assert meta["parent"] == study_io.sha(root / "results.json")
    data = {
        n: tuple(Sample(fv.games(root, plan, results, n, k)) for k in ("fit", "validation"))
        for n in fv.SOURCES
    }
    for a, b in zip(*data.values()):
        assert np.array_equal(a.p.ids, b.p.ids)
    for a, b in data.values():
        assert not np.intersect1d(a.p.ids, b.p.ids).size
    report, blobs = develop(data, meta, plan)
    # The control MUST be identical to the earlier late/paired validation fit.
    same = meta["validation"]["late-paired"]
    control = report["late"]
    assert same["epoch"] == control["epoch"]
    assert abs(same["loss"] - control["objective"]) < 1e-12
    for name in data:
        for k, v in same["metrics"][name].items():
            assert abs(control["sources"][name][k] - v) < 1e-12
    assert (report, blobs) == develop(data, meta, plan)
    fv.validate(root, digest)
    for name, blob in blobs.items():
        with open(name, "xb") as stream:
            stream.write(blob)
    study_io.write(
        "report.json",
        dict(
            models=report,
            artifacts={k: study_io.sha(k) for k in blobs},
            plan=digest,
            parent=study_io.sha(root / "results.json"),
            original=study_io.sha(original / "selection.json"),
            code=study_io.sha(__file__),
        ),
    )
    print("verified", study_io.sha("report.json"), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("root", type=Path)
    parser.add_argument("digest")
    parser.add_argument("original", type=Path)
    args = parser.parse_args()
    fv.configure()
    main(args.root, args.digest, args.original)
