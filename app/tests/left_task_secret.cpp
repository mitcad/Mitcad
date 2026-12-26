// SPDX-License-Identifier: MIT
// A secret that a closed window's task brings while MitCad quits
// (mitcad#6839): RemoteTask::finishOwn, called as WindowManager's destructor
// calls it, with no event loop running. A stand-in takes the keychain's
// place and, as QtKeychain does, works and answers only through the event
// loop. The secret is handed over and the step after it done before
// finishOwn returns, also beside a task that never ends; a keychain that
// never answers holds the end no longer than the limit; with no time at all
// (the user's session ends) nothing is waited for.
// In the bundle test_app_services (app.left_task_secret): RemoteTask needs
// the Rust bridge, which test_app does not link.
#include "cloud/CloudSecrets.hpp"
#include "files/RemoteTask.hpp"

#include <atomic>
#include <chrono>
#include <cstdio>
#include <memory>
#include <thread>

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QJsonObject>
#include <QList>
#include <QObject>
#include <QPair>
#include <QString>
#include <QTimer>

#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "left_task_secret.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CloudSecret;
using mitcad::RemoteTask;
using mitcad::SecretAnswered;

const QString kService = QStringLiteral("https://cloud.example.invalid");
// Long enough for a loaded machine: the cases that use it end by themselves.
constexpr int kAmpleMs = 20000;
// What a case waits out.
constexpr int kLimitMs = 500;

// The keychain's stand-in.
struct Keychain {
  QList<QPair<QString, QString>> kept;
  QList<SecretAnswered> unanswered;
  bool answers = true;

  void install() {
    mitcad::setSecretKeeperForTests([this](const QString& entry, const QString& text, const SecretAnswered& answered) {
      QTimer::singleShot(0, QCoreApplication::instance(), [this, entry, text, answered] {
        kept.append({entry, text});
        if (!answers) {
          unanswered.append(answered);
          return;
        }
        QTimer::singleShot(0, QCoreApplication::instance(), [answered] { answered(QString()); });
      });
    });
  }
};

// A task a closed window left, whose answer brings `key`; `after` is set by
// the step after the keychain's answer.
void leaveTask(const QString& key, bool* after) {
  RemoteTask* task = RemoteTask::custom(
      QStringLiteral("installation_register"),
      [key](const mitcad::SyncControl&) {
        // Still running when finishOwn begins.
        std::this_thread::sleep_for(std::chrono::milliseconds(50));
        return QJsonObject{{QStringLiteral("installation_key"), key}};
      },
      nullptr);
  task->start();
  task->endOnItsOwn(nullptr);
  QObject::connect(task, &RemoteTask::finished, task, [task, after] {
    mitcad::keepSecret(kService, CloudSecret::InstallationKey,
                       task->answer().value(QStringLiteral("installation_key")).toString(), nullptr,
                       [after](const QString& error) { *after = error.isEmpty(); });
  });
}

void keptBeforeTheEnd() {
  Keychain keychain;
  keychain.install();
  bool after = false;
  leaveTask(QStringLiteral("key one"), &after);
  CHECK(RemoteTask::ownRunning() == 1);
  CHECK(RemoteTask::finishOwn(kAmpleMs) == 0);
  CHECK(keychain.kept.size() == 1);
  CHECK(keychain.kept.value(0).first == mitcad::cloudKeychainEntry(kService, CloudSecret::InstallationKey));
  CHECK(keychain.kept.value(0).second == QStringLiteral("key one"));
  CHECK(after);
  CHECK(RemoteTask::ownRunning() == 0);
  CHECK(RemoteTask::endsHeld() == 0);
}

void handedOverJustBefore() {
  // The task ended before the loop did; only its secret is on its way.
  Keychain keychain;
  keychain.install();
  bool after = false;
  mitcad::keepSecret(kService, CloudSecret::RefreshToken, QStringLiteral("token"), nullptr,
                     [&after](const QString& error) { after = error.isEmpty(); });
  CHECK(keychain.kept.isEmpty());
  CHECK(RemoteTask::endsHeld() == 1);
  CHECK(RemoteTask::finishOwn(kAmpleMs) == 0);
  CHECK(keychain.kept.size() == 1);
  CHECK(after);
  CHECK(RemoteTask::endsHeld() == 0);
}

void noAnswer() {
  Keychain keychain;
  keychain.answers = false;
  keychain.install();
  bool after = false;
  leaveTask(QStringLiteral("key two"), &after);
  QElapsedTimer time;
  time.start();
  CHECK(RemoteTask::finishOwn(kLimitMs) == 0);
  const qint64 waited = time.elapsed();
  std::printf("a keychain that never answers: %lld ms of %d\n", static_cast<long long>(waited), kLimitMs);
  CHECK(keychain.kept.size() == 1);
  CHECK(!after);
  // The whole limit, and no more than a loaded machine adds to it.
  CHECK(waited >= kLimitMs - 50);
  CHECK(waited < kLimitMs + 10000);
  CHECK(RemoteTask::endsHeld() == 1);
  // It answers after all: the next case begins with nothing held.
  for (const SecretAnswered& answered : keychain.unanswered) {
    answered(QString());
  }
  CHECK(RemoteTask::endsHeld() == 0);
}

void sessionEnds() {
  Keychain keychain;
  keychain.install();
  bool after = false;
  mitcad::keepSecret(kService, CloudSecret::RefreshToken, QStringLiteral("token"), nullptr,
                     [&after](const QString&) { after = true; });
  CHECK(RemoteTask::finishOwn(0) == 0);
  CHECK(keychain.kept.isEmpty() && !after);
  // With time again, what is left of it runs while the stand-in is here.
  CHECK(RemoteTask::finishOwn(kAmpleMs) == 0);
  CHECK(after);
}

void besideATaskThatHangs() {
  Keychain keychain;
  keychain.install();
  const auto stop = std::make_shared<std::atomic<bool>>(false);
  const auto stopped = std::make_shared<std::atomic<bool>>(false);
  RemoteTask* hung = RemoteTask::custom(
      QStringLiteral("upload"),
      [stop, stopped](const mitcad::SyncControl&) {
        while (!stop->load()) {
          std::this_thread::sleep_for(std::chrono::milliseconds(5));
        }
        stopped->store(true);
        return QJsonObject();
      },
      nullptr);
  hung->start();
  hung->endOnItsOwn(nullptr);
  bool after = false;
  leaveTask(QStringLiteral("key three"), &after);
  // The hung one is first in line and takes the whole time; the key does
  // not wait for it.
  CHECK(RemoteTask::finishOwn(4 * kLimitMs) == 1);
  CHECK(keychain.kept.size() == 1);
  CHECK(after);
  CHECK(RemoteTask::abandonedAny());
  // Its thread ends before the test does.
  stop->store(true);
  for (int waited = 0; !stopped->load() && waited < kAmpleMs; waited += 5) {
    std::this_thread::sleep_for(std::chrono::milliseconds(5));
  }
  CHECK(stopped->load());
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(left_task_secret) {
  QCoreApplication application(argc, argv);
  keptBeforeTheEnd();
  handedOverJustBefore();
  noAnswer();
  sessionEnds();
  besideATaskThatHangs();
  mitcad::setSecretKeeperForTests(nullptr);
  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("left task secret tests passed\n");
  return 0;
}
