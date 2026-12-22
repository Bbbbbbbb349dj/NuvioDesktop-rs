"""Canonical generated fixture + reviewed stored mode; actual Windows execution remains mocked."""
from pathlib import Path
import copy
import json
import shutil
import tempfile
import unittest
from unittest.mock import patch
import portable_fixture_pack as pack
import stored_codec_fixture as stored
import portable_pipeline as p
import test_provider_assembly as pa

class StoredTests(unittest.TestCase):
    def test_exact_canonical_pair(self):
        with tempfile.TemporaryDirectory() as d:
            work=Path(d).resolve();raw,rawsha,mp4,mp4sha=pack.verified_fixture_pair(work)
            self.assertEqual((raw.stat().st_size,mp4.stat().st_size),(15560872,61389))
            self.assertEqual((p.a.sha(raw),p.a.sha(mp4)),(rawsha,mp4sha));self.assertEqual({f.name for f in work.iterdir()},{raw.name,mp4.name})
            with self.assertRaises(ValueError):pack.verified_fixture_pair(work)
    def test_receipt_rejects_missing_or_invalid_evidence(self):
        asset,receipt,_=pack.canonical_inputs();data=json.loads(receipt.read_text())
        for mutate in [lambda r:r.update(independent_encodes=1),lambda r:r.update(source_avi_sha256='0'*64),
              lambda r:r['encoded_reports'][0].update(bytes=1),lambda r:r['encoded_reports'][0]['decoded_frames'].pop(),
              lambda r:r['encoded_reports'][0]['decoded_stereo_pcm'][0].update(rms_left_right=[0,0]),
              lambda r:r['encoded_reports'][0]['decoded_frames'][0].update(average_left_right_rgb=[[0,0,252],[250,0,0]]),
              lambda r:r['encoded_reports'][0]['decoded_stereo_pcm'][0].update(pcm_s16le_sha256='bad')]:
            with self.subTest(mutate=mutate):
                modified=copy.deepcopy(data);mutate(modified);modified['encoded_reports'][1]=copy.deepcopy(modified['encoded_reports'][0])
                with self.assertRaises(ValueError):stored.validated_receipt(modified,pack.MP4_SHA,pack.MP4_BYTES,pack.PINS)
    def setup_case(self,is_static):
        assembly=pa.Assembly();case=assembly.setup_case(is_static);self.addCleanup(assembly.doCleanups)
        asset,receipt,_=pack.canonical_inputs();fixtures=case.dirs/'fixtures';fixtures.mkdir()
        for path in (asset,receipt,Path(pack.__file__),Path(stored.__file__)):
            shutil.copyfile(path,fixtures/path.name if path in (asset,receipt) else case.dirs/path.name)
        case.media=asset.read_bytes();case.args.compressed_fixture_mode=stored.MODE
        case.args.codec_tool_prefix=None;case.args.codec_provenance_dir=None
        case.review.pop('test_codec_tools');case.review.update(compressed_fixture_mode=stored.MODE,compressed_fixture_sha256=pack.MP4_SHA,
            stored_fixture={'mode':stored.MODE,'asset_sha256':pack.MP4_SHA,'receipt_sha256':pack.RECEIPT_SHA,'pack_sha256':p.a.sha(case.dirs/'portable_fixture_pack.py'),
                **pack.PINS,'source_avi_sha256':pack.RAW_SHA,**{k:True for k in ('project_owned_generated_media_reviewed','no_external_or_user_media_reviewed',
                    'actual_linux_double_encode_evidence_reviewed','recipe_and_raw_source_reviewed','test_only_not_redistributed','rights_reviewed')}})
        case.args.review.write_text(json.dumps(case.review));case.args.review_sha256=p.a.sha(case.args.review)
        return assembly,case
    def run_case(self,assembly,case,mutate=None):
        with (patch.object(pack,'__file__',str(case.dirs/'portable_fixture_pack.py')),
              patch.object(stored,'__file__',str(case.dirs/'stored_codec_fixture.py')),
              patch.object(p,'verified_codec_tools',side_effect=AssertionError('stored mode touched Windows tools')),
              patch.object(p,'verified_compressed_pair',side_effect=AssertionError('stored mode tried to encode on Windows'))):
            return assembly.run_case(case,mutate)
    def test_stored_mode_real_shared_zip_replay_both_providers(self):
        for static in (False,True):
            with self.subTest(static=static):
                assembly,case=self.setup_case(static);self.assertEqual(self.run_case(assembly,case),0)
                import zipfile
                with zipfile.ZipFile(case.args.output/'NuvioGPUI-Windows-x64-core-only.zip') as archive:
                    report=json.loads(archive.read('SOURCE-AND-RUNTIME-MANIFEST.json'))
                    self.assertEqual(report['compressed_fixture_mode'],stored.MODE)
                    self.assertEqual(report['compressed_fixture_encode_platform'],'reviewed Linux');self.assertEqual(report['compressed_fixture_windows_rehydrations'],2)
                    self.assertEqual(report['synthetic_compressed_mp4_sha256'],pack.MP4_SHA)
                    self.assertNotIn(stored.ASSET,archive.namelist());self.assertNotIn(stored.RECEIPT,archive.namelist())
    def test_review_asset_or_receipt_drift_reject_before_or_after_native_gate(self):
        for change in ('review','asset','receipt','post-asset','post-receipt','mode'):
            with self.subTest(change=change):
                assembly,case=self.setup_case(True)
                def drift(c,target):
                    with (c.dirs/'fixtures'/target).open('ab') as out:out.write(b'drift')
                mutate=None
                if change=='review':case.review['stored_fixture']['actual_linux_double_encode_evidence_reviewed']=False
                if change=='mode':case.review['compressed_fixture_mode']='windows-tools'
                if change in ('asset','receipt'):drift(case,stored.ASSET if change=='asset' else stored.RECEIPT)
                if change in ('post-asset','post-receipt'):mutate=lambda c:drift(c,stored.ASSET if change=='post-asset' else stored.RECEIPT)
                case.args.review.write_text(json.dumps(case.review));case.args.review_sha256=p.a.sha(case.args.review)
                with self.assertRaises(ValueError):self.run_case(assembly,case,mutate)
                self.assertFalse(case.args.output.exists())

if __name__=='__main__':unittest.main()
