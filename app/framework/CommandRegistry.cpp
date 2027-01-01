// SPDX-License-Identifier: MIT
#include "CommandRegistry.hpp"

#include <algorithm>
#include <exception>
#include <memory>
#include <utility>

#include <QAction>
#include <QEvent>
#include <QJsonObject>
#include <QPointer>
#include <QSettings>
#include <QShortcutEvent>
#include <QStringList>
#include <QWidget>
#include <QtGlobal>
#include <QtLogging>

#include "../mcp/LogNames.hpp"
#include "CommandSearchRank.hpp"
#include "Icons.hpp"
#include "RibbonLabels.hpp"
#include "Unfinished.hpp"

namespace mitcad {
namespace {

const QString kShortcutGroup = QStringLiteral("shortcuts");
// A command hidden in the UI (CommandDef::hiddenInUi, mitcad#4451).
const char* const kHiddenInUiProperty = "mitcadHiddenInUi";

QString settingsKey(const QString& id) { return kShortcutGroup + QLatin1Char('/') + id; }

// A command's key in one context where its keys differ by context
// (mitcad#720); "shortcuts/<id>" stays the key of every context.
QString contextSettingsKey(const QString& id, unsigned context) {
  const QString group = context == SketchShortcutContext         ? QStringLiteral("shortcuts.sketch")
                        : context == CommandShortcutContext      ? QStringLiteral("shortcuts.commands")
                        : context == Sketch3dToolShortcutContext ? QStringLiteral("shortcuts.sketch3d_tools")
                        : context == DrawingShortcutContext      ? QStringLiteral("shortcuts.drawing")
                                                                 : QStringLiteral("shortcuts.model");
  return group + QLatin1Char('/') + id;
}

// A key in portable text: one combination, or a sequence of up to four
// ("E, X, C", mitcad#2095). Qt quotes a value with commas in an INI file;
// one written there by hand without the quotes reads as a list of its
// parts (shortcutTextFromList).
QString storedText(const QSettings& settings, const QString& key) {
  const QVariant value = settings.value(key);
  return value.typeId() == QMetaType::QStringList ? shortcutTextFromList(value.toStringList()) : value.toString();
}

// The keys in use: every key of the "shortcuts" groups.
ShortcutOverrides storedShortcuts(const QSettings& settings) {
  ShortcutOverrides keys;
  const QStringList all = settings.allKeys();
  for (const QString& key : all) {
    if (key.startsWith(kShortcutGroup + QLatin1Char('/')) || key.startsWith(kShortcutGroup + QLatin1Char('.'))) {
      keys.insert(key, storedText(settings, key));
    }
  }
  return keys;
}

// The command of a shortcut's settings key.
QString commandOfKey(const QString& key) { return key.section(QLatin1Char('/'), 1); }

// Whether one key is the other or its start: an enabled action with the one
// takes the presses of the other.
bool sameStart(const QKeySequence& a, const QKeySequence& b) {
  return a.matches(b) != QKeySequence::NoMatch || b.matches(a) != QKeySequence::NoMatch;
}

// A command that would leave an open drawing and has keys in the 3D view.
bool leavesDrawing(unsigned contexts) {
  return (contexts & ModelShortcutContext) != 0 && (contexts & DrawingShortcutContext) == 0;
}

// A command's name without its ellipsis: "Export as Symbol…" and "Export as
// Symbol" read as the same command.
QString plainName(QString name) {
  while (name.endsWith(QChar(0x2026)) || name.endsWith(QLatin1Char('.'))) {
    name.chop(1);
  }
  return name;
}

// For UI tests of a handle whose field is disabled or folded away
// (mitcad#3917), which no command has today:
// MITCAD_TEST_INPUT_STATE="<command id>:<input>=disabled|folded[;...]"
// disables that input's field (as InputDef::enabled saying no does) or
// starts a section of the panel at it that is folded at the start.
void applyTestInputStates(CommandDef& def) {
  static const QString wanted = qEnvironmentVariable("MITCAD_TEST_INPUT_STATE");
  if (wanted.isEmpty()) {
    return;
  }
  for (const QString& entry : wanted.split(QLatin1Char(';'), Qt::SkipEmptyParts)) {
    const qsizetype colon = entry.indexOf(QLatin1Char(':'));
    const qsizetype equals = entry.lastIndexOf(QLatin1Char('='));
    if (colon <= 0 || equals <= colon || entry.left(colon).trimmed() != def.id) {
      continue;
    }
    const QString key = entry.mid(colon + 1, equals - colon - 1).trimmed();
    const QString state = entry.mid(equals + 1).trimmed();
    for (InputDef& input : def.inputs) {
      if (input.id != key) {
        continue;
      }
      if (state == QLatin1String("disabled")) {
        input.enabled = [](const CommandState&) { return false; };
      } else if (state == QLatin1String("folded")) {
        input.heading = QStringLiteral("Test section");
        input.headingFolded = [](const CommandState&) { return true; };
      } else {
        continue;
      }
      qInfo().noquote() << QStringLiteral("Test input state: %1 %2 %3").arg(def.id, key, state);
    }
  }
}

} // namespace

// The changed keys that a key is looked up in: those in use, in the
// settings (one look each: reading them all for one command's key would be
// slow), or a set's (mitcad#7316). Made of either where one is passed.
class SavedShortcuts {
public:
  SavedShortcuts(const QSettings& settings) : m_settings(&settings) {}
  SavedShortcuts(const ShortcutOverrides& keys) : m_keys(&keys) {}
  bool contains(const QString& key) const {
    return m_settings != nullptr ? m_settings->contains(key) : m_keys->contains(key);
  }
  QKeySequence key(const QString& key) const {
    return QKeySequence(m_settings != nullptr ? storedText(*m_settings, key) : m_keys->value(key),
                        QKeySequence::PortableText);
  }

private:
  const QSettings* m_settings = nullptr;
  const ShortcutOverrides* m_keys = nullptr;
};

CommandRegistry::CommandRegistry(QObject* parent) : QObject(parent) {}

CommandRegistry::~CommandRegistry() = default;

void CommandRegistry::add(const CommandDef& def) {
  auto added = std::make_unique<CommandDef>(def);
  // The names users know its function by elsewhere (mitcad#1983).
  added->keywords = search::withOtherNames(added->id, added->keywords);
  applyTestInputStates(*added);
  m_commands.push_back(std::move(added));
}

const CommandDef* CommandRegistry::find(const QString& id) const {
  const QString current = m_aliases.value(id, id);
  for (const auto& def : m_commands) {
    if (def->id == current) {
      return def.get();
    }
  }
  return nullptr;
}

void CommandRegistry::alias(const QString& oldId, const QString& id) {
  if (oldId == id) {
    return;
  }
  m_aliases.insert(oldId, id);
  // A shortcut saved under the former id (a custom one only: the default
  // is the command's own) is the new command's, unless that has one; so
  // are its keys per context.
  QSettings settings;
  const auto move = [&settings](const QString& from, const QString& to) {
    if (settings.contains(from)) {
      if (!settings.contains(to)) {
        settings.setValue(to, settings.value(from));
      }
      settings.remove(from);
    }
  };
  move(settingsKey(oldId), settingsKey(id));
  for (const unsigned context : shortcutContextList(EveryShortcutContext)) {
    move(contextSettingsKey(oldId, context), contextSettingsKey(id, context));
  }
}

const CommandDef* CommandRegistry::editorOf(const QJsonObject& feature) const {
  const QString type = feature.value(QStringLiteral("type")).toString();
  // A command that made the feature first (CommandDef::editsMade,
  // mitcad#4533: a mount's hole opens Mount Component, not Hole).
  for (const auto& def : m_commands) {
    if (def->kind == CommandDef::Kind::Feature && !type.isEmpty() && def->load && def->editsMade &&
        def->editsMade(feature)) {
      return def.get();
    }
  }
  for (const auto& def : m_commands) {
    if (def->kind == CommandDef::Kind::Feature && !type.isEmpty() &&
        (def->featureType == type || def->editsAlso.contains(type)) && def->load &&
        (!def->canEdit || def->canEdit(feature))) {
      return def.get();
    }
  }
  return nullptr;
}

QString CommandRegistry::editRefusal(const QJsonObject& feature) const {
  const QString type = feature.value(QStringLiteral("type")).toString();
  for (const auto& def : m_commands) {
    if (def->kind == CommandDef::Kind::Feature && !type.isEmpty() &&
        (def->featureType == type || def->editsAlso.contains(type)) && def->load && def->editRefusal) {
      const QString why = def->editRefusal(feature);
      if (!why.isEmpty()) {
        return why;
      }
    }
  }
  return QString();
}

CommandRegistry::FeatureEditor
CommandRegistry::featureEditor(const QString& uid, const std::function<QJsonObject(const QJsonObject&)>& query) const {
  FeatureEditor found;
  found.name = uid;
  try {
    const QJsonObject feature =
        query({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}});
    found.name = feature.value(QStringLiteral("name")).toString(uid);
    QJsonObject def = feature.value(QStringLiteral("def")).toObject();
    if (def.value(QStringLiteral("type")).toString().isEmpty()) {
      found.failure = QStringLiteral("the answer has no definition");
      return found;
    }
    // With its uid, for a command that edits the features it made
    // (CommandDef::editsMade, mitcad#4533).
    def.insert(QStringLiteral("uid"), uid);
    // (Whether a command can edit it may ask the model too.)
    found.command = editorOf(def);
    if (found.command == nullptr) {
      found.refusal = editRefusal(def);
    }
  } catch (const std::exception& error) {
    found.command = nullptr;
    found.refusal.clear();
    found.failure = QString::fromUtf8(error.what());
    if (found.failure.isEmpty()) {
      found.failure = QStringLiteral("unknown error");
    }
  }
  return found;
}

