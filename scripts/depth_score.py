"""Score frozen position readouts on verified search disagreements, not Elo."""

import argparse
import json
import subprocess
from pathlib import Path
from types import SimpleNamespace

import depth_forks as df
import frontier_value as fv
import numpy as np
import study_io
import torch


def predictions(games, native, model, frame, head):
    raw = b"".join(json.dumps(g).encode() + b"\n" for g in games)
    output = subprocess.check_output([native, model, head], input=raw, timeout=120)
    actual = np.frombuffer(output, "<f4").reshape(-1, 2)
    rows = [row for g in games for site in g["sites"] for row in site["rows"]]
    assert len(rows) == actual.size and np.isfinite(actual).all()
    if rows:
        x = torch.zeros(len(rows), fv.WIDTH)
        meta = torch.zeros(len(rows), 3)
        for i, row in enumerate(rows):
            if "terminal" in row:
                meta[i, 1] = 1
                meta[i, 2] = row["terminal"]
            else:
                x[i] = torch.from_numpy(fv.decode(row["x"])[1:])
        batch = SimpleNamespace(x=x, h=meta.reshape(-1, 2, 3))
        expected = fv.evaluate(head.read_bytes(), frame, batch).numpy()
        np.testing.assert_allclose(actual, expected, atol=2e-5, rtol=0)
    # Each setup is one resampling unit, including setups without a fork.
    offsets = np.cumsum([len(g["sites"]) for g in games])
    assert offsets[-1] == len(actual)
    return np.split(actual, offsets[:-1])


def score(base, digest, fit, spec):
    if (
        not __debug__
        or study_io.sha(base / "plan.json") != digest
        or study_io.sha(fit / "spec.json") != spec
    ):
        raise ValueError("require assertions and pinned inputs")
    plan = study_io.read(base / "plan.json")
    study = study_io.read(base / "results.json")
    logs = (base / "trial.log").read_text().splitlines()
    assert (
        logs[-1] == "complete"
        and logs.count("verified " + study_io.sha(base / "results.json")) == 2
    )
    assert study["plan"] == digest and len(study["receipts"]) == 256
    assert plan["count"] == 1024
    for folder in (base, fit):
        assert all(
            study_io.sha(folder / k) == v
            for k, v in study_io.read(folder / "plan.json")["inputs"].items()
        )
    selection = study_io.read(fit / "selection.json")
    parity = study_io.read(fit / "parity.json")
    assert parity["check"] == study_io.sha(fit / "check")
    assert parity["selection"] == study_io.sha(fit / "selection.json")
    assert (fit / "fit.log").read_text().splitlines()[-1] == (
        "complete " + parity["selection"] + " " + study_io.sha(fit / "parity.json")
    )
    assert all(study_io.sha(fit / k) == v for k, v in selection["artifacts"].items())
    report = {}
    for source, (model, frame) in sorted(plan["models"].items()):
        games = []
        for first in range(plan["first"], plan["first"] + plan["count"], 8):
            path = base / f"{source}-{first}.jsonl"
            rc = path.with_suffix(".receipt")
            assert study_io.sha(rc) == study["receipts"][path.name]
            assert study_io.read(rc) == dict(
                plan=digest, sha=study_io.sha(path), games=8, source=source, start=first
            )
            group = list(map(json.loads, path.read_bytes().splitlines()))
            assert [g["seed"] for g in group] == list(range(first, first + 8))
            games.extend(group)
        raw = df.summarize([df.game_stats(g) for g in games])
        assert raw == study["sources"][source]
        report[source] = {"original": raw}
        for arm in selection["models"]:
            prefix = arm + "-" + source
            assert prefix in parity["error"] and prefix + ".head" in selection["artifacts"]
            values = predictions(
                games,
                (fit / "check").resolve(),
                (base / model).resolve(),
                frame,
                fit / (prefix + ".head"),
            )
            assert len(games) == len(values)
            stats = df.summarize([df.game_stats(g, y) for g, y in zip(games, values)])
            assert stats["deeper_points"] == raw["deeper_points"]
            report[source][arm] = stats
    return dict(
        parent=study_io.sha(base / "results.json"),
        selection=parity["selection"],
        sources=report,
        code=study_io.sha(__file__),
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("base", type=Path)
    parser.add_argument("digest")
    parser.add_argument("fit", type=Path)
    parser.add_argument("spec")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    fv.configure()
    result = score(args.base, args.digest, args.fit, args.spec)
    if result != score(args.base, args.digest, args.fit, args.spec):
        raise ValueError("disagreement report did not reproduce")
    study_io.write(args.output, result)
    print(study_io.sha(args.output))
