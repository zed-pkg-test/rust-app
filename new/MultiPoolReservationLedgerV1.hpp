#pragma once
// Trusted host candidate: backing must be reclaimed before refund.
// One mutex linearizes a fixed-size ledger and all receipt identities.
#include <array>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <mutex>
#include <optional>
#include <utility>

namespace atto_multi_pool_v1 {
template<std::size_t Pools, std::size_t Slots>
class Ledger final {
    static_assert(Pools > 0 && Slots > 0);
public:
    using Counts = std::array<std::uint64_t, Pools>;
    using Request = std::array<std::optional<std::uint64_t>, Pools>;
    class Receipt final {
        friend class Ledger;
        const Ledger* owner_;
        std::size_t slot_;
        std::uint64_t generation_;
        Receipt(const Ledger* owner, std::size_t slot, std::uint64_t gen) noexcept
            : owner_(owner), slot_(slot), generation_(gen) {}
    public:
        Receipt(const Receipt&) = delete;
        Receipt& operator=(const Receipt&) = delete;
        Receipt& operator=(Receipt&&) = delete;
        Receipt(Receipt&& r) noexcept : owner_(std::exchange(r.owner_, nullptr)),
            slot_(r.slot_), generation_(r.generation_) {}
    };
private:
    struct Entry {
        Counts charges{};
        std::uint64_t generation = 1;
        bool active = false;
    };
    const Counts cap_;
    Counts used_{};
    std::array<Entry, Slots> entries_{};
    bool sealed_ = false;
    std::size_t active_ = 0;
    mutable std::mutex gate_;
public:
    explicit Ledger(Counts cap) noexcept : cap_(cap) {}
    Ledger(const Ledger&) = delete;
    Ledger& operator=(const Ledger&) = delete;
    [[nodiscard]] Counts used() const { std::lock_guard lock(gate_); return used_; }
    // Close admission without discarding receipts or refunding backing.
    void seal() { std::lock_guard lock(gate_); sealed_ = true; }
    // Zero charges do not imply that every live receipt has settled.
    [[nodiscard]] bool drained() const {
        std::lock_guard lock(gate_); return sealed_ && active_ == 0;
    }
    [[nodiscard]] std::optional<Receipt> reserve(const Request& request) {
        std::lock_guard lock(gate_);
        if (sealed_) return std::nullopt;
        bool selected = false;
        for (std::size_t i = 0; i < Pools; ++i) {
            if (!request[i]) continue;
            selected = true;
            if (*request[i] > cap_[i] - used_[i]) return std::nullopt;
        }
        if (!selected) return std::nullopt;
        for (std::size_t s = 0; s < Slots; ++s) {
            auto& e = entries_[s];
            if (e.active || e.generation == std::numeric_limits<std::uint64_t>::max()) continue;
            for (std::size_t i = 0; i < Pools; ++i) {
                e.charges[i] = request[i].value_or(0);
                used_[i] += e.charges[i];
            }
            e.active = true;
            ++active_;
            return std::optional<Receipt>(Receipt(this, s, e.generation));
        }
        return std::nullopt;
    }
    // Receipt must remain stable during concurrent acknowledgement; ledger must
    // outlive receipts. No implicit refund, and no caller-supplied release amounts.
    [[nodiscard]] bool acknowledge_reclaim(const Receipt& r) {
        std::lock_guard lock(gate_);
        if (r.owner_ != this || r.slot_ >= Slots) return false;
        auto& e = entries_[r.slot_];
        if (!e.active || e.generation != r.generation_) return false;
        for (std::size_t i = 0; i < Pools; ++i) used_[i] -= e.charges[i];
        e.charges = {};
        e.active = false;
        --active_;
        ++e.generation;
        return true;
    }
};
}
