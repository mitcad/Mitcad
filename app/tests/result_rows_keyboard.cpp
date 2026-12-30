// SPDX-License-Identifier: MIT
// The rows of an inspection's answer that have commands (Interference's
// pairs), from the keyboard (mitcad#7579). Before, only the mouse chose a
// row, opened its menu or unfolded a group. Real key events to the widget
// with the keyboard: Space chooses, Shift+Space chooses beside, the menu key
// and what the system sends for it open the row's menu, Space on a header
// unfolds it and the arrow keys go on into the group; Enter and Esc are left
// to the panel. The ring of the row with the keyboard as drawn, the
// accessible names, the button that is off and says how several rows are
// chosen, the keyboard in a new answer, and an answer without row commands,
// which takes no keyboard. The title Volume sorts by Space too (mitcad#7584),
// the keyboard staying on it, and tells a screen reader the order.
#include "UnitTests.hpp"
#include "framework/Command.hpp"
#include "framework/ResultRows.hpp"
#include "framework/Selection.hpp"
#include "framework/Theme.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <memory>
#include <vector>

#include <QAccessible>
#include <QAction>
#include <QApplication>
#include <QColor>
#include <QContextMenuEvent>
#include <QCoreApplication>
#include <QEvent>
#include <QImage>
#include <QKeyEvent>
#include <QLineEdit>
#include <QMenu>
#include <QPixmap>
#include <QPoint>
#include <QPushButton>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QToolButton>
#include <QVBoxLayout>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "result_rows_keyboard.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QString s(const char* text) { return QString::fromUtf8(text); }

Inspection::Value row(const char* name, const char* value, const char* detail, const QStringList& commands) {
  Inspection::Value made;
  made.name = s(name);
  made.value = s(value);
  made.detail = s(detail);
  made.commands = commands;
  made.marks.append(SelectionItem{SelectKind::Body, made.name, QString(), QString()});
  return made;
}

// Two pairs, and one accepted in a folded group.
Inspection answer() {
  Inspection result;
  result.values = {row("Lid × Box", "500 mm³", "", {s("accept")}),
                   row("Pin × Bore", "7 mm³", "Grown: accepted 3 mm³, now 7 mm³", {s("accept"), s("stop")})};
  Inspection::Group accepted;
  accepted.title = s("Accepted (1)");
  accepted.key = s("accepted");
  accepted.folded = true;
  accepted.values = {row("Hub × Seal", "50 mm³", "Squeezed", {s("stop")})};
  result.groups = {accepted};
  result.rowCommands = {{s("accept"), s("Accept"), s("Accepts"), true, -1},
                        {s("stop"), s("Stop"), s("Stops"), true, 0}};
  result.copyText = s("all");
  return result;
}

void flush() {
  for (int i = 0; i < 4; ++i) {
    QApplication::processEvents();
    QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete); // the rows of the answer before
  }
}

QWidget* keyboard() { return QApplication::focusWidget(); }

QString nameOfKeyboard() { return keyboard() != nullptr ? keyboard()->accessibleName() : QString(); }

// A key as the platform delivers it: offered against the shortcuts first.
// Whether the widget with the keyboard kept it from them.
bool press(Qt::Key key, Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
  QWidget* to = keyboard();
  if (to == nullptr) {
    return false;
  }
  const QString text = key == Qt::Key_Space ? s(" ") : QString();
  QKeyEvent offer(QEvent::ShortcutOverride, key, modifiers, text);
  offer.ignore();
  QCoreApplication::sendEvent(to, &offer);
  QKeyEvent down(QEvent::KeyPress, key, modifiers, text);
  QCoreApplication::sendEvent(to, &down);
  if (QWidget* now = keyboard()) {
    QKeyEvent up(QEvent::KeyRelease, key, modifiers, text);
    QCoreApplication::sendEvent(now, &up);
  }
  flush();
  return offer.isAccepted();
}

// The entries of the menu `open` shows, which is then closed; `panel` is the
// active window again.
QStringList menuOf(QWidget& panel, const std::function<void()>& open) {
  const auto entries = std::make_shared<QStringList>();
  QTimer closer;
  QObject::connect(&closer, &QTimer::timeout, &closer, [entries] {
    if (auto* menu = qobject_cast<QMenu*>(QApplication::activePopupWidget())) {
      for (const QAction* action : menu->actions()) {
        if (!action->isSeparator()) {
          entries->append(action->text());
        }
      }
      menu->close();
    }
  });
  closer.start(5);
  open();
  closer.stop();
  panel.activateWindow();
  flush();
  return *entries;
}

