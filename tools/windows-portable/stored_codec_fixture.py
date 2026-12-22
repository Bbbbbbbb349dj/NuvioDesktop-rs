"""Project-owned compact synthetic MP4, no downloaded media or Windows codec execution.

Linux preparation alone encodes twice from a newly generated exact AVI. Future
Windows packaging only rehydrates reviewed stored bytes twice; the common
native changing-frame playback probe still runs against the exact package.
"""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import sys
import tempfile
import codec_fixture as codec
import prepare_runtime as replay
import audit as a
import static_provider as static

MODE="stored-linux-fixture"
ASSET="portable-generated.mp4"
RECEIPT="portable-generated.receipt.json"
MAX_BYTES=100_000
# Two seconds of distinct audible synthetic stereo at each end, silence in between.
# Video changes every second across all 60 seconds.
TONE=r"aevalsrc=if(lt(t\,2)+gte(t\,58)\,0.15*sin(2*PI*440*t)\,0)|if(lt(t\,2)+gte(t\,58)\,0.10*sin(2*PI*660*t)\,0):s=48000:d=60"
RECIPE=['-nostdin','-hide_banner','-loglevel','error','-n','-protocol_whitelist','file,pipe','-f','avi','-i','{source-avi}',
        '-f','lavfi','-i',TONE,'-map','0:v:0','-map','1:a:0','-t','60','-c:v','libx264','-preset','veryfast','-crf','18','-pix_fmt','yuv420p',
        '-r','6','-g','6','-keyint_min','6','-sc_threshold','0','-threads','1','-c:a','aac','-ac','2','-ar','48000','-b:a','24k',
        '-fflags','+bitexact','-flags:v','+bitexact','-flags:a','+bitexact','-map_metadata','-1','-movflags','+faststart','{output-mp4}']

def req(c,label):a.require(c,label)

def local_report(tools,path):
    report=codec.verify(tools,path)
    # Bind independent raw decode evidence as well as color/RMS measurements.
    for row in report['decoded_frames']:
        raw=tools.call('encoder',['-nostdin','-v','error','-protocol_whitelist','file,pipe','-i',path,'-ss',str(row['seconds']),
            '-map','0:v:0','-frames:v','1','-threads','1','-pix_fmt','rgb24','-f','rawvideo','pipe:1'])
        req(codec.frame_halves(raw,row['seconds'])==row['average_left_right_rgb'],'repeat-frame-measurement-drift')
        row['rgb24_sha256']=hashlib.sha256(raw).hexdigest()
    for row in report['decoded_stereo_pcm']:
        raw=tools.call('encoder',['-nostdin','-v','error','-protocol_whitelist','file,pipe','-i',path,'-ss',str(row['seconds']),
            '-t','0.5','-map','0:a:0','-ac','2','-ar',str(codec.AUDIO_RATE),'-c:a','pcm_s16le','-f','s16le','pipe:1'])
        req(codec.audio_stats(raw)=={k:v for k,v in row.items() if k!='seconds'},'repeat-pcm-measurement-drift')
        row['pcm_s16le_sha256']=hashlib.sha256(raw).hexdigest()
    return report


