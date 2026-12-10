#include "MultiPoolReservationLedgerV1.hpp"
#include <cstdlib>
#include <iostream>
#include <vector>
using Ledger = atto_multi_pool_v1::Ledger<2, 2>;
static void need(bool ok) { if (!ok) std::abort(); }
int main() {
    constexpr unsigned limit = RETIREMENT_LIMIT;
    static_assert(limit >= 2);
    Ledger l({10, 20});
    std::vector<Ledger::Receipt> retired;
    unsigned successes = 0, stale = 0;
    auto peer = l.reserve({3, 5}); need(peer.has_value());
    for (unsigned g = 1; g < limit; ++g) {
        auto r = l.reserve({2, 4}); need(r.has_value());
        need(l.used() == Ledger::Counts{5, 9});
        for (const auto& old : retired) { need(!l.acknowledge_reclaim(old)); ++stale; }
        need(!l.reserve({0, 0}));
        need(l.acknowledge_reclaim(*r)); ++successes;
        need(!l.acknowledge_reclaim(*r)); ++stale;
        need(l.used() == Ledger::Counts{3, 5});
        retired.push_back(std::move(*r));
    }
    need(!l.reserve({0, 0}));
    need(l.used() == Ledger::Counts{3, 5});
    need(l.acknowledge_reclaim(*peer)); ++successes;
    retired.push_back(std::move(*peer));
    for (unsigned g = 2; g < limit; ++g) {
        auto r = l.reserve({1, 7}); need(r.has_value());
        for (const auto& old : retired) { need(!l.acknowledge_reclaim(old)); ++stale; }
        need(l.used() == Ledger::Counts{1, 7});
        need(!l.reserve({0, 0}));
        need(l.acknowledge_reclaim(*r)); ++successes;
        need(!l.acknowledge_reclaim(*r)); ++stale;
        retired.push_back(std::move(*r));
    }
    for (const auto& old : retired) { need(!l.acknowledge_reclaim(old)); ++stale; }
    need(!l.reserve({0, 0})); need(!l.reserve({1, 1}));
    need(l.used() == Ledger::Counts{0, 0});
    need(successes == 2 * (limit - 1));
    std::cout << "RETIREMENT_PASS limit=" << limit << " refunds=" << successes << " stale_denied=" << stale << '\n';
}
