// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <vector>

#include <QHash>
#include <QJsonObject>
#include <QMap>
#include <QObject>
#include <QString>
#include <QStringList>

namespace mitcad {

// Where the commands sit (mitcad#1951, app/COMMANDS.md "The layout file"):
// the toolbar's tabs, their groups and the groups' menus, and the menu
// bar's menus, as data. The shipped default is one JSON file
// (app/resources/layout/default.json, `:/layout/default.json`); the user's
// changes are a layer over it (LayoutUserLayer), kept in the settings as a
// difference, so that commands a later version adds still appear. Nothing
// here is visible text: tabs, groups, menus and submenus are keys whose
// captions the code translates (displayName, the menus' own). Plain Qt
// Core.

// One entry of a place: a command (with or without a button of its own), a
// separator, a submenu, or a key of entries the code provides that are not
// commands (the Select group's filters: an extra).
struct LayoutEntry {
  enum class Kind { Command, Separator, Submenu, Extra };
  Kind kind = Kind::Command;
  // The command's id, the submenu's key ("Pattern", "PROJECT") or the
  // extra's key ("solid.selection").
  QString id;
  // A command: a button of its own in the toolbar group (in a submenu: the
  // submenu's split button, the first such command).
  bool button = false;
  // A command's second place (mitcad#1975, a named repeat: Create Sketch
  // on the Surface tab, Material in Solid › Modify): shown there as
  // anywhere, but never the command's home while it has a place without
  // this mark.
  bool repeat = false;
  // Where in a drawing the entry shows (mitcad#6208): kModelSpace only
  // while its Model tab shows the model space, kSheetSpace only on a
  // sheet; empty: on both, as on every tab that is no drawing's. Left out
  // elsewhere, not disabled (forSpace).
  QString space;
  // A command shown in its toolbar group only while something lasts
  // ("while" in the file, mitcad#6569): "block", a sketch block edited in
  // place, "sheet_sketch", a drawing sketch edited on its sheet
  // (mitcad#6869) (Ribbon::setDuring). Such entries are the last of their
  // group, in no submenu. Empty: always.
  QString during;
  // A submenu of the menu bar: its icon's name (app/icons without .svg).
  QString icon;
  // A submenu's entries.
  std::vector<LayoutEntry> entries;

  static LayoutEntry command(const QString& id, bool button = false);
  static LayoutEntry separator();

  // The values of `space`, as the layout file has them.
  static const QString kModelSpace; // "model"
  static const QString kSheetSpace; // "sheet"
};

// A toolbar group and a tab of them.
struct LayoutGroup {
  QString key; // "CREATE", "SHEET PARTS"
  std::vector<LayoutEntry> entries;
  // Its buttons stay in sight in a narrow window, whatever the other groups
  // give up ("keep": true, mitcad#6479: the Simulate tabs' Solve;
  // RibbonFitGroup::keep).
  bool keep = false;
};
struct LayoutTab {
  QString key; // "SOLID"
  std::vector<LayoutGroup> groups;
};

// A command's first place on a toolbar tab, in the tabs' order, that is no
// repeat (LayoutEntry::repeat; the first repeat when it has only those):
// its "home", by which a pin goes to its group and the window tells a BUILD
// command from a SOLID one. Empty for a command on no tab.
struct LayoutPlace {
  QString tab;
  QString group;
  bool isEmpty() const { return tab.isEmpty(); }
};

class CommandLayout {
public:
  // The tabs in order, and the menu bar's menus (each a Submenu entry: its
  // key "FILE" and its entries).
  std::vector<LayoutTab> tabs;
  std::vector<LayoutEntry> menus;
  // The commands deliberately on no toolbar and in no menu of the layout:
  // reached by the command search, context menus, shortcuts, or placed by
  // the code that owns them (a panel's toggle in the View menu).
  QStringList unplaced;
  // Commands that a build or a run may lack (the render worker's, the test
  // hooks'): left out without a log line when they are not registered.
  QStringList optional;

