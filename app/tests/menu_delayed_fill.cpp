// SPDX-License-Identifier: MIT
// A submenu that fills itself as it opens (mitcad#5273: a crash in Qt's
// delayed popup under the Browser's context menu), as the context menus'
// Material ▸ does: a menu with Zeta, Material ▸ and Rename, Material with
// More… at first and filled by fillMenuWhenShown with Steel, Aluminum,
// Metals ▸ (Iron) and a separator before More…. Material is opened by the
// pointer resting on its row (Qt's delayed popup), with Sort menus off (the
// menu itself shown) and on (its sorted copy shown, sortedMenuToShow):
//
// - The reads run at once: Material is filled while Qt opens it, and shows
//   the entries (sorted with Sort menus on); Metals opens inside it.
// - The reads would wait (a job that gives way to them): Material opens
//   with More… alone and is filled right after it has opened, an event
//   loop running in the fill as a read that gives way waits; the open
//   Material (the same menu, the sorted copy too) then shows the entries.
//   The pointer moving to Zeta while the fill waits closes Material; the
//   menu stays, and Material opened again shows what was filled.
// - A job holds the model: Material opens with More… alone and is filled
//   once the job has ended (whenIdle).
// - Sort menus on: an open submenu copy (Metals) stays the same open menu
//   when its parent's source gets another entry (Copper), which the open
//   Material's copy then shows.
#include "UnitTests.hpp"
#include "framework/MenuFill.hpp"
#include "framework/MenuSort.hpp"

#include <cstdio>
#include <functional>
#include <memory>
#include <utility>

#include <QAction>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QMenu>
#include <QMouseEvent>
#include <QObject>
#include <QPoint>
#include <QPointF>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QStyle>
#include <QTimer>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "menu_delayed_fill.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The events of `milliseconds`.
void runEvents(int milliseconds) {
  QEventLoop loop;
  QTimer::singleShot(milliseconds, &loop, &QEventLoop::quit);
  loop.exec();
}

// The events until `done` (true) or `milliseconds` have passed (false).
bool waitUntil(const std::function<bool()>& done, int milliseconds) {
  QElapsedTimer elapsed;
  elapsed.start();
  while (!done()) {
    if (elapsed.elapsed() > milliseconds) {
      return false;
    }
    runEvents(20);
  }
  return true;
}

// The menu's shown entries by label, "-" a separator.
QStringList labels(const QMenu* menu) {
  QStringList shown;
  if (menu == nullptr) {
    return shown;
  }
  for (const QAction* action : menu->actions()) {
    if (action->isVisible()) {
      shown << (action->isSeparator() ? QStringLiteral("-") : mitcad::menuSortLabel(action->text()));
    }
  }
  return shown;
}

// The menu's entry with this label.
QAction* entry(const QMenu* menu, const QString& label) {
  if (menu == nullptr) {
    return nullptr;
  }
  for (QAction* action : menu->actions()) {
    if (!action->isSeparator() && mitcad::menuSortLabel(action->text()) == label) {
      return action;
    }
  }
  return nullptr;
}

// The pointer moved to `global`, given to `menu`.
void moveTo(QMenu* menu, const QPoint& global) {
  QMouseEvent move(QEvent::MouseMove, QPointF(menu->mapFromGlobal(global)), QPointF(global), Qt::NoButton,
                   Qt::NoButton, Qt::NoModifier);
  QCoreApplication::sendEvent(menu, &move);
}

// The pointer resting on the submenu's row `label` of `menu` (a few moves,
// as a hand makes them) until Qt's delayed popup opens it; where the
// platform does not pass the moves on, the menu's current entry set as the
// pointer sets it (the same delayed popup, at once). Whether it opened (it
// may have closed again since, as the pointer moved on).
bool openByPointer(QMenu* menu, const QString& label) {
  QAction* row = entry(menu, label);
  QMenu* submenu = row != nullptr ? row->menu() : nullptr;
  if (submenu == nullptr) {
    return false;
  }
  bool opened = false;
  const QMetaObject::Connection shown =
      QObject::connect(submenu, &QMenu::aboutToShow, submenu, [&opened] { opened = true; });
  const QPoint local = menu->actionGeometry(row).center();
  for (int step = 0; step < 8; ++step) {
    moveTo(menu, menu->mapToGlobal(local + QPoint(step % 2, 0)));
  }
  const int delay = menu->style()->styleHint(QStyle::SH_Menu_SubMenuPopupDelay, nullptr, menu);
  if (!waitUntil([&opened] { return opened; }, delay + 1500)) {
    menu->setActiveAction(row);
    QCoreApplication::processEvents();
  }
  QObject::disconnect(shown);
  return opened;
}

