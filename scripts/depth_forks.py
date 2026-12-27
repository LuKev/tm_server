"""Paired position tests where 256 and 2048 fresh simulations disagree.

The observation unit is the setup. Each position's utility is in the
decision owner's frame, never the child-to-move frame. Both branches
have actual self-play outcomes, not just scores from the search tree.
"""

import numpy as np


def child_value(row):
    if "terminal" in row:
        assert not row["line"]["trace"] and "x" not in row
        end = row["terminal"]
        assert end in (-1, 0, 1)
        a, b = row["line"]["result"]["vp"]
        assert np.sign(a - b) * (1 - 2 * row["owner"]) == end
        return end
    x = np.asarray(row["x"], dtype="<u4").view("<f4")
    assert x.shape == (822,) and np.isfinite(x).all()
    assert abs(np.tanh(x[1]) - x[0]) < 3e-6
    return x[0]


def game_stats(g, predictions=None):
    """Counts and utility sums, including setups with no disagreements."""
    probes, sites = g["probes"], g["sites"]
    assert len(g["seen"]) == 7 and len(g["result"]["end"]) == 16
    assert [x["round"] for x in probes] == [i for i, count in enumerate(g["seen"]) if count]
    assert all(x["owner"] in (0, 1) and x["ply"] < len(g["trace"]) for x in probes)
    for probe in probes:
        a, b = probe["ids"]
        first, second = probe["moves"]
        assert (a == b) == (first == second)
        assert all(0 <= n <= limit for row in probe["counts"] for n, limit in zip(row, (256, 2048)))
    changed = [x for x in probes if x["ids"][0] != x["ids"][1]]
    assert len(changed) == len(sites)
    raw = np.asarray([[child_value(row) for row in s["rows"]] for s in sites]).reshape(-1, 2)
    if predictions is None:
        predictions = raw
    assert raw.shape == np.asarray(predictions).shape
    counts = np.zeros(11)
    counts[:2] = len(probes), len(sites)
    for i, (site, probe) in enumerate(zip(sites, changed)):
        assert all(site[k] == probe[k] for k in ("round", "ply", "owner", "key"))
        assert [r["moves"] for r in site["rows"]] == probe["moves"]
        owner = site["owner"]
        margins = []
        signs = []
        for row in site["rows"]:
            assert row["owner"] in (0, 1)
            a, b = row["line"]["result"]["vp"]
            margins.append((a - b) * (1 - 2 * owner))
            signs.append(1 if row["owner"] == owner else -1)
        if site["rows"][0]["key"] == site["rows"][1]["key"]:
            assert site["rows"][0]["line"] == site["rows"][1]["line"]
        points = (np.sign(margins) + 1) / 2
        delta = points[1] - points[0]
        vp = margins[1] - margins[0]

        def prefer_deep(pair):
            assert np.all(np.abs(pair) <= 1)
            return (np.sign(signs[1] * pair[1] - signs[0] * pair[0]) + 1) / 2

        base = prefer_deep(raw[i])
        choice = prefer_deep(predictions[i])
        counts[2:] += [
            probe["counts"][1][0] == 0,
            delta != 0,
            delta,
            vp,
            choice,
            choice * delta,
            choice * vp,
            (choice - base) * delta,
            (choice - base) * vp,
        ]
    return counts


def summarize(rows):
    data = np.array(rows, dtype=float)
    assert data.shape == (len(rows), 11) and len(rows) > 0
    total = data.sum(axis=0)
    assert 0 < total[1] <= total[0]
    # Resample every decision and both continuations of a setup together.
    rng = np.random.default_rng(2612638)
    samples = []
    for _ in range(100):
        idx = rng.integers(len(data), size=(100, len(data)), dtype=np.int32)
        samples.append(data[idx].sum(axis=1))
    draws = np.concatenate(samples)

    def ratio(i, denom=1):
        assert np.all(draws[:, denom] > 0)
        ci = np.quantile(draws[:, i] / draws[:, denom], (0.025, 0.975))
        return [float(total[i] / total[denom]), *ci.tolist()]

    return dict(
        setups=len(data),
        probes=int(total[0]),
        disagreements=int(total[1]),
        unseen=int(total[2]),
        changed_points=int(total[3]),
        disagreement_rate=ratio(1, 0),
        deeper_points=ratio(4),
        deeper_vp=ratio(5),
        prefer_deep=ratio(6),
        points_vs_256=ratio(7),
        vp_vs_256=ratio(8),
        points_vs_raw=ratio(9),
        vp_vs_raw=ratio(10),
    )
