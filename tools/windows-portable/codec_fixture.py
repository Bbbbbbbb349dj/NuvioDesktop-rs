"""Generate and validate the synthetic MP4 H.264/AAC counterpart of the raw AVI fixture.

No media download, library redistribution or playback device use. Windows requires a
separate test-only tool directory inside RUNNER_TEMP with both explicit binary SHA pins.
"""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import stat
import struct
import subprocess
import sys
import tempfile

AVI_SHA="e6c8aabaaed5e044185adf9013e5876b65c063a5da6bd2a8472c0f6a4138701e"
WIDTH,HEIGHT,FPS,DURATION=160,90,6,60
AUDIO_RATE=48000
MAX_FILE=32*1024*1024
FRAME_TIMES=(0.5,1.5,2.5,3.5,58.5,59.5)

def require(condition,message):
    if not condition: raise ValueError(message)

def regular(path):
    path=Path(path)
    require(path.is_absolute() and path.resolve(strict=True)==path,"noncanonical-path")
    for p in (path,*path.parents):
        st=os.lstat(p)
        require(not stat.S_ISLNK(st.st_mode) and not
                (getattr(st,"st_file_attributes",0)&getattr(stat,"FILE_ATTRIBUTE_REPARSE_POINT",0x400)),
                "symlink-or-reparse-point")
    return path

def digest(path):
    p=regular(path)
    require(p.is_file(),"not-regular-file")
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()

def validate_pin(path,expected):
    require(re.fullmatch(r"[a-f0-9]{64}",expected) is not None,"invalid-sha256-pin")
    require(digest(path)==expected,"hash-pin-mismatch")

class Tools:
    def __init__(self,prefix,ffmpeg_sha,ffprobe_sha,local_linux=False,reviewed_files=None):
        self.prefix=regular(prefix)
        require(self.prefix.is_dir(),"tool-prefix-not-directory")
        if local_linux:
            require(sys.platform.startswith("linux") and self.prefix==Path("/usr/bin"),
                    "local-test-requires-installed-linux-tools")
            suffix=""
        else:
            require(sys.platform=="win32" and os.environ.get("GITHUB_ACTIONS")=="true" and
                    os.environ.get("RUNNER_OS")=="Windows" and os.environ.get("RUNNER_ARCH")=="X64"
                    and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
                    and os.environ.get("GITHUB_REPOSITORY")=="haaihond/nuvio-gpui",
                    "future-test-only-windows-runner-required")
            runner=regular(Path(os.environ["RUNNER_TEMP"]))
            require(self.prefix!=runner and self.prefix.is_relative_to(runner),
                    "test-tool-prefix-must-be-runner-scratch")
            require(not any(p.casefold()=="msys64" for p in self.prefix.parts),
                    "runtime-prefix-not-allowed")
            suffix=".exe"
        self.encoder=self.prefix/("ffmpeg"+suffix)
        self.verifier=self.prefix/("ffprobe"+suffix)
        self.encoder_sha=ffmpeg_sha
        self.verifier_sha=ffprobe_sha
        self.reviewed_files=dict(reviewed_files or {})
        self.check()
        if local_linux:
            self.env={"PATH":"/usr/bin:/bin","LANG":"C","LC_ALL":"C"}
        else:
            root=os.environ["SystemRoot"]
            require(root.casefold()==r"c:\windows","unexpected-system-root")
            self.env={"SystemRoot":root,"WINDIR":root,"PATH":root+r"\System32",
                      "LANG":"C","LC_ALL":"C"}

    def check(self):
        for path,sha in ((self.encoder,self.encoder_sha),(self.verifier,self.verifier_sha)):
            require(path.parent==self.prefix and path.is_file() and os.access(path,os.X_OK),
                    "tool-not-executable")
            validate_pin(path,sha)
        if self.reviewed_files:
            entries=[p.name.lower() for p in self.prefix.iterdir()]
            require(len(entries)==len(set(entries)) and set(entries)==set(self.reviewed_files),
                    "reviewed-codec-tool-prefix-layout-changed")
        for name,sha in self.reviewed_files.items():
            require(re.fullmatch(r"[a-z0-9][a-z0-9._+-]{0,180}[.](?:exe|dll)",name) is not None,
                    "invalid-reviewed-codec-tool-filename")
            validate_pin(self.prefix/name,sha)

    def call(self,kind,args,timeout=120):
        # Absolute path, never resolve executables on PATH. The caller must separately
        # vet the isolated prefix and any adjacent library dependencies.
        self.check()
        exe=self.encoder if kind=="encoder" else self.verifier
        r=subprocess.run([str(exe),*map(str,args)],env=self.env,stdin=subprocess.DEVNULL,
                         stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=timeout)
        require(r.returncode==0,"pinned-tool-command-failed")
        self.check()
        require(len(r.stdout)<=MAX_FILE,"tool-output-too-large")
        return r.stdout

