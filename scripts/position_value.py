"""Train a standalone next-owner evaluator on self-play branches (no policy inputs)."""

import argparse
import copy
import json
import time
from pathlib import Path

import numpy as np
import torch
from scipy.optimize import minimize_scalar
from study_io import sha
from torch import nn

WIDTH = 660
SIDE = 113
RECORD = 15 + WIDTH
HEADER = 9
PHASE, LINE, PARENT, OWNER, TERMINAL, VISITS, RAW, SEARCH, GAP = range(HEADER)


def files(dataset, split):
    base = Path(dataset + "-" + split)
    manifest = json.loads(base.with_suffix(".json").read_text())
    if manifest["extract"] != sha("extract") or manifest["prepare"] != sha("prepare.py"):
        raise ValueError("extractor changed")
    for f, h in manifest["files"].items():
        p = base / f
        if sha(p) != h:
            raise ValueError(f"changed data: {p}")
        yield p


def records(f):
    data = np.fromfile(f, "<f4").reshape(-1, RECORD)
    if not np.isfinite(data[:, 6:]).all():
        raise ValueError("non-finite data")
    return data


def pairs(dataset, split, source=None):
    blocks = []
    for f in files(dataset, split):
        if source and not f.name.startswith(source + "-"):
            continue
        r = records(f)
        blocks.append(r[r[:, 7] != 2])
    rows = np.concatenate(blocks)
    if not (
        np.all(rows[::2, 7] == 0)
        and np.all(rows[1::2, 7] == 1)
        and np.array_equal(rows[::2, :2].view("<u8"), rows[1::2, :2].view("<u8"))
        and np.array_equal(rows[::2, 8], rows[1::2, 8])
    ):
        raise ValueError("broken afterstate pairing")
    return rows


def transform(x):
    # Fixed orthogonal sum/difference coordinates for both seat states and occupancies.
    a = x[:, 128 : 128 + SIDE]
    b = x[:, 128 + SIDE : 128 + 2 * SIDE]
    own, other = x[:, -306:-153], x[:, -153:]
    return np.concatenate([x[:, :128], a - b, a + b, own - other, own + other], 1)


def scaling(rows):
    live = rows[:, 6 + TERMINAL] == 0
    z = transform(rows[live, 15:])
    mu = z.mean(0, dtype=np.float64).astype("f")
    scale = z.std(0, dtype=np.float64).astype("f")
    # Do not amplify arbitrarily rare binary features; scale by observed range if sparse.
    scale = np.maximum(scale, np.ptp(z, axis=0) / 6)
    scale[scale == 0] = 1
    return mu, 1 / scale


def make_net(width=WIDTH):
    return nn.Sequential(
        nn.Linear(width, 128),
        nn.ReLU(),
        nn.Linear(128, 64),
        nn.ReLU(),
        nn.Linear(64, 2),
    )


def unpack(rows, stats):
    mu, scale = stats
    x = (transform(rows[:, 15:]) - mu) * scale
    return torch.from_numpy(x), torch.from_numpy(rows[:, 6:15].copy())


def calibrated(q, slope):
    return torch.tanh(slope * torch.atanh(q.clamp(-0.999999, 0.999999)))


def slope(rows):
    live = rows[rows[:, 6 + TERMINAL] == 0, 6:15]
    y = np.sign(live[:, GAP]).astype(float)
    x = np.arctanh(live[:, SEARCH].astype(float).clip(-0.999999, 0.999999))

    def bce(a):
        return np.logaddexp(x * a, -x * a).mean() - a * np.mean(x * y)

    result = minimize_scalar(bce, bounds=(0, 20), method="bounded")
    if not result.success:
        raise RuntimeError("calibration failed")
    return float(result.x)


def forward(net, x):
    logits = net(x)
    if x.shape[1] == WIDTH + 2:
        # Two pre-tanh state logits. Their mean is the starting signed value
        # logit, so the offset for the binary cross entropy is their sum.
        logits = logits + torch.stack([x[:, -2:].sum(1), torch.zeros_like(x[:, 0])], 1)
    return logits