def local_generate(output,encoder_sha,verifier_sha):
    req(sys.platform.startswith('linux'),'stored-fixture-generation-linux-only')
    output=a.plain(output)
    req(output.is_dir() and not list(output.iterdir()),'stored-fixture-output-not-empty')
    tools=codec.Tools(Path('/usr/bin'),encoder_sha,verifier_sha,local_linux=True)
    with tempfile.TemporaryDirectory(prefix='synthetic-codec-',dir=output) as temp:
        root=Path(temp);source=root/'source.avi';replay.generate(source)
        req(a.sha(source)==codec.AVI_SHA,'stored-source-avi-not-deterministic')
        reports=[];movies=[]
        for name in ('first.mp4','second.mp4'):
            file=root/name;args=[source if x=='{source-avi}' else file if x=='{output-mp4}' else x for x in RECIPE]
            tools.call('encoder',args)
            req(0<file.stat().st_size<=MAX_BYTES,'stored-synthetic-asset-too-large')
            reports.append(local_report(tools,file));movies.append(file)
        req(reports[0]==reports[1] and a.sha(movies[0])==a.sha(movies[1]) and a.sha(source)==codec.AVI_SHA,
            'stored-double-encode-or-source-drift')
        tool_versions={name:tools.call(kind,['-version']).decode('utf-8','strict').splitlines()[0] for name,kind in [('ffmpeg','encoder'),('ffprobe','verifier')]}
        receipt={'schema':1,'mode':MODE,'scope':'project-owned new generated media; local Linux codec evidence only; no Windows audio claim',
            'encoder_sha256':encoder_sha,'verifier_sha256':verifier_sha,'tool_versions':tool_versions,
            'recipe_sha256':a.sha(Path(__file__)),'raw_generator_sha256':a.sha(Path(replay.__file__)),
            'codec_validator_sha256':a.sha(Path(codec.__file__)),'source_avi_sha256':codec.AVI_SHA,
            'source_avi_bytes':source.stat().st_size,'recipe':RECIPE,'independent_encodes':2,
            'encoded_reports':reports,'tone_scope':'distinct synthetic channels at 0–2s and 58–60s, intentional silence elsewhere'}
        asset=output/ASSET
        with movies[0].open('rb') as src,asset.open('xb') as dst:shutil.copyfileobj(src,dst)
        req(a.sha(asset)==reports[0]['sha256'],'stored-asset-write-drift')
        with (output/RECEIPT).open('x',encoding='utf-8',newline='\n') as out:out.write(json.dumps(receipt,sort_keys=True,indent=2)+'\n')
    return receipt


def validated_receipt(receipt,asset_sha,asset_bytes,review):
    req(receipt.get('schema')==1 and receipt.get('mode')==MODE and receipt.get('independent_encodes')==2
        and receipt.get('recipe')==RECIPE and receipt.get('source_avi_sha256')==codec.AVI_SHA
        and all(receipt.get(k)==review.get(k) for k in ('recipe_sha256','raw_generator_sha256','codec_validator_sha256','encoder_sha256','verifier_sha256')),
        'stored-receipt-recipe-pin-mismatch')
    req(type(receipt.get('source_avi_bytes')) is int and 0<receipt['source_avi_bytes']<=codec.MAX_FILE
        and set(receipt.get('tool_versions',{}))=={'ffmpeg','ffprobe'},'stored-receipt-source-or-tool-metadata-missing')
    rows=receipt.get('encoded_reports')
    req(isinstance(rows,list) and len(rows)==2 and rows[0]==rows[1], 'stored-double-encode-receipt-mismatch')
    report=rows[0];req(report.get('sha256')==asset_sha and report.get('bytes')==asset_bytes
        and report.get('duration_seconds')==60 and 'mp4' in report.get('container','').split(',')
        and report.get('video')=={'codec':'h264','width':160,'height':90,'fps':6,'pixel_format':'yuv420p'}
        and report.get('audio')=={'codec':'aac','channels':2,'layout':'stereo','sample_rate':48000},'stored-receipt-media-contract-drift')
    frames=report.get('decoded_frames',[]);audio=report.get('decoded_stereo_pcm',[])
    req([r['seconds'] for r in frames]==list(codec.FRAME_TIMES) and [r['seconds'] for r in audio]==[0.25,1.25,58.25,59.25],
        'stored-receipt-measurement-window-missing')
    for row in frames:
        static.digest(row['rgb24_sha256']);samples=row['average_left_right_rgb']
        req(len(samples)==2 and all(len(s)==3 and all(isinstance(v,(float,int)) and 0<=v<=255 for v in s) for s in samples),'stored-receipt-rgb-invalid')
        red,blue=samples if int(row['seconds'])%2==0 else samples[::-1]
        req(red[0]>180 and red[1]<55 and red[2]<55 and blue[2]>180 and blue[0]<55 and blue[1]<55,'stored-receipt-temporal-color-invalid')
    for row in audio:
        static.digest(row['pcm_s16le_sha256']);rms=row['rms_left_right']
        req(type(row['sample_frames']) is int and 23000<=row['sample_frames']<=25000 and len(rms)==2
            and all(isinstance(v,(float,int)) and 500<v<15000 for v in rms)
            and 500<row['rms_channel_difference']<30000,'stored-receipt-stereo-invalid')
    return report


