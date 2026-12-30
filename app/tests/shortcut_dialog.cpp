// SPDX-License-Identifier: MIT
// Keyboard Shortcuts' lists (mitcad#7315, GitHub mitcad/Mitcad#2001), on the
// window itself with a few commands at their places of the shipped toolbar:
// a click on the Command header, or Space and Enter on it, sorts A to Z, Z to
// A and not at all, the other headers nothing; Group by toolbar puts the rows under the toolbar's
// tabs and groups and General, sorted with them; All Commands, With and
// Without Shortcuts beside the search, the context list and Only conflicting
// shortcuts; an opening at a context and a tab; the choices back at the next
// opening, while an opening at a command or at a conflict shows its rows
// whatever they are; headings that fold and take no key; Remember expanded
// rows (mitcad#7916, GitHub mitcad/Mitcad#2092), which keeps what the user
// opened and folded, and not what a search or a command shown opened.
#include "UnitTests.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/ShortcutDialog.hpp"
#include "framework/ShortcutGroups.hpp"
#include "framework/ShortcutSets.hpp"
#include "framework/Theme.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>

#include <QAction>
#include <QCheckBox>
#include <QColor>
#include <QComboBox>
#include <QCoreApplication>
#include <QHeaderView>
#include <QImage>
#include <QKeyEvent>
#include <QKeySequence>
#include <QKeySequenceEdit>
#include <QLineEdit>
#include <QLocale>
#include <QMouseEvent>
#include <QPixmap>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "shortcut_dialog.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

void checkRows(const QStringList& rows, const QStringList& expected, int line) {
  if (rows != expected) {
    std::fprintf(stderr, "shortcut_dialog.cpp:%d: check failed: rows \"%s\", expected \"%s\"\n", line,
                 qPrintable(rows.join(QStringLiteral(" | "))), qPrintable(expected.join(QStringLiteral(" | "))));
    ++failures;
  }
}

#define CHECK_ROWS(rows, ...) checkRows((rows), QStringList{__VA_ARGS__}, __LINE__)

using mitcad::ShortcutDialog;

const unsigned kModel = mitcad::ModelShortcutContext;
const unsigned kSketch = mitcad::SketchShortcutContext;

mitcad::CommandDef command(const char* id, const char* name, unsigned contexts, const QKeySequence& key = {}) {
  mitcad::CommandDef def;
  def.id = QString::fromLatin1(id);
  def.name = QString::fromLatin1(name);
  def.kind = mitcad::CommandDef::Kind::Action;
  def.mode = mitcad::CommandDef::Mode::Any;
  def.shortcutContexts = contexts;
  def.shortcut = key;
  return def;
}

// In an order that is neither the names' nor the toolbar's: Solid › Create
// has Extrude before Sweep, Solid › Modify Fillet before Chamfer, Sketch ›
// Create Line; the two Zooms are on no tab.
void fill(mitcad::CommandRegistry& registry) {
  registry.add(command("solid.sweep", "Sweep", kModel));
  registry.add(command("solid.chamfer", "Chamfer", kModel));
  registry.add(command("solid.extrude", "Extrude", kModel | kSketch, QKeySequence(Qt::Key_E)));
  registry.add(command("test.zoom_out", "Zoom Out", kModel));
  registry.add(command("solid.fillet", "Fillet", kModel, QKeySequence(Qt::Key_F)));
  registry.add(command("sketch.line", "Line", kSketch, QKeySequence(Qt::Key_L)));
  registry.add(command("test.zoom_in", "Zoom In", kModel, QKeySequence(Qt::Key_Z)));
  registry.reloadShortcuts();
}

void clearSettings() {
  QSettings settings;
  settings.clear();
  settings.sync();
}

// "SOLID" as the toolbar shows it.
QString toolbarName(const QString& key) { return key.left(1) + key.mid(1).toLower(); }

// The window with its controls, shown, as it is after its first turn.
struct Window {
  explicit Window(mitcad::CommandRegistry& registry) : dialog(registry, toolbarName) {
    search = dialog.findChild<QLineEdit*>(QStringLiteral("shortcutSearch"));
    contexts = dialog.findChild<QComboBox*>(QStringLiteral("shortcutContextFilter"));
    show = dialog.findChild<QComboBox*>(QStringLiteral("shortcutShowFilter"));
    conflicts = dialog.findChild<QCheckBox*>(QStringLiteral("shortcutConflictFilter"));
    group = dialog.findChild<QCheckBox*>(QStringLiteral("shortcutGroupFilter"));
    remember = dialog.findChild<QCheckBox*>(QStringLiteral("shortcutRememberExpanded"));
    tree = dialog.findChild<QTreeWidget*>(QStringLiteral("shortcutTree"));
    dialog.show();
    QCoreApplication::processEvents();
  }

