// Fixed five-replica host witness using the reviewed etcd Raft library.
// In-process deterministic message delivery; separate durable files; no
// production transport, dynamic membership, compact application state or Atto guest.
package reference

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"testing"

	raft "go.etcd.io/raft/v3"
	pb "go.etcd.io/raft/v3/raftpb"
)

type replica struct {
	id uint64
	raw *raft.RawNode
	mem *raft.MemoryStorage
	path string
	disk disk
	applied []string
	txBase *txState
	reads map[string]uint64
}
type cluster struct {
	t *testing.T
	nodes map[uint64]*replica
	groups map[uint64]int
	queue []pb.Message
}
func must(t *testing.T, err error) {t.Helper();if err!=nil {t.Fatal(err)}}
func persistFile(t *testing.T,path string,d disk){
	t.Helper()
	b,err:=json.Marshal(d);must(t,err)
	f,err:=os.CreateTemp(filepath.Dir(path),".raft-");must(t,err)
	name:=f.Name();defer os.Remove(name)
	_,err=f.Write(b);must(t,err);must(t,f.Sync());must(t,f.Close())
	must(t,os.Rename(name,path))
	dir,err:=os.Open(filepath.Dir(path));must(t,err);must(t,dir.Sync());must(t,dir.Close())
}
func open(t *testing.T,path string,id uint64,fresh bool)*replica{
 return openFixed(t,path,id,fresh,5)
}
func openFixed(t *testing.T,path string,id uint64,fresh bool,n uint64)*replica{
	t.Helper()
	if (n!=3&&n!=5)||id<1||id>n{t.Fatal("invalid fixed roster")}
	r:=&replica{id:id,mem:raft.NewMemoryStorage(),path:path,reads:map[string]uint64{}}
	if fresh && sqliteMode(){must(t,sqliteCreate(path,id))}
	if !fresh{
		if sqliteMode(){d,err:=sqliteLoad(path,id);must(t,err);r.disk=d}else{b,err:=os.ReadFile(path);must(t,err);must(t,json.Unmarshal(b,&r.disk))}
		must(t,validateFixedRoster(r.disk,n))
		if !raft.IsEmptySnap(r.disk.Snapshot){
			body,err:=decodeSnapshotBody(r.disk.Snapshot);must(t,err)
			if r.disk.Snapshot.Metadata.Index>r.disk.Hard.Commit{t.Fatal("snapshot beyond commit")}
			r.applied=body.Commands;r.txBase=body.State;must(t,r.mem.ApplySnapshot(r.disk.Snapshot))
		}
		must(t,validateDisk(r.disk));must(t,r.mem.Append(r.disk.Entries));must(t,r.mem.SetHardState(r.disk.Hard))
		// Bootstrap config entries remain in the uncompacted log. Supply
		// committed membership as snapshot metadata at index zero through
		// InitialState instead of fabricating or replaying an election.
		for _,e:=range r.disk.Entries {
			if e.Index<=r.disk.Hard.Commit&&e.Type==pb.EntryNormal&&len(e.Data)>0{r.applied=append(r.applied,string(e.Data))}
		}
	}
	store:=&fixedStore{MemoryStorage:r.mem,restored:!fresh,n:n}
	cfg:=&raft.Config{ID:id,ElectionTick:10,HeartbeatTick:1,Storage:store,Applied:r.disk.Hard.Commit,MaxSizePerMsg:1<<20,MaxInflightMsgs:16,CheckQuorum:true,PreVote:true}
	raw,err:=raft.NewRawNode(cfg);must(t,err);r.raw=raw
	if fresh {
		peers:=make([]raft.Peer,n);for i:=range peers{peers[i].ID=uint64(i)+1}
		must(t,raw.Bootstrap(peers))
	}
	return r
}
type fixedStore struct{*raft.MemoryStorage;restored bool;n uint64}
func(s *fixedStore)InitialState()(pb.HardState,pb.ConfState,error){
	h,c,e:=s.MemoryStorage.InitialState()
	if s.restored {c.Voters=make([]uint64,s.n);for i:=range c.Voters{c.Voters[i]=uint64(i)+1}}
	return h,c,e
}
func(c *cluster)drain(){
	c.t.Helper()
	for round:=0;round<2000;round++{
		progress:=false
		for i:=uint64(1);i<=5;i++{
			r:=c.nodes[i];if r==nil||!r.raw.HasReady(){continue};progress=true
			c.queue=append(c.queue,r.ready(c.t)...)

		}
		if len(c.queue)>0{progress=true;msgs:=c.queue;c.queue=nil
			for _,m:=range msgs{
				if c.nodes[m.From]==nil||c.nodes[m.To]==nil||c.groups[m.From]!=c.groups[m.To]{continue}
				must(c.t,c.nodes[m.To].raw.Step(m))
			}
		}
		if !progress{return}
	}
	c.t.Fatal("message drain did not quiesce")
}
func(c *cluster)tick(n int){for j:=0;j<n;j++{for i:=uint64(1);i<=5;i++{if r:=c.nodes[i];r!=nil{r.raw.Tick()}};c.drain()}}
func(c *cluster)assertPrefix(want ...string){
	c.t.Helper()
	for i,r:=range c.nodes{
		if r==nil{continue}
		if fmt.Sprint(r.applied)!=fmt.Sprint(want){c.t.Fatalf("replica %d applied %v want %v",i,r.applied,want)}
	}
}
func TestFiveReplicasPartitionRestart(t *testing.T){
	c:=&cluster{t:t,nodes:map[uint64]*replica{},groups:map[uint64]int{}}
	dir:=t.TempDir()
	for i:=uint64(1);i<=5;i++{c.nodes[i]=open(t,filepath.Join(dir,fmt.Sprint(i)),i,true)}
	c.drain()
	must(t,c.nodes[1].raw.Campaign());c.drain()
	if c.nodes[1].raw.Status().RaftState!=raft.StateLeader{t.Fatal("no first leader")}
	must(t,c.nodes[1].raw.Propose([]byte("prepare/all")));c.drain();c.assertPrefix("prepare/all")
	// Old leader and one follower are isolated from the three-voter majority.
	c.groups[3]=1;c.groups[4]=1;c.groups[5]=1
	must(t,c.nodes[1].raw.Propose([]byte("minority/forbidden")));c.drain()
	c.assertPrefix("prepare/all")
	// Kill old majority-side replica in the harness and reconstruct from disk.
	path:=c.nodes[3].path;c.nodes[3]=nil
	c.nodes[3]=open(t,path,3,false);c.drain()
	// Wait out the prior leader's lease without triggering an uncontrolled
	// election: tick majority nodes nine times then explicitly campaign.
	// PreVote can refuse while a prior leader is considered alive. Tick
	// normally until a majority leader is elected, regardless of identity.
	var leader uint64
	for j:=0;j<100&&leader==0;j++{
		c.tick(1)
		for _,i:=range []uint64{3,4,5}{if c.nodes[i].raw.Status().RaftState==raft.StateLeader{leader=i;break}}
	}
	if leader==0{t.Fatal("majority did not elect")}
	must(t,c.nodes[leader].raw.Propose([]byte("decision/commit")));c.drain()
	for _,i:=range []uint64{3,4,5}{if fmt.Sprint(c.nodes[i].applied)!="[prepare/all decision/commit]"{t.Fatalf("majority %d: %v",i,c.nodes[i].applied)}}
	for _,i:=range []uint64{1,2}{if fmt.Sprint(c.nodes[i].applied)!="[prepare/all]"{t.Fatal("minority committed")}}
	for i:=uint64(1);i<=5;i++{c.groups[i]=0}
	c.tick(3);c.assertPrefix("prepare/all","decision/commit")
	// All five are reopened from independent files. The committed prefix is
	// recovered from persisted log + hard-state commit, never from a suffix.
	for i:=uint64(1);i<=5;i++{path:=c.nodes[i].path;c.nodes[i]=open(t,path,i,false)}
	c.drain();c.assertPrefix("prepare/all","decision/commit")
	t.Log("RAFT_FIVE_REPLICA_PASS voters=5 quorum=3 minority_uncommitted=1 restart=6 guest_atto=0")
}

