#!/usr/bin/env python3
"""Opt-in ephemeral native Windows diagnostic, never a package release entry point.
No network access, source archive input, rights decision, output directory or upload.
Caller owns its fresh, disposable RUNNER_TEMP inputs; this process removes every
candidate/replay/fixture file it creates before reporting success.
"""
import argparse
import hashlib
import importlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile
import zipfile

ROOT='tools/windows-portable/'
VALIDATOR='apps/desktop-gpui/tools/package-native/package.py'
PROBE=ROOT+'verify-portable-windows.ps1'
REPO='haaihond/nuvio-gpui'
HEX=re.compile(r'[a-f0-9]{64}\Z'); COMMIT=re.compile(r'[a-f0-9]{40}\Z')
PINNED_HELPERS=(ROOT+'candidate_probe.py',ROOT+'audit.py',ROOT+'static_provider.py',ROOT+'prepare_runtime.py',
               ROOT+'portable_pipeline.py',ROOT+'codec_fixture.py',ROOT+'sidecar_contract.py',ROOT+'sidecars/prepare.py',
               ROOT+'portable_fixture_pack.py',ROOT+'stored_codec_fixture.py',VALIDATOR,PROBE,'LICENSE')
OFFICIAL_URL='https://github.com/mpv-player/mpv/releases/download/git-release/libmpv-v0.42.0-dev-gaf4a2cd74-50751117642-x86_64-w64-mingw32-gpl.zip'
SUCCESS='Three isolated portable release probes passed: no-argument, raw AVI, H.264/AAC MP4.'
NOTICE='EPHEMERAL PRIVATE DIAGNOSTIC ONLY. NOT A DISTRIBUTABLE PACKAGE. No corresponding-source or redistribution review is represented. SDK, Blu-ray Java and engine sidecars are intentionally absent. Do not retain, publish or upload this ZIP.'

class Refused(ValueError): pass

PHASES=frozenset({'host-checkout-guard','helper-commit-pin','candidate-input-identity','fixture-integrity','provider-archive-members','native-static-import-closure','flat-zip-replay','pre-native-integrity','post-native-integrity','temporary-cleanup','native-host-or-firewall','native-profile-safety','native-runtime-closure','native-input-integrity','native-process-launch','native-visible-client','native-console','native-moving-media','native-shutdown','native-cleanup','native-timeout','native-unclassified','native-success-marker-missing','unexpected-diagnostic-failure'})
class ProbeFailure(Refused):
    def __init__(self,phase):
        self.phase=phase if phase in PHASES else 'unexpected-diagnostic-failure'
        super().__init__(self.phase)

def phase_call(phase,fn,*args,**kwargs):
    try:return fn(*args,**kwargs)
    except ProbeFailure:raise
    except (ValueError,OSError,subprocess.SubprocessError,zipfile.BadZipFile,RuntimeError) as e:raise ProbeFailure(phase) from e

