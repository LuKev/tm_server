"""Report matched opening choices from a closed, verified competitive arena."""

import argparse
import json
import subprocess
from pathlib import Path

import numpy as np
from study_io import read, sha


def games(root, plan, report):
    """Accept the two existing formats: banked and fixed-visit matches."""
    if "receipts" in report:
        groups = [(None, report["receipts"])]
    else:
        groups = [(label, s["receipts"]) for label, s in report["stats"].items()]
    for label, receipts in groups:
        for name, digest in receipts.items():
            path = root / name
            rc = path.with_suffix(".receipt")
            assert sha(rc) == digest
            meta = read(rc)
            assert meta["sha"] == sha(path) and meta["plan"] == report["plan"]
            lines = path.read_bytes().splitlines()
            assert len(lines) == meta["games"] == plan["step"] * 2
            for j, line in enumerate(lines):
                game = json.loads(line)
                assert game["seed"] == meta["start"] + j // 2 and game["seat"] == j % 2
                if j % 2 == 0:
                    factions = game["factions"]
                assert game["factions"] == factions
                yield label or path.stem.rsplit("-", 1)[0], game, line


def summarize(root, faction, binary):
    plan = read(root / "plan.json")
    report = read(root / "results.json")
    log = (root / "trial.log").read_text().splitlines()
    result = sha(root / "results.json")
    assert log[-1] == "complete " + result and log.count("verified " + result) == 2
    assert report["plan"] == sha(root / "plan.json")
    paired = {}
    selected = []
    for key, game, line in games(root, plan, report):
        pair = paired.setdefault(key, {})
        draw = game["seed"]
        assert plan["first"] <= draw < plan["first"] + plan["pairs"]
        assert (draw, game["seat"]) not in pair
        pair[draw, game["seat"]] = game["factions"]
        if faction in game["factions"]:
            selected.append((key, game, line))
    assert all(len(pair) == plan["pairs"] * 2 for pair in paired.values())
    rows = {}
    for base in range(0, len(selected), 128):
        chunk = selected[base : base + 128]
        data = b"".join(line + b"\n" for _, _, line in chunk)
        out = subprocess.check_output([binary], input=data, timeout=120).splitlines()
        assert len(out) == 2 * len(chunk)
        for j, (key, game, _) in enumerate(chunk):
            seat = game["factions"].index(faction)
            seed, pos, side, direct, offered, sh, temple = json.loads(out[2 * j + seat])
            assert (seed, pos, side) == (game["seed"], seat, seat ^ game["seat"])
            assert (not direct or offered) and (sh != 1 or offered)
            item = rows.setdefault(key, {}).setdefault((seed, seat), [None, None])
            assert item[side] is None
            vp = game["vp"]
            index = side if "steps" in game else seat
            margin = vp[index] - vp[1 - index]
            item[side] = [
                direct,
                offered,
                sh == 1,
                sh == 1 and temple,
                sh == 2,
                temple,
                (1 + int(np.sign(margin))) / 2,
            ]
    assert rows and rows.keys() == paired.keys()
    for key, sample in sorted(rows.items()):
        z = np.array(list(sample.values()), dtype=float)
        assert z.shape == (len(sample), 2, 7) and np.isfinite(z).all()
        delta = z[:, 0, 2] - z[:, 1, 2]
        rng = np.random.default_rng(plan["first"])
        # Identical outcomes on every draw give no useful bootstrap interval.
        interval = None
        if np.ptp(delta):
            changes = rng.choice(delta, (10000, len(delta))).mean(1)
            interval = (100 * np.quantile(changes, [0.025, 0.975])).tolist()

        def stats(x):
            return dict(
                zip(
                    [
                        "direct",
                        "offered",
                        "r1",
                        "r1_plus_temple_by_r2",
                        "r2_only",
                        "temple_by_r2",
                        "game_points",
                    ],
                    x.sum(0).tolist(),
                )
            )

        print(
            json.dumps(
                dict(
                    match=key,
                    faction=faction,
                    pairs=len(sample),
                    candidate=stats(z[:, 0]),
                    control=stats(z[:, 1]),
                    gained=int(sum(delta > 0)),
                    lost=int(sum(delta < 0)),
                    r1_delta_pp=100 * delta.mean(),
                    bootstrap95_pp=interval,
                )
            )
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("verification requires assertions")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--faction", default="Swarmlings")
    parser.add_argument(
        "--binary",
        type=Path,
        default=Path(__file__).resolve().parents[1] / "server/bazel-bin/rust_engine/opening_audit",
    )
    args = parser.parse_args()
    summarize(args.root, args.faction, args.binary)
