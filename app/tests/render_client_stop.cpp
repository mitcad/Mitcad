// SPDX-License-Identifier: MIT
// The render worker's client after stop() (mitcad#7903). stop() waits for
// the worker's end and reads its output meanwhile; RenderMode's destructor
// calls it when the window is half gone, so that the "ready" of a worker
// stopped while it started must reach nobody: MitCad crashed at quit. With
// a stand-in worker (tests/render_client_stub_worker.cpp) that says "ready"
// and all the rest once more after "stop":
// - stopped before its "hello" was read: no signal;
// - stopped after its "ready": no further signal;
// - started again by the same client: "ready" comes.
#include "UnitTests.hpp"
#include "render/RenderClient.hpp"

#include <cstdint>
#include <cstdio>

#include <QByteArray>
#include <QEventLoop>
#include <QJsonObject>
#include <QObject>
#include <QString>
#include <QTimer>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "render_client_stop.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::render::RenderClient;

// The stand-in's path, from tests/unit/render_client_stop.cmake; without it
// the checks fail.
#ifndef MITCAD_TEST_RENDER_CLIENT_STUB
#define MITCAD_TEST_RENDER_CLIENT_STUB ""
#endif

// The stand-in as the worker while it lives.
class StubWorker {
public:
  StubWorker() : m_set(qEnvironmentVariableIsSet(kName)), m_before(qgetenv(kName)) {
    qputenv(kName, QByteArray(MITCAD_TEST_RENDER_CLIENT_STUB));
  }
  ~StubWorker() {
    if (m_set) {
      qputenv(kName, m_before);
    } else {
      qunsetenv(kName);
    }
  }
  StubWorker(const StubWorker&) = delete;
  StubWorker& operator=(const StubWorker&) = delete;

private:
  static constexpr const char* kName = "MITCAD_RENDER_WORKER";
  bool m_set;
  QByteArray m_before;
};

// Counts every signal of the client; `ready` those of its "ready".
struct Signals {
  explicit Signals(RenderClient& client) {
    QObject::connect(&client, &RenderClient::ready, &context, [this](const QString&) {
      ++ready;
      ++all;
      loop.quit();
    });
    QObject::connect(&client, &RenderClient::sceneApplied, &context, [this](const QJsonObject&) { ++all; });
    QObject::connect(&client, &RenderClient::frameAvailable, &context, [this] { ++all; });
    QObject::connect(&client, &RenderClient::finished, &context, [this](std::uint64_t, int, double) { ++all; });
    QObject::connect(&client, &RenderClient::message, &context, [this](const QString&) { ++all; });
    QObject::connect(&client, &RenderClient::deviceFallback, &context, [this](const QString&) { ++all; });
    QObject::connect(&client, &RenderClient::deviceInUseChanged, &context, [this] { ++all; });
    QObject::connect(&client, &RenderClient::failed, &context, [this](const QString&) {
      ++all;
      loop.quit();
    });
    QObject::connect(&client, &RenderClient::workerFallback, &context, [this](const QString&) { ++all; });
  }

  // Runs the loop until "ready" has come `count` times, a failure or 20 s.
  void waitReady(int count) {
    if (ready < count) {
      QTimer::singleShot(20000, &loop, &QEventLoop::quit);
      loop.exec();
    }
  }

  int ready = 0;
  int all = 0;
  QEventLoop loop;
  QObject context; // last: its connections go first
};

// Stopped at once: its "hello" and all it says after "stop" are read by
// stop() alone.
void stoppedWhileStarting() {
  RenderClient client;
  Signals heard(client);
  client.start();
  CHECK(client.isRunning());
  client.stop();
  CHECK(!client.isRunning());
  CHECK(heard.all == 0);
}

// Stopped after its "ready", and started again.
void stoppedAndStartedAgain() {
  RenderClient client;
  Signals heard(client);
  for (int run = 1; run <= 2; ++run) {
    client.start();
    heard.waitReady(run);
    CHECK(heard.ready == run);
    const int before = heard.all;
    client.stop();
    CHECK(!client.isRunning());
    CHECK(heard.all == before);
  }
}

} // namespace

int renderClientStopTests() {
  failures = 0;
  const StubWorker worker;
  CHECK(!RenderClient::workerPath().isEmpty());
  if (RenderClient::workerPath().isEmpty()) {
    return failures;
  }
  stoppedWhileStarting();
  stoppedAndStartedAgain();
  return failures;
}

MITCAD_UNIT_TEST(renderClientStopTests);
