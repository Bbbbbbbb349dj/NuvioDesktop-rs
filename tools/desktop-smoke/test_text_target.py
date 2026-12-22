import importlib.util
import pathlib
import unittest

spec = importlib.util.spec_from_file_location('selector',pathlib.Path(__file__).with_name('text-target.py'))
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)

def row(text, x, y, line=1, conf=95, w=35, h=20):
    return dict(level='5', text=text, conf=str(conf),left=str(x),top=str(y),width=str(w),height=str(h),
                page_num='1',block_num='1',par_num='1',line_num=str(line))

class Selector(unittest.TestCase):
    def test_phrase_not_exact_line(self):
        rows=[row('Home',55,100),row('other',95,100)]
        self.assertEqual(m.find(rows,m.words('Home'),True,400,960),[])
        self.assertEqual(m.find(rows,m.words('Home'),False,400,960),[(72,110)])
    def test_paired_sidebar_unique(self):
        rows=[row('Home',55,100),row('Other',100,100),row('Settings',55,600,2,w=70)]
        self.assertEqual(m.nav_points(rows,400,960),{'Home':(72,110),'Settings':(90,610)})
    def test_ambiguous_rejected(self):
        rows=[row('Home',55,100),row('Settings',55,600,2),row('Home',55,340,3)]
        with self.assertRaises(ValueError): m.nav_points(rows,400,960)
    def test_missing_other_label_rejected(self):
        self.assertIsNone(m.nav_points([row('Home',55,100)],400,960))
    def test_horizontal_alignment_required(self):
        self.assertIsNone(m.nav_points([row('Home',55,100),row('Settings',250,600,2)],400,960))
    def test_vertical_separation_required(self):
        self.assertIsNone(m.nav_points([row('Home',55,100),row('Settings',70,110,2)],400,960))
    def test_unreliable_and_outside_crop(self):
        rows=[row('Home',395,100),row('Home',55,100,2,conf=12),row('Home',-5,52,3)]
        self.assertEqual(m.find(rows,m.words('Home'),False,400,960),[])
    def test_body_multiword_phrase(self):
        rows=[row('Add',550,400),row('an',590,400,w=20),row('addon',620,400,w=45),row('!',670,400)]
        self.assertEqual(m.find(rows,m.words('Add an addon'),False,1600,960),[(607,410)])

class SettingsRoute(unittest.TestCase):
    def test_confirmed_981_client(self):
        # Actual observed center at (96,575), independent of Home OCR.
        rows=[row('Settings',64,565,w=64,h=20)]
        self.assertEqual(m.settings_row(rows,192,981),(96,575))
    def test_other_view_height(self):
        self.assertEqual(m.settings_row([row('Settings',64,474,w=64,h=20)],192,800),(96,484))
    def test_settings_word_outside_expected_row(self):
        with self.assertRaises(ValueError):
            m.settings_row([row('Settings',64,70,w=64)],192,981)
    def test_duplicate_rejected_even_with_correct_expected_row(self):
        with self.assertRaises(ValueError):
            m.settings_row([row('Settings',64,565,w=64),row('Settings',64,300,2,w=64)],192,981)
    def test_outside_crop(self):
        self.assertIsNone(m.settings_row([row('Settings',596,60,w=64)],192,981))
    def test_wrong_crop_rejected(self):
        with self.assertRaises(ValueError):
            m.settings_row([row('Settings',64,565,w=64)],400,981)
    def test_incomplete_or_generic_text_not_target(self):
        self.assertIsNone(m.settings_row([row('Setting',64,565,w=64)],192,981))
    def test_weak_confidence_not_target(self):
        self.assertIsNone(m.settings_row([row('Settings',64,565,conf=12,w=64)],192,981))
    def test_diagnostics_only_no_targeting_expansion(self):
        self.assertIn('Something went wrong',m.DIAGNOSTIC_LABELS)
        self.assertNotIn('Something went wrong',m.LABELS)

if __name__ == '__main__':
    unittest.main()
