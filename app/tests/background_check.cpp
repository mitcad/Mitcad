// SPDX-License-Identifier: MIT
// Checks that would hold Preferences' opening (mitcad#5518): run on the
// thread pool by runBackgroundCheck, their answer handed back on the UI
// thread, none to an object deleted before the answer came, and only the
// newest check's answer kept (BackgroundChecks), the environment taken
// beforehand (environmentForCheck); 3D Print's Open in list
// (slicerComboBox) made before the slicers were found, filled by
// setFoundSlicers without its choice changing. On Qt's offscreen platform.
#include "UnitTests.hpp"
#include "files/Print3d.hpp"
#include "framework/BackgroundCheck.hpp"

#include <cstdio>
#include <memory>

#include <QByteArray>
#include <QComboBox>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QJsonDocument>
#include <QJsonObject>
#include <QObject>
#include <QStringList>
#include <QThread>
#include <QThreadPool>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "background_check.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// Handles the UI thread's events until `done` holds, at most 10 s.
template <typename Done>
bool waitFor(Done done) {
  QElapsedTimer elapsed;
  elapsed.start();
  while (!done() && elapsed.elapsed() < 10000) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
    QThread::msleep(5);
  }
  return done();
}

// Every check of the pool ended and its answer handled.
void settle() {
  QThreadPool::globalInstance()->waitForDone();
  QCoreApplication::processEvents();
  QCoreApplication::processEvents();
}

void answerOnTheUiThread() {
  QObject context;
  QThread* worked = nullptr;
  QThread* answered = nullptr;
  int answer = 0;
  runBackgroundCheck(
      &context, QStringLiteral("test check"),
      [&worked] {
        worked = QThread::currentThread();
        return 42;
      },
      [&answered, &answer](int value) {
        answered = QThread::currentThread();
        answer = value;
      });
  CHECK(waitFor([&answer] { return answer != 0; }));
  CHECK(answer == 42);
  CHECK(worked != nullptr && worked != QCoreApplication::instance()->thread());
  CHECK(answered == QCoreApplication::instance()->thread());
  settle();
}

void noAnswerToADeletedObject() {
  // Preferences closed before the check answered: nothing is written.
  auto context = std::make_unique<QObject>();
  bool called = false;
  runBackgroundCheck(
      context.get(), QStringLiteral("test check"),
      [] {
        QThread::msleep(100);
        return QStringLiteral("git 2.45.1");
      },
      [&called](const QString&) { called = true; });
  context.reset();
  settle();
  CHECK(!called);
}

void newestCheckWins() {
  // The git field edited while the first check still runs: its answer,
  // which comes last, is dropped.
  QObject context;
  BackgroundChecks checks;
  QStringList shown;
  const auto start = [&](const QString& text, unsigned long milliseconds) {
    const int started = checks.start();
    runBackgroundCheck(
        &context, QStringLiteral("test check"),
        [text, milliseconds] {
          QThread::msleep(milliseconds);
          return text;
        },
        [&checks, &shown, started](const QString& answer) {
          if (checks.isLatest(started)) {
            shown << answer;
          }
        });
  };
  start(QStringLiteral("old"), 300);
  start(QStringLiteral("new"), 10);
  settle();
  CHECK(shown == QStringList{QStringLiteral("new")});
}

void environmentTakenBeforehand() {
  // git_info_at gets the environment taken on the UI thread (mitcad#5518):
  // the variables as they were then, whatever the UI thread sets later.
  qputenv("MITCAD_TEST_TAKEN", QByteArrayLiteral("before"));
  const QByteArray taken = environmentForCheck();
  qputenv("MITCAD_TEST_TAKEN", QByteArrayLiteral("after")); // set on the UI thread meanwhile
  const QJsonObject variables = QJsonDocument::fromJson(taken).object();
  CHECK(variables.value(QStringLiteral("MITCAD_TEST_TAKEN")).toString() == QStringLiteral("before"));
  qunsetenv("MITCAD_TEST_TAKEN");
}

void slicersFoundLater() {
  const Slicer orca{QStringLiteral("OrcaSlicer"), QStringLiteral("/opt/orca/orca-slicer"), {}, {}};
  const Slicer bambu{QStringLiteral("Bambu Studio"), QStringLiteral("/opt/bambu/bambu-studio"), {}, {}};
  const Slicer own{QStringLiteral("My Slicer"), QStringLiteral("/home/me/my-slicer"), {}, {}};

  // The saved choice shows at once; the first entry says it still looks.
  std::unique_ptr<QComboBox> combo(slicerComboBox({}, orca, QStringLiteral("Looking…"), nullptr));
  CHECK(combo->count() == 3); // Looking…, the saved slicer, Other program…
  CHECK(combo->itemText(0) == QStringLiteral("Looking…"));
  CHECK(slicerOf(combo.get()) == orca);
  int changes = 0;
  QObject::connect(combo.get(), &QComboBox::currentIndexChanged, combo.get(), [&changes] { ++changes; });
  setFoundSlicers(combo.get(), {bambu, orca}, orca, QStringLiteral("Automatic: Bambu Studio"));
  // Listed as when they were found at once: none, the found ones, Other.
  CHECK(combo->count() == 4);
  CHECK(combo->itemText(0) == QStringLiteral("Automatic: Bambu Studio"));
  CHECK(combo->itemText(1).startsWith(QStringLiteral("Bambu Studio")));
  CHECK(combo->itemText(2).startsWith(QStringLiteral("OrcaSlicer")));
  CHECK(slicerOf(combo.get()) == orca);
  CHECK(combo->property("previous").toInt() == 2);
  CHECK(changes == 0); // the Settings window saves nothing for it

  // The first found (none) chosen meanwhile stays chosen; a program chosen
  // by hand meanwhile stays listed, after the found ones.
  std::unique_ptr<QComboBox> automatic(slicerComboBox({}, Slicer{}, QStringLiteral("Looking…"), nullptr));
  std::unique_ptr<QComboBox> picked(slicerComboBox({}, own, QString(), nullptr));
  automatic->insertItem(1, picked->itemText(1), picked->itemData(1));
  automatic->setCurrentIndex(0);
  setFoundSlicers(automatic.get(), {bambu}, Slicer{}, QStringLiteral("Automatic: Bambu Studio"));
  CHECK(automatic->count() == 4); // Automatic, Bambu Studio, My Slicer, Other program…
  CHECK(automatic->currentIndex() == 0);
  CHECK(!slicerOf(automatic.get()).isValid());
  CHECK(automatic->itemText(2).startsWith(QStringLiteral("My Slicer")));
  automatic->setCurrentIndex(2);
  setFoundSlicers(automatic.get(), {bambu}, Slicer{}, QStringLiteral("Automatic: Bambu Studio"));
  CHECK(slicerOf(automatic.get()) == own);

  // Nothing found: Folder only.
  std::unique_ptr<QComboBox> none(slicerComboBox({}, Slicer{}, QStringLiteral("Looking…"), nullptr));
  setFoundSlicers(none.get(), {}, Slicer{}, QStringLiteral("Folder only"));
  CHECK(none->count() == 2);
  CHECK(none->itemText(0) == QStringLiteral("Folder only"));
  CHECK(none->currentIndex() == 0);
}

} // namespace

int backgroundCheckTests() {
  failures = 0;
  answerOnTheUiThread();
  noAnswerToADeletedObject();
  newestCheckWins();
  environmentTakenBeforehand();
  slicersFoundLater();
  return failures;
}
MITCAD_UNIT_TEST(backgroundCheckTests);
