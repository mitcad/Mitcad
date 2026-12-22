// SPDX-License-Identifier: MIT
// The main loop Qt turns on Linux and the browser engine's source on it
// (mitcad#5745): see CefMainLoop.hpp.
#include "CefMainLoop.hpp"

#if defined(__linux__)
#include <algorithm>
#include <atomic>
#include <cstdint>
#include <map>

#include <QDebug>
#include <QElapsedTimer>
#include <QLibrary>
#include <QString>
#include <QStringList>
#include <QtLogging>
#endif

namespace mitcad::cef::mainloop {

#if defined(__linux__)
namespace {

// glib's types as far as they are used here, from its public and stable
// interface (gmain.h): gboolean and gint are int; a GSourceFuncs; the first
// fields of a GSource (its callback's data and functions, its functions).
using GBool = int;
struct SourceFuncs {
  GBool (*prepare)(void* source, int* timeout);
  GBool (*check)(void* source);
  GBool (*dispatch)(void* source, void* callback, void* data);
  void (*finalize)(void* source);
  void (*closureCallback)();
  void (*closureMarshal)();
};
struct SourceHead {
  void* callbackData;
  const void* callbackFuncs;
  const SourceFuncs* funcs;
};
// More than a GSource's size (96 bytes on 64-bit systems), as g_source_new
// asks for at least that.
constexpr unsigned kSourceSize = 256;
// G_PRIORITY_HIGH: the counting source is prepared first in every turn.
constexpr int kPriorityHigh = -100;
// How long and how often the engine's source is looked for, how far apart
// its two looks are, and how many sources after the mark are looked at.
constexpr qint64 kLookForMs = 60 * 1000;
constexpr qint64 kLookEveryMs = 250;
constexpr qint64 kConfirmAfterMs = 200;
constexpr unsigned kLookAtSources = 4096;

struct Glib {
  void* (*contextDefault)() = nullptr;
  void* (*findById)(void* context, unsigned id) = nullptr;
  void* (*idleNew)() = nullptr;
  void* (*sourceNew)(SourceFuncs* funcs, unsigned size) = nullptr;
  unsigned (*attach)(void* source, void* context) = nullptr;
  void (*destroy)(void* source) = nullptr;
  void (*unref)(void* source) = nullptr;
  GBool (*canRecurse)(void* source) = nullptr;
  int (*priority)(void* source) = nullptr;
  void (*setPriority)(void* source, int priority) = nullptr;
  const char* (*name)(void* source) = nullptr;
  bool tried = false;
  bool ok = false;
};

Glib& glib() {
  static Glib functions;
  return functions;
}

template <typename Function>
bool resolve(QLibrary& library, const char* symbol, Function& function) {
  function = reinterpret_cast<Function>(library.resolve(symbol));
  return function != nullptr;
}

// glib's functions from the library already in the process (Qt's and
// CEF's); none where it is not there.
bool loaded() {
  Glib& g = glib();
  if (g.tried) {
    return g.ok;
  }
  g.tried = true;
  QLibrary library(QStringLiteral("glib-2.0"), 0);
  if (!library.load()) {
    return false;
  }
  g.ok = resolve(library, "g_main_context_default", g.contextDefault) &&
         resolve(library, "g_main_context_find_source_by_id", g.findById) &&
         resolve(library, "g_idle_source_new", g.idleNew) && resolve(library, "g_source_new", g.sourceNew) &&
         resolve(library, "g_source_attach", g.attach) && resolve(library, "g_source_destroy", g.destroy) &&
         resolve(library, "g_source_unref", g.unref) && resolve(library, "g_source_get_can_recurse", g.canRecurse) &&
         resolve(library, "g_source_get_priority", g.priority) &&
         resolve(library, "g_source_set_priority", g.setPriority) && resolve(library, "g_source_get_name", g.name);
  return g.ok;
}

// The id the main context gives its next source: one attached and taken
// off at once.
unsigned nextId(void* context) {
  Glib& g = glib();
  void* probe = g.idleNew();
  const unsigned id = g.attach(probe, context);
  g.destroy(probe);
  g.unref(probe);
  return id;
}

struct Look {
  unsigned mark = 0;            // the main context's next source id before CEF started; 0: not marked
  QElapsedTimer sinceStart;
  qint64 lastLookMs = -1;
  bool done = false;
  std::map<unsigned, qint64> candidates; // id: when it first asked for no wait
};

Look& look() {
  static Look state;
  return state;
}

// The counting source: each turn of the main context prepares it.
std::atomic<std::uint64_t> g_turns{0};
void* g_counter = nullptr;

GBool countPrepare(void* /*source*/, int* timeout) {
  g_turns.fetch_add(1, std::memory_order_relaxed);
  *timeout = -1;
  return 0;
}

GBool countCheck(void* /*source*/) { return 0; }

GBool countDispatch(void* /*source*/, void* /*callback*/, void* /*data*/) { return 1; }

SourceFuncs g_countFuncs{countPrepare, countCheck, countDispatch, nullptr, nullptr, nullptr};

} // namespace

void markEngineStart() {
  if (!loaded()) {
    return;
  }
  Look& state = look();
  state.mark = nextId(glib().contextDefault());
  state.sinceStart.start();
  state.lastLookMs = -1;
  state.done = false;
  state.candidates.clear();
}

void quietEngineSource() {
  Look& state = look();
  if (state.done || state.mark == 0 || !loaded()) {
    return;
  }
  const qint64 now = state.sinceStart.elapsed();
  if (state.lastLookMs >= 0 && now - state.lastLookMs < kLookEveryMs) {
    return;
  }
  state.lastLookMs = now;
  Glib& g = glib();
  void* context = g.contextDefault();
  if (now > kLookForMs) {
    state.done = true;
    // The sources attached since the engine's start as they are, for the
    // log of a run in which none matched (their functions not called).
    QStringList sources;
    const unsigned end = nextId(context);
    for (unsigned id = state.mark + 1; id < end && id < state.mark + kLookAtSources; ++id) {
      void* source = g.findById(context, id);
      if (source == nullptr) {
        continue;
      }
      const auto* head = static_cast<const SourceHead*>(source);
      const char* name = g.name(source);
      sources << QStringLiteral("%1%2 priority %3%4%5")
                     .arg(id)
                     .arg(name != nullptr ? QStringLiteral(" '%1'").arg(QString::fromUtf8(name)) : QString())
                     .arg(g.priority(source))
                     .arg(g.canRecurse(source) != 0 ? QStringLiteral(", can recurse") : QString())
                     .arg(head->callbackFuncs != nullptr ? QStringLiteral(", with a callback") : QString());
    }
    qInfo().noquote() << QStringLiteral("Component browser: main loop: no source of the engine keeps it from "
                                        "waiting (looked for %1 s); the sources attached since its start: %2")
                             .arg(kLookForMs / 1000)
                             .arg(sources.isEmpty() ? QStringLiteral("none") : sources.join(QStringLiteral("; ")));
    return;
  }
  const unsigned end = nextId(context);
  if (end <= state.mark) {
    // The ids turned over: nothing to tell the engine's from.
    state.done = true;
    return;
  }
  const unsigned last = std::min(end, state.mark + kLookAtSources);
  int quieted = 0;
  for (unsigned id = state.mark + 1; id < last; ++id) {
    void* source = g.findById(context, id);
    if (source == nullptr) {
      state.candidates.erase(id);
      continue;
    }
    // A source whose functions do its work (no callback) and that may run
    // a loop inside its dispatch: so the engine's pump attaches its own.
    const auto* head = static_cast<const SourceHead*>(source);
    if (!g.canRecurse(source) || head->callbackFuncs != nullptr || head->funcs == nullptr ||
        head->funcs->prepare == nullptr) {
      continue;
    }
    int timeout = -1;
    const GBool ready = head->funcs->prepare(source, &timeout);
    if (ready != 0 || timeout != 0) {
      state.candidates.erase(id);
      continue;
    }
    const auto seen = state.candidates.find(id);
    if (seen == state.candidates.end()) {
      state.candidates.emplace(id, now);
      continue;
    }
    if (now - seen->second < kConfirmAfterMs) {
      continue;
    }
    const char* name = g.name(source);
    const int priority = g.priority(source);
    g.destroy(source);
    state.candidates.erase(seen);
    ++quieted;
    qInfo().noquote() << QStringLiteral("Component browser: main loop: took the engine's idle source off Qt's main "
                                        "loop (source %1%2, priority %3): it asked the loop not to wait while "
                                        "the engine's own loop is not running, which it never is with MitCad's")
                             .arg(id)
                             .arg(name != nullptr ? QStringLiteral(" '%1'").arg(QString::fromUtf8(name)) : QString())
                             .arg(priority);
  }
  if (quieted > 0) {
    state.done = true;
    state.candidates.clear();
  }
}

void startCounting() {
  if (g_counter != nullptr || !loaded()) {
    return;
  }
  Glib& g = glib();
  g_counter = g.sourceNew(&g_countFuncs, kSourceSize);
  if (g_counter == nullptr) {
    return;
  }
  g.setPriority(g_counter, kPriorityHigh);
  g.attach(g_counter, g.contextDefault());
  g_turns.store(0, std::memory_order_relaxed);
}

void stopCounting() {
  if (g_counter == nullptr) {
    return;
  }
  Glib& g = glib();
  g.destroy(g_counter);
  g.unref(g_counter);
  g_counter = nullptr;
}

qint64 takeTurns() {
  if (g_counter == nullptr) {
    return -1;
  }
  return static_cast<qint64>(g_turns.exchange(0, std::memory_order_relaxed));
}

#else

void markEngineStart() {}
void quietEngineSource() {}
void startCounting() {}
void stopCounting() {}
qint64 takeTurns() { return -1; }

#endif

} // namespace mitcad::cef::mainloop
