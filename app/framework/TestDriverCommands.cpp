// SPDX-License-Identifier: MIT
// Test steps for the toolbar and the commands: the toolbar's height, the
// command search, a command's state and icon, the parameter table's cells.
// Split from TestDriver.cpp (mitcad#2173), so that a UI test depends on the
// step areas it uses; the steps are described in TestDriver.hpp.
#include "TestDriver.hpp"
#include "Diagnostics.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdlib>
#include <exception>
#include <iterator>
#include <limits>
#include <memory>
#include <unordered_set>
#include <utility>
#include <vector>

#include <BRep_Tool.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Polygon3D.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_TShape.hxx>

#include <QAbstractButton>
#include <QAbstractItemView>
#include <QAction>
#include <QAbstractScrollArea>
#include <QApplication>
#include <QClipboard>
#include <QColor>
#include <QComboBox>
#include <QContextMenuEvent>
#include <QDir>
#include <QDockWidget>
#include <QEnterEvent>
#include <QEvent>
#include <QFile>
#include <QFileInfo>
#include <QFontMetrics>
#include <QFormLayout>
#include <QHash>
#include <QHeaderView>
#include <QIcon>
#include <QImage>
#include <QJsonDocument>
#include <QJsonObject>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QPlainTextEdit>
#include <QMenu>
#include <QMenuBar>
#include <QMessageBox>
#include <QMouseEvent>
#include <QNativeGestureEvent>
#include <QOpenGLWidget>
#include <QPainter>
#include <QPalette>
#include <QPixmap>
#include <QPointingDevice>
#include <QRegion>
#include <QRegularExpression>
#include <QScreen>
#include <QScrollArea>
#include <QSettings>
#include <QShortcut>
#include <QStyleHints>
#include <QTabWidget>
#include <QThread>
#include <QTimer>
#include <QToolBar>
#include <QToolButton>
#include <QToolTip>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QTextDocument>
#include <QWheelEvent>
#include <QWidget>
#include <QWindow>
#include <QtGlobal>
#include <QtLogging>

#include "../platform/MacChrome.hpp"
#include "../platform/MacTestApplication.hpp"
#include "../platform/NativeTestInput.hpp"
#include "../OcctViewer.hpp"
#include "../DocumentFrame.hpp"
#include "../MainWindow.hpp"
#include "../WindowManager.hpp"
#include "../update/UpdateController.hpp"
#include "../view/SpaceMouseController.hpp"
#include "../view/ViewController.hpp"
#include "../view/ViewEdges.hpp"
#include "../sketch/SketchController.hpp"
#include "../sketch/SketchOverlay.hpp"
#include "../sketch/SketchTool.hpp"
#include "../browser/TimelineWidget.hpp"
#include "GlassCard.hpp"
#include "Ribbon.hpp"
#include "TestSync.hpp"
#include "HangWatchdog.hpp"
#include "SessionLog.hpp"
#include "Dialogs.hpp"
#include "DisplayMeshes.hpp"
#include "Icons.hpp"
#include "ComputeProgress.hpp"
#include "Theme.hpp"
#include "TreeItemDelegate.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad/io/mesh.hpp"

