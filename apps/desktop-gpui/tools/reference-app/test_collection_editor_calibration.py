"""Numerical editor geometry tests; synthetic corruptions are never emitted as evidence."""
import importlib.util
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

TOOL=Path(__file__).with_name("compare-collection-editor.py")
spec=importlib.util.spec_from_file_location("editor_gate",TOOL)
gate=importlib.util.module_from_spec(spec)
spec.loader.exec_module(gate)
ROOT=Path(os.environ.get("COLLECTION_EDITOR_RELEASE",Path(__file__).resolve().parents[4]/"docs/gpui/native-collection-editor/release"))


class CollectionEditorCalibration(unittest.TestCase):
    def load(self,case):
        size=(1024,860 if "tall" in case else 576)
        image,digest=gate.open_source(ROOT/f"collection-edit-{case}.png",size)
        self.assertEqual(digest,gate.PINNED[case])
        return image

    def test_exact_pinned_original_geometry_all_44_boxes(self):
        count=0
        for state in gate.PINNED:
            p=self.load(state)
            r=gate.measure(p,p,state)
            self.assertFalse(r["failures"])
            count+=len(r["anchors"])
        self.assertEqual(count,44)

    def test_moved_actual_heading_and_missing_layout_chip_fail_independently(self):
        image=self.load("root")
        moved=image.copy()
        title=moved.crop((70,10,360,54))
        moved.paste((13,13,13),(70,10,364,54))
        moved.paste(title,(74,10))
        result=gate.measure(image,moved,"root")
        self.assertEqual(result["anchors"]["header-title"]["edge_delta_px"],[4,0,4,0])
        self.assertTrue(any(f.startswith("header-title:") for f in result["failures"]))
        missing=image.copy()
        missing.paste((26,26,26),(31,353,121,398))
        result=gate.measure(image,missing,"root")
        self.assertIn("selected-layout-chip: missing or unreadable native anchor",result["failures"])

    def test_substituted_original_rejected_even_when_boxes_are_exact(self):
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            shutil.copyfile(ROOT/"collection-edit-root.png",folder/"native-collection-edit-root.png")
            result=subprocess.run([sys.executable,str(TOOL),str(ROOT),work,"--state","root"],
                    capture_output=True,text=True,timeout=10)
            self.assertNotEqual(result.returncode,0)
            self.assertIn("cannot substitute",result.stderr)

if __name__=="__main__":
    unittest.main()
