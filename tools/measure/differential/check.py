import sys,struct,math,collections,pathlib,decimal
from decimal import Decimal as D
decimal.getcontext().prec=100
def data(what):
 d={}
 for s in open(pathlib.Path(sys.argv[1])/what/'out'):
  if '/' in s.split()[0]:
   tag,_,v=s.rstrip().partition(' ');d[tag]=v
 return d
a,b=data('base'),data('head')
def tofp(h):return struct.unpack('>d',bytes.fromhex(h))[0]
def vals(s):return [tofp(x) for x in s.partition(' values=')[0].removeprefix('bits=').split()]
def dist(n,m):
 if n==m:return 0
 return abs(int.from_bytes(struct.pack('>d',n),'big')-int.from_bytes(struct.pack('>d',m),'big')) if n*m>=0 else math.inf
for tag in ('rotor','typed','obs','limit','force','spring','extra','norm','grid'):
 keys=[k for k in a if k.startswith(tag+'/')];diffs=[k for k in keys if a[k]!=b[k]]
 print(tag,'changed',len(diffs),'/',len(keys))
 if tag=='grid':
  d=collections.Counter(abs(int(a[k],16)-int(b[k],16)) for k in keys);print('distances',d);key=next(k for k in diffs if abs(int(a[k],16)-int(b[k],16))==max(d));print(key,a[key],b[key],tofp(a[key]),tofp(b[key]));continue
 if tag=='norm':
  f=[k for k in keys if math.isfinite(tofp(a[k].split()[0])) and math.isfinite(tofp(b[k].split()[0]))];print('both finite',len(f),'changed',sum(a[k]!=b[k] for k in f));
  for k in diffs:print(k,a[k],b[k]);continue
 if tag in ('typed','obs','rotor'):
  cases=[(k,i,n,m,dist(n,m)) for k in diffs for i,(n,m) in enumerate(zip(vals(a[k]),vals(b[k]))) if n!=m];print('max distances away from zero',max((d for k,i,n,m,d in cases if max(abs(n),abs(m))>1e-15),default=0));print('over 16:',[(k,i,n,m,d) for k,i,n,m,d in cases if d>16]);continue
 if tag in ('limit','force','spring'):
  if tag=='spring': print('r1 range',keys[:11],'changed',len(set(keys[:11])&set(diffs)))
  for k in keys: print(k,vals(a[k])[1],vals(b[k])[1])
  continue
 for k in diffs:print(k, a[k], b[k])
for k in b:
 if k.startswith('reflect/'):
  xyz=list(map(float,k[8:].split(','))); xyz=[D(x) for x in xyz]
  if not all(x.is_finite() for x in xyz) or not any(xyz):ref=[1.,0.,0.]
  else:ref=[float(x/sum(x*x for x in xyz).sqrt()) for x in xyz]
  got=[vals(b[k])[i] for i in (1,2,4)];print(k,'base',[vals(a[k])[i] for i in (1,2,4)],'head',got,'exact->rounded',ref,'ulps',[dist(n,m) for n,m in zip(got,ref)])
for e in (-750,-745):print('reference',e,float(D(1e300)*D(e).exp()))
