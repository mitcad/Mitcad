// SPDX-License-Identifier: MIT
// The hidden menu bar and Enter's repeat (mitcad#1620): Show the menu bar
// is on by default and saved at once, MenuBarNotifier tells of a change
// only, a watched menu bar is no higher than nothing while the setting hides
// it (still visible to Qt, so that its menus' keys work) and gets its height
// back when it is shown; the names of a bar's menus and of a menu's entries
// as the UI tests' logs give them (no separators, hidden entries or "&");
// a bar watched with an opener (the Floating top bar, mitcad#1990) hidden
// outright, its menus' commands with a shortcut its window's actions;
// and the widgets that take Enter themselves, so that Enter does not
// repeat the last command there; the command Repeat's own key
// (mitcad#2052): such a widget gets it as a key press, the view keeps it
// for the log, no key bound and a disabled Repeat take nothing; Alt used by
// a drag or a gesture, or pressed while a popup is open, opens no menu, and
// a menu opened by the keys highlights its first entry without opening its
// submenu (mitcad#4101); Alt+E's submenu opens in the same call as the ☰
// menu (mitcad#4208); the ☰ menu, its menus and their submenus from A to Z
// while Sort menus alphabetically is on, as the popups show them, also
// where File and ? open theirs (mitcad#7914); what Repeat can remember and in which environment
// (mitcad#4632).
#include "UnitTests.hpp"
#include "framework/EnterRepeat.hpp"
#include "framework/MenuBarReveal.hpp"
#include "framework/MenuSort.hpp"

#include <algorithm>
#include <cstdio>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QCheckBox>
#include <QCoreApplication>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QList>
#include <QMenu>
#include <QMenuBar>
#include <QMouseEvent>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QSettings>
#include <QSpinBox>
#include <QStringList>
#include <QTemporaryDir>
#include <QTreeWidget>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "menu_bar.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::MenuBarNotifier;
using mitcad::MenuBarReveal;
using mitcad::MenuBarSettings;

void settingTests() {
  QSettings().remove(MenuBarSettings::settingsKey());
  CHECK(MenuBarSettings::loadShown());
  int told = 0;
  bool toldShown = true;
  const QMetaObject::Connection connection =
      QObject::connect(&MenuBarNotifier::instance(), &MenuBarNotifier::shownChanged, [&](bool shown) {
        ++told;
        toldShown = shown;
      });
  // Already shown: nothing saved, nothing told.
  CHECK(!MenuBarSettings::saveShown(true));
  CHECK(told == 0);
  if (MenuBarSettings::offered()) {
    CHECK(MenuBarSettings::saveShown(false));
    CHECK(!MenuBarSettings::loadShown());
    CHECK(told == 1 && !toldShown);
    CHECK(QSettings().value(MenuBarSettings::settingsKey()).toBool() == false);
    CHECK(!MenuBarSettings::saveShown(false));
    CHECK(told == 1);
    CHECK(MenuBarSettings::saveShown(true));
    CHECK(MenuBarSettings::loadShown());
    CHECK(told == 2 && toldShown);
  } else {
    // macOS: the system's menu bar; nothing to hide.
    CHECK(!MenuBarSettings::saveShown(false));
    CHECK(MenuBarSettings::loadShown());
  }
  QObject::disconnect(connection);
}

void collapseTests() {
  QWidget window;
  auto* bar = new QMenuBar(&window);
  bar->addMenu(QStringLiteral("&File"));
  MenuBarReveal::instance().watch(bar);
  CHECK(!MenuBarReveal::isCollapsed(*bar));
  if (!MenuBarSettings::offered()) {
    return;
  }
  MenuBarSettings::saveShown(false);
  CHECK(MenuBarReveal::isCollapsed(*bar));
  // Hidden by its height, not by Qt's hide: its menus' keys stay.
  CHECK(!bar->isHidden());
  // A bar watched while the setting hides the bars is hidden at once.
  auto* second = new QMenuBar(&window);
  MenuBarReveal::instance().watch(second);
  CHECK(MenuBarReveal::isCollapsed(*second));
  MenuBarSettings::saveShown(true);
  CHECK(!MenuBarReveal::isCollapsed(*bar));
  CHECK(!MenuBarReveal::isCollapsed(*second));
  CHECK(bar->maximumHeight() == QWIDGETSIZE_MAX);
}

