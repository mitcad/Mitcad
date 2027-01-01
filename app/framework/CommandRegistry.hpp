// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <memory>
#include <utility>
#include <vector>

#include <QHash>
#include <QKeySequence>
#include <QObject>
#include <QSet>
#include <QString>

#include "Command.hpp"
#include "ShortcutBindings.hpp"
#include "ShortcutSets.hpp"

class QAction;
class QSettings;
class QWidget;

namespace mitcad {

class SavedShortcuts;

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
  // Offers a command in the UI or withholds it (CommandDef::withheld,
  // mitcad#7161); the toolbar and the menus follow the layout's setWithheld.
  void setOffered(const QString& id, bool on);
  // Withholds the unfinished features' commands (Unfinished.hpp,
  // mitcad#7998), after they are added and before createActions(): offered
  // nowhere, without a key, and never available, by their ids either.
  void withholdUnfinished();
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
  // The editor of a feature in the design, its definition read with `query`
  // (a `feature` query of the model, which throws when it is refused).
  struct FeatureEditor {
    // The command whose panel edits it; null when none does, or `failure`.
    const CommandDef* command = nullptr;
    QString name;    // the feature's
    QString refusal; // editRefusal, where no command edits it
    // Why the definition could not be read, in the words of the error, for
    // the log; empty when it was read. A feature that could not be read is
    // not one without a panel.
    QString failure;
  };
  FeatureEditor featureEditor(const QString& uid, const std::function<QJsonObject(const QJsonObject&)>& query) const;

  // Makes an action per command, with window-wide shortcuts on `owner`;
  // triggering one calls `trigger` with the command's id.
  void createActions(QWidget* owner, const std::function<void(const QString&)>& trigger);
  // The same with what triggered it (mitcad#7828): Key for its shortcut, from
  // Qt's shortcut map or by triggerByKey(), else Other.
  void createActions(QWidget* owner, const std::function<void(const QString&, CommandOrigin)>& trigger);
  // Triggers an action as its key press does, for a shortcut that Qt's
  // shortcut map does not run (ShortcutSequenceWait).
  void triggerByKey(QAction* action);
  QAction* action(const QString& id) const { return m_actions.value(m_aliases.value(id, id)); }

  // The contexts a command's keys live in (ShortcutContext bits): Model,
  // Sketch or both by its mode, a profile feature's Sketch too, During
  // commands for one that runs beside a panel, and Drawing for one that runs
  // in an open drawing (CommandDef::inDrawing, mitcad#6800). A command of
  // several contexts has a key in each (mitcad#720), the same one unless
  // changed.
  unsigned shortcutContexts(const QString& id) const;
  // Marks the commands that run beside an open drawing (`works`) as
  // InDrawing::Works, unless they are the drawing's own or a sketch's. Once,
  // after every command is added.
  void noteDrawingCommands(const std::function<bool(const CommandDef&)>& works);
  // A command's name in Keyboard Shortcuts and its messages, and wherever
  // commands are named without their place on the toolbar: a drawing's
  // command with the name of another command says where it is, "Dimension
  // (Drawing)", "Line (Drafting)" (mitcad#6800); any other its name.
  QString shortcutName(const CommandDef& def) const;
  // The same for a button or a row that follows the command's action: its
  // text where that says what the command does for now, else shortcutName().
  QString shownName(const CommandDef& def) const;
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
  unsigned shortcutOverlay() const { return m_overlay; }
  // While a drawing is open (mitcad#6800), the commands that would leave it
  // do not install the keys that are, start or go on from a key of the
  // commands that run in it: D is the drawing's Dimension there and the 3D
  // view's Dimension elsewhere, also when both are enabled. Nor do they
  // install any shortcut of several keys, which would leave the drawing: the
  // drawing can keep only single keys from them (mitcad#7189).
  void setDrawingOpen(bool open);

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
  // Whether `key` is or starts a key of an enabled command with keys in
  // `contexts`: G of G, L too.
  bool startsShortcut(const QKeySequence& key, unsigned contexts) const;
  // `proposed`: keys by command and context; the others as saved.
  QList<ShortcutConflict> shortcutConflicts(const QHash<QString, ContextShortcuts>& proposed = {}) const;
  // Registered defaults, independent of any saved user overrides.
  QList<ShortcutConflict> defaultShortcutConflicts() const;
  const QStringList& shortcutWarnings() const { return m_shortcutWarnings; }
  // The saved conflicts that disable a command's key `typed` where it
  // would work now (the current context and overlay; mitcad#3804,
  // disabledShortcutConflicts); `longer`: a disabled key starts with it.
  QList<ShortcutConflict> disabledShortcutConflicts(const QKeySequence& typed, bool* longer = nullptr) const;
  // A command's name with its present key, "Extrude (E)"; its name alone when
  // it has none (texts with it: CommandKeyTexts.hpp).
  QString shortcutHint(const QString& id) const;
  // The key alone, to stand after words about the command: " (X)", with the
  // space before it; empty when it has none.
  QString shortcutAside(const QString& id) const;
  // Applies one complete proposal so swaps do not create intermediate
  // conflicts. A command's contexts left out keep their keys; one key in
  // all its contexts is saved as before ("shortcuts/<id>"), different keys
  // per context ("shortcuts.model/<id>", "shortcuts.sketch/<id>",
  // "shortcuts.commands/<id>", "shortcuts.drawing/<id>"). The change is one
  // of the set in use; with MitCad Default in use it makes a set.
  void setShortcuts(const QHash<QString, ContextShortcuts>& proposal);
  // Changes a shortcut in every context of the command and saves it; an
  // empty sequence removes it.
  void setShortcut(const QString& id, const QKeySequence& shortcut);
  // Changes a shortcut in one context.
  void setShortcut(const QString& id, unsigned context, const QKeySequence& shortcut);