const QStringList kFilledInOrder{QStringLiteral("Steel"), QStringLiteral("Aluminum"), QStringLiteral("Metals"),
                                 QStringLiteral("-"), QStringLiteral("More…")};
const QStringList kFilledSorted{QStringLiteral("Aluminum"), QStringLiteral("Metals"), QStringLiteral("More…"),
                                QStringLiteral("Steel")};
const QStringList kUnfilled{QStringLiteral("More…")};

// The context menu with its self-filling Material ▸.
struct Scene {
  QMenu top;
  QMenu* material = nullptr; // the source submenu
  QAction* more = nullptr;
  // How the fill's reads meet the model's jobs.
  bool readsNow = true;
  bool held = false;
  std::function<void()> idleCall; // what whenIdle was given
  // The fill waits in an event loop (as a read that gives way does), and
  // the pointer goes to Zeta meanwhile.
  bool waitsInFill = false;
  bool leavesWhileWaiting = false;
  int fills = 0;
  bool openAtFill = false; // the shown Material was open when it was filled
  std::unique_ptr<QMenu> copy;
  QMenu* shown = nullptr; // the menu or its sorted copy

  Scene() {
    top.setObjectName(QStringLiteral("browser menu"));
    mitcad::setMenuSortable(&top);
    top.addAction(QStringLiteral("Zeta"));
    material = new QMenu(QStringLiteral("Material"), &top);
    more = material->addAction(QStringLiteral("More…"));
    top.addMenu(material);
    top.addAction(QStringLiteral("Rename"));
    mitcad::MenuReads reads;
    reads.now = [this] { return readsNow; };
    reads.held = [this] { return held; };
    reads.whenIdle = [this](QObject*, std::function<void()> call) { idleCall = std::move(call); };
    mitcad::fillMenuWhenShown(material, QStringLiteral("Material"), reads, [this] { fill(); });
  }

  ~Scene() {
    if (shown != nullptr) {
      shown->hide();
    }
  }

  void fill() {
    ++fills;
    const QMenu* open = shownMaterial();
    openAtFill = open != nullptr && open->isVisible();
    if (waitsInFill) {
      if (leavesWhileWaiting) {
        QTimer::singleShot(5, shown, [this] { shown->setActiveAction(entry(shown, QStringLiteral("Zeta"))); });
      }
      runEvents(60);
    }
    material->insertAction(more, new QAction(QStringLiteral("Steel"), material));
    material->insertAction(more, new QAction(QStringLiteral("Aluminum"), material));
    auto* metals = new QMenu(QStringLiteral("Metals"), material);
    metals->addAction(QStringLiteral("Iron"));
    material->insertMenu(more, metals);
    material->insertSeparator(more);
  }

  // The menu shown as execMenu shows it (its sorted copy with Sort menus
  // on), by popup.
  void show() {
    copy.reset(mitcad::sortedMenuToShow(&top));
    shown = copy != nullptr ? copy.get() : &top;
    shown->popup(QPoint(40, 40));
    QCoreApplication::processEvents();
  }

  // Material as the shown menu has it (the sorted copy's own copy).
  QMenu* shownMaterial() const {
    QAction* row = entry(shown, QStringLiteral("Material"));
    return row != nullptr ? row->menu() : nullptr;
  }

  const QStringList& filled(bool sorted) const { return sorted ? kFilledSorted : kFilledInOrder; }
};

// The reads run at once: filled as Qt opens Material.
void readsNowTests(bool sorted) {
  Scene scene;
  scene.show();
  CHECK(scene.shown->isVisible());
  CHECK(openByPointer(scene.shown, QStringLiteral("Material")));
  CHECK(scene.fills == 1);
  CHECK(!scene.openAtFill);
  QMenu* material = scene.shownMaterial();
  CHECK(labels(material) == scene.filled(sorted));
  CHECK(scene.shown->isVisible());
  // Metals opens inside it, with Iron.
  if (material != nullptr) {
    CHECK(openByPointer(material, QStringLiteral("Metals")));
    const QAction* metals = entry(material, QStringLiteral("Metals"));
    CHECK(metals != nullptr && labels(metals->menu()) == QStringList{QStringLiteral("Iron")});
  }
  CHECK(scene.fills == 1);
}

