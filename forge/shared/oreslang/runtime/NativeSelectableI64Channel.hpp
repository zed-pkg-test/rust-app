#pragma once

#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdint>
#include <exception>
#include <functional>
#include <limits>
#include <memory>
#include <mutex>
#include <optional>
#include <stdexcept>
#include <utility>

namespace oreslang::runtime {

/**
 * Host/runtime bounded i64 channel substrate for native static-select lowering.
 *
 * Read readiness includes terminal EOF. Write readiness includes terminal
 * closed-channel failure, so a select arm cannot hang forever when a channel
 * closes while registered. Buffered values drain before EOF.
 *
 * Lock order contract:
 *   select arbiter -> channel mutexes in stable identity order
 *
 * Callback targets are copied, invoked and finally destroyed outside channel
 * mutexes. Copies of immutable notification handles are noexcept snapshots.
 * A target-copy failure during publication is a notification failure, not a
 * rollback of a committed operation. Trusted target copies must be safe to
 * perform concurrently; each delivery invokes its own target copy.
 */
template <std::size_t Capacity, std::size_t MaxWaiters = 64>
class NativeSelectableI64Channel final {
    static_assert(Capacity > 0, "channel capacity must be positive");
    static_assert(MaxWaiters > 0, "channel waiter capacity must be positive");

private:
    template <std::size_t, std::size_t> friend class NativeSelectableI64Channel;
    enum class WaitKind { Read, Write };

    using Notify = std::shared_ptr<const std::function<void()>>;

    struct Waiter final {
        std::uint64_t id = 0;
        bool active = false;
        Notify notify;
    };

    struct State final {
        mutable std::mutex mutex;
        std::array<std::int64_t, Capacity> values{};
        std::size_t head = 0;
        std::size_t tail = 0;
        std::size_t count = 0;
        std::array<Waiter, MaxWaiters> readers{};
        std::array<Waiter, MaxWaiters> writers{};
        std::uint64_t next_waiter_id = 1;
        std::exception_ptr notification_failure;
        bool closed = false;
    };

public:
    enum class ReadStatus {
        WouldBlock,
        Value,
        Eof,
    };

    struct ReadResult final {
        ReadStatus status = ReadStatus::WouldBlock;
        std::int64_t value = 0;
    };

    enum class WriteStatus {
        WouldBlock,
        Written,
        Closed,
    };

    class Subscription final {
    public:
        Subscription() = default;

        bool close() const {
            auto state = state_.lock();
            if (!state) return false;
            Notify retired;
            {
                std::lock_guard<std::mutex> guard(state->mutex);
                auto& waiters = kind_ == WaitKind::Read
                        ? state->readers : state->writers;
                if (index_ >= MaxWaiters) return false;
                auto& waiter = waiters[index_];
                if (!waiter.active || waiter.id != id_) return false;
                waiter.active = false;
                retired = std::move(waiter.notify);
            }
            return true;
        }

        bool active() const {
            auto state = state_.lock();
            if (!state) return false;
            std::lock_guard<std::mutex> guard(state->mutex);
            if (index_ >= MaxWaiters) return false;
            const auto& waiters = kind_ == WaitKind::Read
                    ? state->readers : state->writers;
            const auto& waiter = waiters[index_];
            return waiter.active && waiter.id == id_;
        }

    private:
        friend class NativeSelectableI64Channel;
        Subscription(const std::shared_ptr<State>& state,
                     WaitKind kind,
                     std::size_t index,
                     std::uint64_t id)
            : state_(state), kind_(kind), index_(index), id_(id) {}

        std::weak_ptr<State> state_;
        WaitKind kind_ = WaitKind::Read;
        std::size_t index_ = MaxWaiters;
        std::uint64_t id_ = 0;
    };

    class NotificationBatch final {
    public:
        NotificationBatch() = default;
        NotificationBatch(const NotificationBatch&) = delete;
        NotificationBatch& operator=(const NotificationBatch&) = delete;
        NotificationBatch(NotificationBatch&& other) noexcept
            : callbacks_(std::move(other.callbacks_)),
              count_(std::exchange(other.count_, 0)),
              state_(std::move(other.state_)),
              retired_(std::move(other.retired_)) {}

        NotificationBatch& operator=(NotificationBatch&& other) noexcept {
            if (this != &other) {
                reset();
                callbacks_ = std::move(other.callbacks_);
                count_ = std::exchange(other.count_, 0);
                state_ = std::move(other.state_);
                retired_ = std::move(other.retired_);
            }
            return *this;
        }

