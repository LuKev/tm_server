"""Compare native Rust inference and SGD with the PyTorch reference."""

import json
import struct
import subprocess
import sys
import unittest

import numpy as np
import torch

from batching import collate_positions
from model import ModelConfig, TerraMysticaNet, load_checkpoint, model_fingerprint, resolve_model_config
from schema import encode_position


class RustNetworkParity(unittest.TestCase):
    def test_scalar_small(self):
        if self.checkpoint:
            self.skipTest("external checkpoint selects the architecture")
        self.compare(ModelConfig(channels=8, residual_blocks=2))

    def test_main_architecture(self):
        self.compare(resolve_model_config("auto", self.checkpoint)[1] if self.checkpoint
                     else ModelConfig(channels=128, residual_blocks=10))

    def compare(self, config):
        torch.set_num_threads(1)
        torch.manual_seed(44)
        model = TerraMysticaNet(config).eval()
        if self.checkpoint:
            payload = load_checkpoint(self.checkpoint, model)
            self.assertEqual(payload["model_id"], "model-" + model_fingerprint(model))
        weights = b"".join(p.detach().numpy().astype("<f4").tobytes() for p in model.parameters())
        record = json.loads(subprocess.check_output([self.go_fixture], timeout=30))
        for actions in (record["actions"], list(reversed(record["actions"]))):
            encoded = encode_position(record["state"], actions)
            spatial, height, width = encoded.spatial.shape
            count, action = encoded.action_features.shape
            payload = struct.pack("<9I", height, width, spatial, encoded.global_features.size, action,
                                  config.channels, config.residual_blocks, count, len(weights) // 4)
            payload += weights
            for array in (encoded.spatial, encoded.global_features, encoded.action_features):
                payload += array.astype("<f4").tobytes()
            payload += encoded.action_hex_indices.astype("<i4").tobytes()
            result = subprocess.check_output([self.rust_fixture], input=payload, timeout=180)
            with torch.inference_mode():
                logits, values = model(*collate_positions([encoded]).model_inputs())
            expected = torch.cat([values, logits[0]]).numpy()
            np.testing.assert_allclose(np.frombuffer(result, dtype="<f4"), expected, atol=2e-5, rtol=2e-5)
            if not self.checkpoint:
                self.compare_optimizer(config, payload, encoded, count, expected)

    def compare_optimizer(self, config, payload, encoded, count, forward):
        # Keep an independent PyTorch learner and compare every parameter after
        # two steps, including momentum and regularization on the masked kernels.
        torch.manual_seed(44)
        model = TerraMysticaNet(config).eval()
        optimizer = torch.optim.SGD(model.parameters(), lr=0.01, momentum=0.9, weight_decay=0.0005)
        visits = (np.arange(count, dtype="<u4") % 5) + 1
        native = np.frombuffer(subprocess.check_output([self.rust_fixture, "train"],
                                input=payload + visits.tobytes(), timeout=180), dtype="<f4")
        np.testing.assert_allclose(native[:count + 1], forward, atol=2e-5, rtol=2e-5)
        target = torch.from_numpy(visits.astype(np.float32)) / float(visits.sum())
        offset = count + 1
        for _ in range(2):
            optimizer.zero_grad()
            logits, values = model(*collate_positions([encoded]).model_inputs())
            loss = -(torch.log_softmax(logits[0], dim=0) * target).sum() + (values[0] - 1).square()
            loss.backward()
            grad = torch.cat([p.grad.flatten() for p in model.parameters()]).numpy()
            np.testing.assert_allclose(native[offset:offset + grad.size], grad, atol=3e-5, rtol=7e-4)
            offset += grad.size
            optimizer.step()
            weights = torch.cat([p.detach().flatten() for p in model.parameters()]).numpy()
            np.testing.assert_allclose(native[offset:offset + weights.size], weights, atol=3e-6, rtol=2e-5)
            offset += weights.size
        self.assertEqual(offset, native.size)


if __name__ == "__main__":
    RustNetworkParity.go_fixture, RustNetworkParity.rust_fixture = sys.argv[1:3]
    RustNetworkParity.checkpoint = sys.argv[3] if len(sys.argv) > 3 else None
    unittest.main(argv=sys.argv[:1])