def review_inputs(approval,workspace):
    r=approval['stored_fixture'];req(r.get('mode')==MODE and all(r.get(k) is True for k in (
        'project_owned_generated_media_reviewed','no_external_or_user_media_reviewed','actual_linux_double_encode_evidence_reviewed',
        'recipe_and_raw_source_reviewed','test_only_not_redistributed','rights_reviewed')),'stored-fixture-review-incomplete')
    req('test_codec_tools' not in approval,'stored-mode-cannot-use-windows-codec-review')
    req(r.get('source_avi_sha256')==codec.AVI_SHA and approval.get('compressed_fixture_sha256')==r.get('asset_sha256'),
        'stored-fixture-source-or-operator-pin-mismatch')
    for key in ('asset_sha256','receipt_sha256','recipe_sha256','raw_generator_sha256','codec_validator_sha256','encoder_sha256','verifier_sha256'):
        static.digest(r[key])
    helper_root=workspace/'tools/windows-portable';asset=a.file(helper_root/'fixtures'/ASSET);receipt_path=a.file(helper_root/'fixtures'/RECEIPT)
    req(a.file(Path(__file__))==helper_root/'stored_codec_fixture.py' and a.sha(Path(__file__))==r['recipe_sha256']
        and a.file(Path(replay.__file__))==helper_root/'prepare_runtime.py' and a.sha(Path(replay.__file__))==r['raw_generator_sha256']
        and a.file(Path(codec.__file__))==helper_root/'codec_fixture.py' and a.sha(Path(codec.__file__))==r['codec_validator_sha256']
        and r['raw_generator_sha256']==approval['prepare_runtime_sha256'] and r['codec_validator_sha256']==approval['codec_fixture_sha256'],
        'stored-fixture-helper-pin-mismatch')
    req(0<asset.stat().st_size<=MAX_BYTES and a.sha(asset)==r['asset_sha256'] and a.sha(receipt_path)==r['receipt_sha256'],
        'stored-fixture-file-pin-mismatch')
    report=validated_receipt(static.read_json(receipt_path),r['asset_sha256'],asset.stat().st_size,r)
    return asset,receipt_path,report


def rehydrate(approval,workspace,source,output):
    asset,receipt,report=review_inputs(approval,workspace)
    source=a.file(source);req(a.sha(source)==codec.AVI_SHA,'stored-mode-raw-source-drift')
    parent=a.plain(output.parent);req(output.parent==parent and output.name=='portable-fixture.mp4','stored-mode-output-path-mismatch')
    second=output.with_name('portable-fixture-repeat.mp4');sha=approval['stored_fixture']['asset_sha256']
    for path in (output,second):
        req(not path.exists() and not path.is_symlink(),'stored-mode-output-exists')
        with asset.open('rb') as inp,path.open('xb') as out:shutil.copyfileobj(inp,out)
        req(a.sha(path)==sha,'stored-mode-rehydration-drift')
    req(output.read_bytes()==second.read_bytes() and a.sha(source)==codec.AVI_SHA and a.sha(asset)==sha,'stored-mode-independent-rehydration-drift')
    second.unlink()
    req(review_inputs(approval,workspace)[2]==report,'stored-mode-receipt-drift')
    return report,sha


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--local-linux-generate',action='store_true',required=True)
    parser.add_argument('--output',type=Path,required=True);parser.add_argument('--ffmpeg-sha256',required=True);parser.add_argument('--ffprobe-sha256',required=True)
    args=parser.parse_args();local_generate(args.output,args.ffmpeg_sha256,args.ffprobe_sha256)
