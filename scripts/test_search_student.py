"""Round-trip a real teacher game through replay, training and play export."""

import json
import subprocess
import tempfile
import unittest
from pathlib import Path

from study_io import read, sha, write

SERVER = Path(__file__).resolve().parents[1] / "server"
BIN = SERVER / "bazel-bin/rust_engine"
MASTER = SERVER / "web/models/1700.play"
FRAME = "df9ddee4c8ad7e4e99c28b273a348542ad848c3ef473674998f4775e63079a1c"


class StudyTests(unittest.TestCase):
    def test_keep_original_receipt(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "report.json"
            with self.assertRaises(ValueError):
                write(path, {"loss": float("nan")})
            write(path, {"games": 1})
            digest = sha(path)
            with self.assertRaises(FileExistsError):
                write(path, {"games": 2})
            self.assertEqual(read(path), {"games": 1})
            self.assertEqual(sha(path), digest)

    @unittest.skipUnless(MASTER.exists(), "requires private website exports")
    def test_search_round_trip(self):
        with tempfile.TemporaryDirectory() as tmp:
            shard = Path(tmp) / "fit.jsonl"
            export = Path(tmp) / "student.play"
            teacher = BIN / "tree_trajectory"
            student = BIN / "search_student"
            args = [MASTER, FRAME, "256"]
            with shard.open("xb") as out:
                subprocess.run([teacher, "run", *args, "314159", "1"], stdout=out, check=True)
            count = subprocess.check_output([teacher, "check", *args], input=shard.read_bytes())
            self.assertEqual(int(count), 1)
            opts = ["41", "0.003", sha(shard), "1"]
            val = f"val {shard}\n"
            before, online, after, frame = subprocess.check_output(
                [student, MASTER, FRAME, *opts],
                input=val + f"fit {shard}\n" + val + f"save {export}\n",
                text=True,
            ).splitlines()
            self.assertEqual(before, online)
            self.assertGreater(json.loads(before)[0][1], 0)
            self.assertNotEqual(before, after)
            restored = subprocess.check_output(
                [student, export, frame, *opts], input=val, text=True
            )
            self.assertEqual(restored.strip(), after)
            wrong = subprocess.run(
                [teacher, "check", export, FRAME, "256"],
                input=shard.read_bytes(),
                capture_output=True,
            )
            self.assertNotEqual(wrong.returncode, 0)
            self.assertIn(b"checkpoint mismatch", wrong.stderr)