# Exact fixed assertions from the existing commit-verified PowerShell probe.
# Never print stderr/stdout, error strings, arbitrary process values or input paths.
NATIVE_ASSERTIONS={
 'native-cleanup':('Failed to terminate own probe process.','Own rule cleanup failed.'),
 'native-host-or-firewall':('Requires dedicated disposable GitHub-hosted Windows runner.','Default MSYS2 runtime exists; refuse rather than cleaning or masking fallback.','Runner has no interactive desktop. No GUI claim.','Cannot install exact application firewall block. No launch.','Firewall disabled or prohibits local rules; no launch.','Rule collision.','Exact outbound rule not active.','Rule program mismatch.','Unexpected Windows directory.'),
 'native-profile-safety':('Unexpected known folders; no profile initialization.','Existing app-specific data in runner profile.'),
 'native-runtime-closure':('Application exited before runtime module check.','App module identity unavailable.','Unexpected or changed adjacent loaded module.','Packaged module resolved outside package.','Non-inbox media/compiler runtime loaded from host.','Native module loaded outside approved portable/system directories.','Exact adjacent libmpv module was not loaded at actual video frame time.'),
 'native-input-integrity':('Reparse path refused.','Expected exact local native executable.','Stage verified binary in a unique RUNNER_TEMP directory first.','Unexpected runner-only input path.','Expected separate synthetic AVI and MP4 in runner-only fixture directory.','Verified synthetic media changed.','Runtime inventory must be beside the staged executable.','Staged runtime manifest digest mismatch.','Malformed staged runtime inventory.','Staged runtime digest mismatch.','Required portable runtime inventory absent.','Staged executable inventory mismatch.','Linked artifact hash mismatch; refusing launch.','Inspector path and digest must both be provided.','Expected separately compiled inspector in runner temp.','Inspector digest mismatch.','Runtime inventory changed.','Artifact changed before process launch.'),
 'native-process-launch':('Verified app launch did not return a process.','Unexpected child session or executable identity.'),
 'native-visible-client':('Application exited before a positively identified visible client.','No stable, visible, titled nonzero client in interactive session (possible runner/GPU limitation).','Client identity/visibility changed before close.','Window ownership changed before media close.'),
 'native-console':('App or inspector identity no longer valid.','Console inspector launch failed.','Console association probe timed out.','Inspector output did not close.','App exited during console association check.','The normal GUI application has a console associated.','Console association inconclusive: ERROR_ACCESS_DENIED.','Console inspector rejected PID arguments.','Console association inconclusive: target missing.','Console association check failed or inconclusive.','App client no longer verified after console inspection.'),
 'native-moving-media':('App exited during local media probe.','Actual moving video phases unverified in exact foreground client.'),
 'native-shutdown':('WM_CLOSE request was not accepted.','Application did not close gracefully.','Application close exit code:','Application output streams did not close.')}

def native_failure_phase(stdout,stderr,returncode):
    if len(stdout)>1024*1024 or len(stderr)>1024*1024:return 'native-unclassified'
    text=(stdout+b'\n'+stderr).decode('utf-8','replace')
    text=' '.join(re.sub(r'\x1b\[[0-?]*[ -/]*[@-~]','',text).split())
    if returncode==0:return 'native-success-marker-missing'
    for phase,messages in NATIVE_ASSERTIONS.items():
        if any(message in text for message in messages):return phase
    return 'native-unclassified'


def require(c, label):
    if not c:raise Refused(label)

def sha(path):
    with plain_file(path).open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def plain(path):
    p=Path(path);require(p.is_absolute(),'nonabsolute-path')
    for x in (p,*p.parents):
        st=os.lstat(x);require(not stat.S_ISLNK(st.st_mode) and not (getattr(st,'st_file_attributes',0)&0x400),'reparse-path')
    require(p.resolve(strict=True)==p,'noncanonical-path');return p

def plain_file(path):
    p=plain(path);require(p.is_file() and 0<p.stat().st_size<=512*1024**2,'file-size-or-type');return p

def exact(path,digest):
    require(isinstance(digest,str) and HEX.fullmatch(digest),'invalid-sha');p=plain_file(path);require(sha(p)==digest,'input-digest-drift');return p

def under(p,root):return p!=root and p.is_relative_to(root)

def guard_env(env,platform,flag):
    require(flag is True and platform=='win32' and env.get('GITHUB_ACTIONS')=='true' and env.get('RUNNER_ENVIRONMENT')=='github-hosted'
            and env.get('RUNNER_OS')=='Windows' and env.get('RUNNER_ARCH')=='X64' and env.get('GITHUB_REPOSITORY')==REPO
            and env.get('GITHUB_EVENT_NAME')=='workflow_dispatch' and env.get('GITHUB_REF')=='refs/heads/main'
            and COMMIT.fullmatch(env.get('GITHUB_SHA','')),'not-explicit-disposable-main-diagnostic')
    return env['GITHUB_SHA']

