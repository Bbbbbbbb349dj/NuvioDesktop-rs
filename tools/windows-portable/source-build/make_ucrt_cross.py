"""Generate exact UCRT cross-file semantics using caller private project prefix."""
import argparse,pathlib
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--compiler-bin',type=pathlib.Path,required=True)
p.add_argument('--output',type=pathlib.Path,required=True)
a=p.parse_args()
root=a.compiler_bin.resolve(strict=True)
target='x86_64-w64-mingw32ucrt'
rows=[('c','gcc'),('cpp','g++'),('ar','ar'),('strip','strip'),('windres','windres'),('dlltool','dlltool')]
out=['[binaries]']
for key,tool in rows:
 path=root/f'{target}-{tool}'
 assert path.is_file() and all(v not in str(path) for v in ("'",'\n','\r','\\'))
 out.append(f"{key} = '{path}'")
out += ["pkg-config = '/usr/bin/pkg-config'",'','[host_machine]',"system = 'windows'","cpu_family = 'x86_64'","cpu = 'x86_64'","endian = 'little'",'','[properties]','needs_exe_wrapper = true']
with a.output.open('x') as f:f.write('\n'.join(out)+'\n')