void openerTests() {
  if (!MenuBarSettings::offered()) {
    return;
  }
  QWidget window;
  auto* bar = new QMenuBar(&window);
  QMenu* file = bar->addMenu(QStringLiteral("&File"));
  QAction* save = file->addAction(QStringLiteral("&Save"));
  save->setShortcut(QKeySequence(Qt::CTRL | Qt::Key_S));
  QAction* plain = file->addAction(QStringLiteral("&About"));
  QMenu* recent = file->addMenu(QStringLiteral("&Recent"));
  QAction* reopen = recent->addAction(QStringLiteral("Reopen"));
  reopen->setShortcut(QKeySequence(Qt::CTRL | Qt::SHIFT | Qt::Key_T));
  // Already the window's (the command registry's actions): not again.
  QAction* undo = file->addAction(QStringLiteral("&Undo"));
  undo->setShortcut(QKeySequence(Qt::CTRL | Qt::Key_Z));
  window.addAction(undo);
  MenuBarReveal& reveal = MenuBarReveal::instance();
  reveal.watch(bar);
  CHECK(!reveal.keepsHidden(bar));
  CHECK(!bar->isHidden());
  reveal.watch(bar, [](QMenu*, const QString&) {});
  CHECK(reveal.keepsHidden(bar));
  // Hidden by Qt's hide, whatever the setting: no row above the top bar.
  CHECK(bar->isHidden());
  CHECK(MenuBarReveal::isCollapsed(*bar));
  CHECK(MenuBarSettings::loadShown());
  // Its menus' keys are the window's: the commands with a shortcut, in the
  // submenus too, once.
  CHECK(window.actions().contains(save));
  CHECK(window.actions().contains(reopen));
  CHECK(!window.actions().contains(plain));
  CHECK(window.actions().count(undo) == 1);
  // A command filled in later (the command layout changed).
  QAction* print = file->addAction(QStringLiteral("&Print…"));
  print->setShortcut(QKeySequence(Qt::CTRL | Qt::Key_P));
  MenuBarReveal::keepShortcuts(bar);
  CHECK(window.actions().contains(print));
  CHECK(window.actions().count(save) == 1);
}

void entryTests() {
  QMenuBar bar;
  QMenu* file = bar.addMenu(QStringLiteral("&File"));
  bar.addMenu(QStringLiteral("&Edit"));
  QMenu* hidden = bar.addMenu(QStringLiteral("&Debug"));
  hidden->menuAction()->setVisible(false);
  bar.addAction(QStringLiteral("Plain")); // no menu: not one of the menus
  bar.addMenu(QStringLiteral("&Help"));
  CHECK(mitcad::menuBarEntries(bar) ==
        (QStringList{QStringLiteral("File"), QStringLiteral("Edit"), QStringLiteral("Help")}));
  file->addAction(QStringLiteral("&New Design…"));
  file->addSeparator();
  file->addAction(QStringLiteral("&Open…"));
  QAction* gone = file->addAction(QStringLiteral("Gone"));
  gone->setVisible(false);
  CHECK(mitcad::menuEntries(*file) == (QStringList{QStringLiteral("New Design…"), QStringLiteral("Open…")}));
}

void focusTests() {
  using mitcad::focusTakesEnter;
  CHECK(!focusTakesEnter(nullptr));
  QWidget plain;
  CHECK(!focusTakesEnter(&plain));
  QLabel label;
  CHECK(!focusTakesEnter(&label));
  QLineEdit field; // a rename's editor too
  CHECK(focusTakesEnter(&field));
  QSpinBox number;
  CHECK(focusTakesEnter(&number));
  QPlainTextEdit text;
  CHECK(focusTakesEnter(&text));
  QTreeWidget tree; // the browser, the Projects panel
  CHECK(focusTakesEnter(&tree));
  QPushButton button;
  CHECK(focusTakesEnter(&button));
}