def git_read(workspace,*args):
    # Standard hosted image Git only. No shell, no remote access, no credential variables.
    exe=plain_file(Path(r'C:\Program Files\Git\cmd\git.exe'))
    env={'SystemRoot':r'C:\Windows','WINDIR':r'C:\Windows','PATH':r'C:\Windows\System32;C:\Program Files\Git\cmd',
         'GIT_CONFIG_NOSYSTEM':'1','GIT_CONFIG_GLOBAL':'NUL','GIT_TERMINAL_PROMPT':'0','GIT_OPTIONAL_LOCKS':'0'}
    out=subprocess.run([str(exe),'-C',str(workspace),*args],env=env,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,timeout=30,check=False)
    require(out.returncode==0 and len(out.stdout)<=4*1024**2,'checkout-git-read-failed');return out.stdout

def commit_pins(workspace,commit,paths,reader=git_read):
    require(reader(workspace,'rev-parse','HEAD').decode('ascii').strip()==commit,'checkout-commit-drift')
    result={}
    for rel in paths:
        require(isinstance(rel,str) and not rel.startswith('/') and '\\' not in rel and all(p not in ('','.','..') for p in rel.split('/')),'unsafe-helper-path')
        p=plain_file(workspace/rel);require(under(p,workspace),'helper-outside-checkout')
        blob=reader(workspace,'cat-file','blob',commit+':'+rel)
        h=hashlib.sha256(blob).hexdigest();require(sha(p)==h,'helper-not-identical-to-checkout-commit');result[p]=h
    return result

def archive_rows(static):
    require(len(static.OFFICIAL_MEMBERS)==11,'official-member-pin-count')
    rows={name:{'path':name,'size':size,'crc32':crc,'sha256':h,'role':role,'type':'regular'} for name,(size,crc,h,role) in static.OFFICIAL_MEMBERS.items()}
    require({n for n,r in rows.items() if r['role'] not in static.OMITTED_ROLES}=={'libmpv-2.dll','LICENSE.GPL','build-details.md'},'unexpected-public-read-scope')
    return rows

def zip_exact(path, files):
    with zipfile.ZipFile(path,'x',compression=zipfile.ZIP_DEFLATED,allowZip64=True) as z:
        for name,(p,h) in sorted(files.items()):
            require(Path(name).name==name and sha(p)==h,'candidate-input-drift');z.write(p,name)
    require(set(files)=={'nuvio-gpui.exe','libmpv-2.dll','runtime-files.json','LICENSE.txt','RuntimeNotices.txt','SOURCE-AND-RUNTIME-MANIFEST.json'},'candidate-file-set')
    return sha(path)

def json_file(path,data):
    with path.open('x',encoding='utf-8',newline='\n') as f:json.dump(data,f,sort_keys=True,indent=2);f.write('\n')
    return path

def copy_exact(src,dst,h):
    require(sha(src)==h,'copy-preimage-drift')
    with src.open('rb') as i,dst.open('xb') as o:
        while b:=i.read(1024**2):o.write(b)
    exact(src,h);exact(dst,h);return dst

