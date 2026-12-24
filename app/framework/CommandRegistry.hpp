// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <memory>
#include <vector>

#include <QHash>
#include <QKeySequence>
#include <QObject>
#include <QSet>
#include <QString>

#include "Command.hpp"
#include "ShortcutBindings.hpp"

class QAction;
class QSettings;
class QWidget;

namespace mitcad {

// Every command of the application with its action: the toolbar, the menus,
// the command search and the context menu use the same actions, and their
// shortcuts can be changed (saved in the settings, group "shortcuts").
class CommandRegistry : public QObject {
  Q_OBJECT

public:
  explicit CommandRegistry(QObject* parent = nullptr);
  ~CommandRegistry() override;

  // Adds a command; its action is made by createActions().
  void add(const CommandDef& def);
  const std::vector<std::unique_ptr<CommandDef>>& commands() const { return m_commands; }
  // A command by its id, or by an id it replaced (alias()).
  const CommandDef* find(const QString& id) const;
  // `oldId` is a former id of the command `id` (mitcad#503: Move to a
  // Project became Save to Project): find() and action() accept it, and
  // a shortcut saved under it moves to `id` (kept when `id` has one of its
  // own).
  void alias(const QString& oldId, const QString& id);
  // The feature command that can edit a definition (the `feature` query's
  // def), or null.
  // (A command that made the feature first, CommandDef::editsMade; `def`
  // carries the feature's "uid" for it.)
  const CommandDef* editorOf(const QJsonObject& def) const;
  // Why the feature command of a definition's type cannot edit it, in words
  // (CommandDef::editRefusal, mitcad#1885); empty when none says.
  QString editRefusal(const QJsonObject& def) const;

  // Makes an action per command, with window-wide shortcuts on `owner`;
  // triggering one calls `trigger` with the command's id.
  void createActions(QWidget* owner, const std::function<void(const QString&)>& trigger);
  QAction* action(const QString& id) const { return m_actions.value(m_aliases.value(id, id)); }

  // The contexts a command's keys live in (ShortcutContext bits): Model,
  // Sketch or both by its mode, a profile feature's Sketch too, and During
  // commands for one that runs beside a panel. A command of several
  // contexts has a key in each (mitcad#720), the same one unless changed.
  unsigned shortcutContexts(const QString& id) const;
  // The context whose keys the actions carry (MainWindow: by its mode).
  // A command of several contexts that is not in it carries its first
  // context's key (its action is disabled there).
  unsigned shortcutContext() const { return m_context; }
  void setShortcutContext(unsigned context);
  // An overlay context active beside it (mitcad#1661:
  // Sketch3dToolShortcutContext while a 3D sketch's drawing tool is
  // active), 0 for none: the keys of its commands are theirs alone, the
  // other commands' actions drop the same keys meanwhile (Turn View Up's
  // Up). Logged "Shortcut overlay: 3D Sketch Tool" ("none") when it changes.
  void setShortcutOverlay(unsigned contexts);

  // A command's key in one context: saved for that context, else saved for
  // every context, else its default.
  QKeySequence shortcut(const QString& id, unsigned context) const;
  // Its key in the current context (or its first).
  QKeySequence shortcut(const QString& id) const;
  // Its key in each of its contexts.
  ContextShortcuts shortcuts(const QString& id) const;
  QKeySequence defaultShortcut(const QString& id) const;
  // The runtime bindings in the current context, including default-only
  // alternates. Conflicting legacy settings remain editable but are not
  // installed on actions.
  QList<QKeySequence> effectiveShortcuts(const QString& id) const;
  QList<QKeySequence> effectiveShortcuts(const QString& id, const QKeySequence& primary) const;
  // The first command with keys in `contexts` that `accepts` takes and that
  // has `key` now (effectiveShortcuts), or null. For a key as it is pressed:
  // the settings are opened once for all the commands, not once for each
  // (mitcad#6104).
  const CommandDef* commandWithShortcut(const QKeySequence& key, unsigned contexts,
                                        const std::function<bool(const CommandDef&)>& accepts) const;
  // `proposed`: keys by command and context; the others as saved.
  QList<ShortcutConflict> shortcutConflicts(const QHash<QString, ContextShortcuts>& proposed = {}) const;
  // Registered defaults, independent of any saved user overrides.
  QList<ShortcutConflict> defaultShortcutConflicts() const;
  const QStringList& shortcutWarnings() const { return m_shortcutWarnings; }
  // The saved conflicts that disable a command's key `typed` where it
  // would work now (the current context and overlay; mitcad#3804,
  // disabledShortcutConflicts); `longer`: a disabled key starts with it.
  QList<ShortcutConflict> disabledShortcutConflicts(const QKeySequence& typed, bool* longer = nullptr) const;
  QString shortcutHint(const QString& id) const;
  // Applies one complete proposal so swaps do not create intermediate
  // conflicts. A command's contexts left out keep their keys; one key in
  // all its contexts is saved as before ("shortcuts/<id>"), different keys
  // per context ("shortcuts.model/<id>", "shortcuts.sketch/<id>",
  // "shortcuts.commands/<id>").
  void setShortcuts(const QHash<QString, ContextShortcuts>& proposal);
  // Changes a shortcut in every context of the command and saves it; an
  // empty sequence removes it.
  void setShortcut(const QString& id, const QKeySequence& shortcut);
  // Changes a shortcut in one context.
  void setShortcut(const QString& id, unsigned context, const QKeySequence& shortcut);

