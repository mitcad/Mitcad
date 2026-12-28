// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QList>
#include <QMap>
#include <QString>
#include <QStringList>

class QSettings;

namespace mitcad {

// The keys a user changed, by their settings key ("shortcuts/<command>",
// "shortcuts.sketch/<command>"), in portable text; an empty text is a key
// the user cleared. A command that is not in it has its default key, or none
// while that gives way (CommandDef::defaultKeyYields).
using ShortcutOverrides = QMap<QString, QString>;

// A named set of keyboard shortcuts of the user's.
struct ShortcutSet {
  QString name;
  ShortcutOverrides keys;
  // Made by settings sync and not changed here since: the profile's next
  // keys go into it, not into one more set.
  bool synced = false;
};

// Where keys that this MitCad did not save come from.
enum class ShortcutsFrom {
  Settings, // the settings as they are: from before the sets, or edited
  Import,   // Preferences › Import Settings
  Sync,     // settings sync
};

// The named sets of Keyboard Shortcuts (mitcad#7316, GitHub
// mitcad/Mitcad#2006, app/command-notes/shortcut-sets.md) and the one in
// use. They are this computer's own: one setting, `shortcutSets/state`,
// which neither a settings file nor settings sync carries. The keys in use
// stay in the "shortcuts" group, which both carry as before. Plain Qt Core.
class ShortcutSets {
public:
  static ShortcutSets load(const QSettings& settings);
  void save(QSettings& settings) const;

  const QList<ShortcutSet>& all() const { return m_sets; }
  QStringList names() const;
  // The name of the set in use; empty for MitCad Default.
  const QString& selected() const { return m_selected; }
  // A set's keys; none for MitCad Default (an empty name).
  ShortcutOverrides keys(const QString& name) const;

  // Adds the set, or replaces the keys of the one with that name.
  void put(const QString& name, const ShortcutOverrides& keys);
  // Uses the set; empty, or a name no set has: MitCad Default.
  void select(const QString& name);
  // The keys in use, as the "shortcuts" group has them now.
  void setActive(const ShortcutOverrides& active);
  // Settings keys renamed (a command's former id).
  void renameKeys(const std::function<QString(const QString& key)>& renamed);

  // Takes the keys in use, `active`, when this MitCad did not save them:
  // MitCad Default for none, a set that has just these keys, else a new set
  // with them; no other set changes. A key `locked` names is the
  // organization's and no change of the user's set. True when anything here
  // changed.
  bool follow(const ShortcutOverrides& active, ShortcutsFrom from,
              const std::function<bool(const QString& key)>& locked);

private:
  QList<ShortcutSet> m_sets;
  QString m_selected;
  // The keys in use as this MitCad last saw them; not known before the
  // first start with the sets.
  ShortcutOverrides m_active;
  bool m_activeKnown = false;
};

// The name of the built-in set, in the interface's language.
QString builtInShortcutSetName();
// The name a set gets when the user gave it none: "Custom".
QString customShortcutSetName();

// Why a new set cannot have a name.
enum class ShortcutSetNameProblem { None, Blank, Taken };
// `taken`: the names of the other sets. Upper and lower case, and spaces,
// make no difference; the built-in set's name is always taken.
ShortcutSetNameProblem shortcutSetNameProblem(const QString& name, const QStringList& taken);
// The name as a set gets it.
QString shortcutSetNameOf(const QString& typed);
// `wanted`, or with a number after it when it is taken: "Custom 2".
QString freeShortcutSetName(const QString& wanted, const QStringList& taken);

} // namespace mitcad
