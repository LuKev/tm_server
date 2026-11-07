import copy
from pathlib import Path
import unittest
from unittest.mock import patch

from transport_probe import compare_rows, identity, select_positions


class TransportProbeTest(unittest.TestCase):
    def test_archived_go_action_key_encoding(self):
        # Go SearchAction always emits kind (including zero); omitempty fields
        # are already omitted in the archived Go JSON. Hex Q/R keep uppercase.
        step = {"state_hash": "abc", "decision_seat": 1,
                "actions": [{"kind": 0, "hexes": [{"Q": 0, "R": -2}], "build": True}, {"kind": 1}]}
        row = identity(step, 9)
        self.assertEqual(row["action_keys"], ['{"kind":0,"hexes":[{"Q":0,"R":-2}],"build":true}', '{"kind":1}'])
        self.assertEqual(row["decision_owner"], "p1")

    def test_numerical_tolerance(self):
        row = {"ply": 1, "state_hash": "abc", "decision_owner": "p0", "action_keys": ["a", "b"],
               "policy_logits": [1., -1.], "value": .2}
        other = copy.deepcopy(row)
        other["value"] += 1e-4
        compare_rows([row], [other], "mps")
        with self.assertRaises(ValueError):
            compare_rows([row], [other], "cpu")
        other["value"] = float("nan")
        with self.assertRaises(ValueError):
            compare_rows([row], [other], "mps")

    def test_identity_and_shapes_fail_closed(self):
        row = {"ply": 1, "state_hash": "abc", "decision_owner": "p0", "action_keys": ["a", "b"],
               "policy_logits": [1., -1.], "value": .2}
        for field, value in (("ply", 2), ("state_hash", "other"), ("decision_owner", "p1"),
                             ("action_keys", ["b", "a"]), ("policy_logits", [1.])):
            other = {**row, field: value}
            with self.assertRaises(ValueError):
                compare_rows([row], [other], "cpu")
        with self.assertRaises(ValueError):
            compare_rows([row], [], "cpu")

    def test_selection_reproducible_order_independent_and_unfiltered(self):
        paths = [Path(str(index)) for index in range(10)]
        with patch("transport_probe._read_trajectory", return_value={"steps": [None] * 20}):
            chosen = select_positions(paths)
            self.assertEqual(chosen, select_positions(paths[::-1]))
            self.assertEqual(len({path for path, _ in chosen}), 4)
            self.assertTrue(all(len(set(plies)) == 4 for _, plies in chosen))
            self.assertNotEqual(chosen, select_positions(paths, seed=1108))
            with self.assertRaises(ValueError):
                select_positions(paths[:3])


if __name__ == "__main__":
    unittest.main()
