"""Read verified self-play decisions for the position readout experiments.

No turn parity assumption: a player can own several consecutive decisions.
The sample unit for splitting and uncertainty is the setup, not the position.
"""

import json
import subprocess
from pathlib import Path
from typing import NamedTuple

import numpy as np
from study_io import read, sha


class Decisions(NamedTuple):
    setup: np.ndarray
    phase: np.ndarray
    owner: np.ndarray
    raw: np.ndarray
    x: np.ndarray
    q: np.ndarray
    leading: np.ndarray
    outcome: np.ndarray
    margin: np.ndarray


def unpack(games, data):
    """Keep only searched roots, preserving order and checking raw value alignment."""
    features = np.frombuffer(data, dtype="<f4").reshape(-1, 822)
    assert np.isfinite(features).all()
    meta, targets, indices = [], [], []
    i = 0
    for game in games:
        a, b = game["vp"]
        for owner, moves, credit, fresh, label, phase, _ in game["rows"]:
            assert owner in (0, 1) and moves and 0 <= phase <= 6
            if label is None:
                assert credit == fresh == 0
            else:
                assert fresh == 512 and 0 < label[3] <= credit + fresh
                meta.append((game["seed"], phase, owner, (a - b) if owner == 0 else (b - a)))
                targets.append(label[:3])
                indices.append(i)
            i += 1
    assert i == len(features) and indices
    setup, phase, owner, margin = np.array(meta, dtype=np.int64).T
    y = np.asarray(targets, dtype="<u4")
    assert np.array_equal(y[:, 0], features[indices, 0].view("<u4"))
    raw, q, leading = y.view("<f4").T
    assert np.all(np.abs(y.view("<f4")) <= 1)
    # Keep only the logit and final layer. The other activations can be
    # discarded as soon as this replay block has been checked.
    x = np.empty((len(indices), 257), dtype=np.float32)
    x[:, 0] = features[indices, 1]
    x[:, 1:] = features[indices, -256:]
    assert np.max(np.abs(np.tanh(x[:, 0]) - raw)) < 3e-6
    return Decisions(
        setup,
        phase,
        owner,
        raw,
        x,
        q,
        leading,
        np.sign(margin).astype(np.float32),
        margin,
    )


def load(base: Path, digest: str, source: str, split: str):
    if not __debug__ or sha(base / "plan.json") != digest:
        raise ValueError("require pinned data and assertions")
    plan = read(base / "plan.json")
    assert all(sha(base / k) == v for k, v in plan["inputs"].items())
    assert plan["pairs"] == 5120 and plan["fresh"] == 512
    log = (base / "trial.log").read_text().splitlines()
    result = base / "results.json"
    assert log[-1] == "complete" and log.count("verified " + sha(result)) == 2
    report = read(result)
    assert report["plan"] == digest and len(report["receipts"]) == 1280
    # Test extraction is deliberately not a mode of the development reader.
    lo, hi = {"fit": (0, 4096), "val": (4096, 4608)}[split]
    parts = []
    for offset in range(lo, hi, 8):
        seed = plan["first"] + offset
        path = base / f"{source}-{split}-{seed}.jsonl"
        receipt = path.with_suffix(".receipt")
        assert report["receipts"][path.name] == sha(receipt)
        rc = read(receipt)
        assert rc["plan"] == digest and rc["sha"] == sha(path)
        assert rc["source"] == source and rc["split"] == split and rc["start"] == seed
        data = path.read_bytes()
        games = list(map(json.loads, data.splitlines()))
        assert [g["seed"] for g in games] == list(range(seed, seed + 8))
        assert all(g["depth"] == 512 for g in games)
        rows = subprocess.check_output(
            ["./trajectory", "extract", *plan["models"][source], "512"],
            cwd=base,
            input=data,
            timeout=120,
        )
        part = unpack(games, rows)
        assert len(part.raw) == rc["counts"][2]
        parts.append(part)
    samples = Decisions(*(np.concatenate(group) for group in zip(*parts)))
    assert len(np.unique(samples.setup)) == hi - lo
    assert len(samples.raw) == report["stats"][source + "-" + split]["counts"][2]
    return samples