func TestReadIndexPartitionAndRecovery(t *testing.T){
	c:=&cluster{t:t,nodes:map[uint64]*replica{},groups:map[uint64]int{}}
	for i:=uint64(1);i<=5;i++{c.nodes[i]=open(t,filepath.Join(t.TempDir(),fmt.Sprint(i)),i,true)}
	c.drain();must(t,c.nodes[1].raw.Campaign());c.drain()
	must(t,c.nodes[1].raw.Propose([]byte("decision/commit")));c.drain()
	c.nodes[1].raw.ReadIndex([]byte("before"));c.drain()
	if ix:=c.nodes[1].reads["before"];ix==0||ix>c.nodes[1].disk.Hard.Commit{t.Fatalf("read barrier %d",ix)}
	c.groups[3]=1;c.groups[4]=1;c.groups[5]=1
	c.nodes[1].raw.ReadIndex([]byte("minority"));c.drain()
	if _,ok:=c.nodes[1].reads["minority"];ok{t.Fatal("minority read confirmed")}
	var leader uint64
	for j:=0;j<100&&leader==0;j++{c.tick(1);for _,i:=range []uint64{3,4,5}{if c.nodes[i].raw.Status().RaftState==raft.StateLeader{leader=i;break}}}
	if leader==0{t.Fatal("no majority leader")}
	must(t,c.nodes[leader].raw.Propose([]byte("applied/all")));c.drain()
	c.nodes[leader].raw.ReadIndex([]byte("majority"));c.drain()
	if ix:=c.nodes[leader].reads["majority"];ix==0||ix>c.nodes[leader].disk.Hard.Commit||fmt.Sprint(c.nodes[leader].applied)!="[decision/commit applied/all]"{t.Fatal("read before apply")}
	if _,ok:=c.nodes[1].reads["minority"];ok{t.Fatal("partitioned read confirmed")}
	for i:=uint64(1);i<=5;i++{c.groups[i]=0};c.tick(5);c.assertPrefix("decision/commit","applied/all")
	path:=c.nodes[leader].path;c.nodes[leader]=open(t,path,leader,false);c.drain()
	if len(c.nodes[leader].reads)!=0{t.Fatal("volatile read token resurrected")}
	c.assertPrefix("decision/commit","applied/all")
	t.Log("RAFT_READINDEX_PASS minority_denied=1 majority_applied=1 restart_token=0 guest_atto=0")
}

