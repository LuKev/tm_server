"""Precompute the two stripped networks' state scores or check the full deployed model."""

import json
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from study_io import sha


def evaluate(base, split, mode, model=None):
    source = Path(os.environ["POSITION_" + base.upper()])
    out = Path(base + "-" + split)
    manifest = json.loads(out.with_suffix(".json").read_bytes())
    assert __debug__ and manifest["parent"] == sha(source / "results.json")
    assert (source / "trial.log").read_text().splitlines()[-1] == "complete"
    closed = json.loads((source / "results.json").read_bytes())
    assert closed["plan"] == manifest["plan"] == sha(source / "plan.json")

    def block(item):
        name, h = item
        network = name.rsplit("-", 2)[0]
        cmd = ["./student3", mode] + (
            ["swa8-121201.tower", "swa8-121202.tower"] if mode == "logits" else [model[network]]
        )
        f = out / name
        assert sha(f) == h
        g = source / f.with_suffix(".jsonl").name
        rc = g.with_suffix(".receipt")
        assert sha(rc) == closed["blocks"][g.name] and sha(g) == json.loads(rc.read_bytes())["sha"]
        x = np.fromfile(f, dtype="<f4").reshape(-1, 675)
        x = x[x[:, 7] != 2]
        raw = subprocess.check_output(cmd, input=g.read_bytes(), timeout=80)
        y = np.frombuffer(raw, dtype="<f4").reshape(-1, 6)
        assert len(x) == len(y) and np.array_equal(x[:, 2:6].view("u4"), y[:, :4].view("u4"))
        score = y[:, 4:]
        live = x[:, 10] == 0
        assert np.isfinite(score).all()
        if mode == "logits":
            col = ["121201", "121202"].index(name.split("-")[1])
            np.testing.assert_allclose(np.tanh(score[live, col]), x[live, 12], atol=3e-6, rtol=0)
        else:
            np.testing.assert_array_equal(score[~live, 0], np.sign(x[~live, 14]))
            np.testing.assert_array_equal(score[~live, 1], x[~live, 14])
            assert np.all(np.abs(score[:, 0]) <= 1.0)
        return score.copy()

    with ThreadPoolExecutor(max_workers=2) as workers:
        return np.concatenate(list(workers.map(block, manifest["files"].items())))


if __name__ == "__main__":
    base, split = sys.argv[1:]
    score = evaluate(base, split, "logits")
    file = base + "-" + split + "-logits.npy"
    with open(file, "xb") as f:
        np.save(f, score)
    print(file, len(score), sha(file), flush=True)
