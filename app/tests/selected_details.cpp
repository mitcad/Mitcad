// SPDX-License-Identifier: MIT
// The order of the answers in Insert from Library (mitcad#7269,
// library/SelectedDetails.hpp): a late answer of a former selection is
// dropped and what was read is kept; tiles passed over are not read; a
// double-click before the details came inserts the component it was on, or
// nothing when another was selected; what waits for the lists to settle
// outlives a selection; a library that changed meanwhile is read again; the
// window closed before the answer hears nothing. The readings are held and
// let go by the test, one at a time. And the tiles' pictures
// (library/TilePictures.hpp): one question for each library version.
#include "UnitTests.hpp"
#include "library/SelectedDetails.hpp"
#include "library/TilePictures.hpp"

#include <cstdio>
#include <memory>

#include <QBuffer>
#include <QByteArray>
#include <QColor>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QMutex>
#include <QMutexLocker>
#include <QSemaphore>
#include <QString>
#include <QStringList>
#include <QThread>
#include <QThreadPool>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "selected_details.cpp:%d: check failed: %s\n", line, expression);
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
    QThread::msleep(1);
  }
  return done();
}

QJsonObject question(const QString& component) { return {{QStringLiteral("component"), component}}; }

// A library whose answers come when the test lets them.
struct Library {
  QMutex mutex;
  QStringList read; // the components asked for, in order
  QSemaphore answers;

  SelectedDetails::Read reader() {
    return [this](const QJsonObject& asked) {
      const QString component = asked.value(QStringLiteral("component")).toString();
      int nth = 0;
      {
        const QMutexLocker lock(&mutex);
        read << component;
        nth = static_cast<int>(read.count(component));
      }
      answers.acquire();
      return QJsonObject{{QStringLiteral("text"), QStringLiteral("%1 #%2").arg(component).arg(nth)}};
    };
  }
  QStringList asked() {
    const QMutexLocker lock(&mutex);
    return read;
  }
};

// Insert from Library in small: a selection asks for its details, and the
// button inserts what is shown.
struct Window {
  explicit Window(Library& library) : details(std::make_unique<SelectedDetails>(library.reader())) {}

  void select(const QString& component, int pause = 0) {
    details->select();
    selected = component;
    text = QStringLiteral("(%1)").arg(component);
    details->ask(
        question(component),
        [this](const QJsonObject& answer) {
          text = answer.value(QStringLiteral("text")).toString();
          shown << text;
        },
        pause);
    details->settle();
  }
  void doubleClick() {
    details->whenShown([this] { inserted << text; });
  }

  std::unique_ptr<SelectedDetails> details;
  QString selected;
  QString text;
  QStringList shown;
  QStringList inserted;
};

void aLateAnswerIsDropped() {
  Library library;
  Window window(library);
  window.select(QStringLiteral("nut"));
  CHECK(window.text == QStringLiteral("(nut)"));
  CHECK(window.details->waiting());
  CHECK(waitFor([&library] { return library.asked().size() == 1; }));
  // Another one selected while the first is read, and passed over two.
  window.select(QStringLiteral("washer"));
  window.select(QStringLiteral("rod"));
  window.select(QStringLiteral("screw"));
  library.answers.release(1);
  CHECK(waitFor([&library] { return library.asked().size() == 2; }));
  CHECK(window.shown.isEmpty());
  CHECK(window.text == QStringLiteral("(screw)"));
  library.answers.release(1);
  CHECK(waitFor([&window] { return !window.details->waiting(); }));
  CHECK(window.shown == QStringList{QStringLiteral("screw #1")});
  CHECK(library.asked() == (QStringList{QStringLiteral("nut"), QStringLiteral("screw")}));

  // Both are known now: shown at once, nothing read.
  window.select(QStringLiteral("nut"));
  CHECK(window.text == QStringLiteral("nut #1"));
  CHECK(!window.details->waiting());
  CHECK(library.asked().size() == 2);

  // Read again once the libraries changed, also one being read then.
  window.details->forget();
  window.select(QStringLiteral("nut"));
  CHECK(waitFor([&library] { return library.asked().size() == 3; }));
  window.details->forget();
  library.answers.release(2);
  CHECK(waitFor([&window] { return !window.details->waiting(); }));
  CHECK(window.text == QStringLiteral("nut #3"));
}

void heldArrowKeysReadTheLastOne() {
  Library library;
  library.answers.release(10);
  Window window(library);
  for (const char* component : {"a", "b", "c", "d"}) {
    window.select(QString::fromLatin1(component), 300);
    QCoreApplication::processEvents();
  }
  CHECK(waitFor([&window] { return !window.details->waiting(); }));
  CHECK(library.asked() == QStringList{QStringLiteral("d")});
  CHECK(window.shown == QStringList{QStringLiteral("d #1")});
}