  // The rows the filters leave, from the top down: a heading in brackets,
  // each level in by a point; the reserved keys' rows as "(reserved)" once,
  // the rows per context left out.
  QStringList rows() const {
    QStringList names;
    for (int i = 0; i < tree->topLevelItemCount(); ++i) add(tree->topLevelItem(i), 0, names);
    return names;
  }

  static void add(const QTreeWidgetItem* item, int level, QStringList& names) {
    if (item->isHidden() || item->text(0).isEmpty()) return;
    const QString in(level, QLatin1Char('.'));
    if (item->text(2).endsWith(QStringLiteral("(reserved)"))) {
      if (names.isEmpty() || !names.last().endsWith(QStringLiteral("(reserved)"))) {
        names.append(in + QStringLiteral("(reserved)"));
      }
      return;
    }
    const bool heading = item->font(0).bold();
    names.append(in + (heading ? QStringLiteral("[%1]").arg(item->text(0)) : item->text(0)));
    for (int i = 0; heading && i < item->childCount(); ++i) add(item->child(i), level + 1, names);
  }

  QTreeWidgetItem* row(const char* name) const {
    for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
      if ((*it)->text(0) == QLatin1String(name)) return *it;
    }
    return nullptr;
  }

  // Whether a row can be seen: not hidden, every row over it open.
  bool inSight(const char* name) const {
    const QTreeWidgetItem* item = row(name);
    bool seen = item != nullptr && !item->isHidden();
    for (const QTreeWidgetItem* over = seen ? item->parent() : nullptr; over != nullptr; over = over->parent()) {
      seen = seen && !over->isHidden() && over->isExpanded();
    }
    return seen;
  }

  void clickHeader(int column) const {
    const QHeaderView* header = tree->header();
    const QPointF at(header->sectionViewportPosition(column) + header->sectionSize(column) / 2.0,
                     header->viewport()->height() / 2.0);
    const QPointF global = header->viewport()->mapToGlobal(at);
    QMouseEvent press(QEvent::MouseButtonPress, at, global, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
    QCoreApplication::sendEvent(header->viewport(), &press);
    QMouseEvent release(QEvent::MouseButtonRelease, at, global, Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
    QCoreApplication::sendEvent(header->viewport(), &release);
  }

  static void key(QWidget* widget, int code) {
    QKeyEvent press(QEvent::KeyPress, code, Qt::NoModifier);
    QCoreApplication::sendEvent(widget, &press);
  }

  // Tab in the widget with the keyboard; the name of the one it goes to.
  QString tab() const {
    key(dialog.focusWidget(), Qt::Key_Tab);
    return dialog.focusWidget()->objectName();
  }

  // Whether the Command header has the accent's focus ring at its top edge.
  bool ringed() const {
    const QHeaderView* header = tree->header();
    const QImage shot = header->viewport()->grab().toImage();
    const QColor accent = mitcad::accentColor(mitcad::surfacePalette(header));
    const int middle = header->sectionViewportPosition(0) + header->sectionSize(0) / 2;
    const QColor edge = shot.pixelColor(shot.width() * middle / header->viewport()->width(), 0);
    return std::max({std::abs(edge.red() - accent.red()), std::abs(edge.green() - accent.green()),
                     std::abs(edge.blue() - accent.blue())}) <= 24;
  }

  void showOnly(const char* text) const { show->setCurrentIndex(show->findText(QLatin1String(text))); }

  ShortcutDialog dialog;
  QLineEdit* search = nullptr;
  QComboBox* contexts = nullptr;
  QComboBox* show = nullptr;
  QCheckBox* conflicts = nullptr;
  QCheckBox* group = nullptr;
  QCheckBox* remember = nullptr;
  QTreeWidget* tree = nullptr;
};

#define REGISTRY_ORDER "Sweep", "Chamfer", "Extrude", "Zoom Out", "Fillet", "Line", "Zoom In", "(reserved)"

void sorting(mitcad::CommandRegistry& registry) {
  clearSettings();
  Window window(registry);
  const QHeaderView* header = window.tree->header();
  CHECK_ROWS(window.rows(), REGISTRY_ORDER);
  CHECK(header->sortIndicatorSection() == -1);
  // A to Z, the reserved keys after the commands.
  window.clickHeader(0);
  CHECK_ROWS(window.rows(), "Chamfer", "Extrude", "Fillet", "Line", "Sweep", "Zoom In", "Zoom Out", "(reserved)");
  CHECK(header->sortIndicatorSection() == 0 && header->sortIndicatorOrder() == Qt::AscendingOrder);
  window.clickHeader(0);
  CHECK_ROWS(window.rows(), "Zoom Out", "Zoom In", "Sweep", "Line", "Fillet", "Extrude", "Chamfer", "(reserved)");
  CHECK(header->sortIndicatorSection() == 0 && header->sortIndicatorOrder() == Qt::DescendingOrder);
  // Another header sorts nothing and leaves the order and its mark.
  window.clickHeader(2);
  CHECK(window.rows().value(0) == QStringLiteral("Zoom Out"));
  CHECK(header->sortIndicatorSection() == 0 && header->sortIndicatorOrder() == Qt::DescendingOrder);
  // The rows per context stay in the contexts' order.
  const QTreeWidgetItem* extrude = window.row("Extrude");
  CHECK(extrude != nullptr && extrude->childCount() == 2 && extrude->child(0)->text(1) == QStringLiteral("3D View") &&
        extrude->child(1)->text(1) == QStringLiteral("Sketch"));
  // The row selected stays selected through a sort.
  window.tree->setCurrentItem(window.row("Fillet"));
  window.clickHeader(0);
  CHECK_ROWS(window.rows(), REGISTRY_ORDER);
  CHECK(header->sortIndicatorSection() == -1);
  CHECK(window.tree->currentItem() != nullptr && window.tree->currentItem() == window.row("Fillet"));
}

// The three orders with keys alone (mitcad#7394), in the flat list and
// grouped, and what the two lists are called.
void sortingByKeys(mitcad::CommandRegistry& registry) {
  clearSettings();
  Window window(registry);
  window.dialog.activateWindow();
  QCoreApplication::processEvents();
  CHECK(window.contexts->accessibleName() == QStringLiteral("Context of the shortcuts shown"));
  CHECK(window.show->accessibleName() == QStringLiteral("Commands shown, by shortcut"));
  window.tree->setCurrentItem(window.row("Fillet"));
  CHECK(!window.ringed());
  // The controls there were before keep their order; the header follows.
  CHECK(window.dialog.focusWidget() == window.search);
  QStringList stops;
  for (int i = 0; i < 7; ++i) stops.append(window.tab());
  CHECK_ROWS(stops, "shortcutContextFilter", "shortcutTree", "shortcutShowFilter", "shortcutConflictFilter",
             "shortcutGroupFilter", "shortcutRememberExpanded", "shortcutHeader");
  QHeaderView* header = window.tree->header();
  CHECK(window.dialog.focusWidget() == header);
  CHECK(window.ringed());
  Window::key(header, Qt::Key_Space);
  CHECK_ROWS(window.rows(), "Chamfer", "Extrude", "Fillet", "Line", "Sweep", "Zoom In", "Zoom Out", "(reserved)");
  CHECK(header->sortIndicatorSection() == 0 && header->sortIndicatorOrder() == Qt::AscendingOrder);
  // Enter as Space: neither the window's OK nor the row's key.
  Window::key(header, Qt::Key_Return);
  CHECK_ROWS(window.rows(), "Zoom Out", "Zoom In", "Sweep", "Line", "Fillet", "Extrude", "Chamfer", "(reserved)");
  CHECK(window.dialog.isVisible() && window.dialog.findChild<QKeySequenceEdit*>() == nullptr);
  // The rows' keys do nothing here.
  Window::key(header, Qt::Key_F2);
  Window::key(header, Qt::Key_Down);
  CHECK(window.dialog.findChild<QKeySequenceEdit*>() == nullptr);
  CHECK(window.tree->currentItem() == window.row("Fillet"));
  Window::key(header, Qt::Key_Space);
  CHECK_ROWS(window.rows(), REGISTRY_ORDER);
  CHECK(header->sortIndicatorSection() == -1);
  CHECK(window.dialog.focusWidget() == header);
  // Grouped: the headings sorted too.
  window.group->setChecked(true);
  Window::key(header, Qt::Key_Space);
  CHECK_ROWS(window.rows(), "[General]", ".Zoom In", ".Zoom Out", ".(reserved)", "[Sketch]", ".[Create]", "..Line",
             "[Solid]", ".[Create]", "..Extrude", "..Sweep", ".[Modify]", "..Chamfer", "..Fillet");
  Window::key(header, Qt::Key_Space);
  CHECK_ROWS(window.rows(), "[Solid]", ".[Modify]", "..Fillet", "..Chamfer", ".[Create]", "..Sweep", "..Extrude",
             "[Sketch]", ".[Create]", "..Line", "[General]", ".Zoom Out", ".Zoom In", ".(reserved)");
  Window::key(header, Qt::Key_Space);
  CHECK_ROWS(window.rows(), "[Solid]", ".[Create]", "..Extrude", "..Sweep", ".[Modify]", "..Fillet", "..Chamfer",
             "[Sketch]", ".[Create]", "..Line", "[General]", ".Zoom Out", ".Zoom In", ".(reserved)");
}

void grouping(mitcad::CommandRegistry& registry) {
  clearSettings();
  Window window(registry);
  window.group->setChecked(true);
  // The toolbar's order: Extrude before Sweep, Fillet before Chamfer.
  CHECK_ROWS(window.rows(), "[Solid]", ".[Create]", "..Extrude", "..Sweep", ".[Modify]", "..Fillet", "..Chamfer",
             "[Sketch]", ".[Create]", "..Line", "[General]", ".Zoom Out", ".Zoom In", ".(reserved)");
  window.clickHeader(0);
  CHECK_ROWS(window.rows(), "[General]", ".Zoom In", ".Zoom Out", ".(reserved)", "[Sketch]", ".[Create]", "..Line",
             "[Solid]", ".[Create]", "..Extrude", "..Sweep", ".[Modify]", "..Chamfer", "..Fillet");
  window.clickHeader(0);
  CHECK_ROWS(window.rows(), "[Solid]", ".[Modify]", "..Fillet", "..Chamfer", ".[Create]", "..Sweep", "..Extrude",
             "[Sketch]", ".[Create]", "..Line", "[General]", ".Zoom Out", ".Zoom In", ".(reserved)");
  window.clickHeader(0);
  // A heading without a row left by the filters is hidden.
  window.search->setText(QStringLiteral("Fil"));
  CHECK_ROWS(window.rows(), "[Solid]", ".[Modify]", "..Fillet");
  // The search opens the headings; Down goes to the first command found.
  CHECK(window.inSight("Fillet"));
  Window::key(window.search, Qt::Key_Down);
  CHECK(window.tree->currentItem() == window.row("Fillet"));
  // The row chosen stays in sight when the search is cleared, the headings
  // the user did not open fold again.
  window.search->clear();
  CHECK(window.inSight("Fillet"));
  CHECK(!window.inSight("Line"));
  // What the user folds stays folded over a sort and a search.
  window.row("Solid")->setExpanded(false);
  window.row("General")->setExpanded(true);
  window.clickHeader(0);
  CHECK(!window.inSight("Fillet"));
  CHECK(window.inSight("Zoom In"));
  window.search->setText(QStringLiteral("Fil"));
  CHECK(window.inSight("Fillet"));
  window.search->clear();
  CHECK(!window.row("Solid")->isExpanded());
  CHECK(window.inSight("Zoom In"));
  window.clickHeader(0);
  window.clickHeader(0);
  // A heading takes no key: Enter and F2 record none, Clear Shortcut and
  // Reset to Default are off.
  window.tree->setCurrentItem(window.row("Solid"));
  Window::key(window.tree, Qt::Key_Return);
  Window::key(window.tree, Qt::Key_F2);
  CHECK(window.dialog.findChild<QKeySequenceEdit*>() == nullptr);
  for (const QAction* action : window.tree->actions()) CHECK(!action->isEnabled());
  window.tree->setCurrentItem(window.row("Fillet"));
  for (const QAction* action : window.tree->actions()) CHECK(action->isEnabled());
  // Off: the list as before.
  window.group->setChecked(false);
  CHECK_ROWS(window.rows(), REGISTRY_ORDER);
}

// Remember expanded rows through the sorts, the grouping, the contexts and the
// filters.
void groupingRemembered(mitcad::CommandRegistry& registry) {
  clearSettings();
  const auto asLeft = [](const Window& window) {
    return window.inSight("Extrude") && window.inSight("Modify") && !window.inSight("Fillet") &&
           !window.inSight("Zoom In");
  };
  {
    // Checked before there are headings: they are remembered as they come.
    Window window(registry);
    window.dialog.openAt(kModel, QStringLiteral("SOLID"));
    window.remember->setChecked(true);
    window.group->setChecked(true);
    CHECK(window.inSight("Extrude") && window.inSight("Fillet") && !window.inSight("Zoom In"));
    window.row("Modify")->setExpanded(false);
    for (int sort = 0; sort < 3; ++sort) {
      window.clickHeader(0);
      CHECK(asLeft(window));
    }
    window.group->setChecked(false);
    window.group->setChecked(true);
    CHECK(asLeft(window));
    // Modify is not in Sketch, and there again after it.
    window.contexts->setCurrentIndex(window.contexts->findData(kSketch));
    CHECK(window.row("Modify") == nullptr);
    window.contexts->setCurrentIndex(window.contexts->findData(kModel));
    CHECK(asLeft(window));
    window.showOnly("With Shortcuts");
    CHECK(asLeft(window));
    window.showOnly("All Commands");
  }
  {
    // With another tab shown.
    Window window(registry);
    window.dialog.openAt(kModel, QStringLiteral("SKETCH"));
    CHECK(asLeft(window));
    // A row found under a folded heading and chosen stays in sight, here only.
    window.search->setText(QStringLiteral("Fil"));
    CHECK(window.inSight("Fillet"));
    Window::key(window.search, Qt::Key_Down);
    window.search->clear();
    CHECK(window.inSight("Fillet"));
  }
  {
    // Two designs' windows: each saves only the rows folded in it.
    Window one(registry);
    Window two(registry);
    one.dialog.openAt(kModel, QStringLiteral("SKETCH"));
    two.dialog.openAt(kModel, QStringLiteral("SKETCH"));
    CHECK(asLeft(one));
    one.row("Modify")->setExpanded(true);
    two.row("General")->setExpanded(true);
    Window next(registry);
    next.dialog.openAt(kModel, QStringLiteral("SKETCH"));
    CHECK(next.inSight("Fillet") && next.inSight("Zoom In"));
  }
  // Checked during a search: the headings as they are without it.
  clearSettings();
  {
    Window window(registry);
    window.group->setChecked(true);
    window.dialog.openAt(kModel, QStringLiteral("SKETCH"));
    window.search->setText(QStringLiteral("Fil"));
    CHECK(window.inSight("Fillet"));
    window.remember->setChecked(true);
  }
  Window window(registry);
  window.dialog.openAt(kModel, QStringLiteral("SOLID"));
  CHECK(!window.row("Solid")->isExpanded());
}

void showing(mitcad::CommandRegistry& registry) {
  clearSettings();
  // In a set of the user's: a key changed in MitCad Default would first ask
  // for the name of a copy (mitcad#7316).
  mitcad::ShortcutSets own;
  own.put(QStringLiteral("Own"), {});
  own.select(QStringLiteral("Own"));
  registry.setShortcutSets(own);
  Window window(registry);
  CHECK(window.show->currentText() == QStringLiteral("All Commands"));
  window.showOnly("With Shortcuts");
  CHECK_ROWS(window.rows(), "Extrude", "Fillet", "Line", "Zoom In", "(reserved)");
  window.showOnly("Without Shortcuts");
  CHECK_ROWS(window.rows(), "Sweep", "Chamfer", "Zoom Out");
  // With the search and the context list, all of them at once.
  window.search->setText(QStringLiteral("Zoom"));
  CHECK_ROWS(window.rows(), "Zoom Out");
  window.showOnly("With Shortcuts");
  CHECK_ROWS(window.rows(), "Zoom In");
  window.search->clear();
  window.contexts->setCurrentIndex(window.contexts->findData(kSketch));
  CHECK_ROWS(window.rows(), "Extrude", "Line", "(reserved)");
  window.showOnly("Without Shortcuts");
  CHECK(window.rows().isEmpty());
  // Extrude without its sketch key: with a shortcut by its 3D View key, its
  // Sketch row without one.
  window.showOnly("With Shortcuts");
  window.tree->setCurrentItem(window.row("Extrude"));
  window.tree->actions().constFirst()->trigger(); // Clear Shortcut
  CHECK_ROWS(window.rows(), "Line", "(reserved)");
  window.contexts->setCurrentIndex(0);
  CHECK_ROWS(window.rows(), "Extrude", "Fillet", "Line", "Zoom In", "(reserved)");
  const QTreeWidgetItem* extrude = window.row("Extrude");
  CHECK(extrude->childCount() == 2 && !extrude->child(0)->isHidden() && extrude->child(1)->isHidden());
  window.showOnly("All Commands");
  CHECK(!window.row("Extrude")->child(1)->isHidden());
  // A key cleared while the filter is on takes the row away at once.
  window.showOnly("With Shortcuts");
  window.tree->setCurrentItem(window.row("Fillet"));
  window.tree->actions().constFirst()->trigger();
  CHECK_ROWS(window.rows(), "Extrude", "Line", "Zoom In", "(reserved)");
}

void opening(mitcad::CommandRegistry& registry) {
  clearSettings();
  {
    Window window(registry);
    window.dialog.openAt(kSketch, QStringLiteral("SKETCH"));
    CHECK(window.contexts->currentData().toUInt() == kSketch);
    CHECK_ROWS(window.rows(), "Extrude", "Line", "(reserved)");
    window.clickHeader(0);
    window.group->setChecked(true);
    window.showOnly("With Shortcuts");
  }
  {
    // The next opening has the order, the groups and Show, not the context;
    // the current tab's headings are open, the others folded.
    Window window(registry);
    CHECK(window.group->isChecked());
    CHECK(window.show->currentText() == QStringLiteral("With Shortcuts"));
    CHECK(window.tree->header()->sortIndicatorSection() == 0);
    window.dialog.openAt(kModel, QStringLiteral("SOLID"));
    CHECK(window.contexts->currentData().toUInt() == kModel);
    CHECK_ROWS(window.rows(), "[General]", ".Zoom In", ".(reserved)", "[Solid]", ".[Create]", "..Extrude", ".[Modify]",
               "..Fillet");
    CHECK(window.inSight("Extrude") && window.inSight("Fillet"));
    CHECK(!window.inSight("Zoom In"));
    QCoreApplication::processEvents();
    window.showOnly("Without Shortcuts");
  }
  {
    // At a command, also one that Without Shortcuts would hide; the saved
    // choice stays.
    Window window(registry);
    window.dialog.showCommand(QStringLiteral("solid.extrude"));
    CHECK(window.contexts->currentIndex() == 0);
    CHECK(window.inSight("Extrude"));
    CHECK(window.tree->currentItem() == window.row("Extrude"));
    CHECK(window.show->currentText() == QStringLiteral("All Commands"));
    // Another one in the window that stayed open (mitcad#7828), where its
    // heading is folded and each filter hides it: its row all the same.
    window.row("Solid")->setExpanded(false);
    window.contexts->setCurrentIndex(window.contexts->findData(kSketch));
    window.showOnly("Without Shortcuts");
    window.conflicts->setChecked(true);
    window.search->setText(QStringLiteral("Zoom"));
    CHECK(window.rows().isEmpty());
    window.dialog.showCommand(QStringLiteral("solid.fillet"));
    CHECK(window.inSight("Fillet"));
    CHECK(window.tree->currentItem() == window.row("Fillet"));
    CHECK(window.search->text().isEmpty() && !window.conflicts->isChecked() && window.group->isChecked());
    CHECK(window.show->currentText() == QStringLiteral("All Commands"));
  }
  Window window(registry);
  CHECK(window.show->currentText() == QStringLiteral("Without Shortcuts"));
}

// The report's view (mitcad#7916): Solid and Create open beside a folded group,
// at each later opening, in whichever design or after a restart: all that a
// window has from the one before is the settings.
void openingRemembered(mitcad::CommandRegistry& registry) {
  clearSettings();
  const unsigned every = mitcad::EveryShortcutContext;
  {
    // Folded and opened before the box is checked; Cancel keeps it.
    Window window(registry);
    CHECK(!window.remember->isChecked());
    window.group->setChecked(true);
    window.dialog.openAt(every, QStringLiteral("SOLID"));
    window.row("Modify")->setExpanded(false);
    window.row("General")->setExpanded(true);
    CHECK(!window.row("Extrude")->isExpanded());
    window.row("Extrude")->setExpanded(true);
    window.remember->setChecked(true);
    window.dialog.reject();
  }
  {
    // Another tab shown: Solid is open all the same, and that tab, which was
    // folded, is folded.
    Window window(registry);
    CHECK(window.remember->isChecked());
    window.dialog.openAt(every, QStringLiteral("SKETCH"));
    CHECK(window.inSight("Extrude") && window.inSight("Modify") && !window.inSight("Fillet"));
    CHECK(window.inSight("Zoom In") && !window.inSight("Line"));
    CHECK(window.row("Extrude")->isExpanded());
    window.row("Solid")->setExpanded(false);
  }
  {
    // The tab shown, folded by the user; the context is the opening's.
    Window window(registry);
    window.dialog.openAt(kModel, QStringLiteral("SOLID"));
    CHECK(window.contexts->currentData().toUInt() == kModel);
    CHECK(!window.row("Solid")->isExpanded());
    // A command shown opens its headings for this time.
    window.dialog.showCommand(QStringLiteral("solid.fillet"));
    CHECK(window.inSight("Fillet"));
  }
  {
    Window window(registry);
    window.dialog.openAt(every, QStringLiteral("SOLID"));
    CHECK(!window.row("Solid")->isExpanded() && !window.row("Modify")->isExpanded());
    CHECK(window.row("Extrude")->isExpanded());
    // Off: nothing moves here, and the next opening is as before.
    window.remember->setChecked(false);
    window.clickHeader(0);
    CHECK(!window.row("Solid")->isExpanded());
  }
  Window window(registry);
  CHECK(!window.remember->isChecked());
  window.dialog.openAt(every, QStringLiteral("SOLID"));
  CHECK(window.inSight("Extrude") && window.inSight("Fillet") && !window.inSight("Zoom In"));
  CHECK(!window.row("Extrude")->isExpanded());
}

void conflicts() {
  // E saved for Sweep clashes with Extrude's in the 3D view.
  clearSettings();
  {
    QSettings settings;
    settings.setValue(QStringLiteral("shortcuts/solid.sweep"), QStringLiteral("E"));
    settings.setValue(QStringLiteral("keyboardShortcuts/show"), QStringLiteral("without"));
    settings.setValue(QStringLiteral("keyboardShortcuts/groupByToolbar"), true);
    settings.sync();
  }
  mitcad::CommandRegistry registry;
  fill(registry);
  {
    // Every heading folded, and remembered so (mitcad#7916).
    Window before(registry);
    before.remember->setChecked(true);
  }
  Window window(registry);
  window.dialog.showConflicts(QKeySequence(Qt::Key_E), kModel);
  CHECK(window.contexts->currentData().toUInt() == kModel);
  CHECK_ROWS(window.rows(), "[Solid]", ".[Create]", "..Extrude", "..Sweep");
  CHECK(window.inSight("Sweep"));
  CHECK(window.tree->currentItem() == window.row("Extrude"));
  // Only conflicting shortcuts and Show: both must match.
  window.showOnly("Without Shortcuts");
  CHECK(window.rows().isEmpty());
  window.showOnly("With Shortcuts");
  CHECK_ROWS(window.rows(), "[Solid]", ".[Create]", "..Extrude", "..Sweep");
  // The next ordinary opening has them folded again.
  Window next(registry);
  next.dialog.openAt(kModel, QStringLiteral("SOLID"));
  CHECK(!next.row("Solid")->isExpanded());
}

} // namespace

int shortcutDialogTests() {
  failures = 0;
  {
    clearSettings();
    mitcad::CommandRegistry registry;
    fill(registry);
    sorting(registry);
    sortingByKeys(registry);
    grouping(registry);
    groupingRemembered(registry);
    showing(registry);
    opening(registry);
    openingRemembered(registry);
  }
  conflicts();
  clearSettings();
  return failures;
}

MITCAD_UNIT_TEST(shortcutDialogTests);