void CommandRegistry::createActions(QWidget* owner, const std::function<void(const QString&)>& trigger) {
  createActions(owner, [trigger](const QString& id, CommandOrigin) { trigger(id); });
}

void CommandRegistry::triggerByKey(QAction* action) {
  if (action == nullptr) return;
  // The command may close the window, and this with it.
  const QPointer<CommandRegistry> self(this);
  m_keyAction = action;
  action->trigger();
  if (self) m_keyAction = nullptr; // not taken: the action was off
}

bool CommandRegistry::eventFilter(QObject* watched, QEvent* event) {
  if (event->type() == QEvent::Shortcut && !static_cast<QShortcutEvent*>(event)->isAmbiguous()) {
    if (auto* action = qobject_cast<QAction*>(watched)) {
      triggerByKey(action); // what QAction::event does, its origin known
      return true;
    }
  }
  return QObject::eventFilter(watched, event);
}

void CommandRegistry::createActions(QWidget* owner,
                                    const std::function<void(const QString&, CommandOrigin)>& trigger) {
  for (const auto& def : m_commands) {
    const QIcon icon = themeIcon(def->icon);
    if (icon.isNull()) {
      qWarning().noquote() << QStringLiteral("Command %1 has no icon '%2'").arg(def->id, def->icon);
    }
    auto* action = new QAction(icon, def->name, owner);
    action->setObjectName(QStringLiteral("command_") + def->id);
    const QString id = def->id;
    connect(action, &QAction::triggered, owner, [this, trigger, id, action] {
      // Taken at once: what the command itself triggers is not by the key.
      const bool byKey = std::exchange(m_keyAction, nullptr) == action;
      trigger(id, byKey ? CommandOrigin::Key : CommandOrigin::Other);
    });
    action->installEventFilter(this);
    // Shortcuts work wherever the keyboard is in the window.
    action->setShortcutContext(Qt::WindowShortcut);
    owner->addAction(action);
    m_actions.insert(id, action);
    // Hidden in the UI (mitcad#4451): offered nowhere, as an unavailable
    // command, but the action stays visible and so enabled (a hidden
    // QAction is disabled), so that its id still starts it.
    if (def->hiddenInUi) {
      action->setProperty(kHiddenInUiProperty, true);
    }
  }
  followShortcuts(ShortcutsFrom::Settings);
  refreshShortcuts();
}

