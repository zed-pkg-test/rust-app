// Independent public two-reply quorum reference, fixed three-member roster.
#include <array>
#include <cstdint>
#include <iostream>
#include <stdexcept>
#include <vector>
struct Reply { unsigned member, flags; std::uint64_t prior; unsigned value; };
// Flags stand for already verified authentication, domain and promise.
static unsigned select(Reply a, Reply b, std::uint64_t ballot) {
    for (Reply r : {a,b}) {
        if (r.member < 1 || r.member > 3 || r.flags != 7 ||
            ((r.prior == 0) != (r.value == 0)) || r.prior > ballot) return 0;
    }
    if (!ballot || a.member == b.member) return 0;
    if (a.prior == b.prior && a.value != b.value) return 0;
    if (a.prior == 0 && b.prior == 0) return 3;
    return a.prior >= b.prior ? a.value : b.value;
}
static unsigned oracle(Reply a, Reply b, std::uint64_t ballot) {
    unsigned mask = 0;
    if (ballot == 0) return 0;
    for (auto r : {a,b}) {
        if (r.member == 0 || r.member > 3 || (mask & (1u << r.member)) ||
            r.flags != 7 || r.prior > ballot || (r.prior ? !r.value : r.value)) return 0;
        mask |= 1u << r.member;
    }
    if (a.prior == b.prior) return a.value != b.value ? 0 : a.prior ? a.value : 3;
    return a.prior < b.prior ? b.value : a.value;
}
int main() {
    const std::array<std::uint64_t,7> values{0,1,2,(1ull<<53)+1,(1ull<<63)-1,1ull<<63,UINT64_MAX};
    std::vector<Reply> replies;
    for (unsigned id=0;id<=4;++id) for(unsigned flags: {0u,3u,5u,6u,7u})
        for(auto prior:values) for(unsigned v=0;v<3;++v) replies.push_back({id,flags,prior,v});
    std::array<std::uint64_t,4> counts{};
    for (auto ballot:values) for (auto a:replies) for (auto b:replies) {
        auto result=select(a,b,ballot);
        if(result!=oracle(a,b,ballot)) throw std::runtime_error("selection mismatch");
        ++counts.at(result);
    }
    std::cout<<"cases="<<counts[0]+counts[1]+counts[2]+counts[3]<<" denied="<<counts[0]
        <<" value1="<<counts[1]<<" value2="<<counts[2]<<" fallback="<<counts[3]<<'\n';
}