// A key offered as a shortcut to `to`, which has the focus, as Qt offers
// it before a press: whether something took it as a key press.
bool offered(QWidget* to, Qt::Key key) {
  to->setFocus(Qt::OtherFocusReason);
  const QString text = key == Qt::Key_Space ? QStringLiteral(" ") : QStringLiteral("a");
  QKeyEvent offer(QEvent::ShortcutOverride, key, Qt::NoModifier, text);
  offer.ignore();
  QCoreApplication::sendEvent(to, &offer);
  return offer.isAccepted();
}

void repeatKeyTests() {
  QWidget window;
  auto* view = new QWidget(&window); // the 3D view: takes no Enter
  view->setFocusPolicy(Qt::StrongFocus);
  auto* box = new QCheckBox(QStringLiteral("Box"), &window);
  auto* button = new QPushButton(QStringLiteral("Button"), &window);
  auto* repeat = new QAction(QStringLiteral("Repeat"), &window);
  window.addAction(repeat);
  mitcad::RepeatKeyFilter keys(repeat, &window);
  window.show();
  const QKeySequence space(Qt::Key_Space);

  // No key bound (the default): Space is nobody's here.
  CHECK(!offered(box, Qt::Key_Space));
  CHECK(!offered(view, Qt::Key_Space));
  CHECK(keys.takeKey().isEmpty());

  // Space bound: a check box and a button get it as a key press (toggled,
  // pressed); the view lets it be Repeat's, and the run names it once.
  repeat->setShortcut(space);
  CHECK(offered(box, Qt::Key_Space));
  CHECK(offered(button, Qt::Key_Space));
  CHECK(keys.takeKey().isEmpty());
  CHECK(!offered(view, Qt::Key_Space));
  CHECK(keys.takeKey() == space);
  CHECK(keys.takeKey().isEmpty());
  // Another key is not Repeat's, and forgets an untaken one.
  CHECK(!offered(view, Qt::Key_Space));
  CHECK(!offered(view, Qt::Key_A));
  CHECK(keys.takeKey().isEmpty());
  // Offered on to the view's parent (nobody took it): only the focus
  // decides.
  view->setFocus(Qt::OtherFocusReason);
  QKeyEvent onward(QEvent::ShortcutOverride, Qt::Key_Space, Qt::NoModifier, QStringLiteral(" "));
  onward.ignore();
  QCoreApplication::sendEvent(&window, &onward);
  CHECK(!onward.isAccepted());
  CHECK(keys.takeKey().isEmpty());

  // Disabled (in a sketch, a panel open, nothing to repeat): the key is
  // left alone everywhere.
  repeat->setEnabled(false);
  CHECK(!offered(box, Qt::Key_Space));
  CHECK(!offered(view, Qt::Key_Space));
  CHECK(keys.takeKey().isEmpty());
}