void CommandRegistry::setOffered(const QString& id, bool on) {
  for (const auto& def : m_commands) {
    if (def->id != id) {
      continue;
    }
    def->withheld = !on;
    def->hiddenInUi = !on;
    if (QAction* made = action(id)) {
      made->setProperty(kHiddenInUiProperty, !on);
    }
  }
}

void CommandRegistry::withholdUnfinished() {
  for (const auto& def : m_commands) {
    if (!unfinished::commandHidden(def->id)) {
      continue;
    }
    def->withheld = true;
    def->hiddenInUi = true;
    def->shortcut = QKeySequence();
    def->alternates.clear();
    // By no key of the user's and by no id either: unlike Piping's, whose
    // command works while its group is not shown.
    def->enabled = [] { return false; };
  }
}

QKeySequence CommandRegistry::defaultShortcut(const QString& id) const {
  const CommandDef* def = find(id);
  return def != nullptr ? def->shortcut : QKeySequence();
}

unsigned CommandRegistry::contextsOf(const CommandDef& def) const {
  // Its own (mitcad#1661: a 3D sketch drawing tool's keys).
  if (def.shortcutContexts != 0) return def.shortcutContexts;
  // A drawing's own command (mitcad#6800): enabled only with one open.
  if (def.inDrawing == CommandDef::InDrawing::Only) {
    return DrawingShortcutContext | (def.duringCommands ? unsigned(CommandShortcutContext) : 0u);
  }
  unsigned contexts = def.mode == CommandDef::Mode::Sketch ? SketchShortcutContext : ModelShortcutContext;
  if (def.mode == CommandDef::Mode::Any) contexts = ModelShortcutContext | SketchShortcutContext;
  if (def.mode == CommandDef::Mode::Model && def.kind == CommandDef::Kind::Feature) {
    // Keep this in step with MainWindow::isAvailable(): Extrude/Revolve can
    // finish a sketch and start a feature, unlike model Move/Copy.
    const InputDef* input = def.primarySelection();
    if (input != nullptr && input->filter.testFlag(SelectKind::Profile)) contexts |= SketchShortcutContext;
  }
  if (def.duringCommands) contexts |= CommandShortcutContext;
  if (def.inDrawing == CommandDef::InDrawing::Works && def.mode != CommandDef::Mode::Sketch) {
    contexts |= DrawingShortcutContext;
  }
  return contexts;
}

void CommandRegistry::noteDrawingCommands(const std::function<bool(const CommandDef&)>& works) {
  for (const auto& def : m_commands) {
    if (def->inDrawing == CommandDef::InDrawing::Only || def->mode == CommandDef::Mode::Sketch) continue;
    def->inDrawing = works(*def) ? CommandDef::InDrawing::Works : CommandDef::InDrawing::Leaves;
  }
}

QString CommandRegistry::shortcutName(const CommandDef& def) const {
  if (def.inDrawing != CommandDef::InDrawing::Only) return def.name;
  const QString plain = plainName(def.name);
  const bool shared = std::any_of(m_commands.cbegin(), m_commands.cend(), [&def, &plain](const auto& other) {
    return other->id != def.id && plainName(other->name).compare(plain, Qt::CaseInsensitive) == 0;
  });
  if (!shared) return def.name;
  // The sheet's Line and the Drafting tab's work in the same drawing.
  const QString named =
      def.id.startsWith(QLatin1String("drafting.")) ? tr("%1 (Drafting)").arg(plain) : tr("%1 (Drawing)").arg(plain);
  // The ellipsis stays last: "Export as Symbol (Drafting)…".
  return named + def.name.mid(plain.size());
}

QString CommandRegistry::shownName(const CommandDef& def) const {
  const QAction* own = action(def.id);
  const QString text = own != nullptr ? own->text() : QString();
  return text.isEmpty() || text == def.name ? shortcutName(def) : text;
}