        bool empty() const noexcept { return count_ == 0 && !retired_; }
        std::size_t size() const noexcept { return count_; }

        void dispatch() noexcept {
            std::exception_ptr first_failure;
            for (std::size_t i = 0; i < count_; ++i) {
                auto callback = std::move(callbacks_[i]);
                callbacks_[i] = {};
                try {
                    if (callback) (*callback)();
                } catch (...) {
                    if (!first_failure)
                        first_failure = std::current_exception();
                }
            }
            count_ = 0;
            retired_.reset(); // release winning target outside the commit locks

            auto state = state_;
            state_.reset();
            if (!state || !first_failure) return;
            try {
                std::lock_guard<std::mutex> guard(state->mutex);
                if (!state->notification_failure)
                    state->notification_failure = std::move(first_failure);
            } catch (...) {
            }
        }

        ~NotificationBatch() noexcept = default;

    private:
        template <std::size_t, std::size_t> friend class NativeSelectableI64Channel;

        void reset() noexcept {
            for (std::size_t i = 0; i < count_; ++i)
                callbacks_[i] = {};
            count_ = 0;
            retired_.reset();
            state_.reset();
        }

        std::array<Notify, MaxWaiters> callbacks_{};
        std::size_t count_ = 0;
        std::shared_ptr<State> state_;
        Notify retired_;
    };

    NativeSelectableI64Channel()
        : state_(std::make_shared<State>()) {}

    NativeSelectableI64Channel(const NativeSelectableI64Channel&) = delete;
    NativeSelectableI64Channel& operator=(const NativeSelectableI64Channel&) = delete;
    NativeSelectableI64Channel(NativeSelectableI64Channel&&) = delete;
    NativeSelectableI64Channel& operator=(NativeSelectableI64Channel&&) = delete;

    template <class Callback>
    Subscription subscribe_readable(Callback&& callback) {
        return subscribe(WaitKind::Read, std::forward<Callback>(callback));
    }

    // Trusted owner-pumped select registrations retain terminal readiness
    // until the owner commits or revokes the exact subscription. Producer
    // callbacks are advisory; this is not the legacy one-shot observer API.
    template <class Callback>
    Subscription subscribe_readable_advisory(Callback&& callback) {
        return subscribe(WaitKind::Read, std::forward<Callback>(callback), true);
    }

    template <class Callback>
    Subscription subscribe_writable(Callback&& callback) {
        return subscribe(WaitKind::Write, std::forward<Callback>(callback));
    }

    bool close() {
        NotificationBatch readers;
        NotificationBatch writers;
        {
            std::lock_guard<std::mutex> guard(state_->mutex);
            if (state_->closed) return false;
            try {
                capture_locked(state_->readers, readers);
                capture_locked(state_->writers, writers);
            } catch (...) {
                readers.reset();
                writers.reset();
                throw;
            }
            state_->closed = true;
        }
        readers.dispatch();
        writers.dispatch();
        return true;
    }

    bool closed() const {
        std::lock_guard<std::mutex> guard(state_->mutex);
        return state_->closed;
    }

    bool try_commit_read(const Subscription& subscription,
                         ReadResult& result,
                         NotificationBatch& notifications) {
        require_empty_batch(notifications);
        result = {};
        std::lock_guard<std::mutex> guard(state_->mutex);
        if (!matches_locked(subscription, WaitKind::Read))
            return false;

        if (state_->count == 0) {
            if (!state_->closed) return false;
            notifications.retired_ = close_locked(state_->readers[subscription.index_]);
            result.status = ReadStatus::Eof;
            return true;
        }

        if (state_->closed && state_->count == 1)
            capture_locked(state_->readers, notifications);
        else
            capture_locked(state_->writers, notifications);

        result.value = state_->values[state_->head];
        state_->head = (state_->head + 1) % Capacity;
        --state_->count;
        notifications.retired_ = close_locked(state_->readers[subscription.index_]);
        result.status = ReadStatus::Value;
        return true;
    }

    bool try_commit_write(const Subscription& subscription,
                          std::int64_t value,
                          WriteStatus& result,
                          NotificationBatch& notifications) {
        require_empty_batch(notifications);
        result = WriteStatus::WouldBlock;
        std::lock_guard<std::mutex> guard(state_->mutex);
        if (!matches_locked(subscription, WaitKind::Write))
            return false;

        if (state_->closed) {
            notifications.retired_ = close_locked(state_->writers[subscription.index_]);
            result = WriteStatus::Closed;
            return true;
        }
        if (state_->count == Capacity) return false;

        capture_locked(state_->readers, notifications);
        state_->values[state_->tail] = value;
        state_->tail = (state_->tail + 1) % Capacity;
        ++state_->count;
        notifications.retired_ = close_locked(state_->writers[subscription.index_]);
        result = WriteStatus::Written;
        return true;
    }