bool chosenForReader(QWidget* line) {
  QAccessibleInterface* read = QAccessible::queryAccessibleInterface(line);
  return read != nullptr && read->role() == QAccessible::ListItem && read->state().selected;
}

// What a screen reader has of the title that sorts the rows: its name and
// its description. Empty for any other widget.
QString sortTitleSays(QWidget* title) {
  QAccessibleInterface* read = title != nullptr && title->objectName() == s("commandResultSort")
                                   ? QAccessible::queryAccessibleInterface(title)
                                   : nullptr;
  return read != nullptr ? read->text(QAccessible::Name) + s(": ") + read->text(QAccessible::Description) : QString();
}

// The ring left of `line`, as the rows draw it: clear of the row itself,
// which is filled while it is chosen or hovered.
bool ringed(ResultRows& rows, const QWidget* line) {
  const QPixmap grabbed = rows.grab();
  const QImage image = grabbed.toImage();
  const double ratio = grabbed.devicePixelRatio();
  const QPoint at = line->mapTo(&rows, QPoint(-4, line->height() / 2));
  const QPoint pixel(static_cast<int>(at.x() * ratio), static_cast<int>(at.y() * ratio));
  if (!image.rect().contains(pixel)) {
    return false;
  }
  const QColor drawn = image.pixelColor(pixel);
  const QColor accent = accentColor(surfacePalette(&rows));
  return std::max({std::abs(drawn.red() - accent.red()), std::abs(drawn.green() - accent.green()),
                   std::abs(drawn.blue() - accent.blue())}) <= 24;
}

