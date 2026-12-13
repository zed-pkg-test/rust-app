#include "PoolRetirementRegistryV1.hpp"
#include <array>
#include <chrono>
#include <future>
#include <iostream>
#include <unistd.h>
using namespace atto::host;
using R=PoolRetirementRegistryV1;
static void check(bool v){if(!v)throw std::logic_error("physical receipt invariant");}
struct Pipe {
    int f[2]{-1,-1};
    Pipe(){if(::pipe(f)!=0)throw std::runtime_error("pipe");}
    ~Pipe(){for(int fd:f)if(fd>=0)::close(fd);}
    Pipe(const Pipe&)=delete;
    Pipe& operator=(const Pipe&)=delete;
};
int main(){
    using namespace std::chrono_literals;
    for(unsigned round=0;round<64;++round){
        R r(2,16,4,16,2),peer(1,8,2,8,1);
        auto a=r.register_pool(1,8),b=r.register_pool(1,8);
        auto h=r.begin_handler();
        auto t=r.enroll_physical().value(),u=r.enroll_physical().value(),foreign=peer.enroll_physical().value();
        check(!r.enroll_physical()&&!r.settle_physical(foreign)&&!peer.settle_physical(t));
        std::array<std::unique_ptr<R::Work>,2> work{r.launch(a,h),r.launch(b,h)};
        std::array<Pipe,2> pipes;
        std::array<std::promise<void>,2> ready,release;
        std::array<std::future<void>,2> done,tail,workers;
        for(unsigned i=0;i<2;++i){
            done[i]=ready[i].get_future();tail[i]=release[i].get_future();
            unsigned char value=static_cast<unsigned char>(41+i);
            check(::write(pipes[i].f[1],&value,1)==1);
            workers[i]=std::async(std::launch::async,[&,i]{
                work[i]->run([&](auto& view){check(::read(pipes[i].f[0],view.data(),1)==1);});
                check(!work[i]->settle([&](auto& view,auto err){check(!err&&view[0]==41+i);}));
                ready[i].set_value();
                check(tail[i].wait_for(5s)==std::future_status::ready);
                // Physical driver tail still owns the read descriptor until here.
                check(::close(pipes[i].f[0])==0);pipes[i].f[0]=-1;
            });
        }
        r.finish_handler(h);r.close();peer.close();
        check(r.cancel_physical(t)&&!r.cancel_physical(t)&&!r.enroll_physical());
        for(auto& f:done)check(f.wait_for(5s)==std::future_status::ready);
        check(!r.try_retire());
        auto s=r.snapshot();check(s.debt.used_bytes==0&&s.debt.free==s.debt.capacity);
        check(s.pools[0].storage_bytes==0&&s.pools[1].storage_bytes==0);
        check(s.physical_live==1&&s.physical_cancelled==1);
        std::array<R::PhysicalTicket,2> tickets{t,u};
        unsigned first=round%2;
        for(unsigned step=0;step<2;++step){
            unsigned i=step?1-first:first;
            release[i].set_value();workers[i].get();
            check(r.settle_physical(tickets[i])&&!r.settle_physical(tickets[i]));
            check(r.try_retire()==(step==1));check(!peer.try_retire());
        }
        check(peer.settle_physical(foreign)&&peer.try_retire());
    }
    for(unsigned i=0;i<128;++i){
        R r(1,8,2,8,1);std::promise<void> go;auto start=go.get_future().share();
        auto f=std::async(std::launch::async,[&]{start.wait();return r.enroll_physical();});
        go.set_value();r.close();bool early=r.try_retire();auto t=f.get();
        check(early==!t.has_value());
        if(t)check(r.settle_physical(*t));
        check(r.try_retire()&&!r.enroll_physical());
    }
    {R r(1,8,2,8,2);auto old=r.enroll_physical().value();check(r.settle_physical(old));
     auto t=r.enroll_physical().value(),u=r.enroll_physical().value();check(!r.settle_physical(old));
     check(r.quarantine_physical(t)&&!r.settle_physical(t)&&!r.settle_physical(u));
     r.close();check(!r.try_retire());auto s=r.snapshot();check(s.physical_failed&&s.physical_quarantine==1&&s.physical_live==1);}
    {R r(1,8,2,8);check(!r.enroll_physical());r.close();check(r.try_retire());}
    std::cout<<"NATIVE_PHYSICAL_TAIL_PASS cases=64 reads=128 joins=128 seal_races=128\n";
}
