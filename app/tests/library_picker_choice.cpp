// SPDX-License-Identifier: MIT
// The shared picker's choice after the click (mitcad#5955): a click on an
// entry, or Enter, closes the picker at once and runs its chooser only
// once the list's own event has returned. A chooser that deletes the
// picker's parent (a panel rebuilt by the model command) or opens a modal
// message box (Replace, Keep or Cancel) therefore never runs inside the
// list's mouseReleaseEvent, which went on using the deleted list and
// crashed; a parent gone before the chooser's turn drops the choice; each
// choice is taken once, with the entry's value. Qt Widgets on the
// offscreen platform.
#include "UnitTests.hpp"
#include "browser/LibraryPicker.hpp"

#include <cstdio>
#include <functional>
#include <utility>

#include <QApplication>
#include <QElapsedTimer>
#include <QEvent>
#include <QImage>
#include <QKeyEvent>
#include <QLineEdit>
#include <QList>
#include <QListWidget>
#include <QListWidgetItem>
#include <QMessageBox>
#include <QMouseEvent>
#include <QPoint>
#include <QPointF>
#include <QPointer>
#include <QRect>
#include <QString>
#include <QTimer>
#include <QVector>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "library_picker_choice.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QVector<PickerEntry> materials() {
  return {{QStringLiteral("pla"), QStringLiteral("PLA Basic"), QStringLiteral("Built-in"), QImage(), QString()},
          {QStringLiteral("petg"), QStringLiteral("PETG"), QStringLiteral("Built-in"), QImage(), QString()}};
}

LibraryPicker* openOn(QWidget* parent, std::function<void(const QString&)> chosen) {
  LibraryPicker* picker =
      LibraryPicker::open(parent, QStringLiteral("Material Picker"), QStringLiteral("Material picker"), materials(),
                          QStringLiteral("pla"), QPoint(40, 40), std::move(chosen));
  QCoreApplication::processEvents();
  return picker;
}

QListWidget* listOf(LibraryPicker* picker) {
  return picker != nullptr ? picker->findChild<QListWidget*>(QStringLiteral("libraryPickerList")) : nullptr;
}

QListWidgetItem* entryNamed(QListWidget* list, const QString& name) {
  const QList<QListWidgetItem*> found = list != nullptr ? list->findItems(name, Qt::MatchExactly) : QList<QListWidgetItem*>();
  return found.isEmpty() ? nullptr : found.first();
}

// A left click on the entry, as the window system gives it: press and
// release on the list's viewport.
void click(QListWidget* list, QListWidgetItem* item) {
  list->scrollToItem(item);
  const QPoint at = list->visualItemRect(item).center();
  const QPoint global = list->viewport()->mapToGlobal(at);
  QMouseEvent press(QEvent::MouseButtonPress, QPointF(at), QPointF(global), Qt::LeftButton, Qt::LeftButton,
                    Qt::NoModifier);
  QCoreApplication::sendEvent(list->viewport(), &press);
  QMouseEvent release(QEvent::MouseButtonRelease, QPointF(at), QPointF(global), Qt::LeftButton, Qt::NoButton,
                      Qt::NoModifier);
  QCoreApplication::sendEvent(list->viewport(), &release);
}

// The events until `done` holds, at most two seconds.
template <typename Done>
bool waitFor(Done done) {
  QElapsedTimer clock;
  clock.start();
  while (!done() && clock.elapsed() < 2000) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 10);
  }
  return done();
}

// A few rounds of events, for what must not happen.
void settle() {
  QElapsedTimer clock;
  clock.start();
  while (clock.elapsed() < 100) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 10);
  }
}

// A click whose chooser deletes the picker's parent, as a panel rebuilt
// by the chosen material's model command does.
void chooserDeletesParent() {
  auto* host = new QWidget;
  host->resize(240, 120);
  QPointer<QWidget> hostAlive(host);
  int calls = 0;
  QString value;
  QPointer<LibraryPicker> picker = openOn(host, [&](const QString& chosen) {
    ++calls;
    value = chosen;
    delete hostAlive.data();
  });
  QListWidget* list = listOf(picker);
  QListWidgetItem* entry = entryNamed(list, QStringLiteral("PETG"));
  CHECK(picker != nullptr);
  CHECK(entry != nullptr);
  if (picker == nullptr || entry == nullptr) {
    delete hostAlive.data();
    return;
  }
  click(list, entry);
  // The click's handler has returned before anything was chosen.
  CHECK(calls == 0);
  CHECK(hostAlive != nullptr);
  CHECK(waitFor([&] { return calls > 0; }));
  CHECK(calls == 1);
  CHECK(value == QStringLiteral("petg"));
  CHECK(hostAlive == nullptr);
  CHECK(waitFor([&] { return picker == nullptr; }));
  settle();
  CHECK(calls == 1); // itemClicked and itemActivated choose once
}