  // The layout of a JSON document; on a malformed one (not the format, a
  // wrong type) an empty layout and `error` in words.
  static CommandLayout fromJson(const QJsonObject& json, QString* error);
  QJsonObject toJson() const;

  const LayoutTab* tab(const QString& key) const;
  const LayoutGroup* group(const QString& tab, const QString& group) const;
  const LayoutEntry* menu(const QString& key) const;
  // The entries of a place: "SOLID/CREATE", "SOLID/CREATE/Pattern",
  // "menu/FILE", "menu/FILE/PROJECT"; null for none.
  const std::vector<LayoutEntry>* entries(const QString& place) const;
  std::vector<LayoutEntry>* entries(const QString& place);
  // The places a layout has, in order (groups, their submenus, the menus
  // and theirs).
  QStringList places() const;

  // The command's first place on a tab (its group's, also from a
  // submenu) that is no repeat, else its first repeat; empty when on no
  // tab.
  LayoutPlace home(const QString& id) const;
  // The same for every command on a tab, by its id: one walk of the layout
  // for all of them, not one for each (mitcad#7101). A command on no tab
  // has no entry.
  QHash<QString, LayoutPlace> homes() const;
  // Every place that holds the command, the home first: the tabs' places
  // where it is no repeat, then its repeats, then the menus, each in the
  // layout's order, as
  // entries() takes them ("SOLID/CREATE", "SOLID/CREATE/Pattern",
  // "menu/TOOLS"); empty for a command in none (mitcad#1983: the command
  // search's place line).
  QStringList placesOf(const QString& id) const;
  // The same for every command of the layout, by its id: one walk of the
  // layout for all of them, not one for each (mitcad#6577: the command
  // search lists every command). A command in no place has no entry.
  QHash<QString, QStringList> placesOfAll() const;
  // Every command id of the tabs and the menus, once each, in order.
  QStringList placedCommands() const;
  // Every toolbar group's and submenu's key, for the captions to translate.
  QStringList groupKeys() const;
  QStringList submenuKeys() const;
  QStringList extraKeys() const;

  // The layout with each command id as `canonical` gives it: an alias
  // becomes its command, an empty answer (no such command) drops the
  // entry with a log line ("Layout: dropped solid.gone from SOLID ›
  // MODIFY: no such command"), silently for an `optional` command.
  CommandLayout resolved(const std::function<QString(const QString& id)>& canonical) const;

  // The layout without the toolbar entries of a drawing's other space
  // (LayoutEntry::space, mitcad#6208): the DRAFTING tab as it shows on the
  // Model tab (kModelSpace) or on a sheet (kSheetSpace). A group left
  // without commands stays, empty, so that the tab's groups keep their
  // order; the toolbar does not show it.
  CommandLayout forSpace(const QString& space) const;
  // Where the command shows on the toolbar: the `space` of its entry, or
  // of the submenu it is in, at its first place that is no repeat; empty
  // for one shown in both or placed on no tab.
  QString spaceOf(const QString& id) const;