    // One immediate attempt: closure dominates capacity exhaustion.
    WriteStatus try_write_result(std::int64_t value) {
        return try_write_batch(std::array<std::int64_t, 1>{value});
    }

    bool try_write(std::int64_t value) {
        return try_write_result(value) == WriteStatus::Written;
    }

    // Fixed-storage input, all-or-nothing publication. Snapshot immutable
    // callback handles before mutation. Delivery (including target copying)
    // occurs after commit; failures retire the waiter and are diagnostic only.
    // Empty batches succeed only while open and do not notify readers.
    template <std::size_t N>
    WriteStatus try_write_batch(const std::array<std::int64_t, N>& values) {
        NotificationBatch notifications;
        {
            std::lock_guard<std::mutex> guard(state_->mutex);
            if (state_->closed) return WriteStatus::Closed;
            if (N > Capacity - state_->count) return WriteStatus::WouldBlock;
            if constexpr (N == 0) return WriteStatus::Written;
            capture_locked(state_->readers, notifications);
            for (const auto value : values) {
                state_->values[state_->tail] = value;
                state_->tail = (state_->tail + 1) % Capacity;
            }
            state_->count += N;
        }
        notifications.dispatch();
        return WriteStatus::Written;
    }

    enum class CombinationStatus { Miss, Value, Exhausted };
    template <std::size_t N>
    struct CombinationReadResult {
        CombinationStatus status = CombinationStatus::Miss;
        std::size_t count = 0;
        std::array<std::size_t, N> indices{};
        std::array<std::int64_t, N> values{};
    };

    // Trusted immediate combination. Stable state-identity lock order, no
    // callbacks dispatched under channel locks. Caller must publish every
    // nonempty batch after its private policy/selection commit.
    template <std::size_t N>
    static CombinationReadResult<N> try_read_combination_deferred(
            const std::array<NativeSelectableI64Channel*, N>& channels,
            std::size_t quorum, std::array<NotificationBatch, N>& notifications) {
        static_assert(N >= 2 && N <= 64, "bounded combination arity");
        if (!quorum || quorum > N) throw std::invalid_argument("invalid read quorum");
        std::array<State*, N> order{};
        for (std::size_t i = 0; i < N; ++i) {
            if (!channels[i]) throw std::invalid_argument("null read channel");
            require_empty_batch(notifications[i]);
            order[i] = channels[i]->state_.get();
        }
        std::sort(order.begin(), order.end(), std::less<const void*>{});
        if (std::adjacent_find(order.begin(), order.end()) != order.end())
            throw std::invalid_argument("aliased combination channel");
        std::array<std::unique_lock<std::mutex>, N> locks;
        for (std::size_t i = 0; i < N; ++i)
            locks[i] = std::unique_lock<std::mutex>(order[i]->mutex);
        CombinationReadResult<N> result;
        std::size_t possible = 0;
        for (std::size_t i = 0; i < N; ++i) {
            const auto& s = *channels[i]->state_;
            if (s.count || !s.closed) ++possible;
            if (s.count && result.count < quorum) {
                result.indices[result.count] = i;
                result.values[result.count++] = s.values[s.head];
            }
        }
        if (result.count != quorum) {
            result = {};
            if (possible < quorum) result.status = CombinationStatus::Exhausted;
            return result;
        }
        // Snapshot every selected endpoint before consuming even one value.
        // Capture failure cannot publish a partial group.
        try {
            for (std::size_t k = 0; k < quorum; ++k) {
                auto& c = *channels[result.indices[k]];
                const auto& s = *c.state_;
                if (s.closed && s.count == 1)
                    c.capture_locked(s.readers, notifications[k]);
                else c.capture_locked(s.writers, notifications[k]);
            }
        } catch (...) {
            for (auto& batch : notifications) batch.reset();
            throw;
        }
        for (std::size_t k = 0; k < quorum; ++k) {
            auto& s = *channels[result.indices[k]]->state_;
            s.head = (s.head + 1) % Capacity;
            --s.count;
        }
        result.status = CombinationStatus::Value;
        return result;
    }