  // The actions' keys as the settings have them now, after the settings
  // changed outside this registry (Preferences › Import Settings,
  // mitcad#1889); logs "Shortcuts reloaded from the settings: N saved". Keys
  // of no set are a new set from now on (ShortcutSets::follow, mitcad#7316).
  void reloadShortcuts(ShortcutsFrom from = ShortcutsFrom::Settings);

  // The named sets of shortcuts and the one in use (mitcad#7316), with the
  // keys the settings have now.
  ShortcutSets shortcutSets() const;
  // Each command's keys in its contexts with a set's `keys`, those the
  // organization locks as they are now.
  QHash<QString, ContextShortcuts> shortcutsOf(const ShortcutOverrides& keys) const;
  // A set's keys with a proposal's in them, as setShortcuts saves one; a
  // locked command's stay.
  ShortcutOverrides changedShortcuts(const ShortcutOverrides& keys,
                                     const QHash<QString, ContextShortcuts>& proposal) const;
  // Saves the sets, and the keys of the one in use as the keys that work
  // from now on, but for the organization's.
  void setShortcutSets(ShortcutSets sets);
  // The settings an organization's profile locks (SettingLocks.hpp), asked
  // each time.
  void setShortcutLocks(std::function<bool(const QString& key)> locked) { m_shortcutLocks = std::move(locked); }
  // Whether the profile locks one of a command's keys, which no set then
  // changes.
  bool shortcutLocked(const QString& id) const;

  // Enables the actions of the commands `available` accepts. A command
  // with its own `disabledReason` that its own `enabled` turns off has the
  // reason as its action's tooltip meanwhile ("Flat Pattern View: the
  // design has no sheet-metal body", mitcad#2446): the ribbon's buttons and
  // the menus say why.
  void updateEnabled(const std::function<bool(const CommandDef&)>& available);
  // The same for one command: its action on or off, with its reason.
  void updateEnabled(const CommandDef& def, bool on);