  // The actions' keys as the settings have them now, after the settings
  // changed outside this registry (Preferences › Import Settings,
  // mitcad#1889); logs "Shortcuts reloaded from the settings: N saved".
  void reloadShortcuts();

  // Enables the actions of the commands `available` accepts. A command
  // with its own `disabledReason` that its own `enabled` turns off has the
  // reason as its action's tooltip meanwhile ("Flat Pattern View: the
  // design has no sheet-metal body", mitcad#2446): the ribbon's buttons and
  // the menus say why.
  void updateEnabled(const std::function<bool(const CommandDef&)>& available);
  // The same for one command: its action on or off, with its reason.
  void updateEnabled(const CommandDef& def, bool on);

signals:
  // setShortcutContext or setShortcutOverlay changed what the keys are
  // (a sketch entered or left, a command's panel opened or closed): a key
  // sequence started before is given up (ShortcutSequenceWait,
  // mitcad#2900).
  void shortcutContextChanged();

private:
  unsigned contextsOf(const CommandDef& def) const;
  // The context whose key a command of `contexts` carries now.
  unsigned activeContext(unsigned contexts) const;
  QKeySequence savedShortcut(const QSettings& settings, const CommandDef& def, unsigned context) const;
  // A command whose default key gives way (CommandDef::defaultKeyYields,
  // mitcad#3100), without a key of its own saved for `context`, while
  // another command has a key of its own saved there that is the default
  // or starts it or that it starts: no key there for now.
  bool defaultKeyTaken(const QSettings& settings, const CommandDef& def, unsigned context) const;
  // `contexts`' binding: with the command's alternates when they work in
  // each of `contexts` (CommandDef::alternateContexts, mitcad#4127).
  ShortcutBinding binding(const CommandDef& def, unsigned contexts, const QKeySequence& primary) const;
  // One binding per distinct key and alternates, with the contexts that
  // have them.
  QList<ShortcutBinding> bindings(const CommandDef& def, const ContextShortcuts& keys) const;
  QList<QKeySequence> effectiveKeys(const CommandDef& def, const QSettings& settings) const;
  void refreshShortcuts();
  void applyShortcut(const CommandDef& def, const QSettings& settings);
  // The keys of the active overlay context's commands (m_overlayKeys).
  void updateOverlayKeys(const QSettings& settings);

  std::vector<std::unique_ptr<CommandDef>> m_commands;
  QHash<QString, QAction*> m_actions;
  QHash<QString, QString> m_aliases; // former id -> id
  QSet<QString> m_disabledShortcuts;
  QList<ShortcutConflict> m_savedConflicts; // the saved keys' conflicts (refreshShortcuts)
  // Each action's tooltip as applyShortcut wrote it (its name, description
  // and key), which updateEnabled puts back when a reason goes.
  QHash<QString, QString> m_tips;
  QStringList m_shortcutWarnings;
  unsigned m_context = ModelShortcutContext;
  unsigned m_overlay = 0;              // mitcad#1661
  QList<QKeySequence> m_overlayKeys; // its commands' keys
  // The commands whose alternatesActive said no at the last updateEnabled
  // (mitcad#4127): their alternate keys are not installed.
  QSet<QString> m_alternatesOff;
};

// A command that is not there at all for this run (mitcad#2988: MitCad
// Cloud's while it is not available, cloud/CloudConsent.hpp): its action
// is hidden, the ribbon makes no button of it, its group's menu no row and
// the command search does not list it. Set once, before the ribbon and the
// menus are made. `commandUnavailable` also holds for a command hidden in
// the UI (CommandDef::hiddenInUi, mitcad#4451), whose action stays
// visible and enabled so that its id still starts it.
void setCommandUnavailable(QAction* action, bool unavailable);
bool commandUnavailable(const QAction* action);

} // namespace mitcad