// Repeat follows the environment shown (mitcad#4632, GitHub
// mitcad/Mitcad#1487): what can be a last command, and whose it becomes.
void repeatEnvironmentTests() {
  using mitcad::repeatEnvironmentOf;
  using mitcad::RepeatEnvironment;
  using mitcad::repeatRemembers;
  using mitcad::RepeatStart;

  // The commands a user repeats: features, Create Sketch and the other
  // commands without a panel, sketch tools, drawing tools.
  CHECK(repeatRemembers(QStringLiteral("solid.extrude")));
  CHECK(repeatRemembers(QStringLiteral("sketch.create")));
  CHECK(repeatRemembers(QStringLiteral("sketch.line")));
  CHECK(repeatRemembers(QStringLiteral("drawing.dimension")));
  CHECK(repeatRemembers(QStringLiteral("make.cam_raster_finish"))); // a CAM operation, not an end
  // Not the view, the files, the window, help and tools (Command Search,
  // Recent Commands, Keyboard Shortcuts, Preferences), Undo, Redo, Repeat,
  // a selection, an end of the environment, an export, a drawing setting.
  CHECK(!repeatRemembers(QString()));
  CHECK(!repeatRemembers(QStringLiteral("view.fit")));
  CHECK(!repeatRemembers(QStringLiteral("file.save")));
  CHECK(!repeatRemembers(QStringLiteral("window.next_tab")));
  CHECK(!repeatRemembers(QStringLiteral("help.user_guide")));
  CHECK(!repeatRemembers(QStringLiteral("tools.search")));
  CHECK(!repeatRemembers(QStringLiteral("tools.recent")));
  CHECK(!repeatRemembers(QStringLiteral("tools.shortcuts")));
  CHECK(!repeatRemembers(QStringLiteral("tools.preferences")));
  CHECK(!repeatRemembers(QStringLiteral("edit.undo")));
  CHECK(!repeatRemembers(QStringLiteral("edit.redo")));
  CHECK(!repeatRemembers(QStringLiteral("edit.repeat")));
  CHECK(!repeatRemembers(QStringLiteral("edit.invert_selection")));
  CHECK(!repeatRemembers(QStringLiteral("sketch.selection")));
  CHECK(!repeatRemembers(QStringLiteral("sketch.finish")));
  CHECK(!repeatRemembers(QStringLiteral("drawing.close")));
  CHECK(!repeatRemembers(QStringLiteral("cut_sheet.close")));
  CHECK(!repeatRemembers(QStringLiteral("assemble.finish_edit_in_place")));
  CHECK(!repeatRemembers(QStringLiteral("drawing.export_pdf")));
  CHECK(!repeatRemembers(QStringLiteral("drawing.snap_grid")));
  CHECK(!repeatRemembers(QStringLiteral("drawing.fillable_fields")));

  // The 3D view: Extrude and Create Sketch are its last command.
  RepeatStart start;
  start.id = QStringLiteral("solid.extrude");
  CHECK(repeatEnvironmentOf(start) == RepeatEnvironment::Model);
  start.id = QStringLiteral("sketch.create");
  CHECK(repeatEnvironmentOf(start) == RepeatEnvironment::Model);
  start.id = QStringLiteral("view.fit");
  CHECK(repeatEnvironmentOf(start) == RepeatEnvironment::None);

  // An open drawing: its tools are its own; a model command never is,
  // one that leaves the drawing first is the 3D view's; Edit Parameters,
  // which stays over it, is nobody's.
  RepeatStart drawing;
  drawing.drawingOpen = true;
  drawing.id = QStringLiteral("drawing.dimension");
  drawing.drawingCommand = true;
  CHECK(repeatEnvironmentOf(drawing) == RepeatEnvironment::Drawing);
  drawing.id = QStringLiteral("drawing.close");
  CHECK(repeatEnvironmentOf(drawing) == RepeatEnvironment::None);
  drawing.id = QStringLiteral("solid.extrude");
  drawing.drawingCommand = false;
  drawing.leavesDrawing = true;
  CHECK(repeatEnvironmentOf(drawing) == RepeatEnvironment::Model);
  drawing.id = QStringLiteral("solid.parameters");
  drawing.leavesDrawing = false;
  CHECK(repeatEnvironmentOf(drawing) == RepeatEnvironment::None);

  // A sketch keeps its own rule (tools, the SKETCH tab's panels): nothing
  // here, and a model command run over it (Edit Parameters) is not the 3D
  // view's either.
  RepeatStart sketch;
  sketch.sketchEditing = true;
  sketch.sketchCommand = true;
  sketch.id = QStringLiteral("sketch.line");
  CHECK(repeatEnvironmentOf(sketch) == RepeatEnvironment::None);
  sketch.sketchCommand = false;
  sketch.id = QStringLiteral("solid.parameters");
  CHECK(repeatEnvironmentOf(sketch) == RepeatEnvironment::None);
}