unsigned CommandRegistry::shortcutContexts(const QString& id) const {
  const CommandDef* def = find(id);
  return def != nullptr ? contextsOf(*def) : 0u;
}

unsigned CommandRegistry::activeContext(unsigned contexts) const {
  if ((contexts & m_context) != 0) return m_context;
  const QList<unsigned> list = shortcutContextList(contexts);
  return list.isEmpty() ? unsigned(ModelShortcutContext) : list.front();
}

void CommandRegistry::setShortcutContext(unsigned context) {
  if (context == m_context) return;
  m_context = context;
  const QSettings settings;
  for (const auto& def : m_commands) {
    // Only a command of several contexts (more than one bit) changes keys,
    // and one that runs in a sketch outside its contexts (inSketch).
    const unsigned contexts = contextsOf(*def);
    if ((contexts & (contexts - 1)) != 0 || def->inSketch) applyShortcut(*def, settings);
  }
  // Which key a command has in the drawing goes by the context too.
  if (m_drawingOpen) applyDrawingKeys(settings);
  emit shortcutContextChanged();
}

QString CommandRegistry::savedKeyName(const SavedShortcuts& saved, const CommandDef& def, unsigned context) const {
  const unsigned contexts = contextsOf(def);
  if ((contexts & context) != 0) {
    const QString own = contextSettingsKey(def.id, context);
    if (saved.contains(own)) return own;
    if (context == DrawingShortcutContext && (contexts & ModelShortcutContext) != 0) {
      const QString model = contextSettingsKey(def.id, ModelShortcutContext);
      if (saved.contains(model)) return model;
    }
  }
  const QString every = settingsKey(def.id);
  return saved.contains(every) ? every : QString();
}

QKeySequence CommandRegistry::savedShortcut(const SavedShortcuts& saved, const CommandDef& def,
                                            unsigned context) const {
  const QString name = savedKeyName(saved, def, context);
  if (!name.isEmpty()) return saved.key(name);
  return defaultKeyTaken(saved, def, context) ? QKeySequence() : def.shortcut;
}

bool CommandRegistry::defaultKeyTaken(const SavedShortcuts& saved, const CommandDef& def, unsigned context) const {
  if (!def.defaultKeyYields || def.shortcut.isEmpty()) return false;
  if (!savedKeyName(saved, def, context).isEmpty()) return false;
  for (const auto& other : m_commands) {
    if (other->id == def.id || (contextsOf(*other) & context) == 0) continue;
    // The other command's key there as savedShortcut reads it, when it
    // is one of its own (saved, not its default).
    const QString name = savedKeyName(saved, *other, context);
    if (name.isEmpty()) continue;
    const QKeySequence key = saved.key(name);
    if (key.isEmpty() || key == other->shortcut) continue;
    if (sameStart(key, def.shortcut)) return true;
  }
  return false;
}

QKeySequence CommandRegistry::shortcut(const QString& id, unsigned context) const {
  const CommandDef* def = find(id);
  if (def == nullptr) return QKeySequence();
  const QSettings settings;
  return savedShortcut(settings, *def, context);
}

QKeySequence CommandRegistry::shortcut(const QString& id) const {
  const CommandDef* def = find(id);
  return def != nullptr ? shortcut(id, activeContext(contextsOf(*def))) : QKeySequence();
}

ContextShortcuts CommandRegistry::shortcuts(const QString& id) const {
  ContextShortcuts keys;
  const CommandDef* def = find(id);
  if (def == nullptr) return keys;
  const QSettings settings;
  for (const unsigned context : shortcutContextList(contextsOf(*def))) {
    keys.insert(context, savedShortcut(settings, *def, context));
  }
  return keys;
}

ShortcutBinding CommandRegistry::binding(const CommandDef& def, unsigned contexts,
                                         const QKeySequence& primary) const {
  // The alternates only where they work (mitcad#4127: Recent Commands' R
  // outside sketches).
  const bool alternates = def.alternateContexts == 0 || (contexts & ~def.alternateContexts) == 0;
  return {def.id, def.name, contexts, primary, def.shortcut, alternates ? def.alternates : QList<QKeySequence>(),
          false};
}

QList<ShortcutBinding> CommandRegistry::bindings(const CommandDef& def, const ContextShortcuts& keys) const {
  QList<ShortcutBinding> list;
  for (auto it = keys.cbegin(); it != keys.cend(); ++it) {
    // A context with the alternates and one without them are apart.
    const auto withAlternates = [&def](unsigned contexts) {
      return def.alternateContexts == 0 || (contexts & ~def.alternateContexts) == 0;
    };
    const auto same = std::find_if(list.begin(), list.end(), [&it, &withAlternates](const ShortcutBinding& entry) {
      return entry.primary == it.value() && withAlternates(entry.contexts) == withAlternates(it.key());
    });
    if (same != list.end()) {
      same->contexts |= it.key();
    } else {
      list.append(binding(def, it.key(), it.value()));
    }
  }
  // The conflicts' messages name the drawing's Dimension apart from the 3D
  // view's (mitcad#6800).
  const QString name = shortcutName(def);
  for (ShortcutBinding& entry : list) entry.name = name;
  return list;
}

QList<QKeySequence> CommandRegistry::effectiveShortcuts(const QString& id,
                                                        const QKeySequence& primary) const {
  const CommandDef* def = find(id);
  return def != nullptr ? binding(*def, contextsOf(*def), primary).effectiveKeys() : QList<QKeySequence>();
}