def _evaluate(*,scratch,workspace,commit,app,app_sha,archive,origin,inspector,inspector_sha,static,replay,validator,fixtures,probe,license_path,pins,recheck_pins,native,default_absent):
    """Internal deterministic core; dependency injection only for isolated synthetic tests."""
    scratch=plain(scratch);workspace=plain(workspace)
    require(origin==OFFICIAL_URL,'wrong-official-origin')
    app=exact(app,app_sha);inspector=exact(inspector,inspector_sha);archive=exact(archive,static.RELEASE.sha256)
    require(app.name=='nuvio-gpui.exe' and inspector.name=='no-console.exe' and all(under(p,scratch) and not under(p,workspace) for p in (app,inspector,archive)), 'non-private-fresh-input')
    require(len({app.parent,inspector.parent,archive.parent})==3 and archive.name==static.RELEASE.name and archive.stat().st_size==static.RELEASE.size,'input-root-or-archive-drift')
    require(validator.pe_machine(inspector,False)==0x8664 and all(validator.windows_inbox_import(n) for n in validator.pe_imports(inspector)),'inspector-pe-closure')
    probe=plain_file(probe);license_path=plain_file(license_path);require(probe in pins and license_path in pins,'unpinned-probe-or-license')
    recheck_pins();default_absent()
    with tempfile.TemporaryDirectory(prefix='nuvio-diagnostic-candidate-',dir=scratch) as name:
        work=Path(name);media=work/'fixture';media.mkdir()
        raw,raw_sha,mp4,mp4_sha=phase_call('fixture-integrity',fixtures,media)
        raw=exact(raw,raw_sha);mp4=exact(mp4,mp4_sha)
        require(raw==media/'portable-fixture.avi' and mp4==media/'portable-fixture.mp4' and raw_sha!=mp4_sha and set(media.iterdir())=={raw,mp4},'fixture-output-not-exact')
        provider=work/'pinned-runtime';provider.mkdir();rows=archive_rows(static)
        dll=phase_call('provider-archive-members',static.zip_members,archive,rows,rows['libmpv-2.dll'],provider)
        dll_sha=rows['libmpv-2.dll']['sha256'];require(dll==provider/'libmpv-2.dll' and set(provider.iterdir())=={dll},'unexpected-provider-stage')
        exact(dll,dll_sha);phase_call('native-static-import-closure',static.static_imports,app,dll,validator)
        stage=work/'stage';stage.mkdir();app_stage=copy_exact(app,stage/app.name,app_sha);dll_stage=copy_exact(dll,stage/dll.name,dll_sha)
        runtime=json_file(stage/'runtime-files.json',{'files':[{'name':app.name,'sha256':app_sha},{'name':dll.name,'sha256':dll_sha}]})
        info=json_file(stage/'SOURCE-AND-RUNTIME-MANIFEST.json',{'scope':'ephemeral-diagnostic-only','notice':NOTICE,'project_commit':commit,'runtime_origin':origin,'runtime_archive_sha256':static.RELEASE.sha256,'app_sha256':app_sha,'dll_sha256':dll_sha,'source_and_rights_review':'not-established'})
        notices=stage/'RuntimeNotices.txt';notices.write_text(NOTICE+'\n',encoding='utf-8')
        lic=copy_exact(license_path,stage/'LICENSE.txt',pins[license_path]);files={p.name:(p,sha(p)) for p in (app_stage,dll_stage,runtime,info,notices,lic)}
        package=work/'DIAGNOSTIC-DO-NOT-DISTRIBUTE.zip';package_sha=zip_exact(package,files);expected={n:h for n,(_,h) in files.items()}
        extracted=work/'replayed-archive';require(phase_call('flat-zip-replay',replay.prepare,package,package_sha,extracted,expected)==expected,'exact-replay-hash-drift')
        replay_app=exact(extracted/app.name,app_sha);replay_dll=exact(extracted/dll.name,dll_sha)
        phase_call('native-static-import-closure',static.static_imports,replay_app,replay_dll,validator)
        def recheck():
            exact(app,app_sha);exact(inspector,inspector_sha);exact(archive,static.RELEASE.sha256);exact(dll,dll_sha)
            exact(raw,raw_sha);exact(mp4,mp4_sha);exact(package,package_sha)
            require(set(media.iterdir())=={raw,mp4} and set(provider.iterdir())=={dll} and {x.name for x in extracted.iterdir()}==set(expected) and {x.name for x in stage.iterdir()}==set(expected),'unexpected-staged-entry')
            for n,h in expected.items():exact(extracted/n,h);exact(stage/n,h)
            static.static_imports(replay_app,replay_dll,validator);recheck_pins();default_absent()
        phase_call('pre-native-integrity',recheck)
        cmd=['-Executable',str(replay_app),'-ExpectedSha256',app_sha,'-Media',str(raw),'-MediaSha256',raw_sha,'-CompressedMedia',str(mp4),'-CompressedMediaSha256',mp4_sha,'-RuntimeManifest',str(extracted/runtime.name),'-RuntimeManifestSha256',expected[runtime.name],'-NoConsoleInspector',str(inspector),'-InspectorExpectedSha256',inspector_sha]
        phase_call('native-unclassified',native,probe,cmd);phase_call('post-native-integrity',recheck)
    if work.exists():raise ProbeFailure('temporary-cleanup')
    return {'scope':'ephemeral-diagnostic-only; no distribution approval','native_gate':'three isolated launches passed','candidate_removed':True,'output_artifact_created':False,'project_commit':commit,'app_sha256':app_sha,'runtime_archive_sha256':static.RELEASE.sha256,'runtime_dll_sha256':dll_sha}