// Alt during a pointer gesture (mitcad#4101, GitHub mitcad/Mitcad#1407):
// a move with a button held and Alt, a gesture's own call, and Alt pressed
// while a popup is open leave Alt no longer alone (its release opens no
// menu); Alt with a plain move stays alone.
void gestureTests() {
  if (!MenuBarSettings::offered()) {
    return;
  }
  QWidget window;
  auto* bar = new QMenuBar(&window);
  bar->addMenu(QStringLiteral("&File"));
  auto* view = new QWidget(&window);
  MenuBarReveal& reveal = MenuBarReveal::instance();
  reveal.watch(bar, [](QMenu*, const QString&) {}); // the application's filter on
  // Alt as the platforms deliver it: QKeyEvent::modifiers() flips a
  // modifier key's own modifier, so the press made without Alt reads as
  // Alt held and the release made with it as none.
  const auto altDown = [view] {
    QKeyEvent press(QEvent::KeyPress, Qt::Key_Alt, Qt::NoModifier);
    QCoreApplication::sendEvent(view, &press);
  };
  const auto altUp = [view] {
    QKeyEvent release(QEvent::KeyRelease, Qt::Key_Alt, Qt::AltModifier);
    QCoreApplication::sendEvent(view, &release);
  };
  const auto move = [view](Qt::MouseButtons buttons) {
    QMouseEvent event(QEvent::MouseMove, QPointF(5, 5), QPointF(5, 5), QPointF(5, 5), Qt::NoButton, buttons,
                      Qt::AltModifier);
    QCoreApplication::sendEvent(view, &event);
  };

  altDown();
  CHECK(reveal.altPressedAlone());
  move(Qt::NoButton); // the pointer nudged while Alt is pressed: still alone
  CHECK(reveal.altPressedAlone());
  move(Qt::LeftButton); // a drag with Alt held: the drag's
  CHECK(!reveal.altPressedAlone());
  altUp();

  altDown();
  CHECK(reveal.altPressedAlone());
  reveal.altUsedByGesture(); // a sketch tool placing with Alt held
  CHECK(!reveal.altPressedAlone());
  altUp();

  // A popup open: Alt closes it rather than opening the menus.
  QMenu popup;
  popup.addAction(QStringLiteral("Entry"));
  popup.popup(QPoint(0, 0));
  CHECK(QApplication::activePopupWidget() == &popup);
  if (QApplication::activePopupWidget() == &popup) {
    altDown();
    CHECK(!reveal.altPressedAlone());
    altUp();
  }
  popup.hide();
  altDown();
  CHECK(reveal.altPressedAlone());
  altUp();
  CHECK(!reveal.altPressedAlone());
}

// A menu opened by the keys has its first entry active, and the submenu
// under that entry stays closed (mitcad#4101: one popup at a time).
void firstEntryTests() {
  QMenu menu;
  QMenu* file = menu.addMenu(QStringLiteral("&File"));
  file->addAction(QStringLiteral("&New Design…"));
  QMenu* edit = menu.addMenu(QStringLiteral("&Edit"));
  edit->addAction(QStringLiteral("&Undo"));
  menu.popup(QPoint(0, 0));
  mitcad::activateFirstEntry(menu);
  CHECK(menu.activeAction() == file->menuAction());
  CHECK(!file->isVisible());
  // Again with another entry active (its submenu open): back to the
  // first, that submenu closed and File's not opened.
  menu.setActiveAction(edit->menuAction());
  mitcad::activateFirstEntry(menu);
  CHECK(menu.activeAction() == file->menuAction());
  CHECK(!file->isVisible());
  CHECK(!edit->isVisible());
  menu.hide();
  // A hidden menu: marked only.
  QMenu hidden;
  QAction* first = hidden.addAction(QStringLiteral("&Open…"));
  mitcad::activateFirstEntry(hidden);
  CHECK(hidden.activeAction() == first);
}

