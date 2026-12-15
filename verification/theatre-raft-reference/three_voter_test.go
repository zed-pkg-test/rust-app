package reference

import (
 "fmt"
 "path/filepath"
 "testing"

 raft "go.etcd.io/raft/v3"
 pb "go.etcd.io/raft/v3/raftpb"
)

// Fixed roster fixtures only. Three-voter snapshots are deliberately not
// supported by the existing five-voter snapshot codec. Without a snapshot,
// the complete committed bootstrap prefix binds the configured membership.
func validateFixedRoster(d disk,n uint64)error{
 if n!=3&&n!=5{return fmt.Errorf("invalid fixed roster")}
 if d.Snapshot.Metadata.Index!=0{
  if n!=5{return fmt.Errorf("three-voter snapshot unsupported")}
  _,e:=decodeSnapshotBody(d.Snapshot);return e
 }
 if d.Hard.Commit<n||uint64(len(d.Entries))<n{return fmt.Errorf("incomplete committed bootstrap")}
 for i,e:=range d.Entries{
  if uint64(i)<n{
   var change pb.ConfChange
   if e.Index!=uint64(i)+1||e.Type!=pb.EntryConfChange||change.Unmarshal(e.Data)!=nil||change.Type!=pb.ConfChangeAddNode||change.NodeID!=uint64(i)+1{return fmt.Errorf("wrong bootstrap roster")}
  }else if e.Type!=pb.EntryNormal{return fmt.Errorf("unexpected dynamic membership")}
 }
 return nil
}

func TestThreeVoterFixedRoster(t *testing.T){
 c:=&cluster{t:t,nodes:map[uint64]*replica{},groups:map[uint64]int{}}
 dir:=t.TempDir()
 for i:=uint64(1);i<=3;i++{c.nodes[i]=openFixed(t,filepath.Join(dir,fmt.Sprint(i)),i,true,3)}
 c.drain();must(t,c.nodes[1].raw.Campaign());c.drain()
 if c.nodes[1].raw.Status().RaftState!=raft.StateLeader{t.Fatal("no leader")}
 must(t,c.nodes[1].raw.Propose([]byte("initial")));c.drain();c.assertPrefix("initial")
 for _,r:=range c.nodes{must(t,validateFixedRoster(r.disk,3));if validateFixedRoster(r.disk,5)==nil{t.Fatal("wrong roster admitted")}}
 c.groups[2]=1;c.groups[3]=1
 must(t,c.nodes[1].raw.Propose([]byte("forbidden")));c.drain();c.assertPrefix("initial")
 c.nodes[1].raw.ReadIndex([]byte("minority"));c.drain()
 if _,ok:=c.nodes[1].reads["minority"];ok{t.Fatal("minority read")}
 var leader uint64
 for j:=0;j<100&&leader==0;j++{c.tick(1);for _,i:=range []uint64{2,3}{if c.nodes[i].raw.Status().RaftState==raft.StateLeader{leader=i;break}}}
 if leader==0{t.Fatal("majority did not elect")}
 must(t,c.nodes[leader].raw.Propose([]byte("majority")));c.drain()
 for _,i:=range []uint64{2,3}{if fmt.Sprint(c.nodes[i].applied)!="[initial majority]"{t.Fatal("majority not applied")}}
 if fmt.Sprint(c.nodes[1].applied)!="[initial]"{t.Fatal("minority committed")}
 c.nodes[leader].raw.ReadIndex([]byte("majority"));c.drain()
 if ix:=c.nodes[leader].reads["majority"];ix==0||ix>c.nodes[leader].disk.Hard.Commit{t.Fatal("missing applied read barrier")}
 for i:=uint64(1);i<=3;i++{c.groups[i]=0}
 c.tick(5);c.assertPrefix("initial","majority")
 for i:=uint64(1);i<=3;i++{p:=c.nodes[i].path;c.nodes[i]=openFixed(t,p,i,false,3)}
 c.drain();c.assertPrefix("initial","majority")
 for _,r:=range c.nodes{if len(r.reads)!=0{t.Fatal("volatile read recovered")}}
 t.Log("RAFT_THREE_VOTER_PASS voters=3 quorum=2 minority_denied=1 readindex=1 restart=3 wrong_roster=1 guest_atto=0")
}