QList<QKeySequence> CommandRegistry::effectiveKeys(const CommandDef& def, const QSettings& settings) const {
  // A hidden unfinished feature's keys, one the user gave it in a run with
  // --experimental too (mitcad#7998), work and are listed nowhere; the
  // settings keep them.
  if (m_disabledShortcuts.contains(def.id) || unfinished::commandHidden(def.id)) return {};
  const unsigned context = activeContext(contextsOf(def));
  ShortcutBinding keys = binding(def, context, savedShortcut(settings, def, context));
  // Its alternates switched off for now (CommandDef::alternatesActive).
  if (m_alternatesOff.contains(def.id)) keys.alternates.clear();
  return keys.effectiveKeys();
}

QList<QKeySequence> CommandRegistry::effectiveShortcuts(const QString& id) const {
  const CommandDef* def = find(id);
  if (def == nullptr) return {};
  const QSettings settings;
  return effectiveKeys(*def, settings);
}

const CommandDef* CommandRegistry::commandWithShortcut(
    const QKeySequence& key, unsigned contexts, const std::function<bool(const CommandDef&)>& accepts) const {
  const QSettings settings;
  for (const auto& def : m_commands) {
    if ((contextsOf(*def) & contexts) != 0 && accepts(*def) && effectiveKeys(*def, settings).contains(key)) {
      return def.get();
    }
  }
  return nullptr;
}

bool CommandRegistry::startsShortcut(const QKeySequence& key, unsigned contexts) const {
  const QSettings settings;
  return std::any_of(m_commands.cbegin(), m_commands.cend(), [&](const auto& def) {
    if ((contextsOf(*def) & contexts) == 0) return false;
    const QAction* action = m_actions.value(def->id);
    if (action == nullptr || !action->isEnabled()) return false;
    const QList<QKeySequence> keys = effectiveKeys(*def, settings);
    return std::any_of(keys.cbegin(), keys.cend(),
                       [&key](const QKeySequence& own) { return key.matches(own) != QKeySequence::NoMatch; });
  });
}

QString CommandRegistry::shortcutHint(const QString& id) const {
  const CommandDef* def = find(id);
  if (def == nullptr) return QString();
  const QList<QKeySequence> keys = effectiveShortcuts(id);
  return keys.isEmpty() ? def->name
                        : tr("%1 (%2)").arg(def->name, keys.front().toString(QKeySequence::NativeText));
}

QString CommandRegistry::shortcutAside(const QString& id) const {
  const QList<QKeySequence> keys = effectiveShortcuts(id);
  return keys.isEmpty() ? QString()
                        : QStringLiteral(" (%1)").arg(keys.front().toString(QKeySequence::NativeText));
}

QList<ShortcutConflict> CommandRegistry::shortcutConflicts(const QHash<QString, ContextShortcuts>& proposed) const {
  const QSettings settings;
  QList<ShortcutBinding> all = fixedShortcutBindings();
  for (const auto& def : m_commands) {
    if (unfinished::commandHidden(def->id)) continue; // no keys: effectiveKeys
    const ContextShortcuts wanted = proposed.value(def->id);
    ContextShortcuts keys;
    for (const unsigned context : shortcutContextList(contextsOf(*def))) {
      keys.insert(context, wanted.contains(context) ? wanted.value(context) : savedShortcut(settings, *def, context));
    }
    // A command's keys meet another's only in the contexts that have them.
    all.append(bindings(*def, keys));
  }
  return mitcad::shortcutConflicts(all);
}

QList<ShortcutConflict> CommandRegistry::disabledShortcutConflicts(const QKeySequence& typed, bool* longer) const {
  return mitcad::disabledShortcutConflicts(m_savedConflicts, m_disabledShortcuts, typed, m_context | m_overlay,
                                           longer);
}

QList<ShortcutConflict> CommandRegistry::defaultShortcutConflicts() const {
  QHash<QString, ContextShortcuts> defaults;
  for (const auto& def : m_commands) {
    ContextShortcuts& keys = defaults[def->id];
    for (const unsigned context : shortcutContextList(contextsOf(*def))) keys.insert(context, def->shortcut);
  }
  return shortcutConflicts(defaults);
}

void CommandRegistry::setShortcut(const QString& id, const QKeySequence& sequence) {
  const CommandDef* def = find(id);
  if (def == nullptr) return;
  ContextShortcuts keys;
  for (const unsigned context : shortcutContextList(contextsOf(*def))) keys.insert(context, sequence);
  QHash<QString, ContextShortcuts> proposal;
  proposal.insert(def->id, keys);
  setShortcuts(proposal);
}

void CommandRegistry::setShortcut(const QString& id, unsigned context, const QKeySequence& sequence) {
  ContextShortcuts keys;
  keys.insert(context, sequence);
  QHash<QString, ContextShortcuts> proposal;
  proposal.insert(id, keys);
  setShortcuts(proposal);
}

void CommandRegistry::setShortcuts(const QHash<QString, ContextShortcuts>& proposal) {
  ShortcutSets sets = shortcutSets();
  const ShortcutOverrides keys = changedShortcuts(sets.keys(sets.selected()), proposal);
  if (!sets.selected().isEmpty()) {
    sets.put(sets.selected(), keys);
  } else if (!keys.isEmpty()) {
    // MitCad Default stays as it is.
    const QString name = freeShortcutSetName(customShortcutSetName(), sets.names());
    sets.put(name, keys);
    sets.select(name);
  }
  setShortcutSets(std::move(sets));
}

