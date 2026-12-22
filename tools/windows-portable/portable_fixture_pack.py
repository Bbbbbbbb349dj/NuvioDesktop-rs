"""Fixed canonical test fixture pair; no arbitrary input media or release approval.

This small API verifies generated source and pre-reviewed project-owned MP4
identity; it never downloads, executes codecs on Windows, or grants approval.
The portable packaging caller must separately verify explicit operator review.
"""
from pathlib import Path
import shutil
import sys
import audit as a
import codec_fixture as codec
import prepare_runtime as replay
import static_provider as static
import stored_codec_fixture as stored

RAW_SHA='e6c8aabaaed5e044185adf9013e5876b65c063a5da6bd2a8472c0f6a4138701e'
RAW_BYTES=15560872
MP4_SHA='1a79e03151b414a57f6b4a3c2074849752d4a055f5ce0df638c8b20c622f6c41'
MP4_BYTES=61389
RECEIPT_SHA='fa17a373839100e40f8d0b8997d4f401dbdc1ed116b9781cedb2460b7f72946e'
PINS={'recipe_sha256':'f90fbf0e59b338437e8fc01c1904268a92feba08e4f07d2e80fd729fa24c31a6',
      'raw_generator_sha256':'360cdc55d2b362d4f782c4470a88f947663a4a32e29f5575044f57718d20de57',
      'codec_validator_sha256':'dc6fb5b81af95e714a822a01e12df271cdbd810cf36ebb94c531e5c21f69ce7d',
      'encoder_sha256':'51ed6e2755d9e0a99607670e0783784be02bde417c933e7fc41ec5693b450983',
      'verifier_sha256':'026397cbb06826b42acfaf121526b77b4b08645ef4dd394a43ac0d0b8233f5b1'}


def canonical_inputs():
    root=a.file(Path(__file__)).parent
    asset=a.file(root/'fixtures'/stored.ASSET);receipt=a.file(root/'fixtures'/stored.RECEIPT)
    a.require(a.sha(asset)==MP4_SHA and asset.stat().st_size==MP4_BYTES and a.sha(receipt)==RECEIPT_SHA,'canonical-fixture-pin-drift')
    for key,path,name in [('recipe_sha256',stored.__file__,'stored_codec_fixture.py'),('raw_generator_sha256',replay.__file__,'prepare_runtime.py'),
                          ('codec_validator_sha256',codec.__file__,'codec_fixture.py')]:
        a.require(a.file(Path(path))==root/name and a.sha(Path(path))==PINS[key],'canonical-fixture-recipe-drift')
    data=static.read_json(receipt);a.require(data['source_avi_bytes']==RAW_BYTES,'canonical-fixture-source-size-drift')
    report=stored.validated_receipt(data,MP4_SHA,MP4_BYTES,PINS)
    return asset,receipt,report


def verified_fixture_pair(work: Path):
    """Return (raw_path, raw_sha, mp4_path, mp4_sha) using only canonical synthetic media."""
    work=a.plain(work);a.require(work.is_dir(),'canonical-fixture-work-not-dir')
    if sys.platform=='win32':
        import os
        a.require(work.is_relative_to(a.plain(Path(os.environ['RUNNER_TEMP']))) and work!=a.plain(Path(os.environ['RUNNER_TEMP'])),
                  'canonical-fixture-work-not-private-runner-child')
    asset,receipt,report=canonical_inputs()
    raw=work/'portable-fixture.avi';raw2=work/'portable-fixture-repeat.avi'
    mp4=work/'portable-fixture.mp4';mp42=work/'portable-fixture-repeat.mp4'
    for path in (raw,raw2,mp4,mp42):a.require(not path.exists() and not path.is_symlink(),'canonical-fixture-output-exists')
    for path in (raw,raw2):
        replay.generate(path);a.require(a.sha(path)==RAW_SHA and path.stat().st_size==RAW_BYTES,'canonical-raw-generation-drift')
    for path in (mp4,mp42):
        with asset.open('rb') as src,path.open('xb') as dst:shutil.copyfileobj(src,dst)
        a.require(a.sha(path)==MP4_SHA and path.stat().st_size==MP4_BYTES,'canonical-compressed-rehydration-drift')
    a.require(raw.read_bytes()==raw2.read_bytes() and mp4.read_bytes()==mp42.read_bytes() and canonical_inputs()[2]==report,
              'canonical-independent-copy-drift')
    raw2.unlink();mp42.unlink()
    return raw,RAW_SHA,mp4,MP4_SHA
