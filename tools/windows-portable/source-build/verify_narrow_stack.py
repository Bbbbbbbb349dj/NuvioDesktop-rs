"""Static PE/link evidence for independently source-built narrow software stack.
No package assembly, runtime execution, broad inbox or rights assertion.
"""
import argparse,hashlib,importlib.util,json,pathlib,re,struct,subprocess
# The .py, .json and parser are project-owned; target DLLs are never loaded.
if not __debug__:
 raise SystemExit("run without -O: assertions enforce the fixed trial identity")
HERE=pathlib.Path(__file__).resolve().parent
PIN="c60601cdd0fa2c621915537c9c675f81d680f5e969718b2487a7ed8ce6e60560"
OBJPIN="be5c822bc1d12c00676898d1fd8df57bf0e78ce9cd088bb453da7edd2de8d19c"
def digest(path):
 with path.open('rb') as f: return hashlib.file_digest(f,'sha256').hexdigest()
rp=HERE/'mpv-narrow-stack-static-receipt.json'
assert not rp.is_symlink() and digest(rp)==PIN,'unexpected narrow receipt'
receipt=json.loads(rp.read_bytes()); expected={d['name']:d for d in receipt['dlls']}
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--build-root',type=pathlib.Path,help='existing isolated narrow component build; omit for offline plan')
args=p.parse_args()
if args.build_root is None:
 print(json.dumps({'mode':'offline-plan','files':sorted(expected),'receipt_sha256':PIN},indent=2));raise SystemExit()
B=args.build_root.resolve(strict=True)
T='x86_64-w64-mingw32ucrt'
OBJ=B/'compiler-verify/sysroot/usr/bin'/f'{T}-objdump'
assert digest(OBJ)==OBJPIN, 'unexpected host objdump'
PE=HERE.parent/'sidecars/prepare.py'
spec=importlib.util.spec_from_file_location('bounded_pe',PE)
pe=importlib.util.module_from_spec(spec);spec.loader.exec_module(pe)
prefixes=[B/'mpv-ucrt-prefix',B/'ucrt-prefix',B/'placebo-ucrt-prefix',B/'winpthreads-ucrt-prefix',B/'subtitle/maintained/prefix']
dlls={};exports={};details={}
for prefix in prefixes:
 for item in sorted((prefix/'bin').glob('*.dll')):
  name=item.name.lower()
  assert name in expected and name not in dlls and not item.is_symlink()
  assert item.stat().st_size==expected[name]['bytes'] and digest(item)==expected[name]['sha256'], 'unexpected trial DLL bytes'
  assert 'pei-x86-64' in subprocess.check_output([str(OBJ),'-f',str(item)],text=True)
  meta=subprocess.check_output([str(OBJ),'-p',str(item)],text=True)
  names=pe.pe_imports(item.read_bytes(),True)
  normal={n.lower() for n in re.findall(r'DLL Name:\s*(\S+)',meta,re.I)}
  assert normal <= set(names)
  assert 'msvcrt.dll' not in names
  assert 'libgcc_s_seh-1.dll' not in names and 'libstdc++-6.dll' not in names
  exp=meta.split('[Ordinal/Name Pointer] Table',1)[1]
  exp=set(re.findall(r'^\s*\[\s*\d+\]\s+(?:\+base\[\s*\d+\]\s+[a-fA-F0-9]+\s+)?(\S+)$',exp,re.M))
  assert exp
  dlls[name]=dict(name=name,bytes=item.stat().st_size,sha256=hashlib.sha256(item.read_bytes()).hexdigest(),imports=names,normal_imports=sorted(normal),delay_only_imports=sorted(set(names)-normal),export_count=len(exp))
  exports[name]=exp;details[name]=meta
assert 'libmpv-2.dll' in dlls
required='client_api_version create initialize terminate_destroy set_option set_option_string command command_async set_property set_property_string get_property get_property_string observe_property wait_event wakeup free error_string request_log_messages render_context_create render_context_render render_context_set_update_callback render_context_report_swap render_context_free render_context_update'.split()
assert {'mpv_'+n for n in required}<=exports['libmpv-2.dll']
missing=[]; checked=[]
for consumer,row in dlls.items():
 for imported in row['imports']:
  if imported not in dlls:continue
  # Normal-import symbol verification for actual source-built edges.
  meta=details[consumer]
  m=re.search(r'DLL Name: '+re.escape(imported)+r'\n(.*?)(?:\n\n|\n\s*DLL Name:)',meta,re.I|re.S)
  if not m:
   missing.append((consumer,imported,'delay-or-ambiguous-symbol-table'));continue
  symbols=set(re.findall(r'^\s*[a-f0-9]+\s+<none>\s+[a-f0-9]+\s+(\S+)',m[1],re.M))
  if not symbols or not symbols<=exports[imported]:missing.append((consumer,imported,sorted(symbols-exports[imported])))
  else:checked.append(dict(consumer=consumer,provider=imported,checked_symbols=len(symbols)))
assert not missing,missing
reached=set();pending=['libmpv-2.dll']
while pending:
 name=pending.pop()
 if name in reached:continue
 reached.add(name)
 pending.extend(n for n in dlls[name]['imports'] if n in dlls)
assert reached==set(dlls),(reached,set(dlls)-reached)
external=sorted({n for d in dlls.values() for n in d['imports'] if n not in dlls})
result=dict(scope='Actual cross-link PE normal+delay import metadata only; unresolved external/system names listed, no Windows inbox certification, dynamic loads or runtime/rights verification.',dll_count=len(dlls),bytes=sum(r['bytes'] for r in dlls.values()),required_mpv_export_count=len(required),all_reachable=sorted(reached),internal_normal_import_symbol_checks=checked,external_unclassified_names=external,dlls=[dlls[n] for n in sorted(dlls)])
assert result==receipt,'reported observation does not match the fixed narrow receipt'
print(json.dumps({'dlls':len(reached),'bytes':result['bytes'],'verified_internal_named_imports':sum(c['checked_symbols'] for c in checked),'internal_edges':len(checked),'external_names_not_certified':len(external),'windows_executed':False},sort_keys=True))