// A click whose chooser asks in a modal message box (a nested event loop,
// where the closed picker's deferred delete may run) and then deletes the
// picker's parent.
void chooserAsksInModalBox() {
  auto* host = new QWidget;
  host->resize(240, 120);
  QPointer<QWidget> hostAlive(host);
  int calls = 0;
  int answered = -1;
  QString value;
  QPointer<LibraryPicker> picker = openOn(host, [&](const QString& chosen) {
    ++calls;
    value = chosen;
    {
      // The box goes before its parent: a child on the stack deleted with
      // the parent would be freed twice.
      QMessageBox box(QMessageBox::Question, QStringLiteral("Material"), QStringLiteral("Replace the appearance?"),
                      QMessageBox::Yes | QMessageBox::No | QMessageBox::Cancel, hostAlive.data());
      QTimer::singleShot(0, &box, [&box] { box.done(QMessageBox::No); });
      answered = box.exec();
    }
    delete hostAlive.data();
  });
  QListWidget* list = listOf(picker);
  QListWidgetItem* entry = entryNamed(list, QStringLiteral("PLA Basic"));
  CHECK(picker != nullptr);
  CHECK(entry != nullptr);
  if (picker == nullptr || entry == nullptr) {
    delete hostAlive.data();
    return;
  }
  click(list, entry);
  CHECK(calls == 0);
  CHECK(waitFor([&] { return calls > 0 && hostAlive == nullptr; }));
  CHECK(calls == 1);
  CHECK(answered == static_cast<int>(QMessageBox::No));
  CHECK(value == QStringLiteral("pla"));
  CHECK(waitFor([&] { return picker == nullptr; }));
}

// Enter chooses the current entry the same way; a picker without a parent
// chooses too.
void enterWithoutParent() {
  int calls = 0;
  QString value;
  QPointer<LibraryPicker> picker = openOn(nullptr, [&](const QString& chosen) {
    ++calls;
    value = chosen;
  });
  QListWidget* list = listOf(picker);
  QListWidgetItem* entry = entryNamed(list, QStringLiteral("PETG"));
  CHECK(picker != nullptr);
  CHECK(entry != nullptr);
  if (picker == nullptr || entry == nullptr) {
    if (picker != nullptr) {
      picker->close();
    }
    return;
  }
  list->setCurrentItem(entry);
  QKeyEvent enter(QEvent::KeyPress, Qt::Key_Return, Qt::NoModifier);
  QCoreApplication::sendEvent(list, &enter);
  CHECK(calls == 0);
  CHECK(picker == nullptr || !picker->isVisible()); // closed at once
  CHECK(waitFor([&] { return calls > 0; }));
  CHECK(calls == 1);
  CHECK(value == QStringLiteral("petg"));
  CHECK(waitFor([&] { return picker == nullptr; }));
}

// The parent gone before the chooser's turn: nothing is chosen.
void parentGoneFirst() {
  auto* host = new QWidget;
  host->resize(240, 120);
  int calls = 0;
  QPointer<LibraryPicker> picker = openOn(host, [&calls](const QString&) { ++calls; });
  QListWidget* list = listOf(picker);
  QListWidgetItem* entry = entryNamed(list, QStringLiteral("PETG"));
  CHECK(picker != nullptr);
  CHECK(entry != nullptr);
  if (picker != nullptr && entry != nullptr) {
    click(list, entry);
  }
  delete host;
  CHECK(picker == nullptr);
  settle();
  CHECK(calls == 0);
}

// Entries listed only while the search finds them (mitcad#7235, the bundled
// dataset's grades): hidden with their heading until then, found by their
// other names, hidden again when the search is emptied.
void foundOnlyBySearch() {
  QVector<PickerEntry> entries = materials();
  PickerEntry grade{QStringLiteral("s355j2"), QStringLiteral("S355J2"), QStringLiteral("Dataset"), QImage(), QString()};
  grade.search = QStringLiteral("1.0577 A572 Grade 50");
  grade.onlyFound = true;
  entries.append(grade);
  // An entry without a heading after them keeps theirs hidden.
  entries.append({QStringLiteral("edit"), QStringLiteral("Edit Materials"), QString(), QImage(), QString()});
  QPointer<LibraryPicker> picker =
      LibraryPicker::open(nullptr, QStringLiteral("Material Picker"), QStringLiteral("Material picker"), entries,
                          QStringLiteral("pla"), QPoint(40, 40), [](const QString&) {});
  QCoreApplication::processEvents();
  QListWidget* list = listOf(picker);
  QListWidgetItem* found = entryNamed(list, QStringLiteral("S355J2"));
  QListWidgetItem* heading = entryNamed(list, QStringLiteral("Dataset"));
  QListWidgetItem* other = entryNamed(list, QStringLiteral("PETG"));
  auto* search = picker != nullptr ? picker->findChild<QLineEdit*>() : nullptr;
  CHECK(found != nullptr);
  CHECK(heading != nullptr);
  CHECK(other != nullptr);
  CHECK(search != nullptr);
  if (found != nullptr && heading != nullptr && other != nullptr && search != nullptr) {
    CHECK(found->isHidden());
    CHECK(heading->isHidden());
    CHECK(!other->isHidden());
    search->setText(QStringLiteral("1.0577"));
    CHECK(!found->isHidden());
    CHECK(!heading->isHidden());
    CHECK(other->isHidden());
    CHECK(list->currentItem() == found);
    search->clear();
    CHECK(found->isHidden());
    CHECK(heading->isHidden());
    CHECK(!other->isHidden());
  }
  if (picker != nullptr) {
    picker->close();
  }
  CHECK(waitFor([&] { return picker == nullptr; }));
}

} // namespace

int libraryPickerChoiceTests() {
  failures = 0;
  chooserDeletesParent();
  chooserAsksInModalBox();
  enterWithoutParent();
  parentGoneFirst();
  foundOnlyBySearch();
  return failures;
}

MITCAD_UNIT_TEST(libraryPickerChoiceTests);