  // The place that holds the command's own entry at `place` or in one of
  // its submenus ("SOLID/CREATE" or "SOLID/CREATE/Pattern"), the place
  // itself first; empty when neither has it (mitcad#1991: a group menu's
  // row of a submenu of one command is the group's row).
  QString commandPlace(const QString& place, const QString& id) const;
  // What the command's entry at the place, or in one of its submenus, shows
  // during (LayoutEntry::during); empty for one always shown or not there.
  QString duringAt(const QString& place, const QString& id) const;
  // Whether the command's entry at the place (no submenu of it) has a
  // button of its own.
  bool hasButton(const QString& place, const QString& id) const;
};

// The user's changes, a difference from the default (app/COMMANDS.md "The
// user layer"): commands hidden from a place, added to one (after a given
// command, else at its end), their buttons switched on or off, an order of
// some commands of a place, and a tab's groups moved (mitcad#1998:
// "group", its place the tab's key, its id the group and `after` the group
// it follows, empty: first; only the moved groups are recorded, so a group
// a later version adds keeps the default's place). A move of a command is
// a hide and an add. Kept in the settings ("commandLayout/user") as JSON.
struct LayoutChange {
  enum class Op { Hide, Add, Button, Order, Group };
  Op op = Op::Add;
  QString place; // "SOLID/CREATE", "menu/FILE"; Group: the tab, "SOLID"
  QString id;     // the command; Group: the group, "INSPECT"
  QString after;  // Add: the command it goes after, empty: at the end;
                  // Group: the group it follows, empty: first
  bool on = true; // Button
  QStringList ids; // Order
};

// A command's button at a place (mitcad#1991): "SOLID/MODIFY" and
// "solid.shell", or a submenu's split button at "SOLID/CREATE/Pattern".
struct LayoutButton {
  QString place;
  QString id;
};

class LayoutUserLayer {
public:
  // The layer's format, written always as kVersion; `version` is the one a
  // layer was read as (a new layer's kVersion). 1: the first. 2: written
  // by a build with either the File menu of mitcad#2628 (moved to it once,
  // migrateFileMenu) or the Assemble group's changes copied to the
  // Assembly tab (mitcad#2859, moveGroupToTab), not both. 3 (the merge of
  // the two, mitcad#2988): both. A layer below 3 is moved to the File menu
  // (again for a 2 that has it: nothing changes then); only a layer of 1
  // has its Assemble changes copied (a 2's are the Solid group's own). 4
  // (the Mesh tab, mitcad#5250): a layer below 4 has its changes of the
  // Solid tab's Mesh menu and Convert Mesh given to the Mesh tab once
  // (migrateMeshTab). 5 (the Assembly tab's Inspect group, mitcad#7585): a
  // layer below 5 has its changes of Motion Study in the Assemble groups
  // given to the Inspect groups once (moveCommandToGroup) and its order of
  // the Assembly tab's groups kept beside the new one (keepGroupOrder).
  static constexpr int kVersion = 5;
  int version = kVersion;
  std::vector<LayoutChange> changes;
  // The commands pinned to the toolbar (mitcad#1001, mitcad#1084), per tab
  // in the order pinned: each a button in its home group after the group's
  // own buttons (ToolbarPins, the Ribbon). Kept here since mitcad#1951; an
  // earlier version's "toolbarPins/<TAB>" settings move in at the start.
  QMap<QString, QStringList> pins;
  // The model tabs the user hid (mitcad#1975, the tabs' menu: a right-click
  // on a tab or the + after the last one), by key ("SURFACE"); every tab
  // is shown when none is listed. Start and the modes' tabs are never
  // hidden (Ribbon::hideableTabs).
  QStringList hiddenTabs;
  // Toolbar groups hidden by the user, by place (for example SKETCH/INSERT).
  // Their layout entries, button choices and pins stay in the layer.
  QStringList hiddenGroups;
  // The toolbar button of a submenu of several commands as the user chose
  // it (mitcad#3198), by the submenu's place ("SKETCH/CREATE/Lines"):
  // Hidden takes the split or menu button off the toolbar, Menu shows a
  // menu button where the submenu would have none. A submenu not listed
  // follows its commands' buttons (Default). Its commands stay in the
  // group's menu either way. Saved as "submenuButtons", {"place":
  // "hidden"|"menu"}.
  enum class SubmenuButton { Default, Hidden, Menu };
  QMap<QString, SubmenuButton> submenuButtons;
  // The order of a toolbar group's buttons as the user set it with Move
  // Button Left and Move Button Right (mitcad#3396, GitHub #1005), by the
  // group's place ("SKETCH/CREATE"): the row's buttons by their keys
  // (submenuButtonKey), its own buttons and its pins alike. The group's menu keeps
  // the layout's order. A group not listed shows its own buttons in the
  // menu's order and its pins after them (the default); a button the list
  // does not name (shown, moved or pinned there later) goes after the
  // listed ones (orderedButtons). Saved as "buttonOrder", {"place": [keys]}.
  QMap<QString, QStringList> buttonOrders;

