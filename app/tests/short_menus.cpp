// SPDX-License-Identifier: MIT
// Menus whose lists hold one entry or several (mitcad#7264): one is an entry
// of the menu itself that says in full what it does, several are a submenu.
// The view's context menu's kinds (framework/KindSubmenu), the names of a
// model path in Edit Parameters (browser/ParameterPathMenu) and the machines
// tools go to (cam/ToolTargets).
#include "UnitTests.hpp"
#include "browser/ParameterPathMenu.hpp"
#include "cam/ToolTargets.hpp"
#include "framework/KindSubmenu.hpp"

#include <cstdio>

#include <QAction>
#include <QList>
#include <QMenu>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "short_menus.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QString text(const char* value) { return QString::fromUtf8(value); }

// The menu's entries: "-" a separator, "Name > [its entries]" a submenu,
// "(Name)" a disabled one.
QString shown(const QMenu& menu) {
  QStringList entries;
  for (const QAction* action : menu.actions()) {
    if (action->isSeparator()) {
      entries << text("-");
      continue;
    }
    QString entry = action->text();
    if (action->menu() != nullptr) {
      entry += text(" > [") + shown(*action->menu()) + text("]");
    }
    entries << (action->isEnabled() ? entry : text("(") + entry + text(")"));
  }
  return entries.join(text(" | "));
}

// No submenu, at any depth, holds one entry or none.
bool noShortSubmenu(const QMenu& menu) {
  for (const QAction* action : menu.actions()) {
    if (const QMenu* submenu = action->menu()) {
      int entries = 0;
      for (const QAction* entry : submenu->actions()) {
        entries += entry->isSeparator() ? 0 : 1;
      }
      if (entries < 2 || !noShortSubmenu(*submenu)) {
        return false;
      }
    }
  }
  return true;
}

// Chooses the entry with that text, in the menu or in one of its submenus.
bool choose(const QMenu& menu, const QString& entry) {
  for (QAction* action : menu.actions()) {
    if (action->menu() != nullptr) {
      if (choose(*action->menu(), entry)) {
        return true;
      }
    } else if (action->text() == entry) {
      action->trigger();
      return true;
    }
  }
  return false;
}

// Solid of a selection: the commands it completes and those under More.
struct Kind {
  Kind(const QStringList& first, const QStringList& further) {
    entry = mitcad::addKindSubmenu(menu, text("Solid"), text("Solid"), text("More"), actions(first), actions(further));
  }
  QList<QAction*> actions(const QStringList& names) {
    QList<QAction*> made;
    for (const QString& name : names) {
      made << new QAction(name, &owner);
    }
    return made;
  }
  QObject owner; // the commands' actions are the registry's, not the menu's
  QMenu menu;
  QString entry;
};

void kinds() {
  const Kind none({}, {});
  CHECK(none.entry.isEmpty() && none.menu.actions().isEmpty());
  // One command, completed or not.
  const Kind one({text("Fillet")}, {});
  CHECK(one.entry == text("Fillet") && shown(one.menu) == text("Fillet"));
  const Kind oneFurther({}, {text("Midplane")});
  CHECK(oneFurther.entry == text("Midplane") && shown(oneFurther.menu) == text("Midplane"));
  // Several, More only with several beside the first ones.
  const Kind two({text("Fillet"), text("Chamfer")}, {});
  CHECK(two.entry == text("Solid") && shown(two.menu) == text("Solid > [Fillet | Chamfer]"));
  const Kind furtherOnly({}, {text("Draft"), text("Hole")});
  CHECK(furtherOnly.entry == text("Solid") && shown(furtherOnly.menu) == text("Solid > [Draft | Hole]"));
  const Kind oneMore({text("Fillet")}, {text("Draft")});
  CHECK(shown(oneMore.menu) == text("Solid > [Fillet | - | Draft]"));
  const Kind both({text("Fillet")}, {text("Draft"), text("Hole")});
  CHECK(both.entry == text("Solid") && shown(both.menu) == text("Solid > [Fillet | - | More > [Draft | Hole]]"));
  for (const Kind* kind : {&one, &oneFurther, &two, &furtherOnly, &oneMore, &both}) {
    CHECK(noShortSubmenu(kind->menu));
  }
}

