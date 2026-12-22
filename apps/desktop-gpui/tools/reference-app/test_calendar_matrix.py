"""Bounded regression tests for the pinned Calendar comparison tool."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

from PIL import Image

TOOL = Path(__file__).with_name("compare-calendar.py")
DOCS = Path(__file__).resolve().parents[4] / "docs" / "gpui" / "native-calendar-reference"
RELEASE = DOCS / "release"
NATIVE = DOCS / "verified-native"
BACK = (24, 18, 57, 51)


def compare(output):
    return subprocess.run(
        [sys.executable, str(TOOL), str(RELEASE), str(output)],
        capture_output=True,
        text=True,
        check=False,
        timeout=15,
    )


class CalendarMatrix(unittest.TestCase):
    def test_exact_verified_native_passes_with_all_37_edges(self):
        run = compare(NATIVE)
        self.assertEqual(run.returncode, 0, run.stderr)
        measurements = json.loads(run.stdout)
        self.assertEqual(sum(len(s["anchors"]) for s in measurements.values()), 37)
        for state in measurements.values():
            self.assertFalse(state["failures"])
            for anchor in state["anchors"].values():
                self.assertLessEqual(max(map(abs, anchor["edge_delta_px"])), 2)
                self.assertIn("region_rgb_gt16_fraction", anchor)

    def test_missing_ink_and_real_four_pixel_edit_are_rejected(self):
        for request in ("remove", "move"):
            with self.subTest(request=request), tempfile.TemporaryDirectory() as work:
                output = Path(work)
                for source in NATIVE.glob("native-calendar-*.png"):
                    shutil.copyfile(source, output / source.name)
                path = output / "native-calendar-month.png"
                # Synthetic corruption of a disposable test copy, not comparison evidence.
                with Image.open(path) as raw:
                    image = raw.convert("RGB")
                glyph = image.crop(BACK)
                image.paste((13, 13, 13), BACK)
                if request == "move":
                    image.paste(glyph.crop((0, 0, 29, glyph.height)), (BACK[0] + 4, BACK[1]))
                image.save(path)
                run = compare(output)
                self.assertNotEqual(run.returncode, 0)
                state = json.loads(run.stdout)["calendar-month"]
                self.assertTrue(any(f.startswith("back:") for f in state["failures"]))
                if request == "remove":
                    self.assertIsNone(state["anchors"]["back"]["native"])
                else:
                    self.assertGreater(max(map(abs, state["anchors"]["back"]["edge_delta_px"])), 2)


if __name__ == "__main__":
    unittest.main()
