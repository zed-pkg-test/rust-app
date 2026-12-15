package reference

// Fixed one-transaction compact state snapshot, using actual etcd Raft
// snapshot transfer. Retains settlement state but no command history.
// Trusted storage, fixture enrollment, no production schema or transport.
import (
 "crypto/sha256"
 "encoding/json"
 "fmt"
 "path/filepath"
 "testing"
 pb "go.etcd.io/raft/v3/raftpb"

)
func compactState(t *testing.T,r *replica){
 t.Helper();ix:=r.disk.Hard.Commit;base:=r.disk.Snapshot.Metadata.Index
 if ix<=base{t.Fatal("nothing to compact")}
 state:=replayTx(t,r);if !validTxState(state){t.Fatal("invalid compact state")}
 term,e:=r.mem.Term(ix);must(t,e)
 body:=snapshotBody{Version:2,Index:ix,Term:term,State:&state}
 b,e:=json.Marshal(body);must(t,e)
 data,e:=json.Marshal(snapshotEnvelope{Body:body,Digest:sha256.Sum256(b)});must(t,e)
 if len(data)>snapshotMax{t.Fatal("snapshot too large")}
 conf:=fixedConf();s,e:=r.mem.CreateSnapshot(ix,&conf,data);must(t,e)
 r.disk.Snapshot=s;r.disk.Entries=append([]pb.Entry(nil),r.disk.Entries[ix-base:]...)
 must(t,validateDisk(r.disk));persist(t,r.path,r.id,r.disk);must(t,r.mem.Compact(ix))
 r.txBase=&state;r.applied=nil
}
func TestRaftCompactTransactionSnapshot(t *testing.T){
 c:=&cluster{t:t,nodes:map[uint64]*replica{},groups:map[uint64]int{}}
 root:=t.TempDir()
 for i:=uint64(1);i<=5;i++{c.nodes[i]=open(t,filepath.Join(root,fmt.Sprint(i)),i,true)}
 c.drain();must(t,c.nodes[1].raw.Campaign());c.drain()
 propose:=func(x txCommand){b,e:=json.Marshal(x);must(t,e);must(t,c.nodes[1].raw.Propose(b));c.drain()}
 check:=func(want txState){t.Helper();for i:=uint64(1);i<=5;i++{if got:=replayTx(t,c.nodes[i]);got!=want{t.Fatalf("node %d got %+v want %+v",i,got,want)}}}
 c.groups[5]=1
 propose(cmd("prepare",1));propose(cmd("prepare",2));propose(cmd("commit",0))
 for j:=0;j<20;j++{propose(cmd("prepare",1))}
 r:=c.nodes[1];compactState(t,r)
 if len(r.applied)!=0||len(r.disk.Entries)!=0{t.Fatal("history retained")}
 // Reopening before settlement must preserve unresolved obligations.
 recovered:=open(t,r.path,1,false)
 if got:=replayTx(t,recovered);got!=(txState{Prepared:3,Rejected:1}){t.Fatal("pending snapshot lost")}
 leader:=uint64(1)
 ix:=r.disk.Snapshot.Metadata.Index
 c.groups[5]=0
 for j:=0;j<30&&c.nodes[5].disk.Snapshot.Metadata.Index<ix;j++{c.tick(1)}
 if c.nodes[5].disk.Snapshot.Metadata.Index!=ix||c.nodes[5].txBase==nil{t.Fatal("pending snapshot not installed")}
 check(txState{Prepared:3,Rejected:1})
 submit:=func(x txCommand){b,e:=json.Marshal(x);must(t,e);must(t,c.nodes[leader].raw.Propose(b));c.drain()}
 c.groups[5]=1
 submit(cmd("prepare",3));submit(cmd("commit",0));submit(cmd("apply",1));submit(cmd("outbox",0))
 compactState(t,c.nodes[leader])
 ix=c.nodes[leader].disk.Snapshot.Metadata.Index
 c.groups[5]=0
 for j:=0;j<30&&c.nodes[5].disk.Snapshot.Metadata.Index<ix;j++{c.tick(1)}
 if c.nodes[5].disk.Snapshot.Metadata.Index!=ix{t.Fatal("partial snapshot not installed")}
 check(txState{Prepared:7,Decision:1,Applied:1,Rejected:2})
 submit(cmd("apply",1));submit(cmd("apply",2));submit(cmd("apply",3));submit(cmd("outbox",0))
 want:=txState{Prepared:7,Decision:1,Applied:7,Rejected:2,Outbox:true};check(want)
 for i:=uint64(1);i<=5;i++{p:=c.nodes[i].path;c.nodes[i]=open(t,p,i,false)};c.drain();check(want)
 t.Log("RAFT_COMPACT_TX_SNAPSHOT_PASS pending=1 partial=1 suffix=1 guest_atto=0")
}