// The ☰ menu opened by Alt+E has Edit open beside it when the call returns,
// with no turn of the event loop between, on every platform (mitcad#4208:
// on native Wayland a submenu opened a turn later asks for its grab with a
// key the compositor no longer takes, and closes at once). Asked again while
// open, the menu closes and opens again with the other submenu; Alt alone
// opens no submenu.
void submenuTests() {
  QMenuBar bar;
  QMenu* file = bar.addMenu(QStringLiteral("&File"));
  file->addAction(QStringLiteral("&New Design…"));
  QMenu* edit = bar.addMenu(QStringLiteral("&Edit"));
  edit->addAction(QStringLiteral("&Undo"));
  mitcad::MenuBarButton button(&bar, 16);
  auto* menu = button.findChild<QMenu*>(QStringLiteral("menuBarButtonMenu"));
  CHECK(menu != nullptr);
  if (menu == nullptr) {
    return;
  }
  button.openMenu(edit);
  CHECK(menu->isVisible());
  CHECK(menu->activeAction() == edit->menuAction());
  CHECK(edit->isVisible());
  CHECK(!file->isVisible());
  button.openMenu(file);
  CHECK(menu->isVisible());
  CHECK(menu->activeAction() == file->menuAction());
  CHECK(file->isVisible());
  CHECK(!edit->isVisible());
  button.openMenu();
  CHECK(menu->isVisible());
  CHECK(menu->activeAction() == file->menuAction());
  CHECK(!file->isVisible());
  CHECK(!edit->isVisible());
  menu->hide();
  CHECK(!menu->isVisible());
}

// The entries of an open menu from its top down, where the popup draws
// them, "-" a separator.
QStringList shownOrder(const QMenu& menu) {
  QList<QAction*> shown;
  for (QAction* action : menu.actions()) {
    if (action->isVisible()) {
      shown.append(action);
    }
  }
  std::stable_sort(shown.begin(), shown.end(), [&menu](QAction* a, QAction* b) {
    return menu.actionGeometry(a).top() < menu.actionGeometry(b).top();
  });
  QStringList entries;
  for (const QAction* action : std::as_const(shown)) {
    entries << (action->isSeparator() ? QStringLiteral("-") : mitcad::menuSortLabel(action->text()));
  }
  return entries;
}