def native_probe(probe,args):
    pwsh=plain_file(Path(r'C:\Program Files\PowerShell\7\pwsh.exe'))
    # The pinned PS probe itself clears the exact app process environment, blocks its outbound network,
    # observes owned client/module/phase state and gracefully closes it. No arbitrary output is emitted here.
    # PowerShell does not need workflow credentials either. Preserve only OS/session/runner flags.
    keys=('SystemRoot','WINDIR','SystemDrive','COMSPEC','OS','TEMP','TMP','USERPROFILE','APPDATA','LOCALAPPDATA','USERNAME','USERDOMAIN','HOMEDRIVE','HOMEPATH','ProgramFiles','ProgramFiles(x86)','ProgramData','GITHUB_ACTIONS','GITHUB_REPOSITORY','RUNNER_ENVIRONMENT','RUNNER_OS','RUNNER_TEMP')
    env={k:os.environ[k] for k in keys if k in os.environ};env['PATH']=r'C:\Windows\System32;C:\Windows;C:\Windows\System32\WindowsPowerShell\v1.0;C:\Program Files\PowerShell\7'
    # Use only built-in PowerShell module roots; no inherited user/runner module search paths.
    env['PSModulePath']=r'C:\Program Files\PowerShell\7\Modules;C:\Windows\System32\WindowsPowerShell\v1.0\Modules'
    try:
        run=subprocess.run([str(pwsh),'-NoLogo','-NoProfile','-NonInteractive','-File',str(probe),*args],env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=300,check=False)
    except subprocess.TimeoutExpired as e:raise ProbeFailure('native-timeout') from e
    if run.returncode!=0 or len(run.stdout)>1024*1024 or len(run.stderr)>1024*1024 or SUCCESS not in run.stdout.decode('utf-8','replace'):
        raise ProbeFailure(native_failure_phase(run.stdout,run.stderr,run.returncode))

LOCAL_FAILURES={
 'host-checkout-guard':{'not-explicit-disposable-main-diagnostic','mandatory-hosted-guard-drift','wrong-candidate-helper-path'},
 'helper-commit-pin':{'checkout-commit-drift','checkout-git-read-failed','unsafe-helper-path','helper-outside-checkout','helper-not-identical-to-checkout-commit','wrong-helper-import','checkout-helper-drift','fixture-pin-path-drift','unpinned-probe-or-license'},
 'candidate-input-identity':{'wrong-official-origin','official-release-pin-drift','input-digest-drift','invalid-sha','file-size-or-type','noncanonical-path','nonabsolute-path','reparse-path','non-private-fresh-input','input-root-or-archive-drift','missing-diagnostic-input','preflight-does-not-consume-runtime','inspector-pe-closure'},
 'fixture-integrity':{'fixture-output-not-exact'},
 'provider-archive-members':{'official-member-pin-count','unexpected-public-read-scope','unexpected-provider-stage'},
 'flat-zip-replay':{'candidate-input-drift','candidate-file-set','exact-replay-hash-drift','copy-preimage-drift'},
 'post-native-integrity':{'unexpected-staged-entry'}}

def local_failure_phase(error):
    # Only own exact constant refusal strings; never echo arbitrary exception messages.
    if isinstance(error,Refused):
        for phase,labels in LOCAL_FAILURES.items():
            if str(error) in labels:return phase
    return 'unexpected-diagnostic-failure'