def train_batch(net, opt, x, h, target):
    logits = forward(net, x)
    # BCE on fractional expected points; a second head predicts standardized VP gap.
    loss = nn.functional.binary_cross_entropy_with_logits(logits[:, 0], 0.5 + 0.5 * target)
    loss = loss + nn.functional.smooth_l1_loss(logits[:, 1], h[:, GAP] / 20)
    opt.zero_grad(set_to_none=True)
    loss.backward()
    opt.step()
    return loss.detach()


def epoch(net, opt, x, h, rng, target):
    ids = rng.permutation(np.flatnonzero(h[:, TERMINAL].numpy() == 0))
    losses = []
    for start in range(0, len(ids), 512):
        ix = torch.from_numpy(ids[start : start + 512])
        losses.append(train_batch(net, opt, x[ix], h[ix], target[ix]))
    if not torch.isfinite(torch.stack(losses)).all():
        raise ValueError("non-finite loss")


@torch.no_grad()
def predict(net, x, h):
    pred = forward(net, x)
    if not torch.isfinite(pred).all():
        raise ValueError("non-finite estimate")
    return torch.where(h[:, TERMINAL].bool(), h[:, GAP].sign(), torch.tanh(0.5 * pred[:, 0]))


def brier(pred, h):
    live = h[:, TERMINAL] == 0
    return float((((pred[live] - h[live, GAP].sign()) * 0.5) ** 2).double().mean())


def fit(rows, val, stats, seed, method, init=None, epochs=20):
    torch.manual_seed(seed)
    rng = np.random.default_rng(seed)
    x, h = unpack(rows, stats)
    vx, vh = unpack(val, stats)
    net = make_net()
    if init is not None:
        net.load_state_dict(init)
    opt = torch.optim.AdamW(net.parameters(), lr=0.001 if init is None else 0.0002)
    q = calibrated(h[:, SEARCH], slope(rows))
    target = {
        "outcome": h[:, GAP].sign(),
        "teacher": q,
        "mixed": (q + h[:, GAP].sign()) * 0.5,
    }[method]
    best = None
    for number in range(1, epochs + 1):
        epoch(net, opt, x, h, rng, target)
        pred = predict(net, vx, vh)
        error = brier(pred, vh)
        if best is None or error < best[0]:
            best = (error, number, copy.deepcopy(net.state_dict()))
    print("fit", seed, method, init is not None, best[:2], flush=True)
    return best


def configure():
    torch.set_num_threads(1)
    torch.set_num_interop_threads(1)
    torch.use_deterministic_algorithms(True)


def pretrain(dataset, stats, val, seed, epochs):
    paths = list(files(dataset, "fit"))
    torch.manual_seed(seed)
    rng = np.random.default_rng(seed)
    net = make_net()
    opt = torch.optim.AdamW(net.parameters(), lr=0.001)
    vx, vh = unpack(val, stats)
    best = None
    for number in range(1, epochs + 1):
        rng.shuffle(paths)
        t = time.monotonic()
        for offset in range(0, len(paths), 4):
            rows = np.concatenate([records(f) for f in paths[offset : offset + 4]])
            x, h = unpack(rows, stats)
            epoch(net, opt, x, h, rng, h[:, SEARCH])
        pred = predict(net, vx, vh)
        error = brier(pred, vh)
        if best is None or error < best[0]:
            best = (error, number, copy.deepcopy(net.state_dict()))
        print(
            "pretrain",
            seed,
            number,
            error,
            "seconds",
            round(time.monotonic() - t, 1),
            flush=True,
        )
    return best


def run_pilot(seed, epochs):
    rows = pairs("old", "fit")
    val = pairs("old", "validation")
    stats = scaling(rows)
    vx, vh = unpack(val, stats)
    print(
        "current",
        brier(vh[:, RAW], vh),
        "teacher",
        brier(vh[:, SEARCH], vh),
        flush=True,
    )
    for mode in ["mixed", "teacher", "outcome"]:
        fit(rows, val, stats, seed, mode)
    best = pretrain("old", stats, val, seed, epochs)
    with open(f"pretrain-{seed}.pt", "xb") as f:
        torch.save(best[2], f)
    for mode in ["mixed", "teacher", "outcome"]:
        fit(rows, val, stats, seed, mode, best[2])


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--seed", type=int, required=True)
    parser.add_argument("--epochs", type=int, default=10)
    args = parser.parse_args()
    configure()
    run_pilot(args.seed, args.epochs)