void aDoubleClickBeforeTheDetails() {
  Library library;
  Window window(library);
  window.select(QStringLiteral("nut"));
  window.doubleClick();
  window.doubleClick(); // Enter pressed twice inserts one
  CHECK(window.inserted.isEmpty());
  library.answers.release(1);
  CHECK(waitFor([&window] { return !window.inserted.isEmpty(); }));
  CHECK(window.inserted == QStringList{QStringLiteral("nut #1")});

  // Another selected before its details came: that one is not inserted, nor
  // is the new one before it is asked for.
  window.select(QStringLiteral("washer"));
  window.doubleClick();
  bool settled = false;
  window.details->whenSettled([&settled] { settled = true; });
  window.select(QStringLiteral("screw"));
  CHECK(!settled);
  library.answers.release(2);
  CHECK(waitFor([&window] { return !window.details->waiting(); }));
  CHECK(window.text == QStringLiteral("screw #1"));
  CHECK(window.inserted.size() == 1);
  CHECK(settled);
  window.doubleClick();
  CHECK(window.inserted == (QStringList{QStringLiteral("nut #1"), QStringLiteral("screw #1")}));
}

void anotherVersionShownNext() {
  // The first answer shows that another version is the one to show: what
  // was double-clicked waits for that one.
  Library library;
  library.answers.release(2);
  SelectedDetails details(library.reader());
  QStringList shown;
  QString inserted;
  details.select();
  details.ask(question(QStringLiteral("v2")), [&](const QJsonObject&) {
    details.drop();
    details.ask(question(QStringLiteral("v1")), [&](const QJsonObject& answer) {
      shown << answer.value(QStringLiteral("text")).toString();
    });
  });
  details.whenShown([&] { inserted = shown.value(0); });
  CHECK(waitFor([&inserted] { return !inserted.isEmpty(); }));
  CHECK(inserted == QStringLiteral("v1 #1"));
  CHECK(shown.size() == 1);
}

void theWindowClosedBeforeTheAnswer() {
  Library library;
  Window window(library);
  window.select(QStringLiteral("nut"));
  window.doubleClick();
  CHECK(waitFor([&library] { return library.asked().size() == 1; }));
  window.details.reset();
  library.answers.release(1);
  QThreadPool::globalInstance()->waitForDone();
  QCoreApplication::processEvents();
  QCoreApplication::processEvents();
  CHECK(window.shown.isEmpty());
  CHECK(window.inserted.isEmpty());
}

QString png(int width) {
  QImage image(width, 8, QImage::Format_ARGB32);
  image.fill(QColor(20, 40, 200));
  QByteArray data;
  QBuffer buffer(&data);
  buffer.open(QIODevice::WriteOnly);
  image.save(&buffer, "PNG");
  return QString::fromLatin1(data.toBase64());
}

TilePicture wanted(const QString& library, const QString& component, const QString& config = QString()) {
  TilePicture picture;
  picture.key = library + component + config;
  picture.label = library + QLatin1Char('/') + component;
  picture.library = library;
  picture.rev = QStringLiteral("1");
  picture.component = component;
  picture.config = config;
  return picture;
}

void picturesOfAVersionAreAskedAtOnce() {
  QList<QJsonObject> commands;
  const auto run = [&commands](const QJsonObject& command) {
    commands << command;
    QJsonArray pictures;
    for (const QJsonValue& value : command.value(QStringLiteral("pictures")).toArray()) {
      const QString component = value.toObject().value(QStringLiteral("component")).toString();
      const bool row = value.toObject().contains(QStringLiteral("config"));
      pictures.append(QJsonObject{{QStringLiteral("component"), component},
                                  {QStringLiteral("png"), component == QStringLiteral("none") ? QJsonValue()
                                                                                              : QJsonValue(png(row ? 24 : 16))}});
    }
    return QJsonObject{{QStringLiteral("pictures"), pictures}};
  };
  const QString bolts = QStringLiteral("bolts");
  const QString pins = QStringLiteral("pins");
  const QList<TilePictureRead> read =
      readTilePictures({wanted(bolts, QStringLiteral("a")), wanted(pins, QStringLiteral("b")),
                        wanted(bolts, QStringLiteral("none")), wanted(bolts, QStringLiteral("a"), QStringLiteral("M5"))},
                       run);
  CHECK(commands.size() == 2);
  CHECK(commands.value(0).value(QStringLiteral("pictures")).toArray().size() == 3);
  CHECK(read.size() == 4);
  CHECK(read.value(0).key == QStringLiteral("boltsa"));
  CHECK(read.value(0).image.width() == 16);
  CHECK(read.value(1).key == QStringLiteral("pinsb"));
  CHECK(!read.value(1).image.isNull());
  CHECK(read.value(2).image.isNull());
  CHECK(read.value(2).line == QStringLiteral("Part picker picture of bolts/none: none"));
  CHECK(read.value(3).image.width() == 24);
  CHECK(read.value(3).line == QStringLiteral("Part picker picture of bolts/a: 24x8"));
  // A library that is gone answers with an error: no picture.
  const QList<TilePictureRead> gone = readTilePictures({wanted(bolts, QStringLiteral("a"))}, [](const QJsonObject&) {
    return QJsonObject{{QStringLiteral("error"), QJsonObject()}};
  });
  CHECK(gone.size() == 1 && gone.value(0).image.isNull());
}

} // namespace

int selectedDetailsTests() {
  failures = 0;
  aLateAnswerIsDropped();
  heldArrowKeysReadTheLastOne();
  aDoubleClickBeforeTheDetails();
  anotherVersionShownNext();
  theWindowClosedBeforeTheAnswer();
  picturesOfAVersionAreAskedAtOnce();
  return failures;
}
MITCAD_UNIT_TEST(selectedDetailsTests);