  bool isEmpty() const {
    return changes.empty() && pins.isEmpty() && hiddenTabs.isEmpty() && hiddenGroups.isEmpty() &&
           submenuButtons.isEmpty() && buttonOrders.isEmpty();
  }
  // An empty layer and `error` in words for a malformed document.
  static LayoutUserLayer fromJson(const QJsonObject& json, QString* error);
  QJsonObject toJson() const;

  // The convenience changes; each replaces an earlier change of the same
  // command and place that it makes moot.
  void hide(const QString& place, const QString& id);
  void add(const QString& place, const QString& id, const QString& after = QString());
  void move(const QString& from, const QString& to, const QString& id, const QString& after = QString());
  void setButton(const QString& place, const QString& id, bool on);
  void setOrder(const QString& place, const QStringList& ids);
  // The command's button at the place as the default has it again (its
  // Button change dropped).
  void resetButton(const QString& place, const QString& id);
  // A tab hidden or shown again.
  void setTabHidden(const QString& tab, bool hidden);
  void setGroupHidden(const QString& place, bool hidden);
  // A submenu's toolbar button choice (mitcad#3198); Default drops it.
  void setSubmenuButton(const QString& place, SubmenuButton choice);
  SubmenuButton submenuButton(const QString& place) const {
    return submenuButtons.value(place, SubmenuButton::Default);
  }
  // A group's button order (buttonOrders, mitcad#3396); an empty list
  // drops it (the default's order again).
  void setButtonOrder(const QString& group, const QStringList& keys);
  QStringList buttonOrder(const QString& group) const { return buttonOrders.value(group); }
  // A button's key in a group's order: a command's button (its own or a
  // pin) is the command's id, a submenu's split or menu button
  // "submenu:" and the submenu's key ("submenu:Lines", whichever of its
  // commands the split button shows).
  static QString submenuButtonKey(const QString& submenu) { return QStringLiteral("submenu:") + submenu; }
  // `row` (a group's button keys in the default's order: its own buttons
  // in the menu's order, then its pins) in the order `saved` gives: the
  // buttons `saved` lists first, in its order, then the others in `row`'s
  // order. An empty `saved` gives `row`.
  static QStringList orderedButtons(const QStringList& row, const QStringList& saved);
  // `order` (a group's button keys as shown) with `key` taken past its
  // neighbour among `shown` (the buttons in sight, in order; a folded pin
  // is not): `step` -1 to just before the neighbour on its left, +1 to
  // just after the one on its right. Empty when there is no neighbour that
  // way: the first button has no Move Button Left, the last no Move Button
  // Right.
  static QStringList movedButton(const QStringList& order, const QStringList& shown, const QString& key, int step);
  // A button moved or copied into a group (Move to Group…, Also Show in
  // Group…) goes to the group's end: `key` taken out of the group's order
  // and, when the group has one, put last. `row`, the group's buttons as
  // shown, is recorded as the order first when the group has none but
  // `pinsAfter` (pins, which follow the group's own buttons by default),
  // so that the new button goes after them.
  void placeButtonLast(const QString& group, const QString& key, const QStringList& row, bool pinsAfter);
  // A group's pins dragged into a new order (`pins`, the group's pins in
  // their new order): where the group's button order lists pins, the
  // places they hold take the pins in that order.
  void reorderPins(const QString& group, const QStringList& pinned);
  // Reset Toolbar of one tab (mitcad#1975): every change of a place on the
  // tab ("SOLID/CREATE", its submenus, group order and visibility, the
  // submenus' button choices, the groups' button orders) and the tab's
  // pins dropped. Other tabs and
  // menus keep their settings.
  void resetTab(const QString& tab);
  // Whether resetTab would change the layer (mitcad#6026): Reset Toolbar's
  // enabled state, which follows every field resetTab drops.
  bool tabChanged(const QString& tab) const;
  // Reset This Group of one toolbar group (mitcad#3291, GitHub #1006):
  // every change of the group's place and its submenus ("SKETCH/CREATE",
  // "SKETCH/CREATE/Lines": commands hidden, added and ordered, buttons
  // switched), its submenus' button choices and its button order dropped,
  // so that the group has the default's entries and buttons, in the
  // default's order, again. The group keeps its place
  // among the tab's groups and its visibility, and every other place keeps
  // its changes, also the other end of a move or copy between groups: a
  // command moved out of the group is back in it and stays in the group it
  // went to as well; one moved in from another group leaves it and stays
  // out of the group it came from. The group's pins are the caller's
  // (ToolbarPins::clearGroup).
  void resetGroup(const QString& tab, const QString& group);
  // Whether resetGroup would change the layer (the pins aside).
  bool groupChanged(const QString& tab, const QString& group) const;