    enum class TransferStatus { SourceEmpty, DestinationFull, SourceEof, DestinationClosed, Transferred };

    // Bounded i64 host primitive across capacities and waiter budgets.
    // All channel-lock ordering uses state identity, even across specializations.
    template <std::size_t DCapacity, std::size_t DWaiters>
    static TransferStatus try_transfer_deferred(
            NativeSelectableI64Channel& source,
            NativeSelectableI64Channel<DCapacity, DWaiters>& destination,
            NotificationBatch& source_notifications,
            typename NativeSelectableI64Channel<DCapacity, DWaiters>::NotificationBatch& destination_notifications) {
        if (static_cast<const void*>(&source) == static_cast<const void*>(&destination) ||
            static_cast<const void*>(&source_notifications) == static_cast<const void*>(&destination_notifications))
            throw std::invalid_argument("aliased channel transfer");
        require_empty_batch(source_notifications);
        destination.require_empty_batch(destination_notifications);
        auto& s = *source.state_;
        auto& d = *destination.state_;
        auto* first = &s.mutex;
        auto* second = &d.mutex;
        if (std::less<const void*>{}(&d, &s)) std::swap(first, second);
        std::unique_lock<std::mutex> first_lock(*first);
        std::unique_lock<std::mutex> second_lock(*second);
        if (!s.count && s.closed) return TransferStatus::SourceEof;
        if (d.closed) return TransferStatus::DestinationClosed;
        if (!s.count) return TransferStatus::SourceEmpty;
        if (d.count == DCapacity) return TransferStatus::DestinationFull;
        try {
            if (s.closed && s.count == 1)
                source.capture_locked(s.readers, source_notifications);
            else source.capture_locked(s.writers, source_notifications);
            destination.capture_locked(d.readers, destination_notifications);
        } catch (...) {
            second_lock.unlock();
            first_lock.unlock();
            source_notifications.reset();
            destination_notifications.reset();
            throw;
        }
        d.values[d.tail] = s.values[s.head];
        d.tail = (d.tail + 1) % DCapacity;
        ++d.count;
        s.head = (s.head + 1) % Capacity;
        --s.count;
        return TransferStatus::Transferred;
    }

    // Trusted immediate read with notification publication deferred to caller.
    // Caller must dispatch the batch after its own commit effects settle.
    ReadResult try_read_result_deferred(NotificationBatch& notifications) {
        require_empty_batch(notifications);
        ReadResult result;
        {
            std::lock_guard<std::mutex> guard(state_->mutex);
            if (state_->count == 0) {
                if (state_->closed)
                    result.status = ReadStatus::Eof;
                return result;
            }

            if (state_->closed && state_->count == 1)
                capture_locked(state_->readers, notifications);
            else
                capture_locked(state_->writers, notifications);

            result.value = state_->values[state_->head];
            state_->head = (state_->head + 1) % Capacity;
            --state_->count;
            result.status = ReadStatus::Value;
        }
        return result;
    }

    ReadResult try_read_result() {
        NotificationBatch notifications;
        const auto result = try_read_result_deferred(notifications);
        notifications.dispatch();
        return result;
    }

    std::optional<std::int64_t> try_read() {
        auto result = try_read_result();
        if (result.status != ReadStatus::Value)
            return std::nullopt;
        return result.value;
    }

    std::size_t size() const {
        std::lock_guard<std::mutex> guard(state_->mutex);
        return state_->count;
    }

    std::size_t pending_readers() const {
        std::lock_guard<std::mutex> guard(state_->mutex);
        return active_count(state_->readers);
    }

    std::size_t pending_writers() const {
        std::lock_guard<std::mutex> guard(state_->mutex);
        return active_count(state_->writers);
    }

    bool has_notification_failure() const {
        std::lock_guard<std::mutex> guard(state_->mutex);
        return bool(state_->notification_failure);
    }

