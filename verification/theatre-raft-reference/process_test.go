package reference

// Real subprocess Raft replicas with separate durable files, loopback TCP,
// authenticated peer envelopes and a deterministic parent-controlled relay.
// Fixture keys and trusted local control channel; not a production transport.
import (
 "bufio"
 "bytes"
 "crypto/ed25519"
 "crypto/hmac"
 "crypto/rand"
 "crypto/sha256"
 "encoding/binary"
 "encoding/hex"
 "encoding/json"
 "fmt"
 "io"
 "net"
 "os"
 "os/exec"
 "path/filepath"
 "strconv"
 "strings"
 "testing"
 "time"

 raft "go.etcd.io/raft/v3"
 pb "go.etcd.io/raft/v3/raftpb"
)
const processFrameLimit=4<<20
type peerEnvelope struct {From,To uint64; Data,Signature []byte}
func peerKey(i uint64)ed25519.PrivateKey{return ed25519.NewKeyFromSeed(bytes.Repeat([]byte{byte(i+20)},32))}
func peerMessage(data []byte)[]byte{return append([]byte("atto-raft-process-fixture-v1\x00"),data...)}
func sealPeer(t *testing.T,m pb.Message)peerEnvelope{
 t.Helper();b,e:=m.Marshal();must(t,e)
 return peerEnvelope{m.From,m.To,b,ed25519.Sign(peerKey(m.From),peerMessage(b))}
}
func openPeer(id uint64,v peerEnvelope)(pb.Message,bool){
 var m pb.Message
 if v.From<1||v.From>5||v.To!=id||len(v.Data)>processFrameLimit||!ed25519.Verify(peerKey(v.From).Public().(ed25519.PublicKey),peerMessage(v.Data),v.Signature){return m,false}
 if m.Unmarshal(v.Data)!=nil||m.From!=v.From||m.To!=v.To{return m,false}
 return m,true
}
type processRequest struct {Op,Value string; Peer peerEnvelope}
// Control requests use per-process random keys and strictly increasing
// sequence numbers. Key material is passed only in the trusted local env.
type controlFrame struct {Seq uint64; Body,MAC []byte}
func controlMAC(key []byte,id,seq uint64,body []byte)[]byte{
 h:=hmac.New(sha256.New,key)
 h.Write([]byte("atto-raft-control-fixture-v1\x00"))
 var b [16]byte;binary.BigEndian.PutUint64(b[:8],id);binary.BigEndian.PutUint64(b[8:],seq)
 h.Write(b[:]);h.Write(body);return h.Sum(nil)
}
func verifyControl(key []byte,id,high uint64,f controlFrame)(processRequest,bool){
 var q processRequest
 if f.Seq<=high||len(f.Body)>processFrameLimit/2||!hmac.Equal(f.MAC,controlMAC(key,id,f.Seq,f.Body)){return q,false}
 if json.Unmarshal(f.Body,&q)!=nil{return q,false};return q,true
}
type processResponse struct {OK,Leader,Ready bool; Applied []string; Messages []peerEnvelope}
func TestRaftProcessWorker(t *testing.T){
 if os.Getenv("ATTO_RAFT_WORKER")!="1"{return}
 id,e:=strconv.ParseUint(os.Getenv("ATTO_RAFT_ID"),10,64);must(t,e)
 key,e:=hex.DecodeString(os.Getenv("ATTO_RAFT_CONTROL_KEY"));must(t,e);if len(key)!=32{t.Fatal("missing control key")}
 var high uint64
 r:=open(t,os.Getenv("ATTO_RAFT_PATH"),id,os.Getenv("ATTO_RAFT_FRESH")=="1")
 ln,e:=net.Listen("tcp","127.0.0.1:0");must(t,e);defer ln.Close()
 fmt.Println("ATTO_PORT "+ln.Addr().String())
 for {
  conn,e:=ln.Accept();must(t,e)
  func(){
   defer conn.Close();must(t,conn.SetDeadline(time.Now().Add(5*time.Second)))
   var f controlFrame
   if json.NewDecoder(io.LimitReader(conn,processFrameLimit)).Decode(&f)!=nil{return}
   q,ok:=verifyControl(key,id,high,f)
   if !ok{_ = json.NewEncoder(conn).Encode(processResponse{});return}
   high=f.Seq
   out:=processResponse{OK:true}
   switch q.Op {
   case "campaign":must(t,r.raw.Campaign())
   case "tick":r.raw.Tick()
   case "propose":if r.raw.Propose([]byte(q.Value))!=nil{out.OK=false}
   case "step":m,ok:=openPeer(id,q.Peer);if !ok{out.OK=false}else{must(t,r.raw.Step(m))}
   case "poll":
   default:out.OK=false
   }
   if out.OK&&r.raw.HasReady(){
    out.Ready=true
    for _,m:=range r.ready(t){out.Messages=append(out.Messages,sealPeer(t,m))}
   }
   out.Applied=r.applied;out.Leader=r.raw.Status().RaftState==raft.StateLeader
   must(t,json.NewEncoder(conn).Encode(out))
  }()
 }
}
type workerProcess struct{cmd *exec.Cmd; address,path string; id uint64; key []byte; seq uint64}
func launchProcess(t *testing.T,path string,id uint64,fresh bool)*workerProcess{
 t.Helper();exe,e:=os.Executable();must(t,e)
 cmd:=exec.Command(exe,"-test.run=^TestRaftProcessWorker$")
 key:=make([]byte,32);_,e=rand.Read(key);must(t,e)
 cmd.Env=append(os.Environ(),"ATTO_RAFT_CONTROL_KEY="+hex.EncodeToString(key),"ATTO_RAFT_WORKER=1","ATTO_RAFT_PATH="+path,"ATTO_RAFT_ID="+fmt.Sprint(id),"ATTO_RAFT_FRESH="+map[bool]string{true:"1",false:"0"}[fresh])
 stdout,e:=cmd.StdoutPipe();must(t,e);cmd.Stderr=os.Stderr
 must(t,cmd.Start())
 p:=&workerProcess{cmd:cmd,path:path,id:id,key:key}
 t.Cleanup(func(){p.kill(t)})
 lines:=bufio.NewScanner(stdout)
 ch:=make(chan string,1)
 go func(){found:=false;for lines.Scan(){line:=lines.Text();if !found&&strings.HasPrefix(line,"ATTO_PORT "){found=true;ch<-strings.TrimPrefix(line,"ATTO_PORT ")} };if !found{ch<-""}}()
 select{case p.address=<-ch:case <-time.After(10*time.Second):t.Fatal("worker readiness timeout")}
 if p.address==""{t.Fatal("worker failed before ready")}
 return p
}
func(p *workerProcess)kill(t *testing.T){
 t.Helper();if p.cmd==nil{return};must(t,p.cmd.Process.Kill());if p.cmd.Wait()==nil{t.Fatal("expected killed process")};p.cmd=nil
}
func(p *workerProcess)call(t *testing.T,q processRequest)processResponse{
 t.Helper();return p.exchange(t,p.frame(t,q))
}
func(p *workerProcess)frame(t *testing.T,q processRequest)controlFrame{
 t.Helper();p.seq++;b,e:=json.Marshal(q);must(t,e)
 return controlFrame{p.seq,b,controlMAC(p.key,p.id,p.seq,b)}
}
func(p *workerProcess)exchange(t *testing.T,f controlFrame)processResponse{
 t.Helper();conn,e:=net.DialTimeout("tcp",p.address,5*time.Second);must(t,e);defer conn.Close()
 must(t,conn.SetDeadline(time.Now().Add(5*time.Second)));must(t,json.NewEncoder(conn).Encode(f))
 var out processResponse;must(t,json.NewDecoder(io.LimitReader(conn,processFrameLimit)).Decode(&out));return out
}
func TestRaftFiveNetworkProcesses(t *testing.T){
 root:=t.TempDir();nodes:=map[uint64]*workerProcess{};groups:=map[uint64]int{};states:=map[uint64]processResponse{}
 var queue []peerEnvelope
 call:=func(i uint64,q processRequest){o:=nodes[i].call(t,q);if !o.OK{t.Fatal("worker rejected "+q.Op)};states[i]=o;queue=append(queue,o.Messages...)}
 drain:=func(){
  for round:=0;round<2000;round++{
   batch:=queue;queue=nil;progress:=len(batch)>0
   for _,m:=range batch{if groups[m.From]==groups[m.To]{call(m.To,processRequest{Op:"step",Peer:m})}}
   for i:=uint64(1);i<=5;i++{call(i,processRequest{Op:"poll"});progress=progress||states[i].Ready}
   if !progress&&len(queue)==0{return}
  };t.Fatal("process relay did not quiesce")
 }
 for i:=uint64(1);i<=5;i++{nodes[i]=launchProcess(t,filepath.Join(root,fmt.Sprint(i)),i,true)}
 drain();call(1,processRequest{Op:"campaign"});drain()
 if !states[1].Leader{t.Fatal("no first leader")}
 call(1,processRequest{Op:"propose",Value:"prepare/all"});drain()
 assertPrefix:=func(ids []uint64,want string){for _,i:=range ids{if fmt.Sprint(states[i].Applied)!=want{t.Fatalf("node %d: %v",i,states[i].Applied)}}}
 all:=[]uint64{1,2,3,4,5};major:=[]uint64{3,4,5}
 assertPrefix(all,"[prepare/all]")
 // Control channel is also authenticated, including exact destination and
 // per-boot sequence. Invalid proposals must not reach Raft.
 stale:=nodes[3].frame(t,processRequest{Op:"poll"})
 if !nodes[3].exchange(t,stale).OK||nodes[3].exchange(t,stale).OK{t.Fatal("control replay")}
 bad:=nodes[1].frame(t,processRequest{Op:"propose",Value:"unauthorized"})
 bad.MAC[0]^=1
 if nodes[1].exchange(t,bad).OK{t.Fatal("forged control")}
 wrongControl:=nodes[1].frame(t,processRequest{Op:"propose",Value:"wrong target"})
 if nodes[2].exchange(t,wrongControl).OK{t.Fatal("wrong control target")}
 drain();assertPrefix(all,"[prepare/all]")
 // Forged and wrong-target signed peer messages must be rejected before Step.
 forged:=sealPeer(t,pb.Message{From:1,To:2,Type:pb.MsgHeartbeat,Term:1});forged.Signature[0]^=1
 if nodes[2].call(t,processRequest{Op:"step",Peer:forged}).OK{t.Fatal("forged peer accepted")}
 wrong:=sealPeer(t,pb.Message{From:1,To:3,Type:pb.MsgHeartbeat,Term:1});wrong.To=2
 if nodes[2].call(t,processRequest{Op:"step",Peer:wrong}).OK{t.Fatal("wrong target accepted")}
 for _,i:=range major{groups[i]=1}
 call(1,processRequest{Op:"propose",Value:"minority/forbidden"});drain();assertPrefix(all,"[prepare/all]")
 nodes[3].kill(t);nodes[3]=launchProcess(t,filepath.Join(root,"3"),3,false);if nodes[3].exchange(t,stale).OK{t.Fatal("prior boot control replay")};drain()
 var leader uint64
 for j:=0;j<100&&leader==0;j++{
  for _,i:=range all{call(i,processRequest{Op:"tick"})};drain()
  for _,i:=range major{if states[i].Leader{leader=i;break}}
 }
 if leader==0{t.Fatal("no majority leader")}
 call(leader,processRequest{Op:"propose",Value:"decision/commit"});drain()
 assertPrefix(major,"[prepare/all decision/commit]");assertPrefix([]uint64{1,2},"[prepare/all]")
 for _,i:=range all{groups[i]=0}
 for j:=0;j<5;j++{for _,i:=range all{call(i,processRequest{Op:"tick"})};drain()}
 assertPrefix(all,"[prepare/all decision/commit]")
 for _,i:=range all{nodes[i].kill(t);nodes[i]=launchProcess(t,filepath.Join(root,fmt.Sprint(i)),i,false)}
 drain();assertPrefix(all,"[prepare/all decision/commit]")
 t.Log("RAFT_CONTROL_AUTH_PASS forged=1 wrong_target=1 replay=1 prior_boot=1 guest_atto=0")
 t.Log("RAFT_NETWORK_PROCESSES_PASS voters=5 kills=6 forged=2 guest_atto=0")
}
