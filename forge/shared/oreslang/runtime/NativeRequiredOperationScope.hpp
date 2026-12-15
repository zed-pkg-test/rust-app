#pragma once
#include <array>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <memory>
#include <mutex>
#include <optional>
#include <stdexcept>
#include <utility>

namespace oreslang::runtime {
// Trusted host registry, not a guest TaskScope. Only short state transitions
// hold the mutex. The scheduler owns cancellation delivery and physical exit.
template <std::size_t Limit = 64>
class NativeRequiredOperationScope final {
    static_assert(Limit > 0 && Limit <= 4096);
    enum class Phase { Free, Active, Settled };
    struct Slot { Phase phase = Phase::Free; std::uint64_t generation = 0; bool cancel_claimed = false; };
    struct State {
        std::mutex mutex;
        std::array<Slot, Limit> slots{};
        std::size_t pending = 0;
        std::size_t deliveries = 0;
        std::uint64_t faults = 0;
        std::uint64_t next = 1;
        bool sealed = false;
        bool cancelled = false;
    };
    std::shared_ptr<State> state_ = std::make_shared<State>();
public:
    enum class Outcome { Ok, Cancelled, Fault };
    struct Snapshot { std::size_t pending; std::uint64_t faults; bool sealed; bool cancelled; bool drained; std::size_t cancellation_deliveries; };
    class Lease;
    // A scheduler claims a cancellation delivery once, then retains the claim
    // until its notification/cleanup returns. Abandonment reports a fault.
    // The delivery is advisory: operation commit/settlement still arbitrates
    // separately. No user callback is invoked by this registry.
    class CancellationClaim final {
        friend class Lease;
        std::shared_ptr<State> state_;
        explicit CancellationClaim(std::shared_ptr<State> state) noexcept
            : state_(std::move(state)) {}
    public:
        CancellationClaim(const CancellationClaim&) = delete;
        CancellationClaim& operator=(const CancellationClaim&) = delete;
        CancellationClaim(CancellationClaim&&) noexcept = default;
        CancellationClaim& operator=(CancellationClaim&&) = delete;
        ~CancellationClaim() { complete(true); }
        bool complete(bool failed = false) {
            if (!state_) return false;
            auto state = std::move(state_);
            std::lock_guard<std::mutex> guard(state->mutex);
            if (failed && state->faults != std::numeric_limits<std::uint64_t>::max())
                ++state->faults;
            --state->deliveries;
            return true;
        }
    };
    class Lease final {
        friend class NativeRequiredOperationScope;
        std::shared_ptr<State> state_;
        std::size_t slot_;
        std::uint64_t generation_;
        Lease(std::shared_ptr<State> state, std::size_t slot, std::uint64_t generation)
            : state_(std::move(state)), slot_(slot), generation_(generation) {}
        bool matches(Phase p) const {
            const auto& s = state_->slots[slot_];
            return s.generation == generation_ && s.phase == p;
        }
    public:
        // Copying a receipt does not create or retire work; stale generations
        // cannot mutate a reused slot. No implicit retirement on destruction.
        Lease(const Lease&) = default;
        Lease& operator=(const Lease&) = default;
        bool settle(Outcome outcome) const {
            if (outcome != Outcome::Ok && outcome != Outcome::Cancelled && outcome != Outcome::Fault)
                throw std::invalid_argument("invalid required operation outcome");
            std::lock_guard<std::mutex> guard(state_->mutex);
            if (!matches(Phase::Active)) return false;
            if (outcome == Outcome::Fault && state_->faults != std::numeric_limits<std::uint64_t>::max())
                ++state_->faults;
            state_->slots[slot_].phase = Phase::Settled;
            return true;
        }
        bool retire() const {
            std::lock_guard<std::mutex> guard(state_->mutex);
            if (!matches(Phase::Settled)) return false;
            state_->slots[slot_].phase = Phase::Free;
            --state_->pending;
            return true;
        }
        std::optional<Lease> admit_child() const {
            std::lock_guard<std::mutex> guard(state_->mutex);
            if (!matches(Phase::Active) || state_->cancelled) return std::nullopt;
            return admit_locked(state_);
        }
        std::optional<CancellationClaim> claim_cancellation() const {
            std::lock_guard<std::mutex> guard(state_->mutex);
            auto& slot = state_->slots[slot_];
            if (!matches(Phase::Active) || !state_->cancelled || slot.cancel_claimed)
                return std::nullopt;
            slot.cancel_claimed = true;
            ++state_->deliveries;
            return CancellationClaim(state_);
        }
        bool cancellation_requested() const {
            std::lock_guard<std::mutex> guard(state_->mutex);
            return matches(Phase::Active) && state_->cancelled;
        }
    };
private:
    static std::optional<Lease> admit_locked(const std::shared_ptr<State>& state) {
        if (state->pending == Limit || state->next == std::numeric_limits<std::uint64_t>::max())
            return std::nullopt;
        for (std::size_t i = 0; i < Limit; ++i) {
            auto& s = state->slots[i];
            if (s.phase != Phase::Free) continue;
            s.generation = state->next++;
            s.phase = Phase::Active;
            s.cancel_claimed = false;
            ++state->pending;
            return Lease(state, i, s.generation);
        }
        throw std::logic_error("required operation accounting diverged");
    }
public:
    NativeRequiredOperationScope() = default;
    NativeRequiredOperationScope(const NativeRequiredOperationScope&) = delete;
    NativeRequiredOperationScope& operator=(const NativeRequiredOperationScope&) = delete;
    std::optional<Lease> admit() {
        std::lock_guard<std::mutex> guard(state_->mutex);
        if (state_->sealed) return std::nullopt;
        return admit_locked(state_);
    }
    void seal() {
        std::lock_guard<std::mutex> guard(state_->mutex);
        state_->sealed = true;
    }
    bool request_cancel() {
        std::lock_guard<std::mutex> guard(state_->mutex);
        if (state_->cancelled || (state_->sealed && state_->pending == 0)) return false;
        state_->sealed = true;
        state_->cancelled = true;
        return true;
    }
    Snapshot snapshot() const {
        std::lock_guard<std::mutex> guard(state_->mutex);
        return {state_->pending, state_->faults, state_->sealed, state_->cancelled,
                state_->sealed && state_->pending == 0 && state_->deliveries == 0,
                state_->deliveries};
    }
};
} // namespace oreslang::runtime