def main(argv=None):
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--diagnostic-only',action='store_true');p.add_argument('--preflight-only',action='store_true')
    p.add_argument('--app',type=Path);p.add_argument('--app-sha256');p.add_argument('--archive',type=Path);p.add_argument('--origin',default=OFFICIAL_URL);p.add_argument('--inspector',type=Path);p.add_argument('--inspector-sha256');a=p.parse_args(argv)
    commit=phase_call('host-checkout-guard',guard_env,os.environ,sys.platform,a.diagnostic_only);scratch=plain(Path(os.environ['RUNNER_TEMP']));workspace=plain(Path(os.environ['GITHUB_WORKSPACE']))
    require(plain_file(Path(__file__))==workspace/ (ROOT+'candidate_probe.py'),'wrong-candidate-helper-path')
    pins=phase_call('helper-commit-pin',commit_pins,workspace,commit,PINNED_HELPERS)
    sys.path.insert(0,str(workspace/ROOT));sys.dont_write_bytecode=True
    audit=importlib.import_module('audit');static=importlib.import_module('static_provider');replay=importlib.import_module('prepare_runtime');pipeline=importlib.import_module('portable_pipeline');fixture=importlib.import_module('portable_fixture_pack');stored=importlib.import_module('stored_codec_fixture')
    for mod in (audit,static,replay,pipeline,fixture,stored):require(plain_file(Path(mod.__file__))==workspace/(ROOT+mod.__name__+'.py'),'wrong-helper-import')
    require(pipeline.guard()==(scratch,workspace),'mandatory-hosted-guard-drift')
    require(static.RELEASE.name==OFFICIAL_URL.rsplit('/',1)[1] and static.RELEASE.sha256=='8a01b466b84188912ecbd615114039951043ad9b5d3ef05801b6754675372f8e' and static.RELEASE.size==68181259 and static.RELEASE.mpv_commit=='af4a2cd74959d5f734f3d772dae7362c661cf740','official-release-pin-drift')
    fixture_names=(stored.ASSET,stored.RECEIPT);require(all(isinstance(n,str) and Path(n).name==n and n in ('portable-generated.mp4','portable-generated.receipt.json') for n in fixture_names) and len(set(fixture_names))==2,'fixture-pin-path-drift')
    paths=PINNED_HELPERS+tuple(ROOT+'fixtures/'+n for n in fixture_names);pins=phase_call('helper-commit-pin',commit_pins,workspace,commit,paths)
    # Reach the canonical fixture helper's own pinned receipt/recipe/media
    # verification even during preflight, before fresh runtime input is accepted.
    asset,receipt,_=phase_call('fixture-integrity',fixture.canonical_inputs)
    require(asset==workspace/(ROOT+'fixtures/'+stored.ASSET) and receipt==workspace/(ROOT+'fixtures/'+stored.RECEIPT),'fixture-pin-path-drift')
    def repin():require(commit_pins(workspace,commit,paths)==pins,'checkout-helper-drift')
    require(a.origin==OFFICIAL_URL,'wrong-official-origin');pipeline.default_mpv_absent();repin()
    if a.preflight_only:
        require(all(v is None for v in (a.app,a.app_sha256,a.archive,a.inspector,a.inspector_sha256)),'preflight-does-not-consume-runtime')
        print(json.dumps({'scope':'diagnostic-preflight-only','native_probe_run':False,'output_artifact_created':False}));return 0
    require(all(v is not None for v in (a.app,a.app_sha256,a.archive,a.inspector,a.inspector_sha256)),'missing-diagnostic-input')
    validator=audit.load_validator(workspace/VALIDATOR,pins[workspace/VALIDATOR])
    # Production fixture helper alone determines source; no public CLI injection or arbitrary media input.
    result=_evaluate(scratch=scratch,workspace=workspace,commit=commit,app=a.app,app_sha=a.app_sha256,archive=a.archive,origin=a.origin,inspector=a.inspector,inspector_sha=a.inspector_sha256,static=static,replay=replay,validator=validator,fixtures=fixture.verified_fixture_pair,probe=workspace/PROBE,license_path=workspace/'LICENSE',pins=pins,recheck_pins=repin,native=native_probe,default_absent=pipeline.default_mpv_absent)
    print(json.dumps(result,sort_keys=True));return 0

if __name__=='__main__':
    try:raise SystemExit(main())
    except ProbeFailure as e:
        print('Diagnostic candidate failed: '+e.phase+'; no distributable output.',file=sys.stderr);raise SystemExit(1)
    except (ValueError,OSError,subprocess.SubprocessError,zipfile.BadZipFile,RuntimeError) as e:
        print('Diagnostic candidate failed: '+local_failure_phase(e)+'; no distributable output.',file=sys.stderr);raise SystemExit(1)
