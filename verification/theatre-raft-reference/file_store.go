package reference

// File adapter for the existing Raft reference. One trusted writer per
// voter; checksum detects corruption, not malicious rollback. New format
// requires explicit provisioning; legacy bare JSON fails closed.
import (
 "bytes"
 "crypto/sha256"
 "encoding/binary"
 "encoding/json"
 "fmt"
 "io"
 "os"
 "path/filepath"
)
const fileHeader=8+8+32
var fileMagic=[]byte("ATTO-RF2")
func fileRecord(id uint64,d disk)([]byte,error){
 if id<1||id>5{return nil,fmt.Errorf("invalid voter")}
 b,e:=diskBytes(d);if e!=nil{return nil,e}
 out:=make([]byte,fileHeader+len(b));copy(out,fileMagic);binary.BigEndian.PutUint64(out[8:16],id);copy(out[fileHeader:],b)
 h:=sha256.New();h.Write(out[:16]);h.Write(b);copy(out[16:fileHeader],h.Sum(nil));return out,nil
}
func fileLoad(path string,id uint64)(disk,error){
 var d disk
 if id<1||id>5{return d,fmt.Errorf("invalid voter")}
 f,e:=os.Open(path);if e!=nil{return d,e};defer f.Close()
 info,e:=f.Stat();if e!=nil{return d,e}
 if !info.Mode().IsRegular()||info.Size()<fileHeader||info.Size()>fileHeader+maxDiskBytes{return d,fmt.Errorf("invalid file length")}
 b,e:=io.ReadAll(io.LimitReader(f,fileHeader+maxDiskBytes+1));if e!=nil{return d,e}
 if len(b)<fileHeader||len(b)>fileHeader+maxDiskBytes||!bytes.Equal(b[:8],fileMagic)||binary.BigEndian.Uint64(b[8:16])!=id{return d,fmt.Errorf("wrong file identity")}
 h:=sha256.New();h.Write(b[:16]);h.Write(b[fileHeader:]);if !bytes.Equal(b[16:fileHeader],h.Sum(nil)){return d,fmt.Errorf("record checksum mismatch")}
 if e=json.Unmarshal(b[fileHeader:],&d);e!=nil{return d,e}
 canonical,e:=diskBytes(d);if e!=nil{return d,e}
 if !bytes.Equal(canonical,b[fileHeader:]){return d,fmt.Errorf("noncanonical record")}
 return d,nil
}
func syncParent(path string)error{
 dir,e:=os.Open(filepath.Dir(path));if e!=nil{return e};defer dir.Close();return dir.Sync()
}
func fileCreate(path string,id uint64)error{
 b,e:=fileRecord(id,disk{});if e!=nil{return e}
 f,e:=os.OpenFile(path,os.O_CREATE|os.O_EXCL|os.O_WRONLY,0600);if e!=nil{return e}
 if _,e=f.Write(b);e!=nil{f.Close();return e};if e=f.Sync();e!=nil{f.Close();return e};if e=f.Close();e!=nil{return e}
 return syncParent(path)
}
func fileSave(path string,id uint64,next disk)error{
 b,e:=fileRecord(id,next);if e!=nil{return e}
 old,e:=fileLoad(path,id);if e!=nil{return e}
 if e=monotoneDisk(old,next);e!=nil{return e}
 f,e:=os.CreateTemp(filepath.Dir(path),".raft-");if e!=nil{return e}
 name:=f.Name();defer os.Remove(name)
 if _,e=f.Write(b);e!=nil{f.Close();return e};if e=f.Sync();e!=nil{f.Close();return e};if e=f.Close();e!=nil{return e}
 if e=os.Rename(name,path);e!=nil{return e};if e=syncParent(path);e!=nil{return e}
 actual,e:=fileLoad(path,id);if e!=nil{return e};got,e:=fileRecord(id,actual);if e!=nil{return e}
 if !bytes.Equal(got,b){return fmt.Errorf("persist readback mismatch")};return nil
}
