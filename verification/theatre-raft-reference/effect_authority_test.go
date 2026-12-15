package reference

// Fixed enrollment host fixture: independent durable Raft replicas attest an
// immutable committed transaction, not a second consensus protocol. Resource
// verifies 3 distinct signatures before invoking its local durable effect.
import (
 "bytes"
 "crypto/ed25519"
 "encoding/binary"
 "encoding/hex"
 "encoding/json"
 "fmt"
 "path/filepath"
 "testing"
 "go.etcd.io/raft/v3"
)
type effectProof struct {ID uint8; Signature []byte}
func effectDelta(resource uint8)int64{switch resource{case 1:return -7;case 2:return 7};return 0}
func effectMessage(resource uint8,epoch uint64,delta int64,decision,id uint8)[]byte{
 b:=append([]byte("atto-committed-effect-fixture-v1\x00"),bytes.Repeat([]byte{7},16)...)
 b=append(b,fixtureScope[:]...);b=append(b,bytes.Repeat([]byte{resource},16)...)
 b=binary.BigEndian.AppendUint64(b,epoch);b=binary.BigEndian.AppendUint64(b,uint64(delta))
 return append(b,decision,id)
}
func attestEffect(t *testing.T,r *replica,resource uint8) (effectProof,bool){
 // Reconstruct state from the durable replica, never from an uncommitted
 // proposal or the caller's requested decision. Enrollment is fixed here.
 if resource<1||resource>3||r.id<1||r.id>5{return effectProof{},false}
 reopened:=open(t,r.path,r.id,false)
 s:=replayTx(t,reopened)
 if s.Decision!=1||s.Prepared!=7{return effectProof{},false}
 id:=uint8(r.id);return effectProof{id,ed25519.Sign(receiptKey(id),effectMessage(resource,1,effectDelta(resource),1,id))},true
}
func verifyEffect(resource uint8,epoch uint64,delta int64,proof []effectProof)bool{
 if resource<1||resource>3||epoch!=1||delta!=effectDelta(resource)||len(proof)<3||len(proof)>5{return false}
 var seen uint8
 for _,p:=range proof{
  if p.ID<1||p.ID>5{return false}
  bit:=uint8(1<<(p.ID-1));if seen&bit!=0{return false};seen|=bit
  if !ed25519.Verify(receiptKey(p.ID).Public().(ed25519.PublicKey),effectMessage(resource,epoch,delta,1,p.ID),p.Signature){return false}
 };return true
}
func applyProof(t *testing.T,path string,id uint8,proof []effectProof)(txCommand,bool){
 if !verifyEffect(id,1,effectDelta(id),proof){return txCommand{},false}
 return durableApply(t,path,id,txState{Prepared:7,Decision:1},false)
}
func TestCommittedEffectAuthority(t *testing.T){
 c:=&cluster{t:t,nodes:map[uint64]*replica{},groups:map[uint64]int{}}
 root:=t.TempDir()
 for i:=uint64(1);i<=5;i++{c.nodes[i]=open(t,filepath.Join(root,fmt.Sprint(i)),i,true)}
 c.drain();must(t,c.nodes[1].raw.Campaign());c.drain()
 leader:=uint64(1)
 propose:=func(x txCommand){b,e:=json.Marshal(x);must(t,e);must(t,c.nodes[leader].raw.Propose(b));c.drain()}
 paths:=[]string{"",filepath.Join(root,"r1"),filepath.Join(root,"r2"),filepath.Join(root,"r3")}
 for i:=uint8(1);i<=3;i++{s:=resourceState{Scope:cmd("commit",0).Scope,ID:i};if i==1{s.Balance=100};writeEffect(t,paths[i],s);propose(durablePrepare(t,paths[i],i))}
 for _,i:=range []uint64{3,4,5}{c.groups[i]=1}
 propose(cmd("commit",0))
 for i:=uint64(1);i<=5;i++{if _,ok:=attestEffect(t,c.nodes[i],1);ok{t.Fatal("uncommitted attestation")}}
 leader=0
 for j:=0;j<100&&leader==0;j++{c.tick(1);for _,i:=range []uint64{3,4,5}{if c.nodes[i].raw.Status().RaftState==raft.StateLeader{leader=i;break}}}
 if leader==0{t.Fatal("no majority leader")}
 propose(cmd("commit",0))
 for i:=uint8(1);i<=3;i++{
  proof:=[]effectProof{}
  for _,v:=range []uint64{3,4,5}{p,ok:=attestEffect(t,c.nodes[v],i);if !ok{t.Fatal("no committed attestation")};proof=append(proof,p)}
  if _,ok:=applyProof(t,paths[i],i,proof[:2]);ok{t.Fatal("minority proof")}
  bad:=append([]effectProof(nil),proof...);bad[1]=bad[0]
  if _,ok:=applyProof(t,paths[i],i,bad);ok{t.Fatal("duplicate proof")}
  bad=append([]effectProof(nil),proof...);bad[0].Signature=append([]byte(nil),bad[0].Signature...);bad[0].Signature[0]^=1
  if _,ok:=applyProof(t,paths[i],i,bad);ok{t.Fatal("forged proof")}
  if verifyEffect(i,2,effectDelta(i),proof)||verifyEffect(i,1,effectDelta(i)+1,proof){t.Fatal("wrong effect scope")}
  if i==1&&verifyEffect(2,1,7,proof){t.Fatal("wrong resource")}
  v,ok:=applyProof(t,paths[i],i,proof);if !ok{t.Fatal("commit proof denied")};propose(v)
  v,ok=applyProof(t,paths[i],i,proof);if !ok{t.Fatal("replay denied")};propose(v)
 }
 propose(cmd("outbox",0))
 if loadResource(t,paths[1],1).Balance!=93||loadResource(t,paths[2],2).Balance!=7{t.Fatal("incorrect effect")}
 for i:=uint64(1);i<=5;i++{c.groups[i]=0};c.tick(5)
 p,ok:=attestEffect(t,c.nodes[1],1);if !ok||hex.EncodeToString(p.Signature)!="68006438130ef21b608ea4d859988705f497e47520a09e9ba811063d490cfb1f90d1bb2e39d4d6b40416b3d47504fe008bdff254a89b021f5effafd5c2481006"{t.Fatal("cross backend golden")}
 for i:=uint64(1);i<=5;i++{if s:=replayTx(t,c.nodes[i]);s.Applied!=7||!s.Outbox{t.Fatal("settlement divergence")}}
 t.Log("RAFT_COMMITTED_EFFECT_PROOF_PASS resources=3 minority_denied=1 golden=1 guest_atto=0")
}
