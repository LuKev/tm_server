"""Read played roots and sibling pairs from the verified tree teacher.

The two branches of a pair inherit no game outcome. Their Q targets
are in the parent frame; the features are in the child's own frame.
"""

import json
import struct
import subprocess
from pathlib import Path
from typing import NamedTuple

import numpy as np
from study_io import read, sha


class Trees(NamedTuple):
    setup: np.ndarray
    phase: np.ndarray
    owner: np.ndarray
    raw: np.ndarray
    x: np.ndarray
    q: np.ndarray
    outcome: np.ndarray
    paired: np.ndarray
    child: np.ndarray
    sign: np.ndarray
    deeper: np.ndarray
    counts: np.ndarray


def remove_static(q, count, signed_raw):
    # The first visit expands the child. Later visits use search below it.
    if not np.all(count >= 2):
        raise ValueError("no deeper evaluation")
    target = (q.astype(np.float64) * count - signed_raw) / (count - 1)
    # One f32 rounding of the stored mean Q, amplified by at most 2.
    if not np.all(np.abs(target) <= 1 + 2 * np.finfo(np.float32).eps):
        raise ValueError("invalid deeper evaluation")
    return np.clip(target, -1, 1).astype(np.float32)


def unpack(games, data):
    rows = np.frombuffer(data, dtype="<f4").reshape(-1, 778)
    assert __debug__ and len(rows) and np.isfinite(rows).all()
    root = rows[:, :258]
    children = rows[:, 258:].reshape(-1, 2, 260)
    paired = children[:, 0, -1] > 0
    assert np.all(children[~paired] == 0)
    group = children[paired]
    sign = group[:, :, 0]
    assert np.all(np.abs(sign) == 1)
    for x in (root, group[:, :, 1:259]):
        assert np.all(np.abs(np.tanh(x[..., 1]) - x[..., 0]) < 3e-6)

    meta, q, pair = [], [], []
    for g in games:
        a, b = g["vp"]
        for owner, moves, credit, fresh, label, phase, _ in g["rows"]:
            assert owner in (0, 1) and moves and 0 <= phase <= 6
            if not label:
                assert label is None and fresh == credit == 0
                continue
            i = len(meta)
            raw, leader, _, edges = label
            assert raw == root[i, 0].view("<u4") and fresh == g["depth"]
            assert sum(e[1] for e in edges) == credit + fresh
            assert all(e[1] > 0 for e in edges)
            meta.append((g["seed"], phase, owner, a - b if owner == 0 else b - a))
            total = 0.0
            for _, n, bits, _ in edges:
                val = struct.unpack("<f", struct.pack("<I", bits))[0]
                assert abs(val) <= 1
                total += n * val
            q.append(total / (credit + fresh))
            if paired[i]:
                first = next(e for e in edges if e[0] == leader)
                other = max(
                    (e for e in edges if e[0] != leader),
                    key=lambda e: (e[1], e[3], -e[0]),
                )
                assert (first[1], first[3]) >= (other[1], other[3])
                assert children[i, 0, -1] == leader + 1
                assert children[i, 1, -1] == other[0] + 1
                pair.append((first[1:3], other[1:3]))
    assert len(rows) == len(meta)
    setup, phase, owner, margin = np.asarray(meta, dtype=np.int64).T
    visits = np.asarray(pair, dtype="<u4").reshape(-1, 2, 2)
    counts = visits[:, :, 0]
    deeper = remove_static(visits[:, :, 1].view("<f4"), counts, sign * group[:, :, 1])
    return Trees(
        setup,
        phase,
        owner,
        root[:, 0].copy(),
        root[:, 1:].copy(),
        np.asarray(q, dtype=np.float32),
        np.sign(margin).astype(np.float32),
        paired,
        group[:, :, 2:259].copy(),
        sign.copy(),
        deeper,
        counts.copy(),
    )


def load(base: Path, digest, source, split, extractor: Path, expected):
    if not __debug__ or sha(base / "plan.json") != digest or sha(extractor) != expected:
        raise ValueError("require pinned inputs and assertions")
    lo, hi = {"fit": (0, 4096), "val": (4096, 4608)}[split]
    plan = read(base / "plan.json")
    assert plan["pairs"] == 5120 and plan["fresh"] == 2048
    assert all(sha(base / k) == v for k, v in plan["inputs"].items())
    log = (base / "trial.log").read_text().splitlines()
    result = base / "results.json"
    assert log[-1] == "complete" and log.count("verified " + sha(result)) == 2
    report = read(result)
    assert report["plan"] == digest and len(report["receipts"]) == 1280
    parts = []
    for offset in range(lo, hi, 8):
        start = plan["first"] + offset
        path = base / f"{source}-{split}-{start}.jsonl"
        receipt = path.with_suffix(".receipt")
        assert report["receipts"][path.name] == sha(receipt)
        rc = read(receipt)
        assert rc["plan"] == digest and rc["sha"] == sha(path)
        assert (rc["source"], rc["split"], rc["start"]) == (source, split, start)
        data = path.read_bytes()
        games = list(map(json.loads, data.splitlines()))
        assert [g["seed"] for g in games] == list(range(start, start + 8))
        assert all(g["depth"] == 2048 for g in games)
        rows = subprocess.check_output(
            [extractor.resolve(), "extract", *plan["models"][source], "2048"],
            cwd=base,
            input=data,
            timeout=120,
        )
        part = unpack(games, rows)
        assert len(part.raw) == rc["counts"][2]
        parts.append(part)
    samples = Trees(*(np.concatenate(group) for group in zip(*parts)))
    assert len(np.unique(samples.setup)) == hi - lo
    assert len(samples.raw) == report["stats"][source + "-" + split]["counts"][2]
    assert samples.paired.sum() == len(samples.child)
    assert sha(extractor) == expected and sha(base / "plan.json") == digest
    return samples
