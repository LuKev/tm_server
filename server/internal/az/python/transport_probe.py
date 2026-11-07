"""Bounded checkpoint-to-actor parity audit; no training or weight publication."""

import argparse
import hashlib
import json
from pathlib import Path
import random
import subprocess
import sys

import numpy as np
import torch

from batching import collate_positions
from learner import _read_trajectory, load_replay, select_replay_paths
from model import TerraMysticaNet, load_checkpoint, model_fingerprint, resolve_device, resolve_model_config
from policy_fit_probe import write_exclusive
from schema import encode_position


TOLERANCES = {"cpu": 2e-5, "mps": 2e-4}


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def select_positions(paths, seed=1107):
    """Uniform shards, then uniform decisions; never filter for interesting actions."""
    if len(paths) < 4:
        raise ValueError("four distinct shards required")
    rng = random.Random(seed)
    selected = []
    for path in rng.sample(sorted(map(Path, paths)), 4):
        trajectory = _read_trajectory(path)
        if len(trajectory["steps"]) < 4:
            raise ValueError("selected shard has fewer than four decisions")
        selected.append((path, rng.sample(range(len(trajectory["steps"])), 4)))
    return selected


def identity(step, ply):
    return {"ply": ply, "state_hash": step["state_hash"],
            "decision_owner": "p" + str(step["decision_seat"]),
            "action_keys": [json.dumps(action, separators=(",", ":"), ensure_ascii=False)
                            for action in step["actions"]]}


def compare_rows(expected, actual, device):
    if len(expected) != len(actual) or not expected:
        raise ValueError("position count mismatch or empty comparison")
    maximum = 0.
    tolerance = TOLERANCES[device]
    for reference, observed in zip(expected, actual):
        for field in ("ply", "state_hash", "decision_owner", "action_keys"):
            if reference[field] != observed[field]:
                raise ValueError("transport identity mismatch: " + field)
        for field in ("policy_logits", "value"):
            left, right = np.asarray(reference[field]), np.asarray(observed[field])
            if left.shape != right.shape or not np.isfinite(left).all() or not np.isfinite(right).all():
                raise ValueError("shape/nonfinite mismatch: " + field)
            if field == "policy_logits" and left.shape != (len(reference["action_keys"]),):
                raise ValueError("logit/action cardinality mismatch")
            if not np.allclose(left, right, atol=tolerance, rtol=tolerance):
                raise ValueError(f"numerical parity failure ({device}, {field}): max_abs={np.max(np.abs(left-right))}")
            maximum = max(maximum, float(np.max(np.abs(left - right))))
    return {"positions": len(expected), "max_absolute_error": maximum,
            "atol": tolerance, "rtol": tolerance}


def forward(model, steps, plies, device, reverse=False):
    encoded = [encode_position(step["state"], list(reversed(step["actions"])) if reverse else step["actions"])
               for step in steps]
    batch = collate_positions(encoded, device)
    with torch.inference_mode():
        logits, values = model(*batch.model_inputs())
    rows = []
    for index, (step, ply) in enumerate(zip(steps, plies)):
        policy = logits[index, :len(step["actions"])].cpu().tolist()
        rows.append({**identity(step, ply), "policy_logits": policy[::-1] if reverse else policy,
                     "value": float(values[index].cpu())})
    return rows


def direct_views(model, steps, plies, device):
    return {"singles": [forward(model, [step], [ply], device)[0] for step, ply in zip(steps, plies)],
            "batch": forward(model, steps, plies, device),
            "reversed_actions": forward(model, steps, plies, device, reverse=True),
            "repeated_state": forward(model, steps + steps[:1], plies + plies[:1], device)}


def checkpoint_reference(latest):
    latest = Path(latest).resolve()
    metadata = json.loads(latest.read_text())
    checkpoint = (latest.parent / metadata["path"]).resolve()
    if sha(checkpoint) != metadata["checkpoint_sha256"]:
        raise ValueError("latest/checkpoint hash mismatch")
    return checkpoint, metadata