  // Remove from Toolbar and Show on Toolbar (mitcad#1991): the command's
  // button at the place switched as `on` says, kept as a change only where
  // that differs from `defaults` (else the change is dropped).
  void setButtonShown(const CommandLayout& defaults, const QString& place, const QString& id, bool on);
  // Whether the user removed the button `defaults` gives the command at the
  // place.
  bool buttonRemoved(const CommandLayout& defaults, const QString& place, const QString& id) const;
  // The buttons the user removed in a group ("SOLID/MODIFY") and its
  // submenus, in the order removed: what the group caption's Show on
  // Toolbar lists.
  std::vector<LayoutButton> removedButtons(const CommandLayout& defaults, const QString& group) const;
  // The order of a tab's groups (mitcad#1991, mitcad#1998): `groups` every
  // group key of the tab in the order wanted, `defaultOrder` the
  // default's. Kept as the fewest group moves that turn the default's order
  // into it (the tab's earlier moves replaced): the groups that keep their
  // order among themselves are not recorded, and of two choices the one
  // that records `moved` (the group the user moved) is taken. The default's
  // order leaves no change.
  void setGroupOrder(const QString& tab, const QStringList& groups, const QStringList& defaultOrder,
                     const QString& moved = QString());
  // `order` with `group` and its neighbour among `shown` (the groups the
  // toolbar shows, in order) swapped: `step` -1 one place to the left, +1
  // to the right; empty when there is no neighbour that way.
  static QStringList movedGroup(const QStringList& order, const QStringList& shown, const QString& group, int step);

  // A layer saved before a version moved a group to another tab
  // (mitcad#2690: SOLID's ASSEMBLE is ASSEMBLY's), upgraded: the changes of
  // the group's place under `from` ("SOLID/ASSEMBLE" and its submenus) go
  // to its place under `to` ("ASSEMBLY/ASSEMBLE"), and when the user moved
  // `from`'s groups past it, their order is kept without it (the earlier
  // version's order, the group after `oldAfter`, with the user's moves
  // applied, recorded again as the fewest moves). Done only while
  // `defaults` has the group under `to`. When `defaults` still has the
  // group under `from` too (mitcad#2859: Solid's Assemble back, at its
  // earlier place), the changes are copied instead: kept for `from`'s
  // group and given to `to`'s as well, the order of `from`'s groups as it
  // was. The caller does it only for a layer of an earlier version
  // (`version` 1), whose changes of the place are the earlier group's. The
  // other changes, pins (ToolbarPins moves them to their commands' tabs)
  // and hidden tabs stay as they are. True when the layer changed.
  bool moveGroupToTab(const CommandLayout& defaults, const QString& from, const QString& to, const QString& group,
                      const QString& oldAfter);