def frame_halves(data,second):
    require(len(data)==WIDTH*HEIGHT*3,"wrong-decoded-frame-byte-count")
    samples=[]
    for cx in (WIDTH//4,3*WIDTH//4):
        # Away from compressed edge/transition. Average a 9x9 real RGB region.
        points=[data[(y*WIDTH+x)*3:(y*WIDTH+x)*3+3]
                for x in range(cx-4,cx+5) for y in range(HEIGHT//2-4,HEIGHT//2+5)]
        samples.append([round(sum(p[ch] for p in points)/len(points),2) for ch in range(3)])
    red,blue=(samples if int(second)%2==0 else samples[::-1])
    require(red[0]>180 and red[1]<55 and red[2]<55,"red-region-incorrect")
    require(blue[2]>180 and blue[0]<55 and blue[1]<55,"blue-region-incorrect")
    return samples

def audio_stats(data,minimum=23000,maximum=25000):
    require(len(data)%4==0,"invalid-stereo-pcm-byte-count")
    n=len(data)//4
    require(minimum<=n<=maximum,"wrong-decoded-sample-count")
    l2=r2=diff=0
    for l,r in struct.iter_unpack("<hh",data):
        l2+=l*l;r2+=r*r;diff+=(l-r)*(l-r)
    rms=[round(math.sqrt(l2/n),2),round(math.sqrt(r2/n),2)]
    distinct=round(math.sqrt(diff/n),2)
    require(min(rms)>500 and max(rms)<15000,"silent-or-invalid-audio-channel")
    require(distinct>500,"stereo-is-not-distinct")
    return {"sample_frames":n,"rms_left_right":rms,"rms_channel_difference":distinct}

def probe(tools,path):
    raw=tools.call("verifier",["-v","error","-protocol_whitelist","file,pipe","-show_streams","-show_format","-of","json",str(path)])
    m=json.loads(raw)
    streams=m.get("streams",[])
    require(len(streams)==2,"unexpected-stream-count")
    v=[s for s in streams if s.get("codec_type")=="video"]
    a=[s for s in streams if s.get("codec_type")=="audio"]
    require(len(v)==len(a)==1,"missing-video-or-audio")
    v,a=v[0],a[0]
    require(v.get("codec_name")=="h264" and (v.get("width"),v.get("height"))==(WIDTH,HEIGHT)
            and v.get("pix_fmt")=="yuv420p" and v.get("avg_frame_rate")=="6/1","unexpected-video")
    require(a.get("codec_name")=="aac" and a.get("channels")==2 and a.get("channel_layout")=="stereo"
            and int(a.get("sample_rate",0))==AUDIO_RATE,"unexpected-audio")
    f=m["format"]
    require("mp4" in f.get("format_name","").split(",") and abs(float(f["duration"])-DURATION)<=0.1,
            "unexpected-container-or-duration")
    require(abs(float(f.get("start_time","99")))<=0.1,"unexpected-container-start")
    return {"container":f["format_name"],"duration_seconds":float(f["duration"]),
            "video":{"codec":"h264","width":WIDTH,"height":HEIGHT,"fps":FPS,"pixel_format":"yuv420p"},
            "audio":{"codec":"aac","channels":2,"layout":"stereo","sample_rate":AUDIO_RATE}}

def verify(tools,path):
    report=probe(tools,path)
    frames=[]
    for time in FRAME_TIMES:
        raw=tools.call("encoder",["-nostdin","-v","error","-protocol_whitelist","file,pipe","-i",path,
                                  "-ss",str(time),"-map","0:v:0","-frames:v","1","-threads","1",
                                  "-pix_fmt","rgb24","-f","rawvideo","pipe:1"])
        frames.append({"seconds":time,"average_left_right_rgb":frame_halves(raw,time)})
    audio=[]
    for time in (0.25,1.25,58.25,59.25):
        raw=tools.call("encoder",["-nostdin","-v","error","-protocol_whitelist","file,pipe","-i",path,
                                  "-ss",str(time),"-t","0.5","-map","0:a:0","-ac","2","-ar",str(AUDIO_RATE),
                                  "-c:a","pcm_s16le","-f","s16le","pipe:1"])
        audio.append({"seconds":time,**audio_stats(raw)})
    return {**report,"decoded_frames":frames,"decoded_stereo_pcm":audio,
            "sha256":digest(path),"bytes":path.stat().st_size}

def generate(tools,avi,output):
    avi=regular(avi)
    require(avi.suffix.lower()==".avi" and avi.stat().st_size<=MAX_FILE,"invalid-synthetic-avi")
    validate_pin(avi,AVI_SHA)
    output=Path(output)
    require(output.is_absolute() and output.name.endswith(".mp4") and not output.exists()
            and not output.is_symlink(),"output-must-be-new-absolute-mp4")
    parent=regular(output.parent)
    require(parent.is_dir(),"invalid-output-directory")
    if sys.platform=="win32":
        require(parent.is_relative_to(regular(Path(os.environ["RUNNER_TEMP"]))),
                "output-not-inside-disposable-runner")
    with tempfile.TemporaryDirectory(prefix=".codec-fixture-",dir=parent) as tmp:
        staged=Path(tmp)/"movie.mp4"
        tone="aevalsrc=0.15*sin(2*PI*440*t)|0.10*sin(2*PI*660*t):s=48000:d=60"
        tools.call("encoder",["-nostdin","-hide_banner","-loglevel","error","-n",
            "-protocol_whitelist","file,pipe","-f","avi","-i",avi,
            "-f","lavfi","-i",tone,"-map","0:v:0","-map","1:a:0",
            "-t","60","-c:v","libx264","-preset","veryfast","-crf","18","-pix_fmt","yuv420p",
            "-r","6","-g","6","-keyint_min","6","-sc_threshold","0","-threads","1",
            "-c:a","aac","-ac","2","-ar","48000","-b:a","128k",
            "-fflags","+bitexact","-flags:v","+bitexact","-flags:a","+bitexact",
            "-map_metadata","-1","-movflags","+faststart",staged])
        require(0<staged.stat().st_size<=MAX_FILE,"generated-file-size-invalid")
        report=verify(tools,staged)
        validate_pin(avi,AVI_SHA)
        tools.check()
        # Same-filesystem exclusive hardlink: no overwrites of an existing output.
        os.link(staged,output)
        require(digest(output)==report["sha256"],"output-hash-mismatch")
        return {"source_avi_sha256":AVI_SHA,"encoder_sha256":tools.encoder_sha,
                "verifier_sha256":tools.verifier_sha,**report}

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--prefix",required=True,type=Path)
    p.add_argument("--ffmpeg-sha256",required=True)
    p.add_argument("--ffprobe-sha256",required=True)
    p.add_argument("--input-avi",required=True,type=Path)
    p.add_argument("--output",required=True,type=Path)
    p.add_argument("--local-linux-test",action="store_true",help="only installed /usr/bin tools on Linux")
    a=p.parse_args()
    tools=Tools(a.prefix,a.ffmpeg_sha256,a.ffprobe_sha256,a.local_linux_test)
    print(json.dumps(generate(tools,a.input_avi,a.output),sort_keys=True,indent=2))

if __name__=="__main__":
    try:main()
    except (OSError,ValueError,TypeError,KeyError,subprocess.TimeoutExpired):
        print('{"verified":false,"error":"synthetic-codec-fixture-failed-closed"}')
        sys.exit(1)
