// SPDX-License-Identifier: MIT
// A pick queued while the model computes, delivered while the view's
// highlights of the selection are made (mitcad#7748, GitHub
// mitcad/Mitcad#2069; framework/SelectionPasses.hpp): the read of an item's
// shape waits with the window's events running, the pick replaces the
// selection there, and the pass goes on with items of its own; what is shown
// at the end is the newer selection's, never the overtaken pass's. The
// window's own way there is tools/ui-selection-card-esc-test.sh's.
#include "UnitTests.hpp"
#include "framework/SelectionPasses.hpp"

#include <cstdio>
#include <utility>

#include <QCoreApplication>
#include <QMetaObject>
#include <QObject>
#include <QString>
#include <QStringList>

namespace {

using namespace mitcad;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "selection_passes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// Texts made at run time, so that a freed item's are freed too.
Selection faces(const QString& body, int count) {
  Selection made;
  for (int i = 0; i < count; ++i) {
    made.append(SelectionItem{SelectKind::Face, body + QStringLiteral(".b%1").arg(i),
                              QStringLiteral("%1:side(c%2)").arg(body).arg(i), QStringLiteral("plane"), QString()});
  }
  return made;
}

QStringList names(const Selection& items) {
  QStringList read;
  for (const SelectionItem& item : items) {
    read << item.owner + QLatin1Char('/') + item.name;
  }
  return read;
}

// The window's selection as its highlights are made: MainWindow::setSelection
// and updateIdleHighlights, whose read of a shape runs the queued events
// while the model gives way.
struct Shown {
  QObject context;
  Selection selection;
  SelectionPasses passes;
  QStringList highlighted; // what the view shows
  int finished = 0;
  int overtaken = 0;

  void select(Selection items) {
    selection = std::move(items);
    show();
  }

  void show() {
    const SelectionPasses::Pass pass = passes.begin(selection);
    QStringList made;
    for (const SelectionItem& item : pass.items) {
      QCoreApplication::processEvents(); // the read waits: queued picks come
      made << item.owner + QLatin1Char('/') + item.name;
    }
    if (!passes.finish(pass)) {
      CHECK(made == names(pass.items)); // its items were whole to the end
      ++overtaken;
      return;
    }
    ++finished;
    highlighted = made;
  }

  void queuePick(const Selection& items) {
    QMetaObject::invokeMethod(&context, [this, items] { select(items); }, Qt::QueuedConnection);
  }
};

} // namespace

int selectionPassesTests() {
  failures = 0;
  QCoreApplication::processEvents(); // nothing of an earlier test left queued

  // Nothing comes between: each pass shows its own selection.
  {
    Shown window;
    window.select(faces(QStringLiteral("F1"), 3));
    CHECK(window.highlighted == names(faces(QStringLiteral("F1"), 3)));
    window.select({});
    CHECK(window.highlighted.isEmpty());
    CHECK(window.finished == 2);
    CHECK(window.overtaken == 0);
  }

  // Two picks queued during a recompute come while the highlights of the
  // selection made after it are read, and replace it one after the other.
  {
    Shown window;
    window.queuePick(faces(QStringLiteral("F2"), 2));
    window.queuePick(faces(QStringLiteral("F3"), 1));
    window.select(faces(QStringLiteral("F1"), 3));
    CHECK(window.selection == faces(QStringLiteral("F3"), 1));
    CHECK(window.highlighted == names(faces(QStringLiteral("F3"), 1)));
    CHECK(window.overtaken >= 1);
    CHECK(window.finished + window.overtaken == 3);
  }

  return failures;
}
MITCAD_UNIT_TEST(selectionPassesTests);
