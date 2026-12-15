package reference
import (
 "os"
 "path/filepath"
 "reflect"
 "testing"
 pb "go.etcd.io/raft/v3/raftpb"
)
func TestFileVoterStore(t *testing.T){
 p:=filepath.Join(t.TempDir(),"voter")
 if _,e:=fileLoad(p,1);e==nil{t.Fatal("missing store")}
 must(t,fileCreate(p,1))
 if e:=fileCreate(p,1);e==nil{t.Fatal("reprovision")}
 if _,e:=fileLoad(p,2);e==nil{t.Fatal("foreign voter")}
 d:=disk{Hard:pb.HardState{Term:1,Vote:1,Commit:1},Entries:[]pb.Entry{{Term:1,Index:1,Data:[]byte("committed")}}}
 must(t,fileSave(p,1,d))
 check:=func(){v,e:=fileLoad(p,1);must(t,e);if !reflect.DeepEqual(v,d){t.Fatal("mutated state")}}
 wrong:=d;wrong.Hard.Vote=2;if e:=fileSave(p,1,wrong);e==nil{t.Fatal("double vote")};check()
 wrong=d;wrong.Hard.Commit=0;if e:=fileSave(p,1,wrong);e==nil{t.Fatal("commit regression")};check()
 wrong=d;wrong.Entries=append([]pb.Entry(nil),d.Entries...);wrong.Entries[0].Data=[]byte("changed")
 if e:=fileSave(p,1,wrong);e==nil{t.Fatal("committed rewrite")};check()
 b,e:=os.ReadFile(p);must(t,e)
 bad:=append([]byte(nil),b...);bad[len(bad)-1]^=1;must(t,os.WriteFile(p,bad,0600))
 if _,e:=fileLoad(p,1);e==nil{t.Fatal("corrupt store")};if e:=fileSave(p,1,d);e==nil{t.Fatal("corruption overwritten")}
 must(t,os.WriteFile(p,b[:len(b)-1],0600));if _,e:=fileLoad(p,1);e==nil{t.Fatal("truncated store")}
 must(t,os.WriteFile(p,make([]byte,maxDiskBytes+fileHeader+1),0600));if _,e:=fileLoad(p,1);e==nil{t.Fatal("oversized store")}
 must(t,os.WriteFile(p,b,0600));check()
 next:=d;next.Hard.Term=2;next.Hard.Vote=2;must(t,fileSave(p,1,next))
 v,e:=fileLoad(p,1);must(t,e);if !reflect.DeepEqual(v,next){t.Fatal("new state missing")}
 t.Log("RAFT_FILE_STORE_PASS identity=1 monotone=3 corruption=3 guest_atto=0")
}