  // A layer saved before a version renamed a group of a tab (mitcad#4609:
  // the Build tab's PROFILE is PLACE), upgraded: its changes of the group's
  // place and its submenus ("BUILD/PROFILE", "BUILD/PROFILE/...") go to the
  // new name's, the tab's group moves name the group by its new key, and
  // the hidden groups, the submenus' button choices and the button orders
  // follow. Done only while `defaults` has `to` on the tab and no `from`,
  // so a layer already upgraded stays as it is. True when the layer
  // changed.
  bool renameGroup(const CommandLayout& defaults, const QString& tab, const QString& from, const QString& to);
  // A layer saved before a version moved a command to another group
  // (mitcad#4609: Mount Component from the Build tab's CONNECT to PLACE),
  // upgraded: the user's hide and button change of the command at `from`
  // go to `to` (a hide stays where the user also added the command at
  // `to`: the user's own move there). Done only while `defaults` has the
  // command at `to` (no submenu of it) and not at `from`, and the user
  // did not add it to `from` again. True when the layer changed.
  bool moveCommandChanges(const CommandLayout& defaults, const QString& id, const QString& from, const QString& to);
  // A layer saved before the Mesh tab (mitcad#5250, GitHub #1711: every
  // mesh tool on the MESH tab, at home there; the Solid tab's Modify › Mesh
  // menu kept as second places, Convert Mesh moved into it from Modify),
  // upgraded once (the caller does it for a layer below version 4):
  // - Convert Mesh's hide and button change in SOLID/MODIFY follow it into
  //   SOLID/MODIFY/Mesh (a button there makes it the menu's split button,
  //   as the button the user gave it in Modify), and a command the user
  //   added after it in Modify goes after Wrap Body, the place it had;
  // - every change of SOLID/MODIFY/Mesh stays there and is copied to the
  //   MESH group that holds its command (a hide, a button change, the
  //   menu's order: of each group the commands it holds; a command the
  //   user added goes after the same command in its group, else at the end
  //   of MESH/MODIFY), once each;
  // - a mesh command pinned to the Solid tab without a group stays in
  //   Solid › Modify (pinned "id@MODIFY"; ToolbarPins would otherwise move
  //   it to its new home on MESH).
  // Done only while `defaults` has the MESH tab and Convert Mesh in Solid's
  // Mesh menu; the other changes, hidden groups, hidden tabs and the
  // submenus' button choices stay as they are. True when the layer changed.
  bool migrateMeshTab(const CommandLayout& defaults);

  // A layer saved before a version moved a command between two groups of a
  // tab (mitcad#7585: Motion Study from ASSEMBLE to INSPECT, on ASSEMBLY and
  // on SOLID), upgraded once (the caller does it for a layer below version
  // 5): what the user did with the command in `from` goes to `to`:
  // - hidden in `from`, it is hidden in `to` as well, unless the user had
  //   added it to `to` (their own move there);
  // - its button in `from` is its button in `to`, unless `defaults` gives it
  //   one there;
  // - its pin in `from` ("id@ASSEMBLE", or the id alone, which names its one
  //   place) is its pin in `to` ("id@INSPECT"), at the same place among the
  //   tab's pins; none where it has a button of its own there.
  // Changes that say nothing any more go: those the layer had of the command
  // in `to` while the group did not have it, an addition of it in either
  // group, its places in `from`'s orders. A command the user added after it
  // in `from` goes after `before`, the command it followed there. Every
  // other change stays. Done only while `defaults` has the command at `to`
  // (no submenu of it) and not at `from`. True when the layer changed.
  bool moveCommandToGroup(const CommandLayout& defaults, const QString& tab, const QString& id, const QString& from,
                          const QString& to, const QString& before);
  // A layer saved before a version gave a tab a new group (mitcad#7585:
  // ASSEMBLY's INSPECT), upgraded once: the user's order of the tab's other
  // groups is kept and the new group follows the group it follows in
  // `defaults`, wherever the user moved that one (the moves alone would put
  // it at the row's start when they moved the group before it to the end).
  // Nothing without a move of the tab's groups. True when the layer
  // changed.
  bool keepGroupOrder(const CommandLayout& defaults, const QString& tab, const QString& added);

  // `base` with the changes applied, in order; a change of a place the
  // layout does not have is skipped with a log line.
  CommandLayout applied(const CommandLayout& base) const;