  // Another name and tooltip for a command whose action does something else
  // for now (mitcad#6725: Show Mesh is Hide Mesh while the mesh is shown), in
  // its action, its buttons and rows and the command search. `shortLabel` is
  // its button's label under the icon.
  void rename(const QString& id, const QString& name, const QString& tooltip, const QString& shortLabel);

signals:
  // setShortcutContext or setShortcutOverlay changed what the keys are
  // (a sketch entered or left, a command's panel opened or closed): a key
  // sequence started before is given up (ShortcutSequenceWait,
  // mitcad#2900).
  void shortcutContextChanged();
  // The keys were read from the settings again: saved here
  // (setShortcutSets), or changed elsewhere (reloadShortcuts; Keyboard
  // Shortcuts while it is open, mitcad#7828).
  void shortcutsRefreshed();

protected:
  // An action's shortcut from Qt's shortcut map (triggerByKey).
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  unsigned contextsOf(const CommandDef& def) const;
  // The context whose key a command of `contexts` carries now.
  unsigned activeContext(unsigned contexts) const;
  // The functions with `saved` take the settings (QSettings) or a set's
  // keys (ShortcutOverrides).
  QKeySequence savedShortcut(const SavedShortcuts& saved, const CommandDef& def, unsigned context) const;
  // The setting that has a command's key in `context`: that context's own,
  // else every context's; empty when it has its default. In a drawing the 3D
  // view's own comes between, which was the drawing's key too before the
  // drawing had a context (mitcad#6800).
  QString savedKeyName(const SavedShortcuts& saved, const CommandDef& def, unsigned context) const;
  // A command whose default key gives way (CommandDef::defaultKeyYields,
  // mitcad#3100), without a key of its own saved for `context`, while
  // another command has a key of its own saved there that is the default
  // or starts it or that it starts: no key there for now.
  bool defaultKeyTaken(const SavedShortcuts& saved, const CommandDef& def, unsigned context) const;
  // `contexts`' binding: with the command's alternates when they work in
  // each of `contexts` (CommandDef::alternateContexts, mitcad#4127).
  ShortcutBinding binding(const CommandDef& def, unsigned contexts, const QKeySequence& primary) const;
  // One binding per distinct key and alternates, with the contexts that
  // have them.
  QList<ShortcutBinding> bindings(const CommandDef& def, const ContextShortcuts& keys) const;
  QList<QKeySequence> effectiveKeys(const CommandDef& def, const QSettings& settings) const;
  // `keys` with the locked commands' as `active` has them.
  ShortcutOverrides withLockedShortcuts(const ShortcutOverrides& keys, const ShortcutOverrides& active) const;
  // The sets as saved, a former id's keys under the command's own.
  ShortcutSets savedShortcutSets(const QSettings& settings) const;
  // Takes the settings' keys into `sets` (ShortcutSets::follow).
  bool followShortcuts(ShortcutSets& sets, const QSettings& settings, ShortcutsFrom from) const;
  // The same, saved.
  void followShortcuts(ShortcutsFrom from);
  void refreshShortcuts();
  void applyShortcut(const CommandDef& def, const QSettings& settings);
  // The keys of the active overlay context's commands (m_overlayKeys).
  void updateOverlayKeys(const QSettings& settings);
  // The keys of the commands that run in the open drawing (m_drawingKeys).
  void updateDrawingKeys(const QSettings& settings);
  // Those and the keys of the commands that would leave it.
  void applyDrawingKeys(const QSettings& settings);

  std::vector<std::unique_ptr<CommandDef>> m_commands;
  QHash<QString, QAction*> m_actions;
  const QAction* m_keyAction = nullptr; // the one its key triggers now (triggerByKey)
  QHash<QString, QString> m_aliases; // former id -> id
  QSet<QString> m_disabledShortcuts;
  QList<ShortcutConflict> m_savedConflicts; // the saved keys' conflicts (refreshShortcuts)
  // Each action's tooltip as applyShortcut wrote it (its name, description
  // and key), which updateEnabled puts back when a reason goes.
  QHash<QString, QString> m_tips;
  QStringList m_shortcutWarnings;
  std::function<bool(const QString& key)> m_shortcutLocks;
  unsigned m_context = ModelShortcutContext;
  unsigned m_overlay = 0;              // mitcad#1661
  QList<QKeySequence> m_overlayKeys; // its commands' keys
  bool m_drawingOpen = false;          // mitcad#6800
  QList<QKeySequence> m_drawingKeys; // the keys of the commands that run in it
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
