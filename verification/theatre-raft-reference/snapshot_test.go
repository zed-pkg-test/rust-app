package reference

// Actual etcd Raft snapshot transfer, fixed trusted five-voter configuration.
// This snapshot retains the application command history (not compacted state).
// Integrity digest detects accidental corruption, not a malicious store.
import (
 "crypto/sha256"
 "encoding/json"
 "fmt"
 "path/filepath"
 "reflect"
 "testing"

 raft "go.etcd.io/raft/v3"
 pb "go.etcd.io/raft/v3/raftpb"
)
const snapshotMax=1<<20
type snapshotBody struct{
 Version uint8
 Index uint64
 Term uint64
 Commands []string
}
type snapshotEnvelope struct{
 Body snapshotBody
 Digest [32]byte
}
func fixedConf() pb.ConfState{return pb.ConfState{Voters:[]uint64{1,2,3,4,5}}}
func encodeSnapshot(index,term uint64,commands []string)([]byte,error){
 body:=snapshotBody{Version:1,Index:index,Term:term,Commands:commands}
 b,e:=json.Marshal(body);if e!=nil{return nil,e}
 result,e:=json.Marshal(snapshotEnvelope{Body:body,Digest:sha256.Sum256(b)})
 if len(result)>snapshotMax{return nil,fmt.Errorf("snapshot too large")}
 return result,e
}
func decodeSnapshot(s pb.Snapshot)([]string,error){
 if s.Metadata.Index==0||s.Metadata.Term==0||!reflect.DeepEqual(s.Metadata.ConfState,fixedConf())||len(s.Data)>snapshotMax{return nil,fmt.Errorf("snapshot metadata")}
 var v snapshotEnvelope
 if e:=json.Unmarshal(s.Data,&v);e!=nil{return nil,e}
 b,e:=json.Marshal(v.Body);if e!=nil{return nil,e}
 if v.Digest!=sha256.Sum256(b)||v.Body.Version!=1||v.Body.Index!=s.Metadata.Index||v.Body.Term!=s.Metadata.Term||uint64(len(v.Body.Commands))>s.Metadata.Index{return nil,fmt.Errorf("snapshot integrity")}
 return v.Body.Commands,nil
}
func validateDisk(d disk)error{
 base,term:=d.Snapshot.Metadata.Index,d.Snapshot.Metadata.Term
 if base>d.Hard.Commit||d.Hard.Commit-base>uint64(len(d.Entries)){return fmt.Errorf("invalid durable commit index")}
 for i,e:=range d.Entries {
  if base==^uint64(0)||uint64(i)>=^uint64(0)-base||e.Index!=base+uint64(i)+1||e.Term<term||e.Term>d.Hard.Term||e.Term==0{return fmt.Errorf("invalid log continuity")}
  term=e.Term
 }
 return nil
}
func compactReplica(t *testing.T,r *replica){
 t.Helper();ix:=r.disk.Hard.Commit;base:=r.disk.Snapshot.Metadata.Index
 if ix<=base{t.Fatal("nothing to compact")}
 term,e:=r.mem.Term(ix);must(t,e)
 data,e:=encodeSnapshot(ix,term,r.applied);must(t,e)
 conf:=fixedConf();s,e:=r.mem.CreateSnapshot(ix,&conf,data);must(t,e)
 r.disk.Snapshot=s;r.disk.Entries=append([]pb.Entry(nil),r.disk.Entries[ix-base:]...)
 must(t,validateDisk(r.disk));persist(t,r.path,r.disk);must(t,r.mem.Compact(ix))
}
func TestRaftSnapshotTransferAndReopen(t *testing.T){
 c:=&cluster{t:t,nodes:map[uint64]*replica{},groups:map[uint64]int{}}
 root:=t.TempDir()
 for i:=uint64(1);i<=5;i++{c.nodes[i]=open(t,filepath.Join(root,fmt.Sprint(i)),i,true)}
 c.drain();must(t,c.nodes[1].raw.Campaign());c.drain()
 c.groups[5]=1
 for _,v:=range []string{"prepare/all","decision/commit","applied/one"}{must(t,c.nodes[1].raw.Propose([]byte(v)));c.drain()}
 r:=c.nodes[1];compactReplica(t,r);index:=r.disk.Snapshot.Metadata.Index
 if len(r.disk.Entries)!=0||index==0{t.Fatal("log was not compacted")}
 bad:=r.disk.Snapshot;bad.Data=append([]byte(nil),bad.Data...);bad.Data[len(bad.Data)/2]^=1
 if _,e:=decodeSnapshot(bad);e==nil{t.Fatal("corrupt snapshot accepted")}
 bad=r.disk.Snapshot;bad.Metadata.Index++
 if _,e:=decodeSnapshot(bad);e==nil{t.Fatal("wrong index accepted")}
 bad=r.disk.Snapshot;bad.Metadata.ConfState.Voters=[]uint64{1,2,3}
 if _,e:=decodeSnapshot(bad);e==nil{t.Fatal("wrong roster accepted")}
 // Leader still active; lagging replica must receive an actual MsgSnap.
 must(t,r.raw.Propose([]byte("applied/all")));c.drain()
 c.groups[5]=0
 for j:=0;j<30&&c.nodes[5].disk.Snapshot.Metadata.Index<index;j++{c.tick(1)}
 if c.nodes[5].disk.Snapshot.Metadata.Index!=index{t.Fatal("no installed snapshot")}
 c.tick(3);c.assertPrefix("prepare/all","decision/commit","applied/one","applied/all")
 for i:=uint64(1);i<=5;i++{p:=c.nodes[i].path;c.nodes[i]=open(t,p,i,false)};c.drain()
 c.assertPrefix("prepare/all","decision/commit","applied/one","applied/all")
 t.Log("RAFT_SNAPSHOT_TRANSFER_PASS replicas=5 installed=1 compacted=1 corruption=3 guest_atto=0")
}
