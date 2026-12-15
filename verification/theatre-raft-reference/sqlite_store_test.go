package reference

import (
 "os"
 "path/filepath"
 "reflect"
 "testing"
 pb "go.etcd.io/raft/v3/raftpb"
)

func persist(t *testing.T,path string,id uint64,d disk){
 t.Helper()
 if sqliteMode(){must(t,sqliteSave(path,id,d))}else{must(t,fileSave(path,id,d))}
}
func TestSQLiteVoterStore(t *testing.T){
 p:=filepath.Join(t.TempDir(),"voter")
 if _,e:=sqliteLoad(p,1);e==nil{t.Fatal("missing recovery admitted")}
 if _,e:=os.Stat(p);!os.IsNotExist(e){t.Fatal("recovery created store")}
 must(t,sqliteCreate(p,1))
 if e:=sqliteCreate(p,1);e==nil{t.Fatal("reprovision admitted")}
 if _,e:=sqliteLoad(p,2);e==nil{t.Fatal("foreign voter admitted")}
 d:=disk{Hard:pb.HardState{Term:1,Vote:1,Commit:1},Entries:[]pb.Entry{{Term:1,Index:1,Data:[]byte("committed")}}}
 must(t,sqliteSave(p,1,d))
 check:=func(){t.Helper();v,e:=sqliteLoad(p,1);must(t,e);if !reflect.DeepEqual(v,d){t.Fatal("rejected operation mutated store")}}
 check()
 wrong:=d;wrong.Hard.Vote=2
 if e:=sqliteSave(p,1,wrong);e==nil{t.Fatal("double vote admitted")};check()
 wrong=d;wrong.Hard.Commit=0
 if e:=sqliteSave(p,1,wrong);e==nil{t.Fatal("commit regression admitted")};check()
 wrong=d;wrong.Entries=append([]pb.Entry(nil),d.Entries...);wrong.Entries[0].Data=[]byte("changed")
 if e:=sqliteSave(p,1,wrong);e==nil{t.Fatal("committed rewrite admitted")};check()
 next:=d;next.Hard.Term=2;next.Hard.Vote=2
 for _,ddl:=range []string{
  "CREATE TRIGGER injected BEFORE UPDATE ON raft_record BEGIN SELECT RAISE(IGNORE); END",
  "CREATE TRIGGER injected AFTER UPDATE ON raft_record BEGIN UPDATE raft_record SET digest=zeroblob(32) WHERE slot=1; END",
 }{
  h,e:=sqliteOpen(p);must(t,e);must(t,h.exec(ddl));h.close()
  if e=sqliteSave(p,1,next);e==nil{t.Fatal("failed persistence admitted")};check()
  h,e=sqliteOpen(p);must(t,e);must(t,h.exec("DROP TRIGGER injected"));h.close()
 }
 must(t,sqliteSave(p,1,next));v,e:=sqliteLoad(p,1);must(t,e);if !reflect.DeepEqual(v,next){t.Fatal("new term not durable")}
 t.Log("RAFT_SQLITE_STORE_PASS missing=1 identity=1 double_vote=1 regress=1 rewrite=1 injected=2 guest_atto=0")
}
