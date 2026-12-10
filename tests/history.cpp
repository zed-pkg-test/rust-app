// Actual pinned host ledger; bounded histories, not an unbounded proof.
#include "MultiPoolReservationLedgerV1.hpp"
#include <algorithm>
#include <array>
#include <atomic>
#include <barrier>
#include <cstdlib>
#include <iostream>
#include <thread>
using L = atto_multi_pool_v1::Ledger<2,3>;
using C = L::Counts;
static void need(bool ok) { if (!ok) std::abort(); }
static bool matches(C cap,C peer,C a,C b,bool ra,bool rb,C actual,
                    const std::array<unsigned,3>& begin,const std::array<unsigned,3>& end) {
    std::array<int,3> order{0,1,2};
    do {
        bool legal=true;
        for(std::size_t i=0;i<3;++i) for(std::size_t j=i+1;j<3;++j)
            if(end[order[j]]<begin[order[i]]) legal=false;
        if(!legal) continue;
        C u=peer; bool result[2]{};
        for(int op:order) {
            if(op==2) { for(std::size_t j=0;j<2;++j) u[j]-=peer[j]; continue; }
            const C& r=op==0?a:b;
            result[op]=r[0]<=cap[0]-u[0] && r[1]<=cap[1]-u[1];
            if(result[op]) for(std::size_t j=0;j<2;++j) u[j]+=r[j];
        }
        if(result[0]==ra && result[1]==rb && u==actual) return true;
    } while(std::next_permutation(order.begin(),order.end()));
    return false;
}
int main() {
    // Nonvacuity: the same outcomes are legal only if release precedes A.
    need(!matches({1,1},{1,1},{1,1},{1,1},true,false,{1,1},{1,3,5},{2,4,6}));
    need(matches({1,1},{1,1},{1,1},{1,1},true,false,{1,1},{3,5,1},{4,6,2}));
    std::size_t histories=0,stale=0,duplicate=0;
    for(std::uint64_t ca=1;ca<=3;++ca) for(std::uint64_t cb=1;cb<=3;++cb)
    for(std::uint64_t pa=0;pa<=ca;++pa) for(std::uint64_t pb=0;pb<=cb;++pb)
    for(std::uint64_t a=1;a<=2;++a) for(std::uint64_t b=1;b<=2;++b)
    for(std::uint64_t x=1;x<=2;++x) for(std::uint64_t y=1;y<=2;++y) {
        L l({ca,cb}); auto peer=l.reserve({pa,pb}); need(peer.has_value());
        std::optional<L::Receipt> ra,rb; bool released=false;
        std::atomic<unsigned> clock{0};
        std::array<unsigned,3> begin{},end{};
        std::barrier start(4);
        std::thread ta([&]{start.arrive_and_wait();begin[0]=++clock;auto r=l.reserve({a,b});end[0]=++clock;if(r)ra.emplace(std::move(*r));});
        std::thread tb([&]{start.arrive_and_wait();begin[1]=++clock;auto r=l.reserve({x,y});end[1]=++clock;if(r)rb.emplace(std::move(*r));});
        std::thread tr([&]{start.arrive_and_wait();begin[2]=++clock;released=l.acknowledge_reclaim(*peer);end[2]=++clock;});
        start.arrive_and_wait();ta.join();tb.join();tr.join();need(released);
        const C used=l.used();need(matches({ca,cb},{pa,pb},{a,b},{x,y},ra.has_value(),rb.has_value(),used,begin,end));
        need(!l.acknowledge_reclaim(*peer));need(l.used()==used);++stale;
        if(ra) need(l.acknowledge_reclaim(*ra));
        if(rb) need(l.acknowledge_reclaim(*rb));
        need(l.used()==C{0,0});
        auto next=l.reserve({ca,cb});need(next.has_value());
        need(!l.acknowledge_reclaim(*peer));need(l.used()==C{ca,cb});++stale;
        bool d1=false,d2=false;std::barrier dup(3);
        std::thread t1([&]{dup.arrive_and_wait();d1=l.acknowledge_reclaim(*next);});
        std::thread t2([&]{dup.arrive_and_wait();d2=l.acknowledge_reclaim(*next);});
        dup.arrive_and_wait();t1.join();t2.join();need(d1!=d2);need(l.used()==C{0,0});++duplicate;++histories;
    }
    need(histories==1296 && stale==2592 && duplicate==1296);
    std::cout<<"LEDGER_HISTORY_PASS histories="<<histories<<" stale="<<stale<<" duplicate_races="<<duplicate<<" ordering_controls=2"<<'\n';
}
