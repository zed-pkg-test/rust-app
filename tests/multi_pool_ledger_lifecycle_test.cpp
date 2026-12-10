#include "MultiPoolReservationLedgerV1.hpp"
#include <barrier>
#include <cstdlib>
#include <iostream>
#include <thread>
using L = atto_multi_pool_v1::Ledger<2, 4>;
static void need(bool v) { if (!v) std::abort(); }
int main() {
    L empty({0,0}); need(!empty.drained()); empty.seal(); need(empty.drained());
    empty.seal(); need(!empty.reserve({0,0}));
    L zero({0,0}); auto z=zero.reserve({0,0}); need(z.has_value());
    zero.seal(); need(!zero.drained()); need(zero.used()==L::Counts{0,0});
    need(!zero.reserve({0,0})); need(zero.acknowledge_reclaim(*z));
    need(zero.drained()); need(!zero.acknowledge_reclaim(*z)); need(zero.drained());
    constexpr unsigned rounds=512;
    unsigned admitted=0;
    for (unsigned r=0;r<rounds;++r) {
        L l({4,4}); auto held=l.reserve({1,2}); need(held.has_value());
        std::optional<L::Receipt> raced;
        std::barrier start(2);
        std::thread t([&]{ start.arrive_and_wait(); auto v=l.reserve({2,1}); if(v) raced.emplace(std::move(*v)); });
        start.arrive_and_wait(); l.seal(); t.join();
        need(!l.drained()); need(!l.reserve({0,0}));
        need(l.used()==(raced?L::Counts{3,3}:L::Counts{1,2}));
        L wrong({4,4}); wrong.seal(); need(!wrong.acknowledge_reclaim(*held)); need(wrong.drained());
        need(l.acknowledge_reclaim(*held)); need(!l.acknowledge_reclaim(*held));
        if(raced) { ++admitted; need(!l.drained()); need(l.used()==L::Counts{2,1}); need(l.acknowledge_reclaim(*raced)); }
        need(l.drained()); need(l.used()==L::Counts{0,0}); l.seal(); need(l.drained());
    }
    std::cout << "LEDGER_LIFECYCLE_PASS rounds=" << rounds << " admitted_before_seal=" << admitted << '\n';
}
