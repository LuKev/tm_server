"""Train and export TMVAL002. Use only grouped self-play afterstates."""

import argparse
import copy
import json
from pathlib import Path

import numpy as np
import position_value as pv
import study_io
import torch

SOURCES = ("swa8-121201", "swa8-121202")
SEEDS = (21, 22)


def active(kind):
    if kind == "small":
        mask = np.zeros(pv.WIDTH, bool)
        for i in (128, 128 + pv.SIDE):
            mask[i + 80 : i + 97] = True
        return mask
    return np.arange(pv.WIDTH) < (128 + 2 * pv.SIDE if kind == "compact" else pv.WIDTH)


def features(rows, stats, towers, kind):
    x, h = pv.unpack(rows, stats)
    if kind != "scratch":
        x[:, ~active(kind)] = 0
        if kind != "ensemble":
            towers = towers[:, 2:4]
        else:
            towers = towers[:, :2]
        x = torch.cat([x, torch.from_numpy(towers)], 1)
    return x, h


def fit(train, val, target, seed, kind):
    x, h = train
    vx, vh = val
    torch.manual_seed(seed)
    rng = np.random.default_rng(seed)
    net = pv.make_net(x.size(1))
    if kind == "scratch":
        net.load_state_dict(
            torch.load(f"pretrain-{seed}.pt", map_location="cpu", weights_only=True)
        )
        rate = 0.0002
    else:
        with torch.no_grad():
            net[-1].weight[0].zero_()
            net[-1].bias[0].zero_()
        rate = 0.001
    opt = torch.optim.AdamW(net.parameters(), lr=rate)
    best = None
    for i in range(1, 21):
        pv.epoch(net, opt, x, h, rng, target)
        error = pv.brier(pv.predict(net, vx, vh), vh)
        if best is None or error < best[0]:
            best = error, i, copy.deepcopy(net)
    return best


def trajectory_fit(train, val, target, seed, kind, stats, datasets):
    """Train the residual on whole-game samples as well as the labeled siblings.

    Alternate an outcome epoch over a new quarter of the ordinary positions
    and one epoch on the paired labels. Supplemental records never carry
    search supervision. They use the issuing evaluator's signed value.
    """
    torch.manual_seed(seed)
    rng = np.random.default_rng(seed)
    net = pv.make_net(pv.WIDTH + 2)
    with torch.no_grad():
        net[-1].weight[0].zero_()
        net[-1].bias[0].zero_()
    opt = torch.optim.AdamW(net.parameters(), lr=0.0005)
    paths = [p for ds in datasets for p in pv.files(ds, "fit")]
    best = None
    for i in range(12):
        if i % 4 == 0:
            rng.shuffle(paths)
        for p in paths[i % 4 :: 4]:
            rows = pv.records(p)
            rows = rows[rows[:, 7] == 2]
            logit = np.arctanh(rows[:, 6 + pv.RAW].clip(-0.9999999, 0.9999999))
            x, h = features(rows, stats, np.repeat(logit[:, None], 4, axis=1), kind)
            pv.epoch(net, opt, x, h, rng, h[:, pv.GAP].sign())
        pv.epoch(net, opt, *train, rng, target)
        error = pv.brier(pv.predict(net, *val), val[1])
        if best is None or error < best[0]:
            best = error, i + 1, copy.deepcopy(net)
    return best


@torch.no_grad()
def predict(nets, val):
    x, h = val
    logits = torch.stack([pv.forward(net, x) for net in nets])
    y = torch.stack([torch.tanh(logits[:, :, 0] * 0.5), 20 * logits[:, :, 1]], 2).mean(0)
    end = h[:, pv.TERMINAL].bool()
    y[end, 0] = h[end, pv.GAP].sign()
    y[end, 1] = h[end, pv.GAP]
    if not torch.isfinite(y).all():
        raise ValueError("invalid prediction")
    return y.numpy()


def export(nets, stats, kind, source):
    mu, scale = (t.astype(float) for t in stats)
    scale[~active(kind)] = 0
    basis = pv.transform(np.eye(pv.WIDTH))
    out = bytearray(b"TMVAL002")
    names = () if kind == "scratch" else SOURCES if kind == "ensemble" else (source,)
    out.append(len(names))
    for name in names:
        out.extend(Path(name + ".tower").read_bytes())
    for net in nets:
        w, b, *rest = [t.detach().numpy().astype(float) for t in net.parameters()]
        folded = np.zeros((128, pv.WIDTH + 2))
        scaled = w[:, : pv.WIDTH] * scale
        folded[:, : pv.WIDTH] = np.einsum("ij,kj->ik", scaled, basis)
        if kind != "scratch":
            folded[:, -2:] = w[:, -2:]
        for param in (folded, b - np.sum(scaled * mu, axis=1), *rest):
            if not np.isfinite(param).all():
                raise ValueError("invalid parameter")
            out.extend(param.astype("<f4").tobytes())
    return bytes(out)


