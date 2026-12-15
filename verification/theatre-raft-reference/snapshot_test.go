package reference

// Actual etcd Raft snapshot transfer, fixed trusted five-voter configuration.
// This snapshot retains the application command history (not compacted state).
// Integrity digest detects accidental corruption, not a malicious store.
import (
 pb "go.etcd.io/raft/v3/raftpb"
 "fmt"
 "path/filepath"
 "testing"

)
func compactReplica(t *testing.T,r *replica){
 t.Helper();if r.txBase!=nil{t.Fatal("cannot use command-history snapshot after compact transaction state")};ix:=r.disk.Hard.Commit;base:=r.disk.Snapshot.Metadata.Index
 if ix<=base{t.Fatal("nothing to compact")}
 term,e:=r.mem.Term(ix);must(t,e)
 data,e:=encodeSnapshot(ix,term,r.applied);must(t,e)
 conf:=fixedConf();s,e:=r.mem.CreateSnapshot(ix,&conf,data);must(t,e)
 r.disk.Snapshot=s;r.disk.Entries=append([]pb.Entry(nil),r.disk.Entries[ix-base:]...)
 must(t,validateDisk(r.disk));persist(t,r.path,r.id,r.disk);must(t,r.mem.Compact(ix))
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
