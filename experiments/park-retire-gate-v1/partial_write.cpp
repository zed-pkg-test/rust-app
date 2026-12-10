// Linux host reference: delivery receipts are distinct from admission receipts.
#include "ready_table.hpp"
#include <unistd.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <cerrno>
#include <algorithm>
#include <vector>
#include <string_view>
struct Stats { size_t partial=0, blocked=0, delivered=0, failed=0, independent=0, bytes=0; };
class Record {
    std::vector<char> data_;
    size_t offset_=0;
    bool terminal_=false;
public:
    explicit Record(size_t n):data_(n) {
        constexpr unsigned char pattern[]={0x41,0,0xc3,0xa9,0xf0,0x9f,0x98,0x80,0x0a};
        for(size_t i=0;i<n;++i)data_[i]=static_cast<char>(pattern[i%sizeof(pattern)]);
    }
    enum class Step { partial, blocked, delivered, failed, rejected };
    Step write_once(int fd) {
        if(terminal_)return Step::rejected;
        ssize_t n;
        do{n=write(fd,data_.data()+offset_,data_.size()-offset_);}while(n<0&&errno==EINTR);
        if(n<0&&(errno==EAGAIN||errno==EWOULDBLOCK))return Step::blocked;
        if(n<=0){assert(n<0&&errno==EPIPE);terminal_=true;return Step::failed;}
        assert(size_t(n)<=data_.size()-offset_);offset_+=size_t(n);
        if(offset_==data_.size()){terminal_=true;return Step::delivered;}
        return Step::partial;
    }
    size_t offset() const{return offset_;}
    size_t charge() const{return data_.size();}
    std::string_view prefix() const{return {data_.data(),offset_};}
    void release(){assert(terminal_);std::vector<char>().swap(data_);}
};
static void drain(int fd,size_t n,std::vector<char>& seen){
    std::array<char,4096> chunk{};
    while(n){ssize_t r;do{r=read(fd,chunk.data(),std::min(n,chunk.size()));}while(r<0&&errno==EINTR);
        assert(r>0);seen.insert(seen.end(),chunk.begin(),chunk.begin()+r);n-=size_t(r);}
}
static void writable(int fd,bool broken){
    pollfd p{fd,POLLOUT,0};int r;do{r=poll(&p,1,5000);}while(r<0&&errno==EINTR);
    assert(r==1);assert(p.revents&(broken?POLLERR:POLLOUT));
}
static void exercise(unsigned round,bool broken,Stats& s){
    using Step=Record::Step;
    int fd[2];assert(pipe(fd)==0);int cap=fcntl(fd[1],F_GETPIPE_SZ);assert(cap>0&&cap<=1048576);
    auto flags=fcntl(fd[1],F_GETFL);assert(flags>=0&&fcntl(fd[1],F_SETFL,flags|O_NONBLOCK)==0);
    // Payload is larger than the pipe and ends at a complete UTF-8 pattern.
    const size_t size=(size_t(cap)*3/9+2)*9;
    Record record(size);std::vector<char> seen;ReadyTable<2> ready(round+1);
    auto delivery=ready.reserve({1,1,1,1});assert(delivery&&ready.arm(*delivery)&&ready.retire(*delivery,77));
    size_t prior=0;bool independent=false;
    for(;;){
        auto step=record.write_once(fd[1]);assert(record.charge()==size);
        if(step==Step::partial){++s.partial;assert(record.offset()>prior&&record.offset()<size);assert(!ready.dispatch());}
        else if(step==Step::blocked){
            ++s.blocked;assert(record.offset()==prior&&record.offset()>0);assert(!ready.dispatch());
            if(!independent){auto t=ready.reserve({1,2,1,1});assert(t&&ready.arm(*t));assert(ready.complete(*t,Outcome::admitted)&&ready.retire(*t,88));auto r=ready.wait_dispatch();assert(r&&r->ticket==*t&&r->frame==88);independent=true;++s.independent;}
            drain(fd[0],record.offset()-seen.size(),seen);
            if(broken){assert(close(fd[0])==0);fd[0]=-1;writable(fd[1],true);}
            else writable(fd[1],false);
        }else{
            assert(independent);assert(step==(broken?Step::failed:Step::delivered));
            if(!broken){drain(fd[0],record.offset()-seen.size(),seen);assert(record.offset()==size);++s.delivered;}
            else{assert(record.offset()==prior&&record.offset()<size);++s.failed;}
            assert(seen.size()==record.offset());assert(std::equal(seen.begin(),seen.end(),record.prefix().begin()));
            s.bytes+=seen.size();assert(record.write_once(fd[1])==Step::rejected);record.release();assert(record.charge()==0);
            assert(ready.complete(*delivery,broken?Outcome::failed:Outcome::admitted));
            auto r=ready.wait_dispatch();assert(r&&r->ticket==*delivery&&r->frame==77&&r->outcome==(broken?Outcome::failed:Outcome::admitted));
            assert(!ready.complete(*delivery,Outcome::admitted));break;
        }
        prior=record.offset();
    }
    ready.seal();assert(!ready.wait_dispatch());assert((ready.accounting()==std::pair<size_t,size_t>{0,0}));
    if(fd[0]>=0){assert(close(fd[0])==0);}assert(close(fd[1])==0);
}
int main(){
    assert(signal(SIGPIPE,SIG_IGN)!=SIG_ERR);Stats s;
    for(unsigned i=0;i<200;++i)exercise(i,i%2==1,s);
    assert(s.partial>=200&&s.blocked>=200&&s.delivered==100&&s.failed==100&&s.independent==200);
    std::cout<<"PARTIAL_PASS rounds=200 partial="<<s.partial<<" EAGAIN="<<s.blocked<<" delivered="<<s.delivered<<" EPIPE="<<s.failed<<" independent="<<s.independent<<" bytes="<<s.bytes<<'\n';
}
