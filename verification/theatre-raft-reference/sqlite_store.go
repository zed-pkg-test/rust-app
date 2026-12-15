// Host-only atomic SQLite record adapter for the existing Raft witness.
// Fixed trusted local directory and one RawNode writer per voter. Version 2
// stores changed log entries individually; the header and log commit atomically.
// Fresh fixtures only: no automatic migration of previous full-record stores.
package reference

/*
#cgo LDFLAGS: -lsqlite3
#include <sqlite3.h>
#include <stdlib.h>
static int bind_copy(sqlite3_stmt *s, int n, const void *p, int len) {
 return sqlite3_bind_blob(s,n,p,len,SQLITE_TRANSIENT);
}
*/
import "C"

import (
 "bytes"
 "crypto/sha256"
 "encoding/json"
 "encoding/binary"
 pb "go.etcd.io/raft/v3/raftpb"
 "fmt"
 "os"
 "path/filepath"
 "reflect"
 "unsafe"
)

const maxDiskBytes=8<<20
type sqliteHandle struct{ db *C.sqlite3 }
func sqliteMode()bool{return os.Getenv("ATTO_RAFT_SQLITE")=="1"}
func (h *sqliteHandle) close(){C.sqlite3_close(h.db)}
func (h *sqliteHandle) err(op string)error{return fmt.Errorf("%s: %s",op,C.GoString(C.sqlite3_errmsg(h.db)))}
func (h *sqliteHandle) exec(sql string)error{
 s:=C.CString(sql);defer C.free(unsafe.Pointer(s))
 if C.sqlite3_exec(h.db,s,nil,nil,nil)!=C.SQLITE_OK{return h.err("exec")}
 return nil
}
func (h *sqliteHandle) stmt(sql string)(*C.sqlite3_stmt,error){
 s:=C.CString(sql);defer C.free(unsafe.Pointer(s))
 var st *C.sqlite3_stmt
 if C.sqlite3_prepare_v2(h.db,s,-1,&st,nil)!=C.SQLITE_OK{return nil,h.err("prepare")}
 return st,nil
}
func (h *sqliteHandle) scalar(sql string)(string,error){
 s,e:=h.stmt(sql);if e!=nil{return "",e};defer C.sqlite3_finalize(s)
 if C.sqlite3_step(s)!=C.SQLITE_ROW{return "",h.err("scalar")}
 return C.GoString((*C.char)(unsafe.Pointer(C.sqlite3_column_text(s,0)))),nil
}
func sqliteOpen(path string)(*sqliteHandle,error){
 p:=C.CString(path);defer C.free(unsafe.Pointer(p))
 h:=&sqliteHandle{}
 if C.sqlite3_open_v2(p,&h.db,C.SQLITE_OPEN_READWRITE,nil)!=C.SQLITE_OK{
  e:=h.err("open existing");h.close();return nil,e
 }
 fail:=func(e error)(*sqliteHandle,error){h.close();return nil,e}
 if C.sqlite3_busy_timeout(h.db,5000)!=C.SQLITE_OK{return fail(h.err("timeout"))}
 if v,e:=h.scalar("PRAGMA journal_mode=WAL");e!=nil||v!="wal"{return fail(fmt.Errorf("WAL unavailable: %s %v",v,e))}
 if e:=h.exec("PRAGMA synchronous=FULL");e!=nil{return fail(e)}
 if v,e:=h.scalar("PRAGMA synchronous");e!=nil||v!="2"{return fail(fmt.Errorf("FULL unavailable: %s %v",v,e))}
 return h,nil
}
func diskBytes(d disk)([]byte,error){
 if e:=validateDisk(d);e!=nil{return nil,e}
 if d.Snapshot.Metadata.Term>d.Hard.Term{return nil,fmt.Errorf("snapshot term exceeds hard term")}
 if d.Snapshot.Metadata.Index!=0{if _,e:=decodeSnapshot(d.Snapshot);e!=nil{return nil,e}}
 b,e:=json.Marshal(d);if e!=nil{return nil,e}
 if len(b)>maxDiskBytes{return nil,fmt.Errorf("record capacity exceeded")}
 return b,nil
}
func bindBlob(st *C.sqlite3_stmt,n int,b []byte)bool{
 p:=C.CBytes(b);defer C.free(p)
 return C.bind_copy(st,C.int(n),p,C.int(len(b)))==C.SQLITE_OK
}
// Header contains no log entries. Digest still binds the full reconstructed
// record, including the order and contents of all entries.
type recordHeader struct {
 Version uint8
 Hard pb.HardState
 Snapshot pb.Snapshot
 Count int
 NilEntries bool
}
func headerBytes(d disk)([]byte,error){
 return json.Marshal(recordHeader{2,d.Hard,d.Snapshot,len(d.Entries),d.Entries==nil})
}
func entryKey(i uint64)[]byte{
 b:=make([]byte,8);binary.BigEndian.PutUint64(b,i);return b
}
func entryBytes(e pb.Entry)([]byte,error){return json.Marshal(e)}
func (h *sqliteHandle) writeEntry(sql string,key,body []byte)error{
 s,e:=h.stmt(sql);if e!=nil{return e};defer C.sqlite3_finalize(s)
 if !bindBlob(s,1,key)||(body!=nil&&!bindBlob(s,2,body))||C.sqlite3_step(s)!=C.SQLITE_DONE||C.sqlite3_changes(h.db)!=1{return h.err("entry write")}
 return nil
}
func sqliteCreate(path string,id uint64)error{
 if id<1||id>5{return fmt.Errorf("invalid voter")}
 f,e:=os.OpenFile(path,os.O_CREATE|os.O_EXCL|os.O_WRONLY,0600);if e!=nil{return e};if e=f.Close();e!=nil{return e}
 h,e:=sqliteOpen(path);if e!=nil{return e};defer h.close()
 if e=h.exec("BEGIN IMMEDIATE; CREATE TABLE raft_record(slot INTEGER PRIMARY KEY CHECK(slot=1), voter INTEGER NOT NULL CHECK(voter BETWEEN 1 AND 5), payload BLOB NOT NULL CHECK(length(payload)<=8388608), digest BLOB NOT NULL CHECK(length(digest)=32)) STRICT; CREATE TABLE raft_entry(idx BLOB PRIMARY KEY CHECK(length(idx)=8), payload BLOB NOT NULL CHECK(length(payload)<=8388608)) STRICT, WITHOUT ROWID");e!=nil{return e};defer h.exec("ROLLBACK")
 b,e:=headerBytes(disk{});if e!=nil{return e};full,e:=diskBytes(disk{});if e!=nil{return e};d:=sha256.Sum256(full)
 s,e:=h.stmt("INSERT INTO raft_record VALUES(1,?,?,?)");if e!=nil{return e}
 ok:=C.sqlite3_bind_int64(s,1,C.sqlite3_int64(id))==C.SQLITE_OK&&bindBlob(s,2,b)&&bindBlob(s,3,d[:])&&C.sqlite3_step(s)==C.SQLITE_DONE&&C.sqlite3_changes(h.db)==1
 C.sqlite3_finalize(s);if !ok{return h.err("provision")}
 if e=h.exec("COMMIT");e!=nil{return e}
 dir,e:=os.Open(filepath.Dir(path));if e!=nil{return e};defer dir.Close();return dir.Sync()
}
func (h *sqliteHandle) read(id uint64)(disk,[]byte,error){
 var d disk
 if id<1||id>5{return d,nil,fmt.Errorf("invalid voter")}
 s,e:=h.stmt("SELECT voter,CASE WHEN typeof(payload)='blob' AND length(payload)<=8388608 THEN payload END, digest FROM raft_record WHERE slot=1");if e!=nil{return d,nil,e};defer C.sqlite3_finalize(s)
 if C.sqlite3_step(s)!=C.SQLITE_ROW||C.sqlite3_column_int64(s,0)!=C.sqlite3_int64(id)||C.sqlite3_column_type(s,1)!=C.SQLITE_BLOB||C.sqlite3_column_type(s,2)!=C.SQLITE_BLOB||C.sqlite3_column_bytes(s,2)!=32{return d,nil,fmt.Errorf("missing or invalid voter record")}
 b:=C.GoBytes(C.sqlite3_column_blob(s,1),C.sqlite3_column_bytes(s,1))
 digest:=C.GoBytes(C.sqlite3_column_blob(s,2),32)
 var header recordHeader
 if e=json.Unmarshal(b,&header);e!=nil{return d,nil,e}
 if header.Version!=2||header.Count<0||header.Count>maxDiskBytes/16||(header.NilEntries&&header.Count!=0){return d,nil,fmt.Errorf("unsupported or invalid record header")}
 d.Hard=header.Hard;d.Snapshot=header.Snapshot
 if !header.NilEntries{d.Entries=make([]pb.Entry,0,header.Count)}
 rows,e:=h.stmt("SELECT idx,CASE WHEN length(payload)<=8388608 THEN payload END FROM raft_entry ORDER BY idx");if e!=nil{return d,nil,e};defer C.sqlite3_finalize(rows)
 total:=len(b)
 for {
  rc:=C.sqlite3_step(rows);if rc==C.SQLITE_DONE{break}
  if rc!=C.SQLITE_ROW||len(d.Entries)>=header.Count||C.sqlite3_column_type(rows,0)!=C.SQLITE_BLOB||C.sqlite3_column_bytes(rows,0)!=8||C.sqlite3_column_type(rows,1)!=C.SQLITE_BLOB{return d,nil,fmt.Errorf("invalid log row")}
  n:=int(C.sqlite3_column_bytes(rows,1));if n>maxDiskBytes-total{return d,nil,fmt.Errorf("log capacity exceeded")};total+=n
  key:=C.GoBytes(C.sqlite3_column_blob(rows,0),8)
  var entry pb.Entry
  if e=json.Unmarshal(C.GoBytes(C.sqlite3_column_blob(rows,1),C.int(n)),&entry);e!=nil{return d,nil,e}
  if entry.Index!=binary.BigEndian.Uint64(key){return d,nil,fmt.Errorf("entry index mismatch")}
  d.Entries=append(d.Entries,entry)
 }
 if len(d.Entries)!=header.Count{return d,nil,fmt.Errorf("entry count mismatch")}
 full,e:=diskBytes(d);if e!=nil{return d,nil,e}
 sum:=sha256.Sum256(full)
 if !bytes.Equal(sum[:],digest){return d,nil,fmt.Errorf("record checksum mismatch")}
 return d,full,nil
}
func sqliteLoad(path string,id uint64)(disk,error){
 h,e:=sqliteOpen(path);if e!=nil{return disk{},e};defer h.close()
 if e=h.exec("BEGIN");e!=nil{return disk{},e};defer h.exec("ROLLBACK")
 d,_,e:=h.read(id);if e!=nil{return disk{},e};if e=h.exec("COMMIT");e!=nil{return disk{},e};return d,nil
}
func monotoneDisk(old,next disk)error{
 a,b:=old.Hard,next.Hard
 if b.Term<a.Term||b.Commit<a.Commit||(b.Term==a.Term&&a.Vote!=0&&b.Vote!=a.Vote){return fmt.Errorf("hard state regressed or double vote")}
 lo,hi:=old.Snapshot.Metadata.Index,next.Snapshot.Metadata.Index
 if hi<lo||(hi==lo&&!reflect.DeepEqual(old.Snapshot,next.Snapshot)){return fmt.Errorf("snapshot regressed or rewritten")}
 // Existing committed suffix entries not covered by the newer trusted
 // snapshot must remain byte-identical. Snapshot semantics are Raft's job.
 for _,v:=range old.Entries{
  if v.Index>a.Commit||v.Index<=hi{continue}
  i:=v.Index-hi-1
  if i>=uint64(len(next.Entries))||!reflect.DeepEqual(v,next.Entries[i]){return fmt.Errorf("committed entry rewritten")}
 }
 return nil
}
func sqliteSave(path string,id uint64,next disk)error{
 b,e:=diskBytes(next);if e!=nil{return e};sum:=sha256.Sum256(b)
 h,e:=sqliteOpen(path);if e!=nil{return e};defer h.close()
 if e=h.exec("BEGIN IMMEDIATE");e!=nil{return e};defer h.exec("ROLLBACK")
 old,_,e:=h.read(id);if e!=nil{return e}
 if e=monotoneDisk(old,next);e!=nil{return e}
 // Only delete entries absent from the new record or whose bytes changed.
 oldBy:=make(map[uint64]pb.Entry,len(old.Entries));nextBy:=make(map[uint64]pb.Entry,len(next.Entries))
 for _,v:=range old.Entries{oldBy[v.Index]=v}
 for _,v:=range next.Entries{nextBy[v.Index]=v}
 for _,v:=range old.Entries{
  if w,ok:=nextBy[v.Index];ok&&reflect.DeepEqual(v,w){continue}
  if e=h.writeEntry("DELETE FROM raft_entry WHERE idx=?",entryKey(v.Index),nil);e!=nil{return e}
 }
 for _,v:=range next.Entries{
  if w,ok:=oldBy[v.Index];ok&&reflect.DeepEqual(v,w){continue}
  body,e:=entryBytes(v);if e!=nil{return e}
  if e=h.writeEntry("INSERT INTO raft_entry(idx,payload) VALUES(?,?)",entryKey(v.Index),body);e!=nil{return e}
 }
 header,e:=headerBytes(next);if e!=nil{return e}
 s,e:=h.stmt("UPDATE raft_record SET payload=?,digest=? WHERE slot=1 AND voter=?");if e!=nil{return e}
 ok:=bindBlob(s,1,header)&&bindBlob(s,2,sum[:])&&C.sqlite3_bind_int64(s,3,C.sqlite3_int64(id))==C.SQLITE_OK&&C.sqlite3_step(s)==C.SQLITE_DONE&&C.sqlite3_changes(h.db)==1
 C.sqlite3_finalize(s);if !ok{return h.err("persist")}
 _,actual,e:=h.read(id);if e!=nil{return e}
 if !bytes.Equal(actual,b){return fmt.Errorf("persist readback mismatch")}
 return h.exec("COMMIT")
}
