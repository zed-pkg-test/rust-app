#include "MultiPoolReservationLedgerV1.hpp"
#include <barrier>
#include <cstdlib>
#include <iostream>
#include <thread>

int main() {
    using L = atto_multi_pool_v1::Ledger<3, 1>;
    constexpr auto max = std::numeric_limits<std::uint64_t>::max();
    constexpr int rounds = 20000;
    const L::Counts full{max, 7, 9}, empty{};
    L ledger(full);
    std::barrier gate(2);
    std::thread writer([&] {
        for (int i=0; i<rounds; ++i) {
            gate.arrive_and_wait();
            auto r = ledger.reserve({max, 7, 9});
            if (!r || !ledger.acknowledge_reclaim(*r)) std::abort();
            gate.arrive_and_wait();
        }
    });
    for (int i=0; i<rounds; ++i) {
        gate.arrive_and_wait();
        auto snapshot = ledger.used();
        if (snapshot != empty && snapshot != full) std::abort();
        gate.arrive_and_wait();
    }
    writer.join();
    if (ledger.used() != empty) std::abort();
    std::cout << "MULTI_POOL_OBSERVER_PASS rounds=20000\n";
}
