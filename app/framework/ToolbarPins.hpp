// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QList>
#include <QMap>
#include <QString>
#include <QStringList>

namespace mitcad {

class CommandLayoutStore;
class LayoutUserLayer;

// The commands the user pinned to the toolbar (mitcad#1001): per tab
// (SOLID, BUILD, SKETCH), in the order pinned or as dragged since. The
// Ribbon shows each as a button in its group, after the group's own
// buttons (mitcad#1084). A view over the command layout's user layer
// (mitcad#1951, LayoutUserLayer::pins, CommandLayoutStore::setPins), the
// one store of the user's layout; an earlier version's "toolbarPins/<TAB>"
// settings moved into it at the start. Every change is saved at once.
// Plain Qt Core.
//
// A pin belongs to one placement of its command (mitcad#2996, GitHub
// #1004): a command shown in several groups of a tab (Also Show in Group)
// is pinned, or not, in each of them. The layer keeps a pin as the
// command's id when the command has that one place on the tab ("solid.draft":
// in its home group, as earlier versions kept every pin), else as the id
// and the group ("solid.draft@CREATE", entry()).
class ToolbarPins {
public:
  // A command as the toolbar places it: its id, its home tab and group
  // ("solid.shell", "SOLID", "MODIFY") and every toolbar group that holds
  // it ("SOLID/MODIFY", also from a submenu; the home first; empty: the
  // home alone). An empty id: no such command.
  struct Command {
    QString id;
    QString tab;
    QString group;
    QStringList places;
  };
  // The command for an id read from the settings or pinned (the command's
  // own, or the one an alias names, CommandRegistry::find), with its place.
  using Resolve = std::function<Command(const QString& id)>;

  // The pins in the settings. An id `resolve` does not know is dropped
  // with a log line ("Toolbar pins: dropped solid.gone from SOLID: no such
  // command"), an alias becomes its command's id, a repeated pin is kept
  // once and a command kept under another tab than its own (one an
  // earlier version moved, mitcad#1049) goes to its own tab's pins, at
  // their end ("Toolbar pins: moved <id> from SOLID to MAKE"). A pin of a
  // group that no longer holds its command goes to the command's home
  // ("Toolbar pins: moved solid.draft from SOLID/CREATE to its home
  // group"). The layer is saved again without what was dropped or moved,
  // and each pin in the shortest form that keeps its group.
  // `resolve` is kept for the groups' pins (pins(tab, group), moveInGroup).
  // `store`: the application's (CommandLayoutStore::instance()) unless a
  // test gives its own.
  static ToolbarPins load(const Resolve& resolve, CommandLayoutStore* store = nullptr);

  // A pin of the command in the group as the layer keeps it when the
  // group must be named: "solid.draft@CREATE".
  static QString entry(const QString& id, const QString& group);

  // A tab's pinned commands, in order, each once (in whichever of its
  // groups it is pinned).
  QStringList pins(const QString& tab) const;
  // A group's pinned commands, in the tab's order: the buttons the Ribbon
  // adds after the group's own (mitcad#1084). None without a `resolve`.
  QStringList pins(const QString& tab, const QString& group) const;
  // Whether the command is pinned in any group of the tab, or in that
  // group.
  bool isPinned(const QString& tab, const QString& id) const;
  bool isPinned(const QString& tab, const QString& group, const QString& id) const;
  // The tabs that have pins.
  QStringList tabs() const { return m_pins.keys(); }

  // Each saves the tab's pins and is false when nothing changed: pin()
  // adds the command in the group (without one: its home group) at the
  // end, unpin() removes its pin from the group (without one: from every
  // group of the tab), move() puts its first pin at `index` of the tab's
  // pins (clamped to them), moveInGroup() its pin in the group (without
  // one: its home group) at `index` of the group's pins (clamped to
  // them), the other groups' pins where they were.
  bool pin(const QString& tab, const QString& id);
  bool pin(const QString& tab, const QString& group, const QString& id);
  bool unpin(const QString& tab, const QString& id);
  bool unpin(const QString& tab, const QString& group, const QString& id);
  bool move(const QString& tab, const QString& id, int index);
  bool moveInGroup(const QString& tab, const QString& id, int index);
  bool moveInGroup(const QString& tab, const QString& group, const QString& id, int index);

  // The command's pins carried into `layer`, the layer about to be set
  // after the command was shown in another group of the tab as well (Also
  // Show in Group: `keep`), moved there (Move to Group) or taken out of
  // `from` (Remove from This Group: `to` empty). The layer's pins of the
  // tab become these pins with every pin of the command written with its
  // group (the change may give the command another home), and with the
  // pin of `from`, when there is one, copied to `to` (`keep`), moved to
  // `to` or removed; nothing is saved here (the layer is). True when the
  // command was pinned in `from`. The next load() writes the pins short
  // again where that keeps their groups.
  bool carry(LayoutUserLayer* layer, const QString& tab, const QString& id, const QString& from, const QString& to,
             bool keep) const;

  // Reset This Group (mitcad#3291, GitHub #1006): the tab's pins carried
  // into `layer`, the layer about to be set with the group's changes
  // dropped (LayoutUserLayer::resetGroup), without the group's pins and
  // with every other pin written with its group (the reset may give a
  // command another home: a command moved out of the group is back in it,
  // and its pin in the group it went to stays there). Nothing is saved here
  // (the layer is); the next load() writes the pins short again where that
  // keeps their groups. Returns how many pins were taken out.
  int clearGroup(LayoutUserLayer* layer, const QString& tab, const QString& group) const;
  // Whether Reset This Group would change anything (mitcad#6257): a change
  // of the group in `layer` (LayoutUserLayer::groupChanged) or a pin in it.
  // The entry's enabled state in every menu that has it.
  bool groupResettable(const LayoutUserLayer& layer, const QString& tab, const QString& group) const;

private:
  // A pin: the command and the group it is pinned in (empty: the command
  // is on no tab, or the pins were made without a `resolve`).
  struct Pin {
    QString id;
    QString group;
  };

  // The command's home group when it is on the tab (empty otherwise).
  QString homeGroup(const QString& tab, const QString& id) const;
  // The tab's pins as the layer keeps them; `qualify`'s each with its
  // group.
  QStringList stored(const QString& tab, const QString& qualify = QString()) const;
  // A pin as the layer keeps it: the id alone when that names the same
  // group (the command's home on the tab, its one place there), else
  // entry(); `qualify` always entry().
  QString storedEntry(const QString& tab, const Pin& kept, bool qualify) const;
  int indexOf(const QString& tab, const QString& group, const QString& id) const;
  void save(const QString& tab) const;

  QMap<QString, QList<Pin>> m_pins;      // by tab; no empty lists
  Resolve m_resolve;                     // load()'s
  CommandLayoutStore* m_store = nullptr; // load()'s; none: nothing is saved
};

} // namespace mitcad
