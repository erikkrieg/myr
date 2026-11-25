import tempfile
import unittest
from pathlib import Path

import pyte
from PIL import Image
from test_support.capture import render_png
from test_support.terminal import Screen


class CaptureTests(unittest.TestCase):
    def test_box_and_block_glyphs_join_across_cells(self):
        screen = Screen(4, 3)
        pyte.Stream(screen).feed('┌──┐\r\n│██│\r\n└──┘')
        with tempfile.TemporaryDirectory() as directory:
            for scale in (1, 3):
                path = Path(directory) / f'{scale}.png'
                render_png(screen, path, scale=scale)
                with Image.open(path) as image:
                    self.assertEqual(image.size, (60 * scale, 86 * scale))
                    foreground = (222, 220, 228)
                    for x in range(15 * scale, 45 * scale):
                        self.assertEqual(image.getpixel((x, 21 * scale)), foreground)
                    for y in range(21 * scale, 65 * scale):
                        self.assertEqual(image.getpixel((15 * scale, y)), foreground)
                    for x in range(20 * scale, 40 * scale):
                        self.assertEqual(image.getpixel((x, 43 * scale)), foreground)

    def test_ansi_yellow_is_preserved(self):
        screen = Screen(1, 1)
        pyte.Stream(screen).feed('\x1b[33m█')
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'yellow.png'
            render_png(screen, path)
            with Image.open(path) as image:
                self.assertEqual(image.getpixel((15, 21)), (222, 219, 112))