// Sort menus alphabetically and the ☰ menu (mitcad#7914, GitHub
// mitcad/Mitcad#2087): off, on and off again, in one window: the headings,
// View with its nested Panels, and File and Help opened directly; the menu
// bar keeps its order, so Alt+V still opens View beside the ☰ menu.
void sortedSubmenuTests() {
  QMenuBar bar;
  const auto addMenu = [&bar](const char* title) {
    QMenu* menu = bar.addMenu(QString::fromLatin1(title));
    mitcad::orderMenuWhenShown(menu); // before it is filled, as the window does
    return menu;
  };
  QMenu* file = addMenu("&File");
  file->addAction(QStringLiteral("&New Design…"));
  file->addAction(QStringLiteral("&Open…"));
  file->addSeparator();
  QAction* closeDesign = file->addAction(QStringLiteral("&Close"));
  QMenu* edit = addMenu("&Edit");
  edit->addAction(QStringLiteral("&Undo"));
  QMenu* view = addMenu("&View");
  QAction* fit = view->addAction(QStringLiteral("&Fit"));
  view->addAction(QStringLiteral("&Zoom to Scale…"));
  QMenu* panels = view->addMenu(QStringLiteral("&Panels"));
  mitcad::orderMenuWhenShown(panels);
  panels->addAction(QStringLiteral("Timeline"));
  panels->addAction(QStringLiteral("Browser"));
  view->addSeparator();
  view->addAction(QStringLiteral("&Annotations…"));
  QMenu* help = addMenu("&Help");
  help->addAction(QStringLiteral("&User Guide"));
  help->addSeparator();
  help->addAction(QStringLiteral("&About MitCad"));
  int fits = 0;
  QObject::connect(fit, &QAction::triggered, &bar, [&fits] { ++fits; });

  mitcad::MenuBarButton button(&bar, 16);
  auto* menu = button.findChild<QMenu*>(QStringLiteral("menuBarButtonMenu"));
  CHECK(menu != nullptr);
  if (menu == nullptr) {
    return;
  }
  const QStringList headings{QStringLiteral("File"), QStringLiteral("Edit"), QStringLiteral("View"),
                             QStringLiteral("Help")};
  const auto checkConfigured = [&] {
    button.openMenu(); // Alt alone
    CHECK(shownOrder(*menu) == headings);
    CHECK(menu->activeAction() == file->menuAction());
    button.openMenu(view); // Alt+V
    CHECK(view->isVisible());
    CHECK((shownOrder(*view) == QStringList{QStringLiteral("Fit"), QStringLiteral("Zoom to Scale…"),
                                            QStringLiteral("Panels"), QStringLiteral("-"),
                                            QStringLiteral("Annotations…")}));
    view->hide();
    menu->hide();
    file->popup(QPoint(0, 0)); // the title row's File
    CHECK((shownOrder(*file) == QStringList{QStringLiteral("New Design…"), QStringLiteral("Open…"),
                                            QStringLiteral("-"), QStringLiteral("Close")}));
    file->hide();
  };

  mitcad::saveSortMenus(false);
  checkConfigured();

  mitcad::saveSortMenus(true);
  button.openMenu();
  CHECK((shownOrder(*menu) == QStringList{QStringLiteral("Edit"), QStringLiteral("File"), QStringLiteral("Help"),
                                          QStringLiteral("View")}));
  CHECK(menu->activeAction() == edit->menuAction());
  CHECK(!edit->isVisible());
  button.openMenu(view);
  CHECK(menu->activeAction() == view->menuAction());
  CHECK(view->isVisible());
  CHECK((shownOrder(*view) == QStringList{QStringLiteral("Annotations…"), QStringLiteral("Fit"),
                                          QStringLiteral("Panels"), QStringLiteral("Zoom to Scale…")}));
  // A nested submenu, opened by the arrow key.
  view->setActiveAction(panels->menuAction());
  QKeyEvent right(QEvent::KeyPress, Qt::Key_Right, Qt::NoModifier);
  QCoreApplication::sendEvent(view, &right);
  CHECK(panels->isVisible());
  CHECK((shownOrder(*panels) == QStringList{QStringLiteral("Browser"), QStringLiteral("Timeline")}));
  panels->hide();
  // A moved command runs its own action.
  view->setActiveAction(fit);
  QKeyEvent enter(QEvent::KeyPress, Qt::Key_Return, Qt::NoModifier);
  QCoreApplication::sendEvent(view, &enter);
  CHECK(fits == 1);
  view->hide();
  menu->hide();
  // File and Help opened by their own buttons: the same menus.
  file->popup(QPoint(0, 0));
  mitcad::activateFirstEntry(*file);
  CHECK((shownOrder(*file) == QStringList{QStringLiteral("Close"), QStringLiteral("New Design…"),
                                          QStringLiteral("Open…")}));
  CHECK(file->activeAction() == closeDesign);
  file->hide();
  help->popup(QPoint(0, 0));
  CHECK((shownOrder(*help) == QStringList{QStringLiteral("About MitCad"), QStringLiteral("User Guide")}));
  help->hide();
  CHECK(mitcad::menuBarEntries(bar) == headings);

  mitcad::saveSortMenus(false);
  checkConfigured();
}

} // namespace

int menuBarTests() {
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("menu_bar"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  CHECK(QSettings().fileName().startsWith(directory.path()));
  settingTests();
  collapseTests();
  openerTests();
  entryTests();
  focusTests();
  repeatKeyTests();
  repeatEnvironmentTests();
  gestureTests();
  firstEntryTests();
  submenuTests();
  sortedSubmenuTests();
  QSettings().remove(MenuBarSettings::settingsKey());
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(menuBarTests);
