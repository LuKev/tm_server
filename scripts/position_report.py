"""Measure a frozen position evaluator on paired continuations, not arena Elo."""

import json
from hashlib import sha256
from pathlib import Path

import numpy as np
import position_encode as encode
import position_value as pv
import study_io
from position_student import SOURCES, setups


def metrics(rows, pred, logits):
    h = rows[:, 6:15]
    matches, idx = np.unique(setups(rows), return_inverse=True)
    assert len(matches) == 512
    assert np.array_equal(idx[0::2], idx[1::2])
    assert np.array_equal(h[0::2, pv.PHASE], h[1::2, pv.PHASE])
    live = h[:, pv.TERMINAL] == 0
    outcome = np.sign(h[:, pv.GAP]).astype(float)
    orient = np.where(h[:, pv.PARENT] == h[:, pv.OWNER], 1.0, -1.0)
    gap = h[:, pv.GAP] * orient
    game = outcome * orient
    est = dict(
        raw=h[:, pv.RAW],
        mean=np.tanh(logits.mean(1)),
        teacher=h[:, pv.SEARCH],
        student=pred[:, 0],
    )
    est = {key: np.where(live, v, outcome) for key, v in est.items()}
    errors = {key: ((v - outcome) / 2) ** 2 for key, v in est.items()}
    unseen = (h[:, pv.VISITS] == 0) & (h[:, pv.LINE] == 1)
    draws = np.random.default_rng(2612607).integers(
        len(matches), size=(10000, len(matches)), dtype=np.int32
    )

    def summary(x, mask, groups=idx):
        n = np.bincount(groups[mask], minlength=len(matches))
        s = np.bincount(groups[mask], x[mask], minlength=len(matches))
        if n.sum() == 0:
            return None
        den = n[draws].sum(1)
        b = s[draws].sum(1)[den > 0] / den[den > 0]
        return [float(s.sum() / n.sum()), *np.quantile(b, [0.025, 0.975]).tolist()]

    def delta(x):
        return x[1::2] - x[::2]

    choice = {k: 0.5 + 0.5 * np.sign(delta(v * orient)) for k, v in est.items()}

    def score(mask):
        selected = mask & live
        if not selected.any():
            return dict(n=0)
        d = errors["student"] - errors["raw"]
        return dict(
            n=int(selected.sum()),
            brier={k: float(x[selected].mean()) for k, x in errors.items()},
            difference=summary(d, selected),
            vp_mae=float(np.abs(pred[selected, 1] - h[selected, pv.GAP]).mean()),
            vs_teacher_mse={
                k: float(((v[selected] - est["teacher"][selected]) ** 2).mean())
                for k, v in est.items()
            },
        )

    def choices(mask):
        if not mask.any():
            return dict(n=0)
        shift = choice["student"] - choice["raw"]
        return dict(
            n=int(mask.sum()),
            changed=int(np.count_nonzero(shift[mask])),
            different_results=int(np.count_nonzero(delta(game)[mask])),
            alternatives={k: float(v[mask].mean()) for k, v in choice.items()},
            points_vs_played={
                k: float((v * delta(game) / 2)[mask].mean()) for k, v in choice.items()
            },
            points_vs_raw=summary(shift * delta(game) / 2, mask, idx[::2]),
            vp_vs_raw=summary(shift * delta(gap), mask, idx[::2]),
        )

    every = np.ones(len(h), bool)
    return dict(
        setups=len(matches),
        terminal=int((~live).sum()),
        all=score(every),
        played=score(h[:, pv.LINE] == 0),
        alternative=score(h[:, pv.LINE] == 1),
        unvisited=score(unseen),
        phases=[score(h[:, pv.PHASE] == i) for i in range(7)],
        choices=choices(every[1::2]),
        unvisited_choices=choices(unseen[1::2]),
        last_round_choices=choices(h[1::2, pv.PHASE] == 6),
    )


def report():
    selected = json.loads(Path("selected.json").read_bytes())
    assert selected["frozen"] == study_io.sha("frozen.npz")
    models = {s: s + ".value" for s in SOURCES}
    with np.load("frozen.npz", allow_pickle=False) as archive:
        for s, f in models.items():
            assert archive[s].tobytes() == Path(f).read_bytes() and selected["model"][
                s
            ] == study_io.sha(f)
    pred = encode.evaluate("wide", "test", "predict", models)
    logits = np.load("wide-test-logits.npy", allow_pickle=False)
    rows = pv.pairs("wide", "test")
    assert len(pred) == len(logits) == len(rows)
    ids = set(setups(rows))
    for name in ("wide", "old"):
        for split in ("fit", "validation"):
            assert ids.isdisjoint(set(setups(pv.pairs(name, split))))
    data = {}
    start = 0
    for i, s in enumerate(SOURCES):
        block = pv.pairs("wide", "test", s)
        assert set(setups(block)) == ids
        ix = slice(start, start + len(block))
        assert rows[ix].tobytes() == block.tobytes()
        live = block[:, 6 + pv.TERMINAL] == 0
        np.testing.assert_allclose(
            np.tanh(logits[ix][live, i]), block[live, 6 + pv.RAW], atol=3e-6, rtol=0
        )
        data[s] = metrics(block, pred[ix], logits[ix])
        start += len(block)
    assert start == len(rows)
    return dict(
        selected=study_io.sha("selected.json"),
        test=study_io.sha("wide-test.json"),
        predictions=sha256(pred.tobytes()).hexdigest(),
        sources=data,
    )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("verification requires assertions")
    result = report()
    if result != report():
        raise ValueError("report mismatch")
    with open("report.json", "x") as f:
        json.dump(result, f, sort_keys=True, allow_nan=False)
    print("verified", study_io.sha("report.json"), flush=True)