ShortcutOverrides CommandRegistry::changedShortcuts(const ShortcutOverrides& keys,
                                                    const QHash<QString, ContextShortcuts>& proposal) const {
  // The keys as Keyboard Shortcuts shows them.
  const ShortcutOverrides shown = withLockedShortcuts(keys, storedShortcuts(QSettings()));
  // The contexts where a default key gives way now (defaultKeyTaken,
  // mitcad#3100): Keyboard Shortcuts shows no key there and gives none back,
  // which keeps the default (it comes back once the other key is changed),
  // not a key cleared by the user.
  QHash<QString, unsigned> yielded;
  for (const auto& def : m_commands) {
    for (const unsigned context : shortcutContextList(contextsOf(*def))) {
      if (defaultKeyTaken(shown, *def, context)) yielded[def->id] |= context;
    }
  }
  ShortcutOverrides next = keys;
  for (auto it = proposal.cbegin(); it != proposal.cend(); ++it) {
    const CommandDef* def = find(it.key());
    if (def == nullptr || shortcutLocked(def->id)) continue;
    ContextShortcuts own;
    for (const unsigned context : shortcutContextList(contextsOf(*def))) {
      QKeySequence key = it.value().contains(context) ? it.value().value(context)
                                                      : savedShortcut(shown, *def, context);
      if (key.isEmpty() && (yielded.value(def->id) & context) != 0) key = def->shortcut;
      own.insert(context, key);
    }
    next.remove(settingsKey(def->id));
    for (const unsigned context : shortcutContextList(EveryShortcutContext)) {
      next.remove(contextSettingsKey(def->id, context));
    }
    const QList<QKeySequence> values = own.values();
    const bool same = std::all_of(values.cbegin(), values.cend(),
                                  [&values](const QKeySequence& key) { return key == values.front(); });
    if (same) {
      // One key in every context: saved as before mitcad#720.
      const QKeySequence key = values.value(0);
      if (key != def->shortcut) next.insert(settingsKey(def->id), key.toString(QKeySequence::PortableText));
      continue;
    }
    for (auto key = own.cbegin(); key != own.cend(); ++key) {
      // A drawing without a key of its own has the 3D view's
      // (savedKeyName).
      const bool asModel = key.key() == DrawingShortcutContext && own.contains(ModelShortcutContext);
      if (key.value() != (asModel ? own.value(ModelShortcutContext) : def->shortcut)) {
        next.insert(contextSettingsKey(def->id, key.key()), key.value().toString(QKeySequence::PortableText));
      }
    }
  }
  return next;
}

bool CommandRegistry::shortcutLocked(const QString& id) const {
  if (!m_shortcutLocks) return false;
  if (m_shortcutLocks(settingsKey(id))) return true;
  const QList<unsigned> contexts = shortcutContextList(EveryShortcutContext);
  return std::any_of(contexts.cbegin(), contexts.cend(), [this, &id](unsigned context) {
    return m_shortcutLocks(contextSettingsKey(id, context));
  });
}

ShortcutOverrides CommandRegistry::withLockedShortcuts(const ShortcutOverrides& keys,
                                                       const ShortcutOverrides& active) const {
  if (!m_shortcutLocks) return keys;
  ShortcutOverrides next;
  for (auto it = keys.cbegin(); it != keys.cend(); ++it) {
    if (!shortcutLocked(commandOfKey(it.key()))) next.insert(it.key(), it.value());
  }
  for (auto it = active.cbegin(); it != active.cend(); ++it) {
    if (shortcutLocked(commandOfKey(it.key()))) next.insert(it.key(), it.value());
  }
  return next;
}

ShortcutSets CommandRegistry::savedShortcutSets(const QSettings& settings) const {
  ShortcutSets sets = ShortcutSets::load(settings);
  // As alias() moves the keys in use.
  sets.renameKeys([this](const QString& key) {
    const QString id = m_aliases.value(commandOfKey(key));
    return id.isEmpty() ? key : key.section(QLatin1Char('/'), 0, 0) + QLatin1Char('/') + id;
  });
  return sets;
}

bool CommandRegistry::followShortcuts(ShortcutSets& sets, const QSettings& settings, ShortcutsFrom from) const {
  return sets.follow(storedShortcuts(settings), from,
                     [this](const QString& key) { return shortcutLocked(commandOfKey(key)); });
}

void CommandRegistry::followShortcuts(ShortcutsFrom from) {
  QSettings settings;
  ShortcutSets sets = savedShortcutSets(settings);
  if (!followShortcuts(sets, settings, from)) return;
  sets.save(settings);
  qInfo().noquote() << QStringLiteral("Shortcut set in use: %1")
                           .arg(sets.selected().isEmpty() ? QStringLiteral("MitCad Default")
                                                          : logname::text(sets.selected()));
}

ShortcutSets CommandRegistry::shortcutSets() const {
  const QSettings settings;
  ShortcutSets sets = savedShortcutSets(settings);
  followShortcuts(sets, settings, ShortcutsFrom::Settings);
  return sets;
}

