use cliffy_protocols::{storage::*,delta::{StateDelta, DeltaApplyError as E}, VectorClock as Clock}; use cliffy_core::GA3;use uuid::Uuid;
type T=[u64;3];fn id(i:usize)->Uuid{Uuid::from_u128(i as u128)} fn clock(t:T,pad:u64)->Clock{let mut c=Clock::new();for i in 0..4{let v=if i==3{0}else{t[i]};if v>0||pad&(1<<i)!=0{c.clocks.insert(id(i),v);}} c}
fn ticks(c:&Clock)->T{std::array::from_fn(|i|*c.clocks.get(&id(i)).unwrap_or(&0))}
fn le(a:T,b:T)->bool{(0..3).all(|i|a[i]<=b[i])}
fn next(t:T,i:usize)->T{let mut x=t;x[i]+=1;x}
#[derive(Copy,Clone,Debug)]struct Op{val:i64,src:usize,from:T,to:T}
#[derive(Default)]struct Model{base:(i64,T),ops:Vec<Op>,snaps:usize}
impl Model{
fn suffix(&self,t:T)->usize{self.ops.iter().take_while(|op|le(op.to,t)).count()}
fn run(&self,n:usize)->(i64,T){let(v,mut t)=self.base;let mut value=v;for op in self.ops.iter().take(n).skip(self.suffix(t)){assert_eq!(op.from[op.src],t[op.src]);assert!(le(op.from,t));t[op.src]+=1;value+=op.val;}(value,t)}
fn now(&self)->(i64,T){self.run(self.ops.len())}
fn save(&mut self,v:i64,t:T)->Result<(),E>{if self.ops.iter().skip(self.suffix(t)).any(|op|le(op.to,t)){return Err(E::SnapshotNotPrefix)}self.base=(v,t);self.snaps+=1;Ok(())}
fn compact(&mut self){self.base=self.now();self.ops.clear();self.snaps+=1;}
fn add(&mut self,op:Op)->Result<(),E>{let(_,t)=self.now();if next(op.from,op.src)!=op.to{return Err(E::NotOneTick)} if !le(op.from,t){return Err(E::MissingPrerequisite)}if op.from[op.src]!=t[op.src]{return Err(E::DuplicateOperation)}self.ops.push(op);Ok(())}
fn check(&self,s:&MemoryStore){let(v,t)=self.now();let r=recover_state(s).unwrap().unwrap();assert_eq!(r.state.scalar_part(),v as f64);assert_eq!(ticks(&r.clock),t);assert_eq!(s.get_current_state().unwrap().unwrap().scalar_part(),v as f64);let n=self.ops.len()-self.suffix(self.base.1);assert_eq!(s.stats().pending_operations,n);assert_eq!(s.stats().operation_count,self.ops.len());assert_eq!(s.stats().snapshot_count,self.snaps.min(3));assert_eq!(r.operations_replayed,n);assert_eq!(s.operations_since(&clock(self.base.1,9)).len(),n);assert!(s.operations_since(&clock(t,15)).is_empty());assert_eq!(s.load_latest_snapshot().unwrap().state.scalar_part(),self.base.0 as f64);}
}
fn main(){let mut counts=[0;13];for seed in 1..=240{let mut rng=seed as u64;let mut pick=|n:u64|->usize{rng=rng.wrapping_mul(2862933555777941757).wrapping_add(3037000493);((rng>>23)%n)as usize};let mut s=MemoryStore::with_config(MemoryStoreConfig{max_snapshots:3,max_operations_before_compact:4,auto_compact:seed%3==1});let mut m=Model::default();m.save(9,[0;3]).unwrap();s.save_snapshot(&GA3::scalar(9.),&clock([0;3],15)).unwrap();for j in 0..128{let(v,t)=m.now();let k=pick(16);let i=pick(3);let z=(i+1)%3;let n=m.ops.len();let r=pick((n-m.suffix(m.base.1)+1)as u64)+m.suffix(m.base.1);let (mut q,u)=m.run(r);
if k==15{m.compact();s.compact().unwrap();counts[9]+=1;}
else if k>=12{let w=if k==12&&n>0 {let a=m.ops[pick(n as u64)].to;if le(m.base.1,a)&&!m.ops.iter().skip(m.suffix(a)).any(|op|le(op.to,a)){u}else if m.ops.iter().skip(m.suffix(a)).any(|op|le(op.to,a)){a}else{u}}else{u};if k==13{q+=547;counts[6]+=1;}let expected=m.save(q,w);let got=s.save_snapshot(&GA3::scalar(q as f64),&clock(w,pick(16)as u64));assert_eq!(got,expected,"seed {seed} step {j} snapshot {w:?}");counts[if got.is_err(){7}else{8}]+=1;}
else{let mut from=t;match k{0|1=>{if t[i]>0{from[i]=pick(t[i])as u64;counts[10]+=1;}from[z]=0;},2=>{from[z]+=1;},3|4=>{from[z]=0;},5=>from=u,_=>{}}let mut to=next(from,i);match k{6=>to[i]+=1,7=>to=from,8=>to[z]+=1,_=>{}}let val=pick(11)as i64-4;let op=Op{val,src:i,from,to};let d=StateDelta::additive(GA3::scalar(val as f64),clock(from,pick(16)as u64),clock(to,pick(16)as u64),id(i));let expected=m.add(op);let got=s.append_operation(d);assert_eq!(got,expected,"seed {seed} step {j} {op:?} on {v}@{t:?}");counts[match got{Ok(_)=>0,Err(E::NotOneTick)=>1,Err(E::DuplicateOperation)=>2,Err(E::MissingPrerequisite)=>3,_=>panic!()}]+=1;if seed%3==1&&m.ops.len()==4{m.compact();counts[4]+=1;}}
m.check(&s);if seed%3==2{m.compact();s.compact().unwrap();m.check(&s);counts[5]+=1;}if j%5==0{let(v,t)=m.now();m.save(v,t).unwrap();s.save_snapshot(&GA3::scalar(v as f64),&clock(t,15)).unwrap();m.check(&s);counts[11]+=1;}}}
println!("240*128 counts ok,shape,duplicate,missing,auto,everyStep,wrong,nonprefix,prefix,explicit,ancestor,resave: {counts:?}");}
