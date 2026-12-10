#include "MultiPoolScopedAllocationV1.hpp"
#include <chrono>
#include <iostream>
#include <semaphore>
#include <thread>
using L = atto_multi_pool_v1::Ledger<2,3>;
static void need(bool ok) { if (!ok) std::abort(); }
struct Backing {
    bool fail;
    unsigned attempts=0, releases=0;
    std::array<void*,2> live{};
    std::binary_semaphore ready{0}, proceed{0};
    explicit Backing(bool f):fail(f) {}
    void* allocate(std::size_t n) noexcept {
        need(attempts<2 && n==(attempts==0?8:16));
        unsigned i=attempts++;
        if(fail && i==1) return nullptr;
        return live[i]=std::malloc(n);
    }
    void release(void* p) noexcept {
        need(releases<2 && p==live[releases] && p);
        ready.release();
        need(proceed.try_acquire_for(std::chrono::seconds(2)));
        std::free(p); live[releases++]=nullptr;
    }
    void wait() { need(ready.try_acquire_for(std::chrono::seconds(2))); }
};
using Scope=atto_multi_pool_v1::ScopedAllocation<2,3,Backing>;
int main() {
    unsigned rounds=0, callbacks=0, probes=0;
    for(unsigned rep=0;rep<32;++rep) for(unsigned mode=0;mode<4;++mode) for(unsigned order=0;order<2;++order) {
        L l({16,32}); Backing a(mode&1), b(mode&2);
        auto work=[&](Backing& x) { Scope s(l,x,{8,16}); need(s.valid()==!x.fail); if(s.valid()) need(s.data(0)&&s.data(1)); };
        std::thread ta(work,std::ref(a)), tb(work,std::ref(b));
        a.wait(); b.wait();
        auto check=[&](L::Counts expected) { need(l.used()==expected); need(!l.reserve({0,expected[1]==32?1:17})); ++probes; };
        check({16,32});
        auto drain=[&](Backing& x,std::thread& t,L::Counts expected) {
            for(unsigned i=0;i<(x.fail?1u:2u);++i) {
                check(expected); ++callbacks; x.proceed.release();
                if(i+1<(x.fail?1u:2u)) x.wait();
            }
            t.join(); need(x.attempts==2 && x.releases==(x.fail?1u:2u));
            need(!x.live[0]&&!x.live[1]);
        };
        if(order==0) { drain(a,ta,{16,32}); drain(b,tb,{8,16}); }
        else { drain(b,tb,{16,32}); drain(a,ta,{8,16}); }
        need(l.used()==L::Counts{0,0});
        auto r=l.reserve({16,32}); need(r.has_value()); need(l.acknowledge_reclaim(*r));
        need(l.used()==L::Counts{0,0}); ++rounds;
    }
    need(rounds==256 && callbacks==768 && probes==1024);
    std::cout<<"CONCURRENT_SCOPE_PASS rounds="<<rounds<<" release_callbacks="<<callbacks<<" denial_probes="<<probes<<'\n';
}