void pathNames() {
  QStringList found;
  const auto name = [&found](const char* called, bool browser, bool timeline) {
    mitcad::PathMenuName made;
    made.name = text(called);
    if (browser) {
      made.browser = [&found, called] { found << text(called) + text(" browser"); };
    }
    if (timeline) {
      made.timeline = [&found, called] { found << text(called) + text(" timeline"); };
    }
    return made;
  };
  QMenu menu;
  const QStringList logged = mitcad::addPathMenuEntries(
      menu, {name("Cut & Bend", true, false), name("Sketch1", true, true), name("Peg", false, true)}, {});
  CHECK(shown(menu) == text("Find Cut && Bend in Browser | Sketch1 > [Find in Browser | Find in Timeline] | "
                            "Find Peg in Timeline"));
  CHECK((logged == QStringList{text("Find Cut & Bend in Browser"), text("Sketch1 ▸ Find in Browser"),
                               text("Sketch1 ▸ Find in Timeline"), text("Find Peg in Timeline")}));
  CHECK(noShortSubmenu(menu));
  CHECK(choose(menu, text("Find Cut && Bend in Browser")) && choose(menu, text("Find in Timeline")) &&
        choose(menu, text("Find Peg in Timeline")));
  CHECK((found == QStringList{text("Cut & Bend browser"), text("Sketch1 timeline"), text("Peg timeline")}));
  // On the name itself: its entries in the menu, as before.
  QMenu own;
  CHECK((mitcad::addPathNameEntries(own, name("Sketch1", true, true), {}) ==
         QStringList{text("Find in Browser"), text("Find in Timeline")}));
  CHECK(shown(own) == text("Find in Browser | Find in Timeline"));
}

using mitcad::cammachines::ToolPlace;
using mitcad::cammachines::ToolPlaceKind;
using mitcad::cammachines::ToolTarget;

ToolPlace place(ToolPlaceKind kind, const char* label, const QStringList& machines) {
  ToolPlace made;
  made.kind = kind;
  made.label = text(label);
  for (const QString& machine : machines) {
    made.machines << ToolTarget{machine.toLower(), machine};
  }
  return made;
}

// Copy to Machine or Move to Machine for the places, and what was chosen.
struct Transfer {
  Transfer(const QList<ToolPlace>& places, bool move, bool enabled = true) {
    mitcad::cammachines::addToolTransfer(menu, places, move, enabled, [this](int at, const QString& id) {
      chosen << QString::number(at) + QLatin1Char(' ') + id;
    });
  }
  QMenu menu;
  QStringList chosen;
};

