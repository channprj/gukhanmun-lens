"""Makes crates/lens-ocr/coreml/ from the published weights. Needs Xcode and, from PyPI:

    coremltools==9.0 torch==2.7.0 torchvision==0.22.0 transformers==5.27.1

    python3 experiments/coreml.py
"""
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import coremltools as ct
import numpy as np
import torch
from transformers import AutoModelForObjectDetection, AutoModelForTextRecognition

OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent.parent / "crates/lens-ocr/coreml"
FIND = ("PaddlePaddle/PP-OCRv6_tiny_det_safetensors", "07595f982703daf0d4e120a12a01da8073542f3a")
READ = ("atonlee/Qota-OCR", "b3e644a61b307b55d82839016576cbee03670d58")
# The sizes in crates/lens-ocr/src/coreml.rs. One size each: a model for several holds hundreds of MiB.
STRIP = (1, 3, 512, 1536)
LINE = (1, 3, 48, 960)


class Find(torch.nn.Module):
    """How likely each pixel is text."""

    def __init__(self):
        super().__init__()
        self.model = AutoModelForObjectDetection.from_pretrained(FIND[0], revision=FIND[1]).eval()

    def forward(self, x):
        return self.model(pixel_values=x).last_hidden_state


class Read(torch.nn.Module):
    """The best character of each position, as its score, its row and its column in a grid of `COLUMNS`, for each half of
    the characters.

    The usual argmax of 30,246 scores runs on the CPU, takes as long as all the rest and holds 130 MiB. The Neural Engine
    takes at most 16,384 numbers on a side, and its half precision is exact for whole numbers up to 2,048.
    """

    COLUMNS = 128

    def __init__(self):
        super().__init__()
        self.model = AutoModelForTextRecognition.from_pretrained(READ[0], revision=READ[1]).eval()
        scores = self.model.head.head
        self.halves = torch.nn.ModuleList()
        for half, (weight, bias) in enumerate(zip(scores.weight.chunk(2), scores.bias.chunk(2))):
            layer = torch.nn.Conv2d(weight.shape[1], weight.shape[0], 1)
            layer.weight.data, layer.bias.data = weight.data[:, :, None, None].clone(), bias.data.clone()
            self.halves.append(layer)
            index = torch.arange(weight.shape[0])[None, :, None, None]
            self.register_buffer(f"row{half}", (index // self.COLUMNS + 1).float())
            self.register_buffer(f"column{half}", (index % self.COLUMNS).float())

    def forward(self, x):
        features = self.model.head.encoder(self.model.model(x).last_hidden_state).last_hidden_state
        features = features.transpose(1, 2).unsqueeze(2)
        out = []
        for half, layer in enumerate(self.halves):
            scores = layer(features)
            rows, columns = getattr(self, f"row{half}"), getattr(self, f"column{half}")
            best = scores.amax(1, True)
            is_best = (scores >= best).float()
            row = (is_best * rows).amax(1, True)
            column = (is_best * (rows >= row).float() * columns).amax(1, True)
            out += [best, row - 1, column]
        return torch.cat(out, 1).squeeze(2)


def convert(name, model, shape):
    example = torch.rand(shape) * 2 - 1
    with torch.no_grad():
        traced = torch.jit.trace(model, example, strict=False)
    package = ct.convert(
        traced,
        inputs=[ct.TensorType(name="x", shape=shape, dtype=np.float32)],
        outputs=[ct.TensorType(name="y", dtype=np.float32)],
        minimum_deployment_target=ct.target.macOS14,
        compute_precision=ct.precision.FLOAT16,
        compute_units=ct.ComputeUnit.CPU_ONLY,
    )
    # It holds the date of the run, which would change the files when the weights stay the same.
    package.user_defined_metadata.clear()
    with tempfile.TemporaryDirectory() as folder:
        package.save(f"{folder}/{name}.mlpackage")
        shutil.rmtree(OUT / f"{name}.mlmodelc", ignore_errors=True)
        subprocess.run(["xcrun", "coremlcompiler", "compile", f"{folder}/{name}.mlpackage", OUT], check=True)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    convert("find", Find(), STRIP)
    convert("read", Read(), LINE)
