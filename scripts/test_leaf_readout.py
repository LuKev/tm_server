"""Regression for the variable-length native root/leaf feature stream."""

import unittest

import numpy as np
from leaf_readout import unpack


class LeafStreamTest(unittest.TestCase):
    def test_unpaired_roots_consume_features_but_not_labels(self):
        features = np.zeros((7, 257), dtype="<f4")
        features[:, 0] = np.arange(7) / 10

        def label(i):
            bits = int(np.tanh(features[i, 0]).view("<u4"))
            return dict(owner=i % 2, key=i, data=[bits, i, [[0, 512, bits, 0]]])

        def row(i, paired=False):
            leaf = None
            if paired:
                child = label(i + 1)
                leaf = dict(label=child, path=[1], eligible=1, raw=child["data"][0])
            return [i % 2, [1], 0, 256, label(i), leaf, i]

        forced = [0, [1], 0, 0, None, None, 0]
        games = [
            dict(seed=1, vp=[120, 90], rows=[row(0), forced, row(1, True), row(3)]),
            dict(seed=2, vp=[95, 95], rows=[row(4, True), row(6)]),
        ]
        batch = unpack(games, features.tobytes())
        np.testing.assert_array_equal(batch.x, features[[1, 4]])
        np.testing.assert_array_equal(batch.leaf, features[[2, 5]])
        np.testing.assert_array_equal(batch.setup, [1, 2])
        np.testing.assert_array_equal(batch.outcome, [-1, 0])
        np.testing.assert_array_equal(batch.leaf_q, np.tanh(features[[2, 5], 0]))
        for bad in (features[:-1], features[1:], features[::-1], features.repeat(2, axis=0)):
            with self.assertRaises((AssertionError, IndexError, ValueError)):
                unpack(games, bad.tobytes())