// The reads would wait: filled right after Material has opened, an event
// loop running in the fill; with `leave`, the pointer goes to Zeta then.
void readsWaitTests(bool sorted, bool leave) {
  Scene scene;
  scene.readsNow = false;
  scene.waitsInFill = true;
  scene.leavesWhileWaiting = leave;
  scene.show();
  CHECK(openByPointer(scene.shown, QStringLiteral("Material")));
  const QPointer<QMenu> opened = scene.shownMaterial();
  CHECK(waitUntil([&scene] { return scene.fills == 1; }, 2000));
  CHECK(scene.openAtFill);
  CHECK(scene.shown->isVisible());
  if (!leave) {
    // The open Material, the same menu, shows the entries.
    CHECK(waitUntil([&scene, sorted] { return labels(scene.shownMaterial()) == scene.filled(sorted); }, 2000));
    CHECK(!opened.isNull() && opened.data() == scene.shownMaterial() && opened->isVisible());
  } else {
    // Closed as the pointer went to Zeta; the menu stays, and Material
    // opened again shows what was filled.
    CHECK(waitUntil([&opened] { return opened.isNull() || !opened->isVisible(); }, 2000));
    CHECK(scene.shown->isVisible());
    runEvents(50);
    CHECK(openByPointer(scene.shown, QStringLiteral("Material")));
    CHECK(labels(scene.shownMaterial()) == scene.filled(sorted));
  }
  CHECK(scene.fills == 1);
}

// A job holds the model: filled once it has ended.
void heldTests(bool sorted) {
  Scene scene;
  scene.readsNow = false;
  scene.held = true;
  scene.show();
  CHECK(openByPointer(scene.shown, QStringLiteral("Material")));
  runEvents(50);
  CHECK(scene.fills == 0);
  CHECK(labels(scene.shownMaterial()) == kUnfilled);
  CHECK(static_cast<bool>(scene.idleCall));
  if (scene.idleCall) {
    scene.idleCall(); // the job ended
  }
  CHECK(scene.fills == 1);
  CHECK(scene.openAtFill);
  CHECK(waitUntil([&scene, sorted] { return labels(scene.shownMaterial()) == scene.filled(sorted); }, 2000));
  CHECK(scene.shownMaterial() != nullptr && scene.shownMaterial()->isVisible());
}

// Sort menus on: an open submenu copy stays when its parent copy refills.
void openCopyKeptTests() {
  Scene scene;
  scene.show();
  CHECK(scene.copy != nullptr);
  CHECK(openByPointer(scene.shown, QStringLiteral("Material")));
  QMenu* material = scene.shownMaterial();
  CHECK(material != nullptr && openByPointer(material, QStringLiteral("Metals")));
  const QAction* row = entry(material, QStringLiteral("Metals"));
  const QPointer<QMenu> metals = row != nullptr ? row->menu() : nullptr;
  CHECK(!metals.isNull() && metals->isVisible());
  scene.material->insertAction(scene.more, new QAction(QStringLiteral("Copper"), scene.material));
  CHECK(waitUntil([material] { return entry(material, QStringLiteral("Copper")) != nullptr; }, 2000));
  CHECK((labels(material) == QStringList{QStringLiteral("Aluminum"), QStringLiteral("Copper"), QStringLiteral("Metals"),
                                         QStringLiteral("More…"), QStringLiteral("Steel")}));
  CHECK(!metals.isNull() && metals->isVisible());
  const QAction* after = entry(material, QStringLiteral("Metals"));
  CHECK(after != nullptr && after->menu() == metals.data());
  CHECK(material->isVisible());
}

} // namespace

int menuDelayedFillTests() {
  const bool kept = mitcad::sortMenus();
  for (const bool sorted : {false, true}) {
    mitcad::saveSortMenus(sorted);
    readsNowTests(sorted);
    readsWaitTests(sorted, false);
    readsWaitTests(sorted, true);
    heldTests(sorted);
  }
  mitcad::saveSortMenus(true);
  openCopyKeptTests();
  mitcad::saveSortMenus(kept);
  return failures;
}
MITCAD_UNIT_TEST(menuDelayedFillTests);
