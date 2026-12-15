package reference

// Real SIGKILL before/after a durable effect, on the existing fixture resource
// store. Parent supplies a committed authority from actual Raft log replay.
// The local control channel is trusted; this is not a remote capability API.
import (
 "encoding/json"
 "fmt"
 "os"
 "os/exec"
 "path/filepath"
 "strconv"
 "syscall"
 "testing"

 "go.etcd.io/raft/v3"
)
func TestResourceCrashWorker(t *testing.T){
 if os.Getenv("ATTO_EFFECT_WORKER")!="1"{return}
 path:=os.Getenv("ATTO_EFFECT_PATH")
 i,e:=strconv.ParseUint(os.Getenv("ATTO_EFFECT_ID"),10,8);must(t,e)
 var authority txState
 must(t,json.Unmarshal([]byte(os.Getenv("ATTO_EFFECT_AUTH")), &authority))
 if authority.Decision!=1||authority.Prepared!=7{t.Fatal("uncommitted authority")}
 s:=loadResource(t,path,uint8(i))
 if !s.Prepared||s.Applied{t.Fatal("unexpected initial state")}
 switch os.Getenv("ATTO_EFFECT_CUT"){
 case "before":
 case "after":
  if _,ok:=durableApply(t,path,uint8(i),authority,true);ok{t.Fatal("unexpected reply")}
 default:t.Fatal("unknown cut")
 }
 must(t,syscall.Kill(os.Getpid(),syscall.SIGKILL))
 t.Fatal("survived SIGKILL")
}
func TestResourceEffectProcessCrashCuts(t *testing.T){
 exe,e:=os.Executable();must(t,e)
 for _,cut:=range []string{"before","after"}{t.Run(cut,func(t *testing.T){
  c:=&cluster{t:t,nodes:map[uint64]*replica{},groups:map[uint64]int{}}
  root:=t.TempDir()
  for i:=uint64(1);i<=5;i++{c.nodes[i]=open(t,filepath.Join(root,fmt.Sprint(i)),i,true)}
  c.drain();must(t,c.nodes[1].raw.Campaign());c.drain()
  leader:=uint64(1)
  propose:=func(x txCommand){b,e:=json.Marshal(x);must(t,e);must(t,c.nodes[leader].raw.Propose(b));c.drain()}
  paths:=[]string{"",filepath.Join(root,"resource1"),filepath.Join(root,"resource2"),filepath.Join(root,"resource3")}
  for i:=uint8(1);i<=3;i++{s:=resourceState{Scope:cmd("commit",0).Scope,ID:i};if i==1{s.Balance=100};writeEffect(t,paths[i],s);propose(durablePrepare(t,paths[i],i))}
  propose(cmd("commit",0))
  auth:=replayTx(t,c.nodes[leader]);b,e:=json.Marshal(auth);must(t,e)
  child:=exec.Command(exe,"-test.run=^TestResourceCrashWorker$")
  child.Env=append(os.Environ(),"ATTO_EFFECT_WORKER=1","ATTO_EFFECT_PATH="+paths[1],"ATTO_EFFECT_ID=1","ATTO_EFFECT_AUTH="+string(b),"ATTO_EFFECT_CUT="+cut)
  output,e:=child.CombinedOutput()
  killed,ok:=e.(*exec.ExitError)
  if !ok||killed.Sys().(syscall.WaitStatus).Signal()!=syscall.SIGKILL{t.Fatalf("expected SIGKILL, got %v %s",e,output)}
  s:=loadResource(t,paths[1],1)
  if cut=="before"&&(s.Applied||s.Balance!=100)||cut=="after"&&(!s.Applied||s.Balance!=93){t.Fatalf("wrong durable cut state %+v",s)}
  if replayTx(t,c.nodes[leader]).Applied!=0{t.Fatal("lost reply was recorded")}
  for _,i:=range []uint64{3,4,5}{c.groups[i]=1}
  leader=0
  for j:=0;j<100&&leader==0;j++{c.tick(1);for _,i:=range []uint64{3,4,5}{if c.nodes[i].raw.Status().RaftState==raft.StateLeader{leader=i;break}}}
  if leader==0{t.Fatal("no takeover")}
  for i:=uint8(1);i<=3;i++{v,ok:=durableApply(t,paths[i],i,replayTx(t,c.nodes[leader]),false);if !ok{t.Fatal("no recovered receipt")};propose(v)}
  propose(cmd("outbox",0))
  sub:=filepath.Join(root,"subscriber");writeEffect(t,sub,subscriberState{Scope:cmd("commit",0).Scope})
  if !deliver(t,sub,replayTx(t,c.nodes[leader]))||!deliver(t,sub,replayTx(t,c.nodes[leader])){t.Fatal("outbox failure")}
  if loadResource(t,paths[1],1).Balance!=93||loadResource(t,paths[2],2).Balance!=7{t.Fatal("duplicate or missing effect")}
  for i:=uint64(1);i<=5;i++{c.groups[i]=0};c.tick(5)
  for i:=uint64(1);i<=5;i++{if s:=replayTx(t,c.nodes[i]);s.Decision!=1||s.Applied!=7||!s.Outbox{t.Fatal("settlement divergence")}}
  t.Log("RAFT_RESOURCE_SIGKILL_PASS cut="+cut+" guest_atto=0")
 })}
}
