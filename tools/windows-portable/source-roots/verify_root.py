#!/usr/bin/env python3
"""Bounded inert tar verification against complete Git SHA-1 tree metadata.
No extraction, execution, or content logging. Metadata-only receipt.
"""
import hashlib, tarfile, pathlib, re, json, stat, io
HEX40=re.compile('[0-9a-f]{40}\\Z')
MAX_UNPACKED=512*1024*1024; MAX_MEMBER=64*1024*1024; MAX_ENTRIES=50000

def need(ok,msg):
 if not ok: raise ValueError(msg)

def validpath(p):
 return bool(p) and not p.startswith('/') and '\\' not in p and not any(q in ('','.','..') for q in p.split('/')) and '\x00' not in p

def gitblob(d): return hashlib.sha1(f'blob {len(d)}\0'.encode()+d).hexdigest()

def verify_tree(entries,root_sha):
 """Recompute nested tree object ids, binding every listed blob to root."""
 need(len(entries)<=MAX_ENTRIES,'tree count limit'); table={}; children={'':[]}
 for x in entries:
  p=x['path']; need(validpath(p),'invalid tree path');need(p not in table,'duplicate tree path'); need(HEX40.fullmatch(x['sha']),'invalid object id')
  mode=x['mode']; typ=x['type'];need((mode,typ) in {('040000','tree'),('100644','blob'),('100755','blob'),('120000','blob'),('160000','commit')},'unsupported tree mode')
  table[p]=x; parent,_,name=p.rpartition('/');children.setdefault(parent,[]).append((name,mode,x['sha']))
  if typ=='tree':children.setdefault(p,[])
 for parent, items in children.items():
  if parent:need(parent in table and table[parent]['type']=='tree','missing tree parent')
  buf=b''
  for name,mode,sha in sorted(items,key=lambda a:a[0].encode('utf-8')+(b'/' if a[1]=='040000' else b'')):
   buf+=mode.lstrip('0').encode()+b' '+name.encode('utf-8')+b'\0'+bytes.fromhex(sha)
  actual=hashlib.sha1(f'tree {len(buf)}\0'.encode()+buf).hexdigest()
  need(actual==(table[parent]['sha'] if parent else root_sha),'tree object mismatch')
 return table

def verify_tar(stream,entries,root_sha,prefix):
 table=verify_tree(entries,root_sha);seen=set(); dirs=set(); hashes={}; gitlinks=[]; total=0; count=0
 need(validpath(prefix) and '/' not in prefix,'invalid prefix')
 with tarfile.open(fileobj=stream,mode='r|gz') as tar:
  for m in tar:
   count+=1;need(count<=MAX_ENTRIES,'entry count limit')
   name=m.name.rstrip('/')
   if name==prefix:need(m.isdir() and not dirs,'invalid root');dirs.add('');continue
   need(name.startswith(prefix+'/'),'wrong archive prefix');p=name[len(prefix)+1:];need(validpath(p),'invalid archive path');need(p not in seen and p not in dirs,'duplicate archive path')
   row=table.get(p);need(row is not None,'untracked archive entry');mode=row['mode']
   if m.isdir():need(mode in ('040000','160000'),'unexpected directory');dirs.add(p);continue
   need(mode in ('100644','100755','120000'),'invalid member type')
   if mode=='120000':need(m.issym(),'expected symlink metadata');d=m.linkname.encode('utf-8')
   else:
    need(m.isreg() and not m.issparse(),'expected ordinary regular member');need(0<=m.size<=MAX_MEMBER,'member size limit');total+=m.size;need(total<=MAX_UNPACKED,'expanded byte limit')
    need(bool(m.mode&0o111)==(mode=='100755'),'executable bit mismatch');need(m.size==row['size'],'blob length mismatch');d=tar.extractfile(m).read(m.size+1);need(len(d)==m.size,'short member')
   need(gitblob(d)==row['sha'],'blob hash mismatch: '+p);seen.add(p);hashes[p]=hashlib.sha256(d).hexdigest()
 missing=sorted(p for p,x in table.items() if x['type']=='blob' and p not in seen)
 gitlinks=sorted([{'path':p,'gitlink':x['sha'],'empty_directory_present':p in dirs} for p,x in table.items() if x['type']=='commit'],key=lambda x:x['path'])
 return {'tree_sha1':root_sha,'entries':count,'matched_blobs':len(seen),'matched_regular':sum(table[p]['mode']!='120000' for p in seen),'matched_symlinks':sum(table[p]['mode']=='120000' for p in seen),'expanded_regular_bytes':total,'missing_blobs':missing,'gitlinks':gitlinks,'all_tracked_blob_bytes_match':not missing,'selected_sha256':{p:hashes[p] for p in sorted(hashes) if p.startswith(('ci/','build','COPYING','LICENSE','NOTICE','configure','meson.build','.gitmodules','.gitattributes'))}}
