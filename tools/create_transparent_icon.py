# /// script
# dependencies = ["pillow>=11.0"]
# requires-python = ">=3.11"
# ///

import argparse
import math
from collections import deque
from pathlib import Path

from PIL import Image


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser()
    parser.add_argument("--input", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    return parser.parse_args()


def color_distance(red: int, green: int, blue: int, key: tuple[int, int, int]) -> int:
    return math.isqrt(
        (red - key[0]) ** 2 + (green - key[1]) ** 2 + (blue - key[2]) ** 2
    )


def remove_connected_background(source: Image.Image) -> Image.Image:
    image: Image.Image = source.convert("RGBA")
    width, height = image.size
    pixels = image.load()
    corner_colors: list[tuple[int, int, int, int]] = [
        pixels[0, 0],
        pixels[width - 1, 0],
        pixels[0, height - 1],
        pixels[width - 1, height - 1],
    ]
    key: tuple[int, int, int] = tuple(
        sum(color[channel] for color in corner_colors) // len(corner_colors)
        for channel in range(3)
    )  # type: ignore[assignment]

    transparent_distance = 4
    connected_distance = 180
    visited = bytearray(width * height)
    pending: deque[tuple[int, int]] = deque()

    def enqueue_if_background(x: int, y: int) -> None:
        offset = y * width + x
        if visited[offset]:
            return
        red, green, blue, _ = pixels[x, y]
        if color_distance(red, green, blue, key) > connected_distance:
            return
        visited[offset] = 1
        pending.append((x, y))

    for x in range(width):
        enqueue_if_background(x, 0)
        enqueue_if_background(x, height - 1)
    for y in range(height):
        enqueue_if_background(0, y)
        enqueue_if_background(width - 1, y)

    while pending:
        x, y = pending.popleft()
        red, green, blue, _ = pixels[x, y]
        distance = color_distance(red, green, blue, key)
        alpha = max(
            0,
            min(
                255,
                round(
                    (distance - transparent_distance)
                    * 255
                    / (connected_distance - transparent_distance)
                ),
            ),
        )
        pixels[x, y] = (red, green, blue, alpha)

        if x > 0:
            enqueue_if_background(x - 1, y)
        if x + 1 < width:
            enqueue_if_background(x + 1, y)
        if y > 0:
            enqueue_if_background(x, y - 1)
        if y + 1 < height:
            enqueue_if_background(x, y + 1)

    return image


def main() -> None:
    args = parse_args()
    output: Image.Image = remove_connected_background(Image.open(args.input))
    args.output.parent.mkdir(parents=True, exist_ok=True)
    output.save(args.output)


if __name__ == "__main__":
    main()