    std::exception_ptr notification_failure() const {
        std::lock_guard<std::mutex> guard(state_->mutex);
        return state_->notification_failure;
    }

private:
    template <class Callback>
    Subscription subscribe(WaitKind kind, Callback&& callback, bool retain_terminal = false) {
        auto consumer = std::make_shared<const std::function<void(const Subscription&)>>(
            std::forward<Callback>(callback));
        if (!*consumer)
            throw std::invalid_argument("channel readiness callback is empty");

        Subscription token;
        Notify immediate;
        {
            std::lock_guard<std::mutex> guard(state_->mutex);
            auto& waiters = kind == WaitKind::Read
                    ? state_->readers : state_->writers;
            std::size_t index = MaxWaiters;
            for (std::size_t i = 0; i < MaxWaiters; ++i) {
                if (!waiters[i].active) {
                    index = i;
                    break;
                }
            }
            if (index == MaxWaiters)
                throw std::overflow_error(
                    "channel select waiter capacity exhausted");
            if (state_->next_waiter_id ==
                std::numeric_limits<std::uint64_t>::max())
                throw std::overflow_error(
                    "channel select waiter identity exhausted");

            const auto id = state_->next_waiter_id;
            token = Subscription(state_, kind, index, id);
            auto wrapped = std::make_shared<const std::function<void()>>(
                [consumer, token,
                 weak_state = std::weak_ptr<State>(state_), retain_terminal]() {
                    // The waiter lives inside State; a strong self-capture
                    // would leak State (and all remaining waiters) at teardown.
                    auto state = weak_state.lock();
                    if (!state) return;
                    try {
                        // Copy the actual target only after every commit lock
                        // is released. A throwing copy is a publication error.
                        auto delivery = *consumer;
                        delivery(token);

                        // Channel close is a terminal readiness edge. A
                        // callback may commit and consume its registration,
                        // lose a select and be revoked, or merely observe the
                        // close. In the observation case no later edge is
                        // guaranteed, so retire the exact waiter after the
                        // terminal notification just as Future completion
                        // does.
                        bool terminal = false;
                        {
                            std::lock_guard<std::mutex> guard(state->mutex);
                            terminal = state->closed;
                        }
                        if (terminal && !retain_terminal) (void)token.close();
                    } catch (...) {
                        // A readiness notification is advisory, but a callback
                        // failure must not strand an inert waiter forever.
                        // Retire this exact generation-checked subscription
                        // before surfacing the diagnostic to the batch.
                        (void)token.close();
                        throw;
                    }
                });

            const bool ready = kind == WaitKind::Read
                    ? state_->count != 0 || state_->closed
                    : state_->count != Capacity || state_->closed;
            if (ready) immediate = wrapped;

            auto& waiter = waiters[index];
            waiter.id = id;
            waiter.active = true;
            waiter.notify = std::move(wrapped);
            ++state_->next_waiter_id;
        }

        if (immediate) {
            try {
                (*immediate)();
            } catch (...) {
                (void)token.close();
                throw;
            }
        }
        return token;
    }

    bool matches_locked(const Subscription& subscription,
                        WaitKind expected) const {
        auto owner = subscription.state_.lock();
        if (!owner || owner.get() != state_.get() ||
            subscription.kind_ != expected ||
            subscription.index_ >= MaxWaiters)
            return false;
        const auto& waiters = expected == WaitKind::Read
                ? state_->readers : state_->writers;
        const auto& waiter = waiters[subscription.index_];
        return waiter.active && waiter.id == subscription.id_;
    }

    static Notify close_locked(Waiter& waiter) noexcept {
        waiter.active = false;
        return std::move(waiter.notify);
    }

    static std::size_t active_count(
            const std::array<Waiter, MaxWaiters>& waiters) {
        std::size_t count = 0;
        for (const auto& waiter : waiters)
            if (waiter.active) ++count;
        return count;
    }

    void capture_locked(const std::array<Waiter, MaxWaiters>& waiters,
                        NotificationBatch& notifications) {
        try {
            // Slot reuse must not promote a younger subscription ahead of
            // an older active waiter. Order snapshots by monotonic identity.
            std::array<const Waiter*, MaxWaiters> ordered{};
            std::size_t count = 0;
            for (const auto& waiter : waiters)
                if (waiter.active) ordered[count++] = &waiter;
            std::sort(ordered.begin(), ordered.end(),
                      [](const Waiter* a, const Waiter* b) {
                          return a && (!b || a->id < b->id);
                      });
            if (count != 0) notifications.state_ = state_;
            for (std::size_t i = 0; i < count; ++i) {
                const auto& waiter = *ordered[i];
                if (notifications.count_ == MaxWaiters)
                    throw std::logic_error(
                        "channel notification batch overflow");
                notifications.callbacks_[notifications.count_++] =
                    waiter.notify;
            }
        } catch (...) {
            notifications.reset();
            throw;
        }
    }

    static void require_empty_batch(
            const NotificationBatch& notifications) {
        if (!notifications.empty())
            throw std::logic_error(
                "channel notification batch must be empty");
    }

    std::shared_ptr<State> state_;
};

}  // namespace oreslang::runtime
