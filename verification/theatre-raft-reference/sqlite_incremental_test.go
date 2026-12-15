package reference

import (
 "fmt"
 "path/filepath"
 "reflect"
 "testing"
 pb "go.etcd.io/raft/v3/raftpb"
)

func TestSQLiteIncrementalEntries(t *testing.T){
 p:=filepath.Join(t.TempDir(),"voter")
 must(t,sqliteCreate(p,1))
 audit:=func(sql string){h,e:=sqliteOpen(p);must(t,e);defer h.close();must(t,h.exec(sql))}
 count:=func(sql string,want int){t.Helper();h,e:=sqliteOpen(p);must(t,e);defer h.close();v,e:=h.scalar(sql);must(t,e);if v!=fmt.Sprint(want){t.Fatalf("%s: %s want %d",sql,v,want)}}
 audit("CREATE TABLE writes(kind TEXT); CREATE TRIGGER add_entry AFTER INSERT ON raft_entry BEGIN INSERT INTO writes VALUES('add'); END; CREATE TRIGGER del_entry AFTER DELETE ON raft_entry BEGIN INSERT INTO writes VALUES('del'); END")
 entry:=func(i,term uint64,text string)pb.Entry{return pb.Entry{Index:i,Term:term,Data:[]byte(text)}}
 d:=disk{Hard:pb.HardState{Term:1,Vote:1,Commit:1},Entries:[]pb.Entry{entry(1,1,"one"),entry(2,1,"two")}}
 must(t,sqliteSave(p,1,d));count("SELECT count(*) FROM writes",2)
 next:=d;next.Entries=append(append([]pb.Entry(nil),d.Entries...),entry(3,1,"three"))
 must(t,sqliteSave(p,1,next));count("SELECT count(*) FROM writes",3)
 next.Hard.Commit=2;must(t,sqliteSave(p,1,next));count("SELECT count(*) FROM writes",3)
 revised:=next;revised.Hard.Term=2;revised.Hard.Vote=2;revised.Entries=append(append([]pb.Entry(nil),next.Entries[:2]...),entry(3,2,"replacement"))
 check:=func(want disk){t.Helper();got,e:=sqliteLoad(p,1);must(t,e);if !reflect.DeepEqual(got,want){t.Fatal("unexpected persisted state")}}
 audit("CREATE TRIGGER deny_insert BEFORE INSERT ON raft_entry BEGIN SELECT RAISE(IGNORE); END")
 if e:=sqliteSave(p,1,revised);e==nil{t.Fatal("suppressed suffix write accepted")};check(next);count("SELECT count(*) FROM writes",3)
 audit("DROP TRIGGER deny_insert; CREATE TRIGGER rewrite_insert AFTER INSERT ON raft_entry BEGIN UPDATE raft_entry SET payload=x'7b7d' WHERE idx=NEW.idx; END")
 if e:=sqliteSave(p,1,revised);e==nil{t.Fatal("rewritten suffix accepted")};check(next);count("SELECT count(*) FROM writes",3)
 audit("DROP TRIGGER rewrite_insert");must(t,sqliteSave(p,1,revised));check(revised);count("SELECT count(*) FROM writes",5)
 data,e:=encodeSnapshot(2,1,[]string{"one","two"});must(t,e)
 compact:=revised;compact.Snapshot=pb.Snapshot{Data:data,Metadata:pb.SnapshotMetadata{Index:2,Term:1,ConfState:fixedConf()}};compact.Entries=append([]pb.Entry(nil),revised.Entries[2:]...)
 audit("CREATE TRIGGER deny_delete BEFORE DELETE ON raft_entry BEGIN SELECT RAISE(IGNORE); END")
 if e=sqliteSave(p,1,compact);e==nil{t.Fatal("suppressed compaction accepted")};check(revised);count("SELECT count(*) FROM writes",5)
 audit("DROP TRIGGER deny_delete");must(t,sqliteSave(p,1,compact));check(compact);count("SELECT count(*) FROM writes",7);count("SELECT count(*) FROM raft_entry",1)
 audit("DELETE FROM raft_entry")
 if _,e=sqliteLoad(p,1);e==nil{t.Fatal("missing suffix accepted")}
 if e=sqliteSave(p,1,compact);e==nil{t.Fatal("corrupt authority recreated")}
 t.Log("RAFT_SQLITE_INCREMENTAL_PASS append=1 unchanged=1 suffix=1 compact=1 rollback=3 missing=1 guest_atto=0")
}
