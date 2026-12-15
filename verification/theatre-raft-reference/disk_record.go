package reference

import (
 "crypto/sha256"
 "encoding/json"
 "fmt"
 "reflect"
 pb "go.etcd.io/raft/v3/raftpb"
)

type disk struct {
	Hard pb.HardState
	Entries []pb.Entry
	Snapshot pb.Snapshot
}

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
