"""Shared artifact I/O for the self-play studies; never overwrite results."""

import hashlib
import json
from pathlib import Path


def sha(path):
    with Path(path).open("rb") as stream:
        digest = hashlib.sha256()
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
        return digest.hexdigest()


def read(path):
    return json.loads(Path(path).read_bytes())


def write(path, obj):
    data = json.dumps(obj, sort_keys=True, allow_nan=False)
    with Path(path).open("x") as stream:
        stream.write(data)
