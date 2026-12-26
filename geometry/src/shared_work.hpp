// SPDX-License-Identifier: MIT
#pragma once

// Work that several threads ask for with the same input at about the same
// time, done once (mitcad#6804). An import evaluates a fillet's candidate
// definitions side by side, each on its own copy of one body, and most of
// them hold the same group of edges: every one of them searched the same
// spaces past the same narrow faces, seconds each time, to fail alike.
//
// The first to ask does the work; the others wait for it (stopping when
// their own operation is cancelled) and take its value. What is asked for
// later finds the value kept, the least recently used dropped beyond a
// number of entries or their weight together. Only for work whose outcome
// is told by its input alone, and that asks for no other work of the same
// store while it runs.

#include <algorithm>
#include <chrono>
#include <condition_variable>
#include <cstddef>
#include <list>
#include <memory>
#include <mutex>
#include <string>
#include <utility>
#include <vector>

#include "mitcad/geometry/cancel.hpp"

namespace mitcad::geometry::detail {

template <class Key, class Value>
class SharedWork {
  enum class State { Running, Done, GivenUp };
  struct Entry {
    std::string told_by;
    std::shared_ptr<const Key> key;
    std::size_t weight = 0;
    // (The rest under the store's lock.)
    State state = State::Running;
    std::shared_ptr<const Value> value;
  };
  using EntryPtr = std::shared_ptr<Entry>;

public:
  SharedWork(std::size_t entries, std::size_t weight) : max_entries_(entries), max_weight_(weight) {}
  SharedWork(const SharedWork&) = delete;
  SharedWork& operator=(const SharedWork&) = delete;

  // What `begin` gives: the value known, or the right to do the work, which
  // ends with `done`. A ticket that ends without it (an exception, a
  // cancel) gives the work up: one of those waiting does it then.
  class Ticket {
  public:
    Ticket(Ticket&& other) noexcept
        : store_(std::exchange(other.store_, nullptr)), entry_(std::move(other.entry_)),
          known_(std::move(other.known_)) {}
    Ticket(const Ticket&) = delete;
    Ticket& operator=(const Ticket&) = delete;
    Ticket& operator=(Ticket&&) = delete;
    ~Ticket() {
      if (store_ != nullptr) {
        store_->end(entry_, nullptr);
      }
    }

    // The value another did the work for; null where this ticket is to.
    const std::shared_ptr<const Value>& known() const { return known_; }

    // The work's value. (Nothing where it was known.)
    void done(Value value) {
      if (store_ == nullptr) {
        return;
      }
      const std::shared_ptr<const Value> made = std::make_shared<const Value>(std::move(value));
      std::exchange(store_, nullptr)->end(entry_, made);
    }

  private:
    friend class SharedWork;
    explicit Ticket(std::shared_ptr<const Value> known) : known_(std::move(known)) {}
    Ticket(SharedWork& store, EntryPtr entry) : store_(&store), entry_(std::move(entry)) {}

    SharedWork* store_ = nullptr;
    EntryPtr entry_;
    std::shared_ptr<const Value> known_;
  };

  // The ticket for the work told by `told_by` (compared as it is) and a key
  // that `same(key)` says is this one's. `make_key` makes the key kept for
  // it, asked only where the work is not known. Waits for the work where
  // another thread does it; throws Cancelled where this thread's operation
  // is cancelled meanwhile.
  template <class Same, class MakeKey>
  Ticket begin(const std::string& told_by, std::size_t weight, Same&& same, MakeKey&& make_key) {
    // (Held, so that none is taken for another one made later.)
    std::vector<EntryPtr> others;
    std::shared_ptr<const Key> key;
    for (;;) {
      EntryPtr candidate;
      {
        const std::lock_guard<std::mutex> lock(mutex_);
        for (const EntryPtr& entry : entries_) {
          if (entry->told_by == told_by && std::find(others.begin(), others.end(), entry) == others.end()) {
            candidate = entry;
            break;
          }
        }
        if (!candidate && key) {
          EntryPtr own = std::make_shared<Entry>();
          own->told_by = told_by;
          own->key = key;
          own->weight = weight;
          entries_.push_front(own);
          return Ticket(*this, std::move(own));
        }
      }
      if (!candidate) {
        // (Made outside the lock; then looked once more.)
        key = make_key();
        continue;
      }
      others.push_back(candidate);
      // (An entry's key never changes: compared outside the lock.)
      if (!same(*candidate->key)) {
        continue;
      }
      if (std::shared_ptr<const Value> value = wait_for(candidate)) {
        return Ticket(std::move(value));
      }
      // (Given up by its thread: another may do it already, or this one.)
    }
  }

private:
  // The entry's value once its work has ended; null where it was given up.
  std::shared_ptr<const Value> wait_for(const EntryPtr& entry) {
    std::unique_lock<std::mutex> lock(mutex_);
    while (entry->state == State::Running) {
      changed_.wait_for(lock, std::chrono::milliseconds(20));
      if (entry->state != State::Running) {
        break;
      }
      lock.unlock();
      // (Waiting is no hang to a caller that watches for one: this
      // operation's own limits still cancel it.)
      if (const CancelSource* source = cancel_source()) {
        source->progressed();
      }
      throw_if_cancelled();
      lock.lock();
    }
    if (entry->state == State::GivenUp) {
      return nullptr;
    }
    const auto at = std::find(entries_.begin(), entries_.end(), entry);
    if (at != entries_.end()) {
      entries_.splice(entries_.begin(), entries_, at);
    }
    return entry->value;
  }

  // The work of `entry` ended with `value`, or given up (null).
  void end(const EntryPtr& entry, std::shared_ptr<const Value> value) {
    {
      const std::lock_guard<std::mutex> lock(mutex_);
      entry->state = value ? State::Done : State::GivenUp;
      entry->value = std::move(value);
      if (entry->state == State::GivenUp) {
        entries_.remove(entry);
      }
      std::size_t weight = 0;
      for (const EntryPtr& kept : entries_) {
        weight += kept->weight;
      }
      // (The least recently used first, never one still running.)
      const auto too_many = [&] { return entries_.size() > max_entries_ || weight > max_weight_; };
      for (auto at = entries_.end(); at != entries_.begin() && too_many();) {
        --at;
        if ((*at)->state != State::Running) {
          weight -= (*at)->weight;
          at = entries_.erase(at);
        }
      }
    }
    changed_.notify_all();
  }

  std::mutex mutex_;
  std::condition_variable changed_;
  std::list<EntryPtr> entries_; // the most recently used first
  const std::size_t max_entries_;
  const std::size_t max_weight_;
};

} // namespace mitcad::geometry::detail