// One persisted Ready batch, shared by in-process and process transport.
func(r *replica)ready(t *testing.T)[]pb.Message{
			rd:=r.raw.Ready()
			if !raft.IsEmptySnap(rd.Snapshot){
				body,err:=decodeSnapshotBody(rd.Snapshot);must(t,err)
				if rd.Snapshot.Metadata.Index<=r.disk.Hard.Commit{t.Fatal("snapshot regresses committed prefix")}
				r.disk.Snapshot=rd.Snapshot;r.disk.Entries=nil;r.applied=body.Commands;r.txBase=body.State
				must(t,r.mem.ApplySnapshot(rd.Snapshot))
			}
			if len(rd.Entries)>0{
				first:=rd.Entries[0].Index
				base:=r.disk.Snapshot.Metadata.Index
				if first<=base||first-base>uint64(len(r.disk.Entries))+1{t.Fatal("log gap")}
				if first<=r.disk.Hard.Commit{t.Fatal("overwrite committed prefix")}
				r.disk.Entries=append(r.disk.Entries[:first-base-1],rd.Entries...)
			}
			if !raft.IsEmptyHardState(rd.HardState){r.disk.Hard=rd.HardState}
			if len(rd.Entries)>0||!raft.IsEmptyHardState(rd.HardState)||!raft.IsEmptySnap(rd.Snapshot){must(t,validateDisk(r.disk));persist(t,r.path,r.id,r.disk)}
			must(t,r.mem.Append(rd.Entries))
			if !raft.IsEmptyHardState(rd.HardState){must(t,r.mem.SetHardState(rd.HardState))}
			for _,e:=range rd.CommittedEntries{
				switch e.Type{
				case pb.EntryConfChange:
					var cc pb.ConfChange;must(t,cc.Unmarshal(e.Data));r.raw.ApplyConfChange(cc)
				case pb.EntryNormal:
					if len(e.Data)>0{r.applied=append(r.applied,string(e.Data))}
				default:t.Fatal("unexpected config change")
				}
			}
			for _,rs:=range rd.ReadStates {r.reads[string(rs.RequestCtx)]=rs.Index}
			
			r.raw.Advance(rd)
	return rd.Messages
}