def run(args):
    output = Path(args.output).resolve()
    output.mkdir(parents=True, exist_ok=False)
    report = {"status": "failed", "comparisons": [], "actor_commands": [],
              "failure_policy": "fail fast; a failure report has incomplete comparison coverage"}
    try:
        torch.set_num_threads(1)
        paths = select_replay_paths([args.input], 100000)
        replay = load_replay(paths, expected_engine_commit=args.engine_commit)
        selected = select_positions(paths)
        checkpoint, metadata = checkpoint_reference(args.checkpoint_latest)
        config_name, config = resolve_model_config("auto", checkpoint)
        source_paths = [Path(__file__).with_name(name) for name in
                        ("transport_probe.py", "policy_fit_probe.py", "learner.py", "model.py", "schema.py", "batching.py", "inference.py")]
        # Include executable bytes; parent pins their transitive build inputs before launch.
        source_paths += [Path(args.probe_executable).resolve(), Path(args.inference_executable).resolve()]
        guarded = {str(path): sha(path) for path in source_paths + paths +
                   [checkpoint, Path(args.checkpoint_latest).resolve()]}
        manifest = {"purpose": "parity only; no weights or training data published", "seed": 1107,
                    "sampling": "four uniform shards then four uniform decisions per shard",
                    "replay_engine_commit": args.engine_commit, "diagnostic_commit": args.diagnostic_commit,
                    "checkpoint": metadata, "model_config": config_name,
                    "replay_identity": replay.identity(), "file_sha256": guarded,
                    "tolerances": TOLERANCES, "torch_version": str(torch.__version__),
                    "selected": [{"path": str(path), "plies": plies,
                                  "identities": [identity(_read_trajectory(path)["steps"][ply], ply) for ply in plies]}
                                 for path, plies in selected]}
        write_exclusive(output / "manifest.json", manifest)
        models = {}
        fingerprints = []
        for device in dict.fromkeys(("cpu", args.device)):
            model = TerraMysticaNet(config)
            payload = load_checkpoint(checkpoint, model)
            fingerprint = "model-" + model_fingerprint(model)
            if fingerprint != metadata["model_id"] or payload.get("model_id") != fingerprint:
                raise ValueError("checkpoint/model fingerprint mismatch")
            fingerprints.append(fingerprint)
            model.to(resolve_device(device)).eval()
            models[device] = model
        # Independent second load verifies the saved checkpoint, without re-saving it.
        reloaded = TerraMysticaNet(config).eval()
        load_checkpoint(checkpoint, reloaded)
        if "model-" + model_fingerprint(reloaded) != metadata["model_id"]:
            raise ValueError("reload fingerprint mismatch")
        report["model_fingerprints"] = fingerprints
        report["direct"] = []
        for index, (path, plies) in enumerate(selected):
            trajectory = _read_trajectory(path)
            steps = [trajectory["steps"][ply] for ply in plies]
            reference = direct_views(models["cpu"], steps, plies, "cpu")
            reload_rows = forward(reloaded, steps, plies, "cpu")
            report["comparisons"].append({"name": f"shard{index}/reload", **compare_rows(reference["batch"], reload_rows, "cpu")})
            for device, model in models.items():
                views = reference if device == "cpu" else direct_views(model, steps, plies, device)
                report["direct"].append({"shard": str(path), "device": device, "views": views})
                actor_path = output / f"actor-{index}-{device}.json"
                command = [args.probe_executable, "--transport-only", "--trajectory", str(path),
                           "--plies", ",".join(map(str, plies)), "--checkpoint", str(checkpoint),
                           "--inference", args.inference_executable, "--device", device,
                           "--engine-commit", args.diagnostic_commit, "--output", str(actor_path)]
                report["actor_commands"].append(command)
                process = subprocess.run(command, capture_output=True, text=True, timeout=600)
                if process.returncode:
                    raise RuntimeError(f"actor failed ({process.returncode}): {process.stderr[-4000:]}")
                actor = json.loads(actor_path.read_text())
                if actor["engine_commit"] != args.diagnostic_commit or actor["trajectory_sha256"] != sha(path) or actor["trajectory_manifest"] != trajectory["manifest"]:
                    raise ValueError("actor diagnostic/replay provenance mismatch")
                if actor["checkpoint"]["model_id"] != metadata["model_id"] or actor["checkpoint"]["checkpoint_sha256"] != metadata["checkpoint_sha256"]:
                    raise ValueError("actor checkpoint identity mismatch")
                if actor["checkpoint"]["device"] != device:
                    raise ValueError("actor device mismatch")
                if set(actor["transport"]) != set(views):
                    raise ValueError("actor comparison modes mismatch")
                for mode, rows in views.items():
                    expected = reference["singles"] + reference["singles"][:1] if mode == "repeated_state" else reference["singles"]
                    for route, observed in (("direct", rows), ("actor", actor["transport"][mode])):
                        report["comparisons"].append({"name": f"shard{index}/{device}/{mode}/{route}",
                                                      **compare_rows(expected, observed, device)})
        if any(sha(path) != digest for path, digest in guarded.items()):
            raise ValueError("source, replay or checkpoint changed during diagnostic")
        report["status"] = "passed"
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    write_exclusive(output / "report.json", report)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("input", "checkpoint-latest", "engine-commit", "diagnostic-commit", "probe-executable", "inference-executable", "output"):
        parser.add_argument("--" + argument, required=True)
    parser.add_argument("--device", choices=("cpu", "mps"), default="mps")
    report = run(parser.parse_args())
    print(json.dumps({"status": report["status"], "error": report.get("error")}))
    sys.exit(0 if report["status"] == "passed" else 1)


if __name__ == "__main__":
    main()