QHash<QString, ContextShortcuts> CommandRegistry::shortcutsOf(const ShortcutOverrides& keys) const {
  const ShortcutOverrides shown = withLockedShortcuts(keys, storedShortcuts(QSettings()));
  QHash<QString, ContextShortcuts> all;
  for (const auto& def : m_commands) {
    ContextShortcuts own;
    for (const unsigned context : shortcutContextList(contextsOf(*def))) {
      own.insert(context, savedShortcut(shown, *def, context));
    }
    if (!own.isEmpty()) all.insert(def->id, own);
  }
  return all;
}

void CommandRegistry::setShortcutSets(ShortcutSets sets) {
  {
    QSettings settings;
    const ShortcutOverrides before = storedShortcuts(settings);
    const ShortcutOverrides active = withLockedShortcuts(sets.keys(sets.selected()), before);
    for (auto it = before.cbegin(); it != before.cend(); ++it) {
      if (!active.contains(it.key())) settings.remove(it.key());
    }
    for (auto it = active.cbegin(); it != active.cend(); ++it) {
      if (!before.contains(it.key()) || before.value(it.key()) != it.value()) settings.setValue(it.key(), it.value());
    }
    sets.setActive(active);
    sets.save(settings);
  }
  refreshShortcuts();
}

void CommandRegistry::reloadShortcuts(ShortcutsFrom from) {
  const qsizetype saved = storedShortcuts(QSettings()).size();
  followShortcuts(from);
  refreshShortcuts();
  qInfo().noquote() << QStringLiteral("Shortcuts reloaded from the settings: %1 saved").arg(saved);
}

void CommandRegistry::refreshShortcuts() {
  const QList<ShortcutConflict> conflicts = shortcutConflicts();
  m_savedConflicts = conflicts;
  m_disabledShortcuts = conflictingShortcutIds(conflicts);
  m_shortcutWarnings.clear();
  for (const auto& conflict : conflicts) {
    m_shortcutWarnings.append(conflict.description());
  }
  const QSettings settings;
  updateOverlayKeys(settings); // before the keys are applied
  updateDrawingKeys(settings);
  for (const auto& def : m_commands) {
    // A command's keys that differ by context, in the log (the UI tests).
    const QList<unsigned> contexts = shortcutContextList(contextsOf(*def));
    if (contexts.size() > 1) {
      const QKeySequence first = savedShortcut(settings, *def, contexts.front());
      bool differ = false;
      QStringList parts;
      for (const unsigned context : contexts) {
        const QKeySequence key = savedShortcut(settings, *def, context);
        differ = differ || key != first;
        parts.append(QStringLiteral("%1 %2").arg(shortcutContextName(context),
                                                 key.isEmpty() ? QStringLiteral("(none)")
                                                               : key.toString(QKeySequence::PortableText)));
      }
      if (differ) {
        qInfo().noquote() << QStringLiteral("Shortcut keys of %1 by context: %2")
                                 .arg(def->id, parts.join(QStringLiteral(", ")));
      }
    }
    applyShortcut(*def, settings);
  }
  if (!m_shortcutWarnings.isEmpty()) {
    qWarning().noquote() << tr("Conflicting saved shortcuts are disabled; commands remain in menus. "
                               "Open Keyboard Shortcuts to repair them.")
                        << logname::text(m_shortcutWarnings.join(QLatin1Char('\n')));
  }
  emit shortcutsRefreshed();
}

void CommandRegistry::applyShortcut(const CommandDef& def, const QSettings& settings) {
  QAction* action = m_actions.value(def.id);
  if (action == nullptr) return;
  const QList<QKeySequence> keys = effectiveKeys(def, settings);
  // An active overlay context's keys are its commands' alone (mitcad#1661:
  // Up goes to Placement Along Normal, not Turn View Up, while a 3D
  // sketch's drawing tool is active); the others keep them otherwise.
  QList<QKeySequence> installed = keys;
  if (m_overlay != 0 && (contextsOf(def) & m_overlay) == 0) {
    installed.removeIf([this](const QKeySequence& key) { return m_overlayKeys.contains(key); });
  }
  // An open drawing's keys are its own commands' (mitcad#6800): a command
  // that would leave it installs none that meets one of them. Its other
  // single keys stay installed; the drawing keeps them from it
  // (DrawingWorkspace). A shortcut of several keys it could not keep: Qt asks
  // no widget for the keys after the first (mitcad#7189), so none is
  // installed.
  if (m_drawingOpen && leavesDrawing(contextsOf(def))) {
    installed.removeIf([this](const QKeySequence& key) {
      return key.count() > 1 || std::any_of(m_drawingKeys.cbegin(), m_drawingKeys.cend(),
                                            [&key](const QKeySequence& own) { return sameStart(own, key); });
    });
  }
  // A Model command that also runs in a sketch (inSketch: Edit Parameters,
  // mitcad#2951) is enabled there, unlike the other Model commands whose
  // actions carry their keys disabled: outside its contexts it installs
  // none, so a sketch command's same key stays the sketch command's alone.
  if (def.inSketch && m_context != DrawingShortcutContext && (contextsOf(def) & m_context) == 0) {
    installed.clear();
  }
  action->setShortcuts(installed);
  // The name before the description without its ellipsis ("Processes: …",
  // not "Processes…: …"), as the quick-access tooltips write it.
  QString name = def.name;
  while (!def.tooltip.isEmpty() && (name.endsWith(QChar(0x2026)) || name.endsWith(QLatin1Char('.')))) {
    name.chop(1);
  }
  QString tip = def.tooltip.isEmpty() ? def.name : QStringLiteral("%1: %2").arg(name, def.tooltip);
  if (!keys.isEmpty()) {
    tip += QStringLiteral(" (%1)").arg(keys.front().toString(QKeySequence::NativeText));
  } else if (m_disabledShortcuts.contains(def.id)) {
    tip += tr(" (conflicting shortcut disabled; change it in Keyboard Shortcuts)");
  }
  // (A disabled command's reason comes back with the next updateEnabled.)
  m_tips.insert(def.id, tip);
  action->setToolTip(tip);
}