void toolTransfer() {
  const ToolPlace noneHere = place(ToolPlaceKind::Here, "This design", {});
  const ToolPlace here = place(ToolPlaceKind::Here, "This design", {text("Mill")});
  const ToolPlace noLibrary = place(ToolPlaceKind::MyLibrary, "My library", {});
  // One machine: named, with where it is when that is not here.
  const Transfer one({here, noLibrary}, false);
  CHECK(shown(one.menu) == text("Copy to Mill"));
  const Transfer oneMoved({here, noLibrary}, true);
  CHECK(shown(oneMoved.menu) == text("Move to Mill"));
  struct Elsewhere {
    ToolPlaceKind kind;
    const char* copy;
    const char* move;
  };
  for (const Elsewhere& at :
       {Elsewhere{ToolPlaceKind::Design, "Copy to R & D in This Design", "Move to R & D in This Design"},
        Elsewhere{ToolPlaceKind::MyLibrary, "Copy to R & D in My Library", "Move to R & D in My Library"},
        Elsewhere{ToolPlaceKind::ProjectLibrary, "Copy to R & D in This Project's Library",
                  "Move to R & D in This Project's Library"}}) {
    for (const bool move : {false, true}) {
      const Transfer only({noneHere, place(at.kind, "Elsewhere", {text("R & D")})}, move);
      const QString entry = text(move ? at.move : at.copy).replace(QLatin1Char('&'), text("&&"));
      CHECK(shown(only.menu) == entry);
      CHECK(choose(only.menu, entry) && only.chosen == QStringList{text("1 r & d")});
    }
  }
  // No tool selected: the same entry, disabled.
  const Transfer unselected({here, noLibrary}, false, false);
  CHECK(shown(unselected.menu) == text("(Copy to Mill)"));
  // No machine: disabled, and it says why.
  const Transfer none({noneHere, noLibrary}, true);
  CHECK(shown(none.menu) == text("(Move to Machine)"));
  CHECK(!none.menu.actions().constFirst()->toolTip().isEmpty() && none.menu.toolTipsVisible());

  // Several: the submenu, each library's own when it has several.
  const Transfer several({place(ToolPlaceKind::Here, "This design", {text("Mill"), text("Lathe")}), noLibrary}, false);
  CHECK(shown(several.menu) == text("Copy to Machine > [Mill | Lathe | - | (My library: no machine)]"));
  const Transfer spread({here, place(ToolPlaceKind::MyLibrary, "My library", {text("Router")}),
                         place(ToolPlaceKind::ProjectLibrary, "This project's library", {text("Saw"), text("Laser")})},
                        true);
  CHECK(shown(spread.menu) == text("Move to Machine > [Mill | - | Router in My Library | - | "
                                   "This project's library > [Saw | Laser]]"));
  CHECK(choose(spread.menu, text("Router in My Library")) && choose(spread.menu, text("Laser")));
  CHECK((spread.chosen == QStringList{text("1 router"), text("2 laser")}));
  const Transfer elsewhere({noneHere, place(ToolPlaceKind::MyLibrary, "My library", {text("Saw"), text("Laser")})},
                           false);
  CHECK(shown(elsewhere.menu) ==
        text("Copy to Machine > [(No other machine here) | - | My library > [Saw | Laser]]"));
  for (const Transfer* transfer : {&one, &several, &spread, &elsewhere}) {
    CHECK(noShortSubmenu(transfer->menu));
  }
}

void toolsToDesign() {
  QStringList added;
  const auto add = [&added](const QString& id) { added << id; };
  const ToolTarget mill{text("m1"), text("Mill")};
  const ToolTarget lathe{text("m2"), text("Lathe")};
  QMenu one;
  mitcad::cammachines::addToolsToDesign(one, {lathe}, true, add);
  CHECK(shown(one) == text("Add to Lathe in This Design"));
  CHECK(choose(one, text("Add to Lathe in This Design")));
  QMenu several;
  mitcad::cammachines::addToolsToDesign(several, {mill, lathe}, true, add);
  CHECK(shown(several) == text("Add to Design > [Mill | Lathe]"));
  CHECK(choose(several, text("Mill")));
  CHECK((added == QStringList{text("m2"), text("m1")}));
  QMenu unselected;
  mitcad::cammachines::addToolsToDesign(unselected, {mill, lathe}, false, add);
  CHECK(shown(unselected) == text("(Add to Design > [Mill | Lathe])"));
  QMenu none;
  mitcad::cammachines::addToolsToDesign(none, {}, true, add);
  CHECK(shown(none) == text("(Add to Design)"));
}

} // namespace

int shortMenusTests() {
  failures = 0;
  kinds();
  pathNames();
  toolTransfer();
  toolsToDesign();
  return failures;
}
MITCAD_UNIT_TEST(shortMenusTests);