  // A layer made for the File menu before mitcad#2628 (version 1) moved to
  // the File menu of `defaults` (the shipped one): the changes of the File
  // menu's places that named an entry of the old File menu which has left
  // it (Open from Project, the MitCad Cloud submenu, Check for Newer
  // Versions, …) are dropped, a hide of an entry the new File menu has in
  // another place (New Project, Web Viewer) follows it there, and what the
  // user added of their own stays (an addition to the gone MitCad Cloud
  // submenu goes to the File menu itself); changes of other places, the
  // pins and the hidden tabs are kept as they are. The new File menu's own
  // entries come with the default. Returns how many changes were dropped
  // or moved; the layer's version is kVersion after it.
  int migrateFileMenu(const CommandLayout& defaults);
};

// The application's layout, read once (mitcad#1951): the default file and
// the user's layer at the start, and again only when the layer changes
// (edited, imported with the settings, restored). Opening a menu, a
// group's menu, another tab or the command search uses what is held here
// and reads no file. Every window's toolbar and menu bar follow changed().
class CommandLayoutStore : public QObject {
  Q_OBJECT

public:
  // `defaultPath`: the default layout file (the resource unless a test
  // gives another); the user's layer from the settings.
  explicit CommandLayoutStore(const QString& defaultPath = QString(), QObject* parent = nullptr);

  // The application's (made at its first use, the start).
  static CommandLayoutStore& instance();
  // How many times a layout was read and validated since the program
  // started, by every store: the start's, then once per change.
  static int loadCount();

  const CommandLayout& defaults() const { return m_defaults; }
  // defaults().home(id), looked up in what load() worked out: a drawing asks
  // it of every command (MainWindow::leavesDrawing, mitcad#7101).
  LayoutPlace defaultHome(const QString& id) const { return m_defaultHomes.value(id); }
  // The default with the user's layer.
  const CommandLayout& layout() const { return m_layout; }
  const LayoutUserLayer& userLayer() const { return m_user; }
  // The notice in words when the user's layer could not be read and the
  // default is used (empty when it was read).
  QString notice() const { return m_notice; }

  // The commands left out of layout() for now, whatever the user's layer
  // says of them (mitcad#7161: Piping without a piping library for
  // subscribers at hand); a group or a submenu left without commands is not
  // shown.
  // defaults() and the layer keep them. changed() follows a change. The
  // unfinished features' commands and tabs are left out the same way for the
  // whole run (Unfinished.hpp, mitcad#7998).
  void setWithheld(const QStringList& ids);
  const QStringList& withheld() const { return m_withheld; }

  // A new layer, saved and applied; changed() follows.
  void setUserLayer(const LayoutUserLayer& layer);
  // The user's layer removed (Preferences › Restore Default Layout).
  void restoreDefault();
  // A tab's pinned commands (LayoutUserLayer::pins), saved at once; the
  // layout is not read again and changed() is not emitted (the toolbar
  // shows its pins itself). An empty list removes the tab's pins.
  QStringList pins(const QString& tab) const { return m_user.pins.value(tab); }
  QStringList pinTabs() const { return m_user.pins.keys(); }
  void setPins(const QString& tab, const QStringList& ids);

  // The layer read again from the settings (Import Settings); the
  // IfChanged one only when the settings hold another than was read or
  // saved last, or an earlier version's toolbar pins (false: nothing to
  // do).
  void reload();
  bool reloadIfChanged();

  // The settings' key of the user's layer, and the group an earlier
  // version kept the toolbar's pins in ("toolbarPins/<TAB>", moved into the
  // layer at the start: "Layout: moved N toolbar pins into the user
  // layer").
  static QString settingsKey();
  static QString oldPinsGroup();

signals:
  void changed();

private:
  void load();
  void apply();
  void save();
  // An earlier version's toolbar pins moved into m_user; true when there
  // were any (their keys are gone then).
  bool migratePins();

  QString m_defaultPath;
  CommandLayout m_defaults;
  QHash<QString, LayoutPlace> m_defaultHomes; // m_defaults' homes()
  LayoutUserLayer m_user;
  CommandLayout m_layout;
  QString m_notice;
  QStringList m_withheld;
  QString m_stored; // the user's layer as the settings had it, read or saved last
};

// The application's effective layout (CommandLayoutStore::instance()).
const CommandLayout& commandLayout();
// A command's home in the default layout: what kind of command it is (a
// BUILD command, a CONSTRUCT one) does not change when the user moves it.
LayoutPlace defaultHome(const QString& id);

} // namespace mitcad