void CommandRegistry::setShortcutOverlay(unsigned contexts) {
  if (contexts == m_overlay) return;
  m_overlay = contexts;
  const QSettings settings;
  updateOverlayKeys(settings);
  for (const auto& def : m_commands) applyShortcut(*def, settings);
  qDebug().noquote() << QStringLiteral("Shortcut overlay: %1")
                            .arg(contexts == 0 ? QStringLiteral("none") : shortcutContextName(contexts));
  emit shortcutContextChanged();
}

void CommandRegistry::updateOverlayKeys(const QSettings& settings) {
  m_overlayKeys.clear();
  if (m_overlay == 0) return;
  for (const auto& def : m_commands) {
    if ((contextsOf(*def) & m_overlay) != 0) m_overlayKeys.append(effectiveKeys(*def, settings));
  }
}

void CommandRegistry::setDrawingOpen(bool open) {
  if (open == m_drawingOpen) return;
  m_drawingOpen = open;
  applyDrawingKeys(QSettings());
}

void CommandRegistry::updateDrawingKeys(const QSettings& settings) {
  m_drawingKeys.clear();
  if (!m_drawingOpen) return;
  for (const auto& def : m_commands) {
    if ((contextsOf(*def) & DrawingShortcutContext) != 0) m_drawingKeys.append(effectiveKeys(*def, settings));
  }
}

void CommandRegistry::applyDrawingKeys(const QSettings& settings) {
  updateDrawingKeys(settings);
  for (const auto& def : m_commands) {
    if (leavesDrawing(contextsOf(*def))) applyShortcut(*def, settings);
  }
}

void CommandRegistry::rename(const QString& id, const QString& name, const QString& tooltip,
                             const QString& shortLabel) {
  QAction* action = m_actions.value(id);
  const auto found = std::find_if(m_commands.begin(), m_commands.end(),
                                  [&id](const std::unique_ptr<CommandDef>& def) { return def->id == id; });
  if (action == nullptr || found == m_commands.end() || (*found)->name == name) {
    return;
  }
  (*found)->name = name;
  (*found)->tooltip = tooltip;
  // Before the text, whose change draws the buttons again.
  action->setProperty(kRibbonActionShortLabel, shortLabel);
  action->setText(name);
  applyShortcut(**found, QSettings()); // the tooltip
}

void CommandRegistry::updateEnabled(const std::function<bool(const CommandDef&)>& available) {
  // Alternate keys that come and go with the window's state
  // (CommandDef::alternatesActive, mitcad#4127), before the reasons below
  // (applyShortcut writes the plain tooltip).
  std::vector<const CommandDef*> switched;
  for (const auto& def : m_commands) {
    if (!def->alternatesActive) continue;
    const bool off = !def->alternatesActive();
    if (off == m_alternatesOff.contains(def->id)) continue;
    if (off) m_alternatesOff.insert(def->id);
    else m_alternatesOff.remove(def->id);
    switched.push_back(def.get());
  }
  if (!switched.empty()) {
    const QSettings settings;
    for (const CommandDef* def : switched) applyShortcut(*def, settings);
  }
  for (const auto& def : m_commands) {
    if (m_actions.contains(def->id)) {
      updateEnabled(*def, available(*def));
    }
  }
}

void CommandRegistry::updateEnabled(const CommandDef& def, bool on) {
  QAction* action = m_actions.value(def.id);
  if (action == nullptr) {
    return;
  }
  action->setEnabled(on);
  if (!def.disabledReason) {
    return;
  }
  // Its own reason while its own condition holds it back (mitcad#2446);
  // the plain tooltip otherwise (the mode's reasons are said elsewhere).
  const auto tip = m_tips.constFind(def.id);
  if (tip == m_tips.cend()) {
    return;
  }
  QString reason;
  if (!on && def.enabled && !def.enabled()) {
    reason = def.disabledReason();
  }
  QString shown = tip.value();
  if (!reason.isEmpty()) {
    QString name = def.name;
    while (name.endsWith(QChar(0x2026)) || name.endsWith(QLatin1Char('.'))) {
      name.chop(1);
    }
    shown = QStringLiteral("%1: %2").arg(name, reason);
  }
  if (action->toolTip() != shown) {
    action->setToolTip(shown);
  }
}

namespace {
const char* const kUnavailableProperty = "mitcadUnavailable";
} // namespace

void setCommandUnavailable(QAction* action, bool unavailable) {
  if (action == nullptr) {
    return;
  }
  action->setProperty(kUnavailableProperty, unavailable);
  if (unavailable) {
    action->setVisible(false);
  }
}

bool commandUnavailable(const QAction* action) {
  return action != nullptr &&
         (action->property(kUnavailableProperty).toBool() || action->property(kHiddenInUiProperty).toBool());
}

} // namespace mitcad