void keyboardTests() {
  QWidget panel;
  panel.setPalette(themePalette(false));
  auto* column = new QVBoxLayout(&panel);
  // A field of the panel that has the keyboard first: a window without one
  // gives it to its first stop of Tab, a row, as it becomes active.
  auto* field = new QLineEdit(&panel);
  column->addWidget(field);
  field->setFocus();
  auto* rows = new ResultRows(QStringLiteral("Test"), &panel);
  rows->setFloatingStyle(true);
  column->addWidget(rows);
  column->addStretch(1);
  // The session's part: which rows are chosen.
  QStringList chosen;
  rows->setRowChosen([&chosen, rows](const QString& key, bool beside) {
    const bool was = beside ? chosen.contains(key) : chosen == QStringList{key};
    if (!beside) {
      chosen.clear();
    }
    if (was) {
      chosen.removeAll(key);
    } else {
      chosen.append(key);
    }
    rows->setChosen(chosen);
  });
  QStringList ran;
  rows->setRowCommand([&ran](const QString& id, const QStringList& keys) { ran << id + s(": ") + keys.join(s(", ")); });
  rows->set(answer());
  panel.resize(420, 400);
  panel.show();
  panel.activateWindow();
  flush();

  // Two rows and none chosen: the button is off and names the key as the
  // system does.
  auto* accept = rows->findChild<QPushButton*>(s("commandResult_accept"));
  auto* stop = rows->findChild<QPushButton*>(s("commandResult_stop"));
  CHECK(accept != nullptr && stop != nullptr);
  if (accept == nullptr || stop == nullptr) {
    return;
  }
#ifdef Q_OS_MACOS
  const QString key = s("⌘");
#else
  const QString key = s("Ctrl");
#endif
  CHECK(!accept->isEnabled() &&
        accept->toolTip() == s("Accepts\nChoose the rows first; %1+click chooses several.").arg(key));

  // Tab's stops: the list, once, and the folded group's header.
  std::vector<ResultRows::TabStop> stops = rows->tabStops();
  CHECK(stops.size() == 2 && stops[0].id == s("result Lid × Box") && stops[1].id == s("group 1"));
  if (stops.size() != 2) {
    return;
  }
  QWidget* first = stops[0].widget;
  CHECK(field->hasFocus() && !ringed(*rows, first));
  first->setFocus(Qt::TabFocusReason);
  flush();
  CHECK(first->hasFocus() && nameOfKeyboard() == s("Lid × Box, 500 mm³"));
  CHECK(ringed(*rows, first));

  // A row chosen, another beside it.
  CHECK(press(Qt::Key_Space));
  CHECK(chosen == QStringList{s("Lid × Box")} && chosenForReader(first) && accept->isEnabled());
  CHECK(press(Qt::Key_Down));
  QWidget* second = keyboard();
  CHECK(second != first && nameOfKeyboard() == s("Pin × Bore, 7 mm³, Grown: accepted 3 mm³, now 7 mm³"));
  CHECK(!ringed(*rows, first) && ringed(*rows, second));
  CHECK(!chosenForReader(second) && press(Qt::Key_Space, Qt::ShiftModifier));
  CHECK(chosen == QStringList({s("Lid × Box"), s("Pin × Bore")}) && chosenForReader(second));

  // Enter and Esc are the panel's.
  CHECK(!press(Qt::Key_Return) && !press(Qt::Key_Escape) && chosen.size() == 2 && second->hasFocus());

  // The context menu, by the key and by what the system sends for its own.
  const QStringList offered{s("Accept"), s("Stop"), s("Copy"), s("Copy All")};
  CHECK(menuOf(panel, [] { press(Qt::Key_F10, Qt::ShiftModifier); }) == offered);
  CHECK(menuOf(panel, [second] {
          QContextMenuEvent asked(QContextMenuEvent::Keyboard, QPoint(5, 5), second->mapToGlobal(QPoint(5, 5)));
          QCoreApplication::sendEvent(second, &asked);
        }) == offered);
  CHECK(second->hasFocus());

  // On to the group: unfolded, its row chosen, its button a stop.
  press(Qt::Key_Down);
  CHECK(qobject_cast<QToolButton*>(keyboard()) != nullptr && ringed(*rows, keyboard()));
  CHECK(!stop->isVisible());
  CHECK(press(Qt::Key_Space) && stop->isVisible());
  press(Qt::Key_Down);
  CHECK(nameOfKeyboard() == s("Hub × Seal, 50 mm³, Squeezed"));
  press(Qt::Key_Space);
  CHECK(chosen == QStringList{s("1 Hub × Seal")} && stop->isEnabled());
  stops = rows->tabStops();
  CHECK(stops.size() == 4 && stops.back().widget == stop);
  // Tab asks the panel, from a button too.
  QStringList asked;
  rows->setTabPressed([&asked, rows](QWidget* from, bool back) {
    for (const ResultRows::TabStop& each : rows->tabStops()) {
      if (each.widget == from) {
        asked << each.id + (back ? s(" back") : s(" on"));
      }
    }
    return true;
  });
  press(Qt::Key_Tab);
  stop->setFocus(Qt::TabFocusReason);
  press(Qt::Key_Backtab, Qt::ShiftModifier);
  CHECK(asked == QStringList({s("result 1 Hub × Seal on"), s("Stop back")}));
  press(Qt::Key_Space);
  CHECK(ran == QStringList{s("stop: 1 Hub × Seal")});

  // A new answer, nothing chosen in it: the button is off, the keyboard at
  // its group's row. Folded, at the header; the group gone, at the list.
  rows->set(answer());
  flush();
  CHECK(nameOfKeyboard() == s("Hub × Seal, 50 mm³, Squeezed"));
  if (auto* header = rows->findChild<QToolButton*>(s("commandResultGroup1"))) {
    header->click();
    flush();
    CHECK(header->hasFocus());
  }
  Inspection without = answer();
  without.groups.clear();
  without.columns = {s("Pair"), s("Volume")};
  without.sortable = true;
  rows->set(without);
  flush();
  CHECK(nameOfKeyboard() == s("Lid × Box, 500 mm³"));

  // The title that sorts them, the stop before the list: Space sorts the
  // other way, and the keyboard is on the title made again.
  stops = rows->tabStops();
  CHECK(stops.size() == 2 && stops[0].id == s("header Volume") && stops[1].id == s("result Lid × Box"));
  if (stops.size() == 2) {
    stops[0].widget->setFocus(Qt::TabFocusReason);
    flush();
    CHECK(sortTitleSays(keyboard()) == s("Volume: Largest first") && ringed(*rows, keyboard()));
    CHECK(press(Qt::Key_Space) && rows->reversed());
    CHECK(sortTitleSays(keyboard()) == s("Volume: Smallest first") && ringed(*rows, keyboard()));
    CHECK(press(Qt::Key_Down));
    CHECK(nameOfKeyboard() == s("Pin × Bore, 7 mm³, Grown: accepted 3 mm³, now 7 mm³"));
    press(Qt::Key_Down);
    CHECK(nameOfKeyboard() == s("Lid × Box, 500 mm³"));
  }

  // An answer without row commands takes no keyboard.
  Inspection plain = answer();
  plain.rowCommands.clear();
  rows->set(plain);
  flush();
  CHECK(rows->tabStops().empty() && (keyboard() == nullptr || !rows->isAncestorOf(keyboard())));
  const auto* header = rows->findChild<QToolButton*>(s("commandResultGroup1"));
  CHECK(header != nullptr && header->focusPolicy() == Qt::NoFocus);
  CHECK(rows->findChild<QWidget*>(s("commandResultRow")) == nullptr);
}

} // namespace

int resultRowsKeyboardTests() {
  failures = 0;
  keyboardTests();
  return failures;
}

MITCAD_UNIT_TEST(resultRowsKeyboardTests);
