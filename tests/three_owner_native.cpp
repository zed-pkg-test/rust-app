#include "MultiPoolScopedAllocationV1.hpp"
#include <algorithm>
#include <chrono>
#include <iostream>
#include <semaphore>
#include <thread>
using L=atto_multi_pool_v1::Ledger<2,4>;
static void need(bool b){if(!b)std::abort();}
struct Backing {
    enum Event { First, Second, FreeFirst, FreeSecond, Done };
    unsigned fail=0, allocs=0, frees=0;
    std::array<void*,2> live{};
    std::binary_semaphore ready{0}, go{0};
    Event event=First;
    void pause(Event e) noexcept {
        event=e; ready.release();
        need(go.try_acquire_for(std::chrono::seconds(5)));
    }
    void* allocate(std::size_t n) noexcept {
        unsigned i=allocs++; need(i<2&&n==(i?16u:8u));
        pause(i?Second:First);
        if(fail==i+1)return nullptr;
        live[i]=std::malloc(n); need(live[i]!=nullptr); return live[i];
    }
    void release(void* p) noexcept {
        unsigned i=frees; need(i<2&&p&&p==live[i]);
        pause(i?FreeSecond:FreeFirst); std::free(p); live[i]=nullptr; ++frees;
    }
    Event wait() {need(ready.try_acquire_for(std::chrono::seconds(5)));return event;}
};
using S=atto_multi_pool_v1::ScopedAllocation<2,4,Backing>;
int main(){
    unsigned rounds=0, probes=0, callbacks=0, successes=0, first_failures=0, second_failures=0;
    for(unsigned code=0;code<27;++code){
        std::array<unsigned,3> order{0,1,2};
        do {
            L l({24,48}); std::array<Backing,3> b; unsigned v=code;
            for(auto& x:b){x.fail=v%3;v/=3;}
            std::array<std::thread,3> threads;
            for(unsigned i=0;i<3;++i)threads[i]=std::thread([&,i]{auto& x=b[i]; {S s(l,x,{8,16});need(s.valid()==(x.fail==0));if(s.valid())need(s.data(0)&&s.data(1));} x.event=Backing::Done;x.ready.release();});
            std::array<Backing::Event,3> events;
            for(unsigned i=0;i<3;++i){events[i]=b[i].wait();need(events[i]==Backing::First);}
            unsigned charged=3;
            auto check=[&]{need(l.used()==L::Counts{8*charged,16*charged});need(!l.reserve({0,49-16*charged}));++probes;};
            auto advance=[&](unsigned i,Backing::Event expected){check();need(events[i]==expected);if(expected==Backing::FreeFirst||expected==Backing::FreeSecond)++callbacks;b[i].go.release();events[i]=b[i].wait();if(events[i]==Backing::Done){--charged;threads[i].join();}check();};
            for(unsigned i:order){advance(i,Backing::First);need(events[i]==(b[i].fail==1?Backing::Done:Backing::Second));}
            for(unsigned i:order)if(b[i].fail!=1){advance(i,Backing::Second);need(events[i]==Backing::FreeFirst);}
            for(unsigned i:order)if(b[i].fail!=1){advance(i,Backing::FreeFirst);need(events[i]==(b[i].fail==2?Backing::Done:Backing::FreeSecond));if(b[i].fail==0)advance(i,Backing::FreeSecond);}
            for(auto& x:b){need(!x.live[0]&&!x.live[1]);need(x.allocs==(x.fail==1?1u:2u));need(x.frees==(x.fail==1?0u:x.fail==2?1u:2u));if(x.fail==0)++successes;else if(x.fail==1)++first_failures;else ++second_failures;}
            need(charged==0&&l.used()==L::Counts{0,0});auto r=l.reserve({24,48});need(r.has_value());need(l.acknowledge_reclaim(*r));++rounds;
        }while(std::next_permutation(order.begin(),order.end()));
    }
    need(rounds==162&&callbacks==486&&probes==2592&&successes==162&&first_failures==162&&second_failures==162);
    std::cout<<"THREE_OWNER_NATIVE_PASS rounds="<<rounds<<" release_callbacks="<<callbacks<<" denial_probes="<<probes<<" success="<<successes<<" first_fail="<<first_failures<<" second_fail="<<second_failures<<'\n';
}
