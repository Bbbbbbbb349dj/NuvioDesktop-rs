import hashlib
import math
import os
from pathlib import Path
import struct
import tempfile
import unittest

from prepare_runtime import generate as generate_avi
from portable_pipeline import verified_compressed_pair
from codec_fixture import WIDTH,HEIGHT,Tools, audio_stats, frame_halves, generate, validate_pin

BASE=Path(__file__).resolve().parent
ENCODER="51ed6e2755d9e0a99607670e0783784be02bde417c933e7fc41ec5693b450983"
VERIFIER="026397cbb06826b42acfaf121526b77b4b08645ef4dd394a43ac0d0b8233f5b1"

class PureTests(unittest.TestCase):
    def test_red_blue_swap(self):
        r,b=bytes((255,0,0)),bytes((0,0,255))
        even=(r*(WIDTH//2)+b*(WIDTH//2))*HEIGHT
        odd=(b*(WIDTH//2)+r*(WIDTH//2))*HEIGHT
        self.assertEqual(frame_halves(even,0.5),[[255,0,0],[0,0,255]])
        self.assertEqual(frame_halves(odd,1.5),[[0,0,255],[255,0,0]])
        with self.assertRaises(ValueError):frame_halves(even,1.5)
        with self.assertRaises(ValueError):frame_halves(even[:-1],0.5)
    def test_audio_non_silent_stereo_distinct(self):
        pcm=b"".join(struct.pack("<hh",int(3000*math.sin(2*math.pi*440*i/48000)),
                                     int(2000*math.sin(2*math.pi*660*i/48000))) for i in range(24000))
        self.assertEqual(audio_stats(pcm)["sample_frames"],24000)
        with self.assertRaises(ValueError):audio_stats(bytes(24000*4))
        with self.assertRaises(ValueError):audio_stats(b"".join(struct.pack("<hh",2000,2000) for _ in range(24000)))
        with self.assertRaises(ValueError):audio_stats(pcm[:-1])
    def test_hash_pins_refuse_wrong_and_symlink(self):
        with tempfile.TemporaryDirectory(dir=BASE) as root:
            p=Path(root)/"synthetic";p.write_bytes(b"fixture")
            good=hashlib.sha256(b"fixture").hexdigest()
            validate_pin(p,good)
            with self.assertRaises(ValueError):validate_pin(p,"0"*64)
            with self.assertRaises(ValueError):validate_pin(p,"wrong")
            aliased=p.with_name("alias");aliased.symlink_to(p)
            with self.assertRaises(ValueError):validate_pin(aliased,good)

@unittest.skipUnless(os.environ.get("NUVIO_LOCAL_CODEC_FIXTURE_TEST")=="1","requires explicit installed local test tools")
class LocalIntegration(unittest.TestCase):
    def test_actual_decode_and_same_toolchain_determinism(self):
        tools=Tools(Path("/usr/bin"),ENCODER,VERIFIER,local_linux=True)
        with tempfile.TemporaryDirectory(dir=BASE) as root:
            out=Path(root)/"again.mp4"
            source_override=os.environ.get("NUVIO_LOCAL_CODEC_SOURCE_AVI")
            source=Path(source_override) if source_override else Path(root)/"source-pattern.avi"
            if not source_override:
                generate_avi(source)
            report, observed=verified_compressed_pair(tools,source,out)
            self.assertEqual(observed,report["sha256"])
            self.assertEqual(report["duration_seconds"],60)
            self.assertEqual(len(report["decoded_frames"]),6)
            self.assertEqual(len(report["decoded_stereo_pcm"]),4)
            self.assertEqual(report["sha256"],"b0c54bf6800aa54622bb72c1439c43f855f7d9f42bad4ca3e82c9c4023cdae2c")
            before=report["sha256"]
            with self.assertRaises(ValueError):generate(tools,source,out)
            validate_pin(out,before)

if __name__=="__main__":unittest.main()
