#include "MultiPoolReservationLedgerV1.hpp"
#include <array>
#include <atomic>
#include <barrier>
#include <cstdlib>
#include <iostream>
#include <limits>
#include <optional>
#include <thread>
#include <vector>
using Ledger = atto_multi_pool_v1::Ledger<2, 4>;
static void need(bool b) { if (!b) std::abort(); }
int main() {
    constexpr unsigned workers = 8, rounds = 256;
    Ledger ledger({3, 6});
    std::array<std::optional<Ledger::Receipt>, workers> receipts;
    std::barrier sync(static_cast<std::ptrdiff_t>(workers));
    std::atomic<unsigned> admitted{0}, refunded{0};
    std::vector<std::thread> threads;
    for (unsigned i=0;i<workers;++i) threads.emplace_back([&, i] {
        for (unsigned r=0;r<rounds;++r) {
            auto receipt = ledger.reserve({1, 2});
            if (receipt) { receipts[i].emplace(std::move(*receipt)); admitted.fetch_add(1); }
            sync.arrive_and_wait();
            if (i==0) { need(ledger.used()==Ledger::Counts{3,6}); need(admitted.load()==3*(r+1)); }
            sync.arrive_and_wait();
            for (unsigned j : {i, (i+1)%workers}) {
                if (receipts[j] && ledger.acknowledge_reclaim(*receipts[j])) refunded.fetch_add(1);
            }
            sync.arrive_and_wait();
            if (i==0) { need(ledger.used()==Ledger::Counts{0,0}); need(refunded.load()==3*(r+1)); }
            sync.arrive_and_wait();
            receipts[i].reset();
            sync.arrive_and_wait();
        }
    });
    for (auto& t : threads) t.join();
    // Force reuse of slot zero, retain old receipt, and reject wrong ledger.
    Ledger a({9,9}), b({9,9});
    auto old=a.reserve({3,4}); need(old.has_value());
    auto other=b.reserve({2,3}); need(other.has_value());
    need(!b.acknowledge_reclaim(*old)); need(b.used()==Ledger::Counts{2,3});
    need(b.acknowledge_reclaim(*other));
    need(a.acknowledge_reclaim(*old));
    auto current=a.reserve({1,2}); need(current.has_value());
    need(!a.acknowledge_reclaim(*old)); need(a.used()==Ledger::Counts{1,2});
    auto moved=std::move(*current); need(!a.acknowledge_reclaim(*current));
    need(a.acknowledge_reclaim(moved)); need(!a.acknowledge_reclaim(moved));
    need(a.used()==Ledger::Counts{0,0});
    // Asymmetric capacity and unsigned boundary: denial must not partially debit.
    constexpr auto max=std::numeric_limits<std::uint64_t>::max();
    Ledger edge({max,7}); auto full=edge.reserve({max,6}); need(full.has_value());
    need(!edge.reserve({0,2})); need(!edge.reserve({1,0}));
    need(edge.used()==Ledger::Counts{max,6}); need(edge.acknowledge_reclaim(*full));
    need(edge.used()==Ledger::Counts{0,0});
    std::cout << "MULTI_POOL_CONCURRENT_PASS rounds=" << rounds << " reserve_attempts=" << rounds*workers
              << " admissions=" << admitted << " refund_attempts=" << 2*admitted << " refunds=" << refunded << '\n';
}