def load(name, split):
    rows = pv.pairs(name, split)
    scores = np.load(f"{name}-{split}-logits.npy", allow_pickle=False)
    assert scores.shape == (len(rows), 2) and np.isfinite(scores).all()
    order = []
    manifest = json.loads(Path(f"{name}-{split}.json").read_bytes())
    for path in manifest["files"]:
        col = SOURCES.index(path.rsplit("-", 2)[0])
        r = np.memmap(Path(name + "-" + split) / path, dtype="<f4", mode="r").reshape(-1, pv.RECORD)
        order.extend([col] * np.count_nonzero(r[:, 7] != 2))
    own = scores[np.arange(len(rows)), order]
    live = rows[:, 6 + pv.TERMINAL] == 0
    np.testing.assert_allclose(np.tanh(own[live]), rows[live, 6 + pv.RAW], atol=3e-6, rtol=0)
    return rows, np.column_stack([scores, own, own])


def setups(rows):
    return rows[:, :2].copy().view("<u8").ravel()


def develop(wide, write=False):
    old, a = load("old", "fit")
    stats = pv.scaling(old)
    data = [(old, a)]
    name = "wide" if wide else "old"
    if wide:
        data.append(load("wide", "fit"))
    val, v = load(name, "validation")
    ids = set(setups(val))
    for rows, _ in data:
        group = set(setups(rows))
        assert ids.isdisjoint(group)
        ids.update(group)
    q = torch.cat(
        [pv.calibrated(torch.from_numpy(r[:, 6 + pv.SEARCH]), pv.slope(r)) for r, _ in data]
    )
    rows = np.concatenate([r for r, _ in data])
    t = np.concatenate([z for _, z in data])
    outcomes = torch.from_numpy(np.sign(rows[:, 6 + pv.GAP]))
    vh = torch.from_numpy(val[:, 6:15].copy())
    log = dict(
        raw=pv.brier(vh[:, pv.RAW], vh),
        search=pv.brier(vh[:, pv.SEARCH], vh),
        ensemble=pv.brier(torch.tanh(torch.from_numpy(v[:, :2]).mean(1)), vh),
    )
    print("baselines", log, flush=True)
    best = None
    for kind in ("full", "small", "compact", "ensemble", "scratch"):
        train = features(rows, stats, t, kind)
        dev = features(val, stats, v, kind)
        methods = [
            ("mixed", 0.5 * (q + outcomes)),
            ("teacher", q),
            ("outcome", outcomes),
        ]
        if kind in ("full", "small", "compact"):
            methods.append(("trajectory", (q + outcomes) * 0.5))
        for method, target in methods:
            if method == "trajectory":
                runs = [
                    trajectory_fit(
                        train,
                        dev,
                        target,
                        seed,
                        kind,
                        stats,
                        ["old", "wide"] if wide else ["old"],
                    )
                    for seed in SEEDS
                ]
            else:
                runs = [fit(train, dev, target, seed, kind) for seed in SEEDS]
            nets = [part[2] for part in runs]
            y = predict(nets, dev)
            error = pv.brier(torch.from_numpy(y[:, 0]), vh)
            key = kind + "-" + method
            log[key] = dict(error=error, individual=[r[:2] for r in runs])
            print(key, log[key], flush=True)
            # Only treatments using both forms of supervision are eligible;
            # single-target runs are ablations on the development set.
            if method in ("mixed", "trajectory") and (best is None or error < best[0]):
                best = error, key, {s: export(nets, stats, kind, s) for s in SOURCES}, y
    if write:
        assert wide
        freeze(best, log)
    return best


def freeze(best, log):
    _, key, model, y = best
    # Refuse to publish unless a completely independent optimization pass
    # reproduces the selected artifact byte for byte.
    _, key2, model2, y2 = develop(True)
    assert key == key2 and model == model2 and np.array_equal(y, y2)
    for s in SOURCES:
        with open(s + ".value", "xb") as f:
            f.write(model[s])
    import position_encode as encode

    check = encode.evaluate("wide", "validation", "predict", {s: s + ".value" for s in SOURCES})
    for col, tol in enumerate((2e-5, 2e-4)):
        np.testing.assert_allclose(check[:, col], y[:, col], atol=tol, rtol=0)
    with open("frozen.npz", "xb") as f:
        np.savez(f, validation=y, **{s: np.frombuffer(model[s], "u1") for s in SOURCES})
    selected = dict(
        frozen=study_io.sha("frozen.npz"),
        model={s: study_io.sha(s + ".value") for s in SOURCES},
        chosen=key,
        development=log,
        parity=np.abs(check - y).max(0).tolist(),
    )
    with open("selected.json", "x") as f:
        json.dump(selected, f, sort_keys=True, allow_nan=False)
    print("frozen", key, selected["model"], selected["parity"], flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("stage", choices=["pilot", "freeze"])
    stage = parser.parse_args().stage
    if not __debug__:
        raise RuntimeError("verification requires assertions")
    pv.configure()
    develop(stage == "freeze", stage == "freeze")
