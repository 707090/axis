#!/usr/bin/env python3
"""
Step 1: Color Quantization Pass on Axis & Allies 1942 Board Map

This script reads `client/src/assets/aa_1942_board.jpg` without modifying it
and applies color quantization directly as the first step. Output is saved to
`tmp_processing/step1_color_quantized.png` for review.
"""

from pathlib import Path
import cv2
import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
INPUT_PATH = ROOT / "client/src/assets/aa_1942_board.jpg"
TMP_DIR = ROOT / "tmp_processing"


def run_step1_color_quantization(colors: int = 16):
    TMP_DIR.mkdir(parents=True, exist_ok=True)
    print(f"Reading original image: {INPUT_PATH}")
    img_pil = Image.open(INPUT_PATH).convert("RGB")

    # Save original copy for comparison if missing
    stage0_path = TMP_DIR / "step0_original.jpg"
    if not stage0_path.exists():
        img_pil.save(stage0_path)

    # Apply Median Cut Color Quantization without dithering to create solid flat regions
    quantized_pil = img_pil.quantize(
        colors=colors, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE
    ).convert("RGB")

    out_path = TMP_DIR / "step1_color_quantized.png"
    quantized_pil.save(out_path)
    print(f"[Step 1 Complete] Color quantized ({colors} colors, no dither): {out_path}")
    return out_path


if __name__ == "__main__":
    run_step1_color_quantization(colors=16)
