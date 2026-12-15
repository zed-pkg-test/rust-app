package reference

// Host fixture: actual durable balance mutation before signing application
// receipts. Committed authority comes from the existing local Raft replay,
// not a production remote capability. One immutable scoped transaction.
import (
 "encoding/json"
 "fmt"
 "os"
 "path/filepath"
 "testing"
 "go.etcd.io/raft/v3"
)

type resourceState struct {
 Scope string
 ID uint8
 Balance int64
 Prepared bool
 Applied bool
}
func writeEffect(t *testing.T,path string,v any) {
 t.Helper()
 b,e:=json.Marshal(v);must(t,e)
 f,e:=os.CreateTemp(filepath.Dir(path),".effect-");must(t,e)
 name:=f.Name();defer os.Remove(name)
 _,e=f.Write(b);must(t,e);must(t,f.Sync());must(t,f.Close())
 must(t,os.Rename(name,path))
 d,e:=os.Open(filepath.Dir(path));must(t,e);must(t,d.Sync());must(t,d.Close())
}
func loadResource(t *testing.T,path string,i uint8) resourceState {
 t.Helper();b,e:=os.ReadFile(path);must(t,e)
 var s resourceState;must(t,json.Unmarshal(b,&s))
 if s.Scope!=cmd("commit",0).Scope||s.ID!=i||s.Applied&&!s.Prepared {t.Fatal("wrong resource identity")}
 return s
}
func durablePrepare(t *testing.T,path string,i uint8) txCommand{
 s:=loadResource(t,path,i)
 if !s.Prepared {s.Prepared=true;writeEffect(t,path,s)}
 return cmd("prepare",i)
}
func durableApply(t *testing.T,path string,i uint8,authority txState,loseReply bool)(txCommand,bool){
 if authority.Decision!=1||authority.Prepared!=7{return txCommand{},false}
 s:=loadResource(t,path,i);if !s.Prepared{return txCommand{},false}
 if !s.Applied{
  switch i{case 1:s.Balance-=7;case 2:s.Balance+=7}
  if s.Balance<0{t.Fatal("negative balance")}
  s.Applied=true;writeEffect(t,path,s)
 }
 if loseReply{return txCommand{},false} // durable commit before reply loss
 return cmd("apply",i),true
}
type subscriberState struct {Scope string; Count int; Seen bool}
func deliver(t *testing.T,path string,authority txState) bool{
 if authority.Decision!=1||authority.Applied!=7||!authority.Outbox{return false}
 b,e:=os.ReadFile(path);must(t,e);var s subscriberState;must(t,json.Unmarshal(b,&s))
 if s.Scope!=cmd("commit",0).Scope||s.Count<0||s.Count>1||s.Seen!=(s.Count==1){t.Fatal("invalid subscriber state")}
 if !s.Seen{s.Seen=true;s.Count++;writeEffect(t,path,s)}
 return true
}
func TestRaftDurableResourceEffects(t *testing.T){
 c:=&cluster{t:t,nodes:map[uint64]*replica{},groups:map[uint64]int{}}
 root:=t.TempDir()
 for i:=uint64(1);i<=5;i++{c.nodes[i]=open(t,filepath.Join(root,fmt.Sprint(i)),i,true)}
 c.drain();must(t,c.nodes[1].raw.Campaign());c.drain()
 leader:=uint64(1)
 propose:=func(x txCommand){b,e:=json.Marshal(x);must(t,e);must(t,c.nodes[leader].raw.Propose(b));c.drain()}
 authority:=func()txState{return replayTx(t,c.nodes[leader])}
 paths:=[]string{"",filepath.Join(root,"resource1"),filepath.Join(root,"resource2"),filepath.Join(root,"resource3")}
 for i:=uint8(1);i<=3;i++{s:=resourceState{Scope:cmd("commit",0).Scope,ID:i};if i==1{s.Balance=100};writeEffect(t,paths[i],s)}
 sub:=filepath.Join(root,"subscriber");writeEffect(t,sub,subscriberState{Scope:cmd("commit",0).Scope})
 propose(durablePrepare(t,paths[1],1));propose(durablePrepare(t,paths[2],2))
 if _,ok:=durableApply(t,paths[1],1,authority(),false);ok{t.Fatal("effect before commit")}
 propose(durablePrepare(t,paths[3],3));propose(cmd("commit",0))
 if _,ok:=durableApply(t,paths[1],1,authority(),true);ok{t.Fatal("lost reply unexpectedly received")}
 if s:=loadResource(t,paths[1],1);s.Balance!=93||!s.Applied{t.Fatal("effect not durable")}
 if authority().Applied!=0||deliver(t,sub,authority()){t.Fatal("early subscriber delivery")}
 // Isolate former leader; new leader reconstructs authority from committed log.
 for _,i:=range []uint64{3,4,5}{c.groups[i]=1}
 leader=0
 for j:=0;j<100&&leader==0;j++{c.tick(1);for _,i:=range []uint64{3,4,5}{if c.nodes[i].raw.Status().RaftState==raft.StateLeader{leader=i;break}}}
 if leader==0{t.Fatal("no takeover")}
 for i:=uint8(1);i<=3;i++{v,ok:=durableApply(t,paths[i],i,authority(),false);if !ok{t.Fatal("missing receipt")};propose(v);propose(v)}
 propose(cmd("outbox",0))
 if !deliver(t,sub,authority())||!deliver(t,sub,authority()){t.Fatal("subscriber delivery")}
 for i:=uint8(1);i<=3;i++{s:=loadResource(t,paths[i],i);want:=int64(0);if i==1{want=93};if i==2{want=7};if !s.Applied||s.Balance!=want{t.Fatal("duplicate/lost mutation")}}
 var ss subscriberState;b,e:=os.ReadFile(sub);must(t,e);must(t,json.Unmarshal(b,&ss));if ss.Count!=1||!ss.Seen{t.Fatal("duplicate subscriber effect")}
 for i:=uint64(1);i<=5;i++{c.groups[i]=0};c.tick(5)
 for i:=uint64(1);i<=5;i++{p:=c.nodes[i].path;c.nodes[i]=open(t,p,i,false)};c.drain()
 for i:=uint64(1);i<=5;i++{if s:=replayTx(t,c.nodes[i]);s.Prepared!=7||s.Applied!=7||!s.Outbox||s.Rejected!=0{t.Fatal("lost committed settlement")}}
 t.Log("RAFT_DURABLE_EFFECT_PASS resources=3 lost_reply=1 subscriber_effect=1 guest_atto=0")
}
