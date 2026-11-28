"""Masked axial hex-CNN with ragged legal-action policy and scalar value heads."""

from __future__ import annotations

from dataclasses import dataclass

import torch
from torch import Tensor, nn
from torch.nn import functional as F

from schema import MANIFEST, SchemaManifest


@dataclass(frozen=True)
class ModelConfig:
    channels: int
    residual_blocks: int


class HexConv2d(nn.Module):
    """A learned center plus the six axial neighbors on the fixed q/r grid."""

    def __init__(self, in_channels: int, out_channels: int, bias: bool = True) -> None:
        super().__init__()
        self.weight = nn.Parameter(torch.empty(out_channels, in_channels, 3, 3))
        self.bias = nn.Parameter(torch.empty(out_channels)) if bias else None
        kernel_mask = torch.zeros(1, 1, 3, 3)
        for row, column in ((1, 1), (1, 2), (0, 2), (0, 1), (1, 0), (2, 0), (2, 1)):
            kernel_mask[0, 0, row, column] = 1
        self.register_buffer("kernel_mask", kernel_mask)
        nn.init.kaiming_normal_(self.weight, nonlinearity="relu")
        if self.bias is not None:
            nn.init.zeros_(self.bias)

    def forward(self, value: Tensor) -> Tensor:
        return F.conv2d(value, self.weight * self.kernel_mask, self.bias, padding=1)


class ResidualHexBlock(nn.Module):
    def __init__(self, channels: int, global_features: int) -> None:
        super().__init__()
        self.conv1 = HexConv2d(channels, channels, bias=False)
        self.norm1 = nn.GroupNorm(8, channels)
        self.conv2 = HexConv2d(channels, channels, bias=False)
        self.norm2 = nn.GroupNorm(8, channels)
        self.film = nn.Linear(global_features, 2 * channels)

    def forward(self, value: Tensor, global_features: Tensor, valid_mask: Tensor) -> Tensor:
        residual = value
        value = F.relu(self.norm1(self.conv1(value * valid_mask)))
        value = self.norm2(self.conv2(value * valid_mask))
        scale, bias = self.film(global_features).chunk(2, dim=-1)
        value = value * (1 + scale[:, :, None, None]) + bias[:, :, None, None]
        return F.relu(value + residual) * valid_mask


class TerraMysticaNet(nn.Module):
    def __init__(self, config: ModelConfig, manifest: SchemaManifest = MANIFEST) -> None:
        super().__init__()
        self.config = config
        self.manifest = manifest
        channels = config.channels
        self.stem = HexConv2d(manifest.spatial_features, channels, bias=False)
        self.stem_norm = nn.GroupNorm(8, channels)
        self.global_broadcast = nn.Linear(manifest.global_features, channels)
        self.blocks = nn.ModuleList(
            ResidualHexBlock(channels, manifest.global_features) for _ in range(config.residual_blocks)
        )
        self.action_global = nn.Sequential(
            nn.Linear(manifest.global_features, channels), nn.ReLU(),
        )
        policy_input = manifest.action_features + 4 * channels
        self.policy = nn.Sequential(
            nn.Linear(policy_input, channels), nn.ReLU(), nn.Linear(channels, 1),
        )
        self.value = nn.Sequential(
            nn.Linear(channels + manifest.global_features, channels),
            nn.ReLU(),
            nn.Linear(channels, 1),
            nn.Tanh(),
        )

    def trunk(self, spatial: Tensor, global_features: Tensor) -> tuple[Tensor, Tensor]:
        valid_mask = spatial[:, :1]
        value = spatial * valid_mask
        value = self.stem_norm(self.stem(value))
        value = F.relu(value + self.global_broadcast(global_features)[:, :, None, None]) * valid_mask
        for block in self.blocks:
            value = block(value, global_features, valid_mask)
        return value, valid_mask

    def forward(
        self,
        spatial: Tensor,
        global_features: Tensor,
        action_features: Tensor,
        action_hex_indices: Tensor,
        action_mask: Tensor,
    ) -> tuple[Tensor, Tensor]:
        trunk, valid_mask = self.trunk(spatial, global_features)
        batch, channels, height, width = trunk.shape
        masked_sum = (trunk * valid_mask).sum(dim=(2, 3))
        valid_count = valid_mask.sum(dim=(2, 3)).clamp_min(1)
        pooled = masked_sum / valid_count
        flat = trunk.reshape(batch, channels, height * width).transpose(1, 2)
        gathered: list[Tensor] = []
        for reference in range(2):
            indices = action_hex_indices[:, :, reference]
            safe_indices = indices.clamp_min(0)
            cells = torch.gather(flat, 1, safe_indices[:, :, None].expand(-1, -1, channels))
            gathered.append(cells * (indices >= 0)[:, :, None])
        global_action = self.action_global(global_features)[:, None, :].expand(-1, action_features.shape[1], -1)
        board_action = pooled[:, None, :].expand(-1, action_features.shape[1], -1)
        policy_input = torch.cat((action_features, gathered[0], gathered[1], global_action, board_action), dim=-1)
        logits = self.policy(policy_input).squeeze(-1)
        logits = logits.masked_fill(~action_mask, torch.finfo(logits.dtype).min)

        value = self.value(torch.cat((pooled, global_features), dim=-1)).squeeze(-1)
        return logits, value