namespace mitcad {

namespace {

const TestDriver::StepSpec kStepSpecs[] = {
    {"capture-toolbar-height", 1, 1, TestDriver::kIdle},
    {"expect-command-search", 2, 3, TestDriver::kIdle},
    {"expect-command-search-order", 3, -1, TestDriver::kIdle},
    {"expect-command-enabled", 2, 2, TestDriver::kIdle},
    // A checkable command's action checked or not (mitcad#3777): the state
    // View › Visual Style and the navigation bar show.
    {"expect-command-checked", 2, 2, TestDriver::kIdle},
    {"expect-command-icon", 2, 3, TestDriver::kIdle},
    {"click-parameter", 2, 2, TestDriver::kInputOfTarget},
    {"expect-parameter-cell", 4, 4, TestDriver::kIdle},
    // A tutorial's guide step (mitcad#2370).
    {"guide-step", 1, 3, TestDriver::kIdle},
    {"guide-end", 0, 0, TestDriver::kIdle},
    // A live MCP tool as an agent calls it (mitcad#2587).
    {"mcp-tool", 2, 4, TestDriver::kInputOfMain},
    // Every row of a parameter shown under several headings of Edit
    // Parameters' grouped views (mitcad#3435).
    {"expect-parameter-rows", 4, 4, TestDriver::kIdle},
    // A double-click on a parameter's cell, as click-parameter's click
    // (mitcad#4719).
    {"dblclick-parameter", 2, 2, TestDriver::kInputOfTarget},
    // The tooltip of a parameter's cell in Edit Parameters (mitcad#4788: a
    // model parameter's ★ cell).
    {"expect-parameter-tooltip", 3, 3, TestDriver::kIdle},
    // The commands' icons side by side in one picture, for the icon
    // review's family comparison (mitcad#5503).
    {"screenshot-command-icons", 2, -1, TestDriver::kIdle},
    // A command's action's tooltip, matched as a regular expression
    // (mitcad#5947: a disabled Simulate button's reason).
    {"expect-command-tooltip", 2, 2, TestDriver::kIdle},
};

// The command search's window that is shown: Command Search (S) and Recent
// Commands (R) each have one (mitcad#3849), both named commandSearch; the
// first when neither is shown.
QWidget* shownCommandSearch(QWidget* main) {
  if (main == nullptr) {
    return nullptr;
  }
  const QList<QWidget*> windows = main->findChildren<QWidget*>(QStringLiteral("commandSearch"));
  for (QWidget* window : windows) {
    if (window->isVisible()) {
      return window;
    }
  }
  return windows.isEmpty() ? nullptr : windows.first();
}

} // namespace

const TestDriver::StepArea TestDriver::kCommandSteps{
    kStepSpecs, std::size(kStepSpecs), &TestDriver::runCommandStep};

void TestDriver::runCommandStep(const QString& name, const QStringList& a, int line) {
  // A regular expression argument.
  const auto regex = [&](const QString& pattern, QRegularExpression& re) {
    re = QRegularExpression(pattern);
    if (!re.isValid()) {
      fail(line, QStringLiteral("bad regular expression '%1': %2").arg(pattern, re.errorString()));
      return false;
    }
    return true;
  };
  if (name == QLatin1String("capture-toolbar-height")) {
    // The toolbar's height as laid out into ${var} (mitcad#2092): the
    // Floating layout's toolbar panel, the Docked layout's toolbar (the
    // ribbon either way).
    const auto* ribbon = m_main ? m_main->findChild<Ribbon*>() : nullptr;
    if (ribbon == nullptr || !ribbon->isVisible()) {
      fail(line, QStringLiteral("capture-toolbar-height needs the toolbar shown"));
      return;
    }
    m_vars.insert(a.at(0), QString::number(ribbon->height()));
    qDebug().noquote() << QStringLiteral("TestDriver: toolbar height %1: %2 px (%3, %4)")
                              .arg(a.at(0))
                              .arg(ribbon->height())
                              .arg(ribbon->isPanel() ? QStringLiteral("panel") : QStringLiteral("toolbar"),
                                   ribbon->buttonLabels() ? QStringLiteral("labels") : QStringLiteral("icons"));
  } else if (name == QLatin1String("expect-command-search")) {
    // `hint`: the first row is the mode's hint (mitcad#1681: "Open a
    // sketch first: ..."), a row without a command; `no-hint`: no such row.
    static const QStringList searchOptions = {QStringLiteral("disabled"), QStringLiteral("shortcuts"),
                                              QStringLiteral("hint"), QStringLiteral("no-hint")};
    if (a.size() == 3 && !searchOptions.contains(a.at(2))) {
      fail(line, QStringLiteral("expect-command-search <filter> <current-id|@N|*|-> "
                                "[disabled|shortcuts|hint|no-hint]"));
      return;
    }
    QWidget* popup = shownCommandSearch(m_main.data());
    auto* input = popup ? popup->findChild<QLineEdit*>() : nullptr;
    auto* list = popup ? popup->findChild<QTreeWidget*>() : nullptr;
    if (!popup || !popup->isVisible() || !input || !list || input->text() != a.at(0)) {
      fail(line, QStringLiteral("command search is not visible with filter '%1'").arg(a.at(0))); return;
    }
    const auto* selected = list->currentItem();
    const QString current = selected ? selected->data(0, Qt::UserRole).toString() : QStringLiteral("-");
    int enabled = 0;
    int disabled = 0;
    int shortcuts = 0;
    int hints = 0;
    bool hintFirst = false;
    QStringList selectable; // the rows the arrow keys can select, in their order
    for (int row = 0; row < list->topLevelItemCount(); ++row) {
      const auto* item = list->topLevelItem(row);
      const QString id = item->data(0, Qt::UserRole).toString();
      if (id.isEmpty()) {
        // The mode's hint: a row without a command, never selectable.
        ++hints;
        hintFirst = hintFirst || row == 0;
        if (item->flags() & Qt::ItemIsEnabled) {
          fail(line, QStringLiteral("the command search's hint row '%1' is selectable").arg(item->text(0))); return;
        }
        continue;
      }
      if (item->flags() & Qt::ItemIsEnabled) {
        ++enabled;
        selectable.append(id);
      } else {
        ++disabled;
      }
      const auto* action = m_main->findChild<QAction*>(QStringLiteral("command_") + id);
      if (!action || item->text(2) != action->shortcut().toString(QKeySequence::NativeText)) {
        fail(line, QStringLiteral("search shortcut differs from the native shortcut for %1").arg(id)); return;
      }
      if (item->text(2).contains(QChar(0x2318))) ++shortcuts;
    }
    const bool needDisabled = a.size() == 3 && a.at(2) == QStringLiteral("disabled");
    const bool needShortcuts = a.size() == 3 && a.at(2) == QStringLiteral("shortcuts");
    const bool needHint = a.size() == 3 && a.at(2) == QStringLiteral("hint");
    const bool needNoHint = a.size() == 3 && a.at(2) == QStringLiteral("no-hint");
    // `@N`: the N-th row the arrow keys can select (@1 the first), so that a
    // walk with the keys need not name every command it passes: a command
    // added later whose name or keyword matches moves the others down.
    QString expected = a.at(1);
    if (expected.startsWith(QLatin1Char('@'))) {
      bool number = false;
      const int nth = expected.mid(1).toInt(&number);
      if (!number || nth < 1) {
        fail(line, QStringLiteral("expect-command-search: '%1' is not @1, @2, ...").arg(expected)); return;
      }
      expected = nth <= selectable.size() ? selectable.at(nth - 1)
                                          : QStringLiteral("(%1 selectable rows)").arg(selectable.size());
    }
    const bool any = a.at(1) == QStringLiteral("*");
    if ((!any && current != expected) || (any && !selected) ||
        (selected && !(selected->flags() & Qt::ItemIsEnabled)) ||
        (needDisabled && disabled == 0) || (needShortcuts && shortcuts == 0) ||
        (needHint && (hints != 1 || !hintFirst || disabled == 0)) || (needNoHint && hints != 0)) {
      const QString wanted = expected != a.at(1) ? QStringLiteral(" (%1 is %2)").arg(a.at(1), expected) : QString();
      fail(line, QStringLiteral("search current %1%2, enabled %3, disabled %4, Command glyphs %5, hint rows %6")
                     .arg(current, wanted).arg(enabled).arg(disabled).arg(shortcuts).arg(hints));
    }
  } else if (name == QLatin1String("expect-command-search-order")) {
    // The commands named are rows of the search that can run, in this order,
    // other rows possibly between them: the ranking (exact name, prefix,
    // keyword, letters in order) checked without the rows a command added
    // later puts between them.
    QWidget* popup = shownCommandSearch(m_main.data());
    auto* input = popup ? popup->findChild<QLineEdit*>() : nullptr;
    auto* list = popup ? popup->findChild<QTreeWidget*>() : nullptr;
    if (!popup || !popup->isVisible() || !input || !list || input->text() != a.at(0)) {
      fail(line, QStringLiteral("command search is not visible with filter '%1'").arg(a.at(0))); return;
    }
    const int rows = list->topLevelItemCount();
    int previous = -1;
    for (qsizetype i = 1; i < a.size(); ++i) {
      int row = 0;
      while (row < rows && list->topLevelItem(row)->data(0, Qt::UserRole).toString() != a.at(i)) {
        ++row;
      }
      if (row == rows) {
        fail(line, QStringLiteral("%1 is not a row of the command search for '%2'").arg(a.at(i), a.at(0))); return;
      }
      if (!(list->topLevelItem(row)->flags() & Qt::ItemIsEnabled)) {
        fail(line, QStringLiteral("%1 is a row of the command search that cannot run").arg(a.at(i))); return;
      }
      if (row <= previous) {
        fail(line, QStringLiteral("%1 is row %2 of the command search, not after %3 (row %4)")
                       .arg(a.at(i)).arg(row).arg(a.at(i - 1)).arg(previous));
        return;
      }
      previous = row;
    }
  } else if (name == QLatin1String("expect-command-enabled")) {
    if (a.at(1) != QLatin1String("true") && a.at(1) != QLatin1String("false")) {
      fail(line, QStringLiteral("expect-command-enabled <id> true|false"));
      return;
    }
    // Registry actions belong to the main window, independently of the
    // buttons that expose them in the current layout.
    const QList<QAction*> actions = m_main
        ? m_main->findChildren<QAction*>(QStringLiteral("command_") + a.at(0), Qt::FindDirectChildrenOnly)
        : QList<QAction*>();
    if (actions.size() != 1) {
      fail(line, QStringLiteral("expected one registered action for command '%1', found %2")
                     .arg(a.at(0)).arg(actions.size()));
      return;
    }
    const bool enabled = actions.first()->isEnabled();
    if (enabled != (a.at(1) == QLatin1String("true"))) {
      fail(line, QStringLiteral("command %1 enabled is %2, expected %3")
                     .arg(a.at(0), enabled ? QStringLiteral("true") : QStringLiteral("false"), a.at(1)));
      return;
    }
    qDebug().noquote() << QStringLiteral("TestDriver: command %1 enabled %2").arg(a.at(0), a.at(1));
  } else if (name == QLatin1String("expect-command-tooltip")) {
    // The registry's action's tooltip, which its buttons and menu rows
    // show: a disabled command's says what is missing (mitcad#5947,
    // CommandDef::disabledReason). Matched as a regular expression.
    const QList<QAction*> actions = m_main
        ? m_main->findChildren<QAction*>(QStringLiteral("command_") + a.at(0), Qt::FindDirectChildrenOnly)
        : QList<QAction*>();
    if (actions.size() != 1) {
      fail(line, QStringLiteral("expected one registered action for command '%1', found %2")
                     .arg(a.at(0)).arg(actions.size()));
      return;
    }
    const QString tip = actions.first()->toolTip();
    const QRegularExpression pattern(a.at(1));
    if (!pattern.isValid() || !pattern.match(tip).hasMatch()) {
      fail(line, QStringLiteral("command %1's tooltip is '%2', not matching '%3'").arg(a.at(0), tip, a.at(1)));
      return;
    }
    qDebug().noquote() << QStringLiteral("TestDriver: command %1 tooltip: %2").arg(a.at(0), tip);
  } else if (name == QLatin1String("expect-command-checked")) {
    if (a.at(1) != QLatin1String("true") && a.at(1) != QLatin1String("false")) {
      fail(line, QStringLiteral("expect-command-checked <id> true|false"));
      return;
    }
    // The registry's action, which the menus and the navigation bar follow.
    const QList<QAction*> actions = m_main
        ? m_main->findChildren<QAction*>(QStringLiteral("command_") + a.at(0), Qt::FindDirectChildrenOnly)
        : QList<QAction*>();
    if (actions.size() != 1) {
      fail(line, QStringLiteral("expected one registered action for command '%1', found %2")
                     .arg(a.at(0)).arg(actions.size()));
      return;
    }
    const QAction* action = actions.first();
    if (!action->isCheckable()) {
      fail(line, QStringLiteral("command %1 is not checkable").arg(a.at(0)));
      return;
    }
    const bool checked = action->isChecked();
    if (checked != (a.at(1) == QLatin1String("true"))) {
      fail(line, QStringLiteral("command %1 checked is %2, expected %3")
                     .arg(a.at(0), checked ? QStringLiteral("true") : QStringLiteral("false"), a.at(1)));
      return;
    }
    qDebug().noquote() << QStringLiteral("TestDriver: command %1 checked %2").arg(a.at(0), a.at(1));
  } else if (name == QLatin1String("expect-command-icon")) {
    // The command's icon as the ribbon, the menus and the command search
    // show it (they all take the command's action's icon), compared with an
    // icon of app/icons by its rendering; with a second command, the two
    // look different (mitcad#1096). The toolbar panel's buttons draw that
    // icon with the thin outline (commandButtonIcon, mitcad#2092), every
    // other button and the action with the sources' outline.
    const auto rendered = [](const QIcon& icon) {
      return icon.pixmap(QSize(24, 24), 1.0).toImage().convertToFormat(QImage::Format_ARGB32);
    };
    const auto* action = m_main ? m_main->findChild<QAction*>(QStringLiteral("command_") + a.at(0)) : nullptr;
    const QIcon expected = themeIcon(a.at(1));
    if (action == nullptr || expected.isNull()) {
      fail(line, QStringLiteral("expect-command-icon needs the command '%1' and the icon '%2'").arg(a.at(0), a.at(1)));
      return;
    }
    const QImage want = rendered(expected);
    const QImage wantThin = rendered(themeIcon(a.at(1), IconBackdrop::Palette, kThinOutlineWeight));
    if (rendered(action->icon()) != want) {
      fail(line, QStringLiteral("the command %1 does not show the icon %2").arg(a.at(0), a.at(1)));
      return;
    }
    int buttons = 0;
    int thin = 0;
    for (const QToolButton* button : m_main->findChildren<QToolButton*>()) {
      if (button->defaultAction() != action) {
        continue;
      }
      ++buttons;
      const QIcon drawn = commandButtonIcon(button);
      // A button of the toolbar panel (Ribbon.cpp's kThinOutlineProperty).
      const bool toolbar = button->property("mitcadThinOutline").toBool();
      thin += toolbar ? 1 : 0;
      if (rendered(drawn) != (toolbar ? wantThin : want) || rendered(button->icon()) != want) {
        fail(line, QStringLiteral("a button of %1 (%2) does not show the icon %3%4")
                       .arg(a.at(0), button->objectName(), a.at(1),
                            toolbar ? QStringLiteral(" with the thin outline") : QString()));
        return;
      }
    }
    if (a.size() == 3) {
      const auto* other = m_main->findChild<QAction*>(QStringLiteral("command_") + a.at(2));
      if (other == nullptr || rendered(other->icon()) == want) {
        fail(line, QStringLiteral("the command %1 shows the same icon as %2").arg(a.at(2), a.at(0)));
        return;
      }
    }
    qDebug().noquote() << QStringLiteral("TestDriver: command %1 shows the icon %2 (%3 buttons, %4 thin)")
                              .arg(a.at(0), a.at(1))
                              .arg(buttons)
                              .arg(thin);
  } else if (name == QLatin1String("click-parameter") || name == QLatin1String("dblclick-parameter") ||
             name == QLatin1String("expect-parameter-cell")) {
    // dblclick-parameter: the press, release, double-click press and
    // release of a person's double-click, each its own event step
    // (mitcad#4719).
    const bool twice = name == QLatin1String("dblclick-parameter");
    QWidget* window = targetWindow();
    auto* table = window ? window->findChild<QTreeWidget*>(QStringLiteral("parametersTable")) : nullptr;
    bool validColumn = false;
    const int column = a.at(1).toInt(&validColumn);
    if (!table || !validColumn || column < 0 || column >= table->columnCount()) {
      fail(line, QStringLiteral("parameter cell requires the parameter table and a valid column")); return;
    }
    QTreeWidgetItem* row = nullptr;
    for (QTreeWidgetItemIterator it(table); *it; ++it) {
      if ((*it)->data(0, Qt::UserRole).toString() == a.at(0)) { row = *it; break; }
    }
    if (name == QLatin1String("expect-parameter-cell")) {
      const QString state = a.at(3);
      if (state == QStringLiteral("absent") && !row) return;
      QRegularExpression re;
      if (!regex(a.at(2), re)) return;
      const bool visible = row && !row->isHidden();
      const auto* message = window->findChild<QLabel*>(QStringLiteral("parametersMessage"));
      // The refusal with the name before it, or as the model's words that
      // name the parameter already (mitcad#2181).
      const bool refused = row && !row->toolTip(column).isEmpty() && message && message->isVisible() &&
          (message->text() == a.at(0) + QStringLiteral(": ") + row->toolTip(column) ||
           message->text() == row->toolTip(column));
      if (!row || !re.match(row->text(column)).hasMatch() ||
          (state == QStringLiteral("hidden") ? visible : !visible) ||
          (state == QStringLiteral("refused") && !refused) || state == QStringLiteral("absent") ||
          (state != QStringLiteral("visible") && state != QStringLiteral("hidden") && state != QStringLiteral("refused"))) {
        fail(line, QStringLiteral("parameter %1 column %2 did not match '%3' (%4)")
                       .arg(a.at(0)).arg(column).arg(a.at(2), state));
      }
      return;
    }
    if (!row || row->isHidden()) {
      fail(line, QStringLiteral("parameter %1 is not visible").arg(a.at(0))); return;
    }
    // A row of the other parameter tab (mitcad#4492: User Parameters and
    // Model Parameters share the table, the other tab's sections hidden):
    // its tab shown first, as a click on the tab would.
    const QTreeWidgetItem* section = row;
    while (section->parent() != nullptr) {
      section = section->parent();
    }
    if (section->isHidden()) {
      const QString role = section->data(0, Qt::UserRole + 72).toString(); // the dialog's section role
      const bool model = role == QStringLiteral("models") || role == QStringLiteral("grouped-models");
      auto* tabs = window->findChild<QTabWidget*>(QStringLiteral("parametersTabs"));
      QWidget* page = tabs != nullptr ? tabs->findChild<QWidget*>(model ? QStringLiteral("parametersModelPage")
                                                                         : QStringLiteral("parametersUserPage"))
                                      : nullptr;
      if (page == nullptr || tabs->indexOf(page) < 0) {
        fail(line, QStringLiteral("parameter %1 is on no parameter tab").arg(a.at(0))); return;
      }
      tabs->setCurrentWidget(page);
      if (page->layout() != nullptr) {
        page->layout()->activate();
      }
      qDebug().noquote() << QStringLiteral("TestDriver: parameter %1 on the %2 tab")
                                .arg(a.at(0), model ? QStringLiteral("Model Parameters") : QStringLiteral("User Parameters"));
    }
    if (mac::test::active()) {
      const QString identifier = QStringLiteral("parameter.%1.%2").arg(a.at(0)).arg(column);
      whenReady([identifier] { return mac::test::controlExists(identifier); }, 6,
                QStringLiteral("no native parameter cell '%1'").arg(identifier), [this, identifier, line, twice] {
        queue([this, identifier, line, twice] {
          QString error;
          if (!(twice ? mac::test::pointerDoubleClick(identifier, error) : mac::test::click(identifier, error))) {
            fail(line, error);
          }
        });
      });
      return;
    }
    const QRect rect = table->visualItemRect(row);
    const QPoint local(table->header()->sectionViewportPosition(column) + table->columnWidth(column) / 2,
                       rect.center().y());
    if (!table->viewport()->rect().contains(local)) {
      fail(line, QStringLiteral("parameter %1 cell is outside the visible table").arg(a.at(0))); return;
    }
    window->raise();
    // As sendKey does for shell-launched windows, establish Qt activation
    // synchronously before the click. A native activation request on every
    // cell can arrive after F2 has opened its editor and take its focus away.
    // Direct sendEvent does not supply platform click focus.
    if (QApplication::activeWindow() != window) {
      QT_WARNING_PUSH
      QT_WARNING_DISABLE_DEPRECATED
      QApplication::setActiveWindow(window);
      QT_WARNING_POP
    }
    table->setFocus(Qt::MouseFocusReason);
    const QPointer<QTreeWidget> guardedTable(table);
    whenReady([guardedTable] { return guardedTable && guardedTable->hasFocus() &&
                                     guardedTable->window()->isActiveWindow(); }, 6,
              QStringLiteral("parameter table did not receive mouse focus"), [this, guardedTable, local, twice] {
      const QPointer<QWidget> viewport(guardedTable->viewport());
      QList<QEvent::Type> kinds{QEvent::MouseButtonPress, QEvent::MouseButtonRelease};
      if (twice) {
        kinds << QEvent::MouseButtonDblClick << QEvent::MouseButtonRelease;
      }
      for (const QEvent::Type kind : kinds) {
        queue([viewport, local, kind] {
          if (!viewport) return;
          const QPoint global = viewport->mapToGlobal(local);
          QMouseEvent event(kind, QPointF(local), QPointF(viewport->window()->mapFromGlobal(global)),
                            QPointF(global), Qt::LeftButton,
                            kind == QEvent::MouseButtonRelease ? Qt::NoButton : Qt::LeftButton, Qt::NoModifier);
          QCoreApplication::sendEvent(viewport, &event);
        });
      }
    });
  } else if (name == QLatin1String("expect-parameter-rows")) {
    // Every row of the parameter in the table, wherever it is shown
    // (mitcad#3435: under each heading of a grouped view): that many rows,
    // each one's cell of the column matching.
    QWidget* window = targetWindow();
    auto* table = window ? window->findChild<QTreeWidget*>(QStringLiteral("parametersTable")) : nullptr;
    bool validColumn = false;
    const int column = a.at(1).toInt(&validColumn);
    bool validCount = false;
    const int count = a.at(3).toInt(&validCount);
    if (!table || !validColumn || column < 0 || column >= table->columnCount() || !validCount || count < 0) {
      fail(line, QStringLiteral("expect-parameter-rows <name> <column> <regex> <count> requires the parameter table"));
      return;
    }
    QRegularExpression re;
    if (!regex(a.at(2), re)) return;
    QStringList texts;
    bool matching = true;
    for (QTreeWidgetItemIterator it(table); *it; ++it) {
      if ((*it)->data(0, Qt::UserRole).toString() != a.at(0)) continue;
      texts << (*it)->text(column);
      matching = matching && re.match(texts.last()).hasMatch();
    }
    qDebug().noquote() << QStringLiteral("TestDriver: parameter %1 rows: %2 (%3)")
                              .arg(a.at(0), texts.join(QStringLiteral(" | ")))
                              .arg(texts.size());
    if (texts.size() != count || !matching) {
      fail(line, QStringLiteral("parameter %1 has %2 row(s) with column %3 '%4', expected %5 matching '%6'")
                     .arg(a.at(0))
                     .arg(texts.size())
                     .arg(column)
                     .arg(texts.join(QStringLiteral(" | ")))
                     .arg(count)
                     .arg(a.at(2)));
    }
  } else if (name == QLatin1String("guide-step") || name == QLatin1String("guide-end")) {
    // A tutorial's guide step shown in the design's window as a tutorial
    // page or live MCP's ui_guide shows it (mitcad#2370), without the
    // tutorial pane; the window logs the step's "Guide: ..." lines.
    if (a.size() == 2 || (a.size() == 3 && a.at(1) != QLatin1String("refused"))) {
      fail(line, QStringLiteral("guide-step <step's JSON> [refused <regex>]"));
      return;
    }
    auto* window = qobject_cast<MainWindow*>(m_main.data());
    if (window == nullptr) {
      fail(line, QStringLiteral("%1 needs a design's window").arg(name));
      return;
    }
    QJsonObject arguments{{QStringLiteral("action"), QStringLiteral("end")}};
    if (name == QLatin1String("guide-step")) {
      QJsonParseError parseError{};
      const QJsonDocument step = QJsonDocument::fromJson(a.at(0).toUtf8(), &parseError);
      if (!step.isObject()) {
        fail(line, QStringLiteral("guide-step needs a step as a JSON object: %1").arg(parseError.errorString()));
        return;
      }
      arguments = {{QStringLiteral("action"), QStringLiteral("start")}, {QStringLiteral("step"), step.object()}};
    }
    try {
      const QJsonObject state = window->mcpTool(QStringLiteral("ui_guide"), arguments);
      qDebug().noquote() << QStringLiteral("TestDriver: %1: %2")
                                .arg(name, QString::fromUtf8(QJsonDocument(state).toJson(QJsonDocument::Compact)));
    } catch (const std::exception& refused) {
      // `guide-step <json> refused <regex>`: the step's refusal expected.
      const QString reason = QString::fromUtf8(refused.what());
      QRegularExpression re;
      if (a.size() == 3 && a.at(1) == QLatin1String("refused") && regex(a.at(2), re)) {
        if (!re.match(reason).hasMatch()) {
          fail(line, QStringLiteral("guide-step refused with '%1', not '%2'").arg(reason, a.at(2)));
        } else {
          qDebug().noquote() << QStringLiteral("TestDriver: guide-step refused: %1").arg(reason);
        }
        return;
      }
      fail(line, QStringLiteral("%1 refused: %2").arg(name, reason));
      return;
    }
    if (a.size() == 3) {
      fail(line, QStringLiteral("guide-step was not refused"));
    }
  } else if (name == QLatin1String("mcp-tool")) {
    // A live MCP tool called in the design's window as an agent's request
    // reaches it (mitcad#2587: document_save refused), without the bridge;
    // `refused <regex>` expects the refusal, matching <regex>.
    if (a.size() == 3 || (a.size() == 4 && a.at(2) != QLatin1String("refused"))) {
      fail(line, QStringLiteral("mcp-tool <tool> <arguments' JSON> [refused <regex>]"));
      return;
    }
    auto* window = qobject_cast<MainWindow*>(m_main.data());
    if (window == nullptr) {
      fail(line, QStringLiteral("mcp-tool needs a design's window"));
      return;
    }
    QJsonParseError parseError{};
    const QJsonDocument arguments = QJsonDocument::fromJson(a.at(1).toUtf8(), &parseError);
    if (!arguments.isObject()) {
      fail(line, QStringLiteral("mcp-tool needs its arguments as a JSON object: %1").arg(parseError.errorString()));
      return;
    }
    try {
      const QJsonObject result = window->mcpTool(a.at(0), arguments.object());
      const QString shown = QString::fromUtf8(QJsonDocument(result).toJson(QJsonDocument::Compact));
      qDebug().noquote() << QStringLiteral("TestDriver: mcp-tool %1: %2").arg(a.at(0), shown);
      // A line the scripts can wait for (TestDriver lines are not read).
      qInfo().noquote() << QStringLiteral("MCP tool run by the test: %1: %2").arg(a.at(0), shown);
    } catch (const std::exception& refused) {
      const QString reason = QString::fromUtf8(refused.what());
      QRegularExpression re;
      if (a.size() == 4 && regex(a.at(3), re)) {
        if (!re.match(reason).hasMatch()) {
          fail(line, QStringLiteral("mcp-tool %1 refused with '%2', not '%3'").arg(a.at(0), reason, a.at(3)));
        } else {
          qDebug().noquote() << QStringLiteral("TestDriver: mcp-tool %1 refused: %2").arg(a.at(0), reason);
          qInfo().noquote() << QStringLiteral("MCP tool run by the test: %1 refused: %2").arg(a.at(0), reason);
        }
        return;
      }
      fail(line, QStringLiteral("mcp-tool %1 refused: %2").arg(a.at(0), reason));
      return;
    }
    if (a.size() == 4) {
      fail(line, QStringLiteral("mcp-tool %1 was not refused").arg(a.at(0)));
    }
  } else if (name == QLatin1String("expect-parameter-tooltip")) {
    // expect-parameter-tooltip <name> <column> <regex>: the tooltip of the
    // parameter's first row's cell in Edit Parameters, such as a model
    // parameter's ★ cell saying why it has no star (mitcad#4788).
    QWidget* window = targetWindow();
    auto* table = window ? window->findChild<QTreeWidget*>(QStringLiteral("parametersTable")) : nullptr;
    bool validColumn = false;
    const int column = a.at(1).toInt(&validColumn);
    if (!table || !validColumn || column < 0 || column >= table->columnCount()) {
      fail(line, QStringLiteral("expect-parameter-tooltip <name> <column> <regex> requires the parameter table"));
      return;
    }
    QRegularExpression re;
    if (!regex(a.at(2), re)) return;
    // `@header` as the name reads the column header's tooltip (mitcad#5678);
    // no parameter name starts with @.
    if (a.at(0) == QLatin1String("@header")) {
      const QString tip = table->headerItem()->toolTip(column);
      qDebug().noquote() << QStringLiteral("TestDriver: parameter header column %1 tooltip: %2").arg(column).arg(tip);
      if (!re.match(tip).hasMatch()) {
        fail(line, QStringLiteral("parameter header column %1 tooltip '%2' did not match '%3'")
                       .arg(column).arg(tip, a.at(2)));
      }
      return;
    }
    for (QTreeWidgetItemIterator it(table); *it; ++it) {
      if ((*it)->data(0, Qt::UserRole).toString() != a.at(0)) continue;
      const QString tip = (*it)->toolTip(column);
      qDebug().noquote() << QStringLiteral("TestDriver: parameter %1 column %2 tooltip: %3").arg(a.at(0)).arg(column).arg(tip);
      if (!re.match(tip).hasMatch()) {
        fail(line, QStringLiteral("parameter %1 column %2 tooltip '%3' did not match '%4'")
                       .arg(a.at(0)).arg(column).arg(tip, a.at(2)));
      }
      return;
    }
    fail(line, QStringLiteral("no parameter %1 in the table").arg(a.at(0)));
  } else if (name == QLatin1String("screenshot-command-icons")) {
    // screenshot-command-icons <png> <command>... (mitcad#5503): the
    // commands' icons side by side, for the icon review's family
    // comparison (tools/ui-icon-review-look.sh, docs/ui-conventions.md
    // "11. Icons"): a row per command with its name, then its icon as the
    // menus and rows draw it (16), as the timeline and the toolbar panel
    // draw it (24 and 30 with the thin outline) and muted (16, disabled),
    // each enlarged four times pixel for pixel, on the window's colour of
    // the theme shown.
    QList<QAction*> actions;
    for (int i = 1; i < a.size(); ++i) {
      auto* action = m_main ? m_main->findChild<QAction*>(QStringLiteral("command_") + a.at(i)) : nullptr;
      if (action == nullptr || action->icon().isNull()) {
        fail(line, QStringLiteral("screenshot-command-icons needs the command '%1' with an icon").arg(a.at(i)));
        return;
      }
      actions << action;
    }
    struct Column {
      const char* title;
      int size;
      bool thin;
      QIcon::Mode mode;
    };
    const Column columns[] = {{"16", 16, false, QIcon::Normal},
                              {"24 thin", 24, true, QIcon::Normal},
                              {"30 thin", 30, true, QIcon::Normal},
                              {"16 muted", 16, false, QIcon::Disabled}};
    constexpr int kZoom = 4;
    constexpr int kCell = 30 * kZoom + 16;
    const QPalette palette = m_main->palette();
    const QFontMetrics metrics(m_main->font());
    int nameWidth = 0;
    QStringList names;
    for (const QAction* action : std::as_const(actions)) {
      const QString text = QString(action->text()).remove(QLatin1Char('&')); // without its mnemonic
      names << text;
      nameWidth = std::max(nameWidth, metrics.horizontalAdvance(text));
    }
    nameWidth += 24;
    const int header = metrics.height() + 12;
    const int columnCount = static_cast<int>(std::size(columns));
    const int rowCount = static_cast<int>(actions.size());
    QImage sheet(nameWidth + kCell * columnCount, header + kCell * rowCount, QImage::Format_ARGB32);
    sheet.fill(palette.color(QPalette::Window));
    QPainter painter(&sheet);
    painter.setFont(m_main->font());
    painter.setPen(palette.color(QPalette::WindowText));
    for (int c = 0; c < columnCount; ++c) {
      painter.drawText(QRect(nameWidth + c * kCell, 0, kCell, header), Qt::AlignCenter,
                       QString::fromLatin1(columns[c].title));
    }
    for (int r = 0; r < rowCount; ++r) {
      const int top = header + r * kCell;
      painter.drawText(QRect(12, top, nameWidth - 12, kCell), Qt::AlignVCenter | Qt::AlignLeft, names.at(r));
      for (int c = 0; c < columnCount; ++c) {
        const Column& column = columns[c];
        const QIcon icon = column.thin ? withOutlineWeight(actions.at(r)->icon(), kThinOutlineWeight)
                                       : actions.at(r)->icon();
        const QImage drawn = icon.pixmap(QSize(column.size, column.size), 1.0, column.mode)
                                 .toImage()
                                 .scaled(column.size * kZoom, column.size * kZoom, Qt::IgnoreAspectRatio,
                                         Qt::FastTransformation);
        const int side = column.size * kZoom;
        painter.drawImage(QPoint(nameWidth + c * kCell + (kCell - side) / 2, top + (kCell - side) / 2), drawn);
      }
    }
    painter.end();
    QDir().mkpath(QFileInfo(a.at(0)).absolutePath());
    if (!sheet.save(a.at(0))) {
      fail(line, QStringLiteral("could not save the command icons %1").arg(a.at(0)));
      return;
    }
    qDebug().noquote()
        << QStringLiteral("TestDriver: command icons %1: %2").arg(a.at(0), a.mid(1).join(QStringLiteral(", ")));
  }
}

} // namespace mitcad
