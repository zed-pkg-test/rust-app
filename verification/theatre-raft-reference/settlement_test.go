package reference

// Host-only deterministic transaction state machine driven by the existing
// etcd Raft committed log. Receipt keys are public test fixtures. Application
// receipts assert external application, not proof of a real remote resource.
import (
 "bytes"
 "crypto/ed25519"
 "crypto/sha256"
 "encoding/hex"
 "encoding/json"
 "fmt"
 "path/filepath"
 "testing"
 "go.etcd.io/raft/v3"
)

type txCommand struct {
 Kind string
 Scope string
 Participant uint8
 Signature []byte
}
type txState struct {
 Prepared uint8
 Decision uint8 // 0 pending, 1 commit, 2 abort
 Applied uint8
 Outbox bool
 Rejected int
}
var fixtureScope = sha256.Sum256([]byte("atto-theatre-raft-settlement-test-fixture-v1"))
func receiptKey(i uint8) ed25519.PrivateKey {
 return ed25519.NewKeyFromSeed(bytes.Repeat([]byte{i},32))
}
func receiptMessage(kind string, i uint8) []byte {
 b:=append([]byte("atto-theatre-raft-settlement-test-v1\x00"),fixtureScope[:]...)
 b=append(b,byte(len(kind)));b=append(b,[]byte(kind)...);return append(b,i)
}
func cmd(kind string,i uint8) txCommand {
 c:=txCommand{Kind:kind,Scope:hex.EncodeToString(fixtureScope[:]),Participant:i}
 if i>0 {c.Signature=ed25519.Sign(receiptKey(i),receiptMessage(kind,i))}
 return c
}
func (s *txState) apply(c txCommand) bool {
 if c.Scope!=hex.EncodeToString(fixtureScope[:]) {return false}
 if c.Kind=="prepare"||c.Kind=="apply"{
  if c.Participant<1||c.Participant>3{return false}
  if !ed25519.Verify(receiptKey(c.Participant).Public().(ed25519.PublicKey),receiptMessage(c.Kind,c.Participant),c.Signature){return false}
  bit:=uint8(1<<(c.Participant-1))
  if c.Kind=="prepare" {
   if s.Decision!=0{return false};s.Prepared|=bit;return true
  }
  if s.Decision!=1||s.Prepared&bit==0{return false}
  s.Applied|=bit;return true
 }
 if c.Participant!=0||len(c.Signature)!=0{return false}
 switch c.Kind {
 case "commit":
  if s.Decision==1{return true}
  if s.Decision!=0||s.Prepared!=7{return false}
  s.Decision=1;return true
 case "abort":
  if s.Decision==2{return true}
  if s.Decision!=0{return false};s.Decision=2;return true
 case "outbox":
  if s.Decision!=1||s.Applied!=7{return false}
  s.Outbox=true;return true
 }
 return false
}
func replayTx(t *testing.T,r *replica) txState {
 t.Helper();var s txState
 for _,raw:=range r.applied {
  var c txCommand
  must(t,json.Unmarshal([]byte(raw),&c))
  if !s.apply(c){s.Rejected++}
 }
 return s
}
func TestCommittedTransactionSettlement(t *testing.T){
 c:=&cluster{t:t,nodes:map[uint64]*replica{},groups:map[uint64]int{}}
 root:=t.TempDir()
 for i:=uint64(1);i<=5;i++{c.nodes[i]=open(t,filepath.Join(root,fmt.Sprint(i)),i,true)}
 c.drain();must(t,c.nodes[1].raw.Campaign());c.drain()
 propose:=func(leader uint64,x txCommand){b,e:=json.Marshal(x);must(t,e);must(t,c.nodes[leader].raw.Propose(b));c.drain()}
 require:=func(nodes []uint64,want txState){
  t.Helper();for _,i:=range nodes{if got:=replayTx(t,c.nodes[i]);got!=want{t.Fatalf("node %d state %+v want %+v",i,got,want)}}
 }
 all:=[]uint64{1,2,3,4,5};major:=[]uint64{3,4,5}
 propose(1,cmd("prepare",1));propose(1,cmd("prepare",2));propose(1,cmd("commit",0))
 bad:=cmd("prepare",3);bad.Signature[0]^=1;propose(1,bad)
 foreign:=cmd("prepare",3);foreign.Scope="foreign";propose(1,foreign)
 require(all,txState{Prepared:3,Rejected:3})
 // A fully signed preparation and commit proposed only in a minority cannot
 // be observed in committed state or resurrected after the new leader wins.
 for _,i:=range major{c.groups[i]=1}
 propose(1,cmd("prepare",3));propose(1,cmd("commit",0))
 require(all,txState{Prepared:3,Rejected:3})
 var leader uint64
 for j:=0;j<100&&leader==0;j++{c.tick(1);for _,i:=range major{if c.nodes[i].raw.Status().RaftState==raft.StateLeader{leader=i;break}}}
 if leader==0{t.Fatal("no majority leader")}
 propose(leader,cmd("prepare",3));propose(leader,cmd("commit",0));propose(leader,cmd("abort",0))
 propose(leader,cmd("apply",1));propose(leader,cmd("outbox",0))
 require(major,txState{Prepared:7,Decision:1,Applied:1,Rejected:5})
 // Reopen a voter from disk between partial application and completion.
 path:=c.nodes[leader].path
 c.nodes[leader]=open(t,path,leader,false);c.drain()
 require(major,txState{Prepared:7,Decision:1,Applied:1,Rejected:5})
 leader=0
 for j:=0;j<100&&leader==0;j++{c.tick(1);for _,i:=range major{if c.nodes[i].raw.Status().RaftState==raft.StateLeader{leader=i;break}}}
 if leader==0{t.Fatal("no recovery leader")}
 propose(leader,cmd("apply",1));propose(leader,cmd("apply",2));propose(leader,cmd("apply",3))
 propose(leader,cmd("outbox",0));propose(leader,cmd("outbox",0))
 want:=txState{Prepared:7,Decision:1,Applied:7,Outbox:true,Rejected:5};require(major,want)
 for _,i:=range all{c.groups[i]=0};c.tick(5);require(all,want)
 for _,i:=range all{p:=c.nodes[i].path;c.nodes[i]=open(t,p,i,false)};c.drain();require(all,want)
 t.Log("RAFT_COMMITTED_SETTLEMENT_PASS voters=5 rejected=5 partial_restart=1 outbox_replay=1 guest_atto=0")
}
