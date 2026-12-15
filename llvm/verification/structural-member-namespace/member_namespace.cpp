#include <array>
#include <cstdint>
#include <cstdlib>
#include <iostream>
#include <string>
#include <unordered_set>
#include <vector>

// Reference for the interface parser's member namespace; no compiler involved.
struct Member { unsigned name; int arity; }; // -1 = field
using Members = std::vector<Member>;

static bool admit(const Members& members, bool old_rule = false) {
    std::unordered_set<std::string> names;
    for (auto m : members) {
        const std::string name = std::to_string(m.name);
        if (m.arity < 0) {
            if (!old_rule && names.count("method-name:" + name)) return false;
            if (!names.insert("field:" + name).second) return false;
        } else {
            if (names.count("field:" + name)) return false;
            if (!names.insert("method:" + name + "/" + std::to_string(m.arity)).second) return false;
            names.insert("method-name:" + name);
        }
    }
    return true;
}

static bool oracle(const Members& members) {
    for (std::size_t i = 0; i < members.size(); ++i)
        for (std::size_t j = i + 1; j < members.size(); ++j) {
            const auto a = members[i], b = members[j];
            if (a.name == b.name && (a.arity < 0 || b.arity < 0 || a.arity == b.arity))
                return false;
        }
    return true;
}

int main() {
    std::uint64_t total = 0, accepted = 0, rejected = 0, old_false_accepts = 0;
    Members seq;
    const auto visit = [&](auto&& self, unsigned remaining) -> void {
        const bool expected = oracle(seq);
        const bool actual = admit(seq);
        if (expected != actual) std::abort();
        ++total;
        if (actual) ++accepted; else ++rejected;
        if (!expected && admit(seq, true)) ++old_false_accepts;
        if (remaining == 0) return;
        for (unsigned name = 0; name < 2; ++name)
            for (int arity = -1; arity <= 2; ++arity) {
                seq.push_back({name, arity});
                self(self, remaining - 1);
                seq.pop_back();
            }
    };
    visit(visit, 6);
    if (total != 299593 || old_false_accepts == 0) return 1;
    std::cout << "STRUCTURAL_MEMBER_REFERENCE_PASS cases=" << total
              << " accepted=" << accepted << " rejected=" << rejected
              << " old_false_accepts=" << old_false_accepts << '\n';
}
