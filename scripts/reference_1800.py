"""Pin the private TM-1800-v1 opponent. Use only the archived rated session."""

import hashlib
import json
import math
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "artifacts/az/reference-1800-v1"
RUNNER = ROOT.parent / "reference-arena-v1/versus"
RUNNER_HASH = "474fad69710cfa851c44e23fed9b0030ccfebef646fc917aa1143a206d788475"
RATING = 1800
SIMULATIONS = 256
MODEL = "swa8-121201.play"
FRAME = "ed5da7167121ab3599e426031d27f59158097cb0ad1f41f29a4baa6276b27a19"
SHA256 = {
    MODEL: "20ac1ac3b4afed42e7f10fd14346928a01bf11c69294598330a98b84cdf5f3e6",
    "arena": "3c4166940086580927c996804b6db56976ea1a1024493bc95ab40169e8ca25e9",
    "frozen-source.tar.gz": "04d25358dbaa62f3f9e8ea722e408ac884082bec4117833fb34107a177966d17",
    "bridge.rs": "7219fb829a73c9b447b58a32f8579240407939b582edca0363475350ddd4dfd5",
    "BUILD.bazel": "96d8f3cbab45ea07b8c66d2e2a0099a7d1c2c74395c803759230cf27ee83c04d",
}


def rating(score: float) -> float:
    """Convert a direct score (half credit for draws) or its interval endpoints."""
    if not 0 <= score <= 1:
        raise ValueError("score must be in [0,1]")
    if score in (0, 1):
        return math.inf if score else -math.inf
    return RATING + 400 * math.log10(score / (1 - score))


def check_files(root):
    if hashlib.sha256(RUNNER.read_bytes()).hexdigest() != RUNNER_HASH:
        raise ValueError("wrong match adapter")
    for filename, expected in SHA256.items():
        if hashlib.sha256((root / filename).read_bytes()).hexdigest() != expected:
            raise ValueError(f"TM-1800-v1 identity mismatch: {filename}")


def verify(root=ROOT, candidate=None):
    check_files(root)
    # Parity mode must produce the archived A-vs-A traces even when
    # a different policy is provided to the unused candidate slot.
    player = candidate or [MODEL, FRAME]
    cmd = [
        RUNNER,
        *player,
        "261247099900",
        "1",
        "parity",
        MODEL,
        FRAME,
        str(SIMULATIONS),
    ]
    raw = subprocess.check_output(cmd, cwd=root, timeout=90)
    rows = list(map(json.loads, raw.splitlines()))
    if len(rows) != 2:
        raise ValueError("missing seat swap")
    for seat, g in enumerate(rows):
        actual = (g["mode"], g["seat"], g["budget"], g["vp"], g["end"], g["trace"])
        expected = (
            "rated",
            seat,
            256,
            [[147, 139], [139, 147]][seat],
            "6ef2e9001e390e38d725c466dc07f236",
            "dc3706f410dfac5f",
        )
        if actual != expected:
            raise ValueError(f"TM-1800-v1 replay mismatch: {actual}")
    if int(subprocess.check_output(["./arena", "verify"], cwd=root, input=raw, timeout=30)) != 2:
        raise ValueError("legal replay failed")


def matches(path, frame, start, pairs, budget):
    """Seat-swapped carry-search candidate versus fixed A. Never pass an opponent."""
    if min(pairs, budget) <= 0 or start < 0:
        raise ValueError("invalid match settings")
    candidate = [Path(path).resolve(), frame]
    verify(candidate=candidate)
    cmd = [
        RUNNER,
        *candidate,
        str(start),
        str(pairs),
        "TM-1800-v1",
        MODEL,
        FRAME,
        str(budget),
    ]
    raw = subprocess.check_output(cmd, cwd=ROOT)
    rows = list(map(json.loads, raw.splitlines()))
    if len(rows) != 2 * pairs or any(
        (g["mode"], g["seed"], g["seat"], g["budget"]) != ("archive", start + i // 2, i % 2, budget)
        for i, g in enumerate(rows)
    ):
        raise ValueError("missing pair or unexpected controller")
    if int(subprocess.check_output(["./arena", "verify"], cwd=ROOT, input=raw)) != len(rows):
        raise ValueError("legal replay failed")
    check_files(ROOT)
    return rows


if __name__ == "__main__":
    verify()
    print("TM-1800-v1: hashes, archived traces and both legal replays match")
