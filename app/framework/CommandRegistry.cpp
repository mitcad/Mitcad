// SPDX-License-Identifier: MIT
#include "CommandRegistry.hpp"

#include <algorithm>
#include <utility>

#include <QAction>
#include <QJsonObject>
#include <QSettings>
#include <QStringList>
#include <QWidget>
#include <QtGlobal>
#include <QtLogging>

#include "CommandSearchRank.hpp"
#include "Icons.hpp"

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
                                                                 : QStringLiteral("shortcuts.model");
  return group + QLatin1Char('/') + id;
}

// A key in portable text: one combination, or a sequence of up to four
// ("E, X, C", mitcad#2095). Qt quotes a value with commas in an INI file;
// one written there by hand without the quotes reads as a list of its
// parts (shortcutTextFromList).
QKeySequence storedKey(const QSettings& settings, const QString& key) {
  const QVariant value = settings.value(key);
  const QString text =
      value.typeId() == QMetaType::QStringList ? shortcutTextFromList(value.toStringList()) : value.toString();
  return QKeySequence(text, QKeySequence::PortableText);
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

void CommandRegistry::createActions(QWidget* owner,
                                    const std::function<void(const QString&)>& trigger) {
  for (const auto& def : m_commands) {
    const QIcon icon = themeIcon(def->icon);
    if (icon.isNull()) {
      qWarning().noquote() << QStringLiteral("Command %1 has no icon '%2'").arg(def->id, def->icon);
    }
    auto* action = new QAction(icon, def->name, owner);
    action->setObjectName(QStringLiteral("command_") + def->id);
    const QString id = def->id;
    connect(action, &QAction::triggered, owner, [trigger, id] { trigger(id); });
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
  refreshShortcuts();
}

QKeySequence CommandRegistry::defaultShortcut(const QString& id) const {
  const CommandDef* def = find(id);
  return def != nullptr ? def->shortcut : QKeySequence();
}

unsigned CommandRegistry::contextsOf(const CommandDef& def) const {
  // Its own (mitcad#1661: a 3D sketch drawing tool's keys).
  if (def.shortcutContexts != 0) return def.shortcutContexts;
  unsigned contexts = def.mode == CommandDef::Mode::Sketch ? SketchShortcutContext : ModelShortcutContext;
  if (def.mode == CommandDef::Mode::Any) contexts = ModelShortcutContext | SketchShortcutContext;
  if (def.mode == CommandDef::Mode::Model && def.kind == CommandDef::Kind::Feature) {
    // Keep this in step with MainWindow::isAvailable(): Extrude/Revolve can
    // finish a sketch and start a feature, unlike model Move/Copy.
    const InputDef* input = def.primarySelection();
    if (input != nullptr && input->filter.testFlag(SelectKind::Profile)) contexts |= SketchShortcutContext;
  }
  if (def.duringCommands) contexts |= CommandShortcutContext;
  return contexts;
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
  emit shortcutContextChanged();
}

QKeySequence CommandRegistry::savedShortcut(const QSettings& settings, const CommandDef& def,
                                            unsigned context) const {
  const QString own = contextSettingsKey(def.id, context);
  if ((contextsOf(def) & context) != 0 && settings.contains(own)) return storedKey(settings, own);
  if (settings.contains(settingsKey(def.id))) return storedKey(settings, settingsKey(def.id));
  return defaultKeyTaken(settings, def, context) ? QKeySequence() : def.shortcut;
}

bool CommandRegistry::defaultKeyTaken(const QSettings& settings, const CommandDef& def, unsigned context) const {
  if (!def.defaultKeyYields || def.shortcut.isEmpty()) return false;
  if (settings.contains(contextSettingsKey(def.id, context)) || settings.contains(settingsKey(def.id))) return false;
  for (const auto& other : m_commands) {
    if (other->id == def.id || (contextsOf(*other) & context) == 0) continue;
    // The other command's key there as savedShortcut reads it, when it
    // is one of its own (saved, not its default).
    const QString own = contextSettingsKey(other->id, context);
    const QString every = settingsKey(other->id);
    if (!settings.contains(own) && !settings.contains(every)) continue;
    const QKeySequence key = storedKey(settings, settings.contains(own) ? own : every);
    if (key.isEmpty() || key == other->shortcut) continue;
    if (key.matches(def.shortcut) != QKeySequence::NoMatch || def.shortcut.matches(key) != QKeySequence::NoMatch) {
      return true;
    }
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
  return list;
}

QList<QKeySequence> CommandRegistry::effectiveShortcuts(const QString& id,
                                                        const QKeySequence& primary) const {
  const CommandDef* def = find(id);
  return def != nullptr ? binding(*def, contextsOf(*def), primary).effectiveKeys() : QList<QKeySequence>();
}

QList<QKeySequence> CommandRegistry::effectiveKeys(const CommandDef& def, const QSettings& settings) const {
  if (m_disabledShortcuts.contains(def.id)) return {};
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

QString CommandRegistry::shortcutHint(const QString& id) const {
  const CommandDef* def = find(id);
  if (def == nullptr) return QString();
  const QList<QKeySequence> keys = effectiveShortcuts(id);
  return keys.isEmpty() ? def->name
                        : tr("%1 (%2)").arg(def->name, keys.front().toString(QKeySequence::NativeText));
}

QList<ShortcutConflict> CommandRegistry::shortcutConflicts(const QHash<QString, ContextShortcuts>& proposed) const {
  const QSettings settings;
  QList<ShortcutBinding> all = fixedShortcutBindings();
  for (const auto& def : m_commands) {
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
  QSettings settings;
  // The contexts where a default key gives way now (defaultKeyTaken,
  // mitcad#3100), read before anything is saved: Keyboard Shortcuts shows
  // no key there and gives none back, which keeps the default (it comes
  // back once the other key is changed), not a key cleared by the user.
  QHash<QString, unsigned> yielded;
  for (const auto& def : m_commands) {
    for (const unsigned context : shortcutContextList(contextsOf(*def))) {
      if (defaultKeyTaken(settings, *def, context)) yielded[def->id] |= context;
    }
  }
  for (auto it = proposal.cbegin(); it != proposal.cend(); ++it) {
    const CommandDef* def = find(it.key());
    if (def == nullptr) continue;
    ContextShortcuts keys;
    for (const unsigned context : shortcutContextList(contextsOf(*def))) {
      QKeySequence key = it.value().contains(context) ? it.value().value(context)
                                                      : savedShortcut(settings, *def, context);
      if (key.isEmpty() && (yielded.value(def->id) & context) != 0) key = def->shortcut;
      keys.insert(context, key);
    }
    for (const unsigned context : shortcutContextList(EveryShortcutContext)) {
      settings.remove(contextSettingsKey(def->id, context));
    }
    const QList<QKeySequence> values = keys.values();
    const bool same = std::all_of(values.cbegin(), values.cend(),
                                  [&values](const QKeySequence& key) { return key == values.front(); });
    if (same) {
      // One key in every context: saved as before mitcad#720.
      const QKeySequence key = values.value(0);
      if (key == def->shortcut) settings.remove(settingsKey(def->id));
      else settings.setValue(settingsKey(def->id), key.toString(QKeySequence::PortableText));
    } else {
      settings.remove(settingsKey(def->id));
      for (auto key = keys.cbegin(); key != keys.cend(); ++key) {
        if (key.value() != def->shortcut) {
          settings.setValue(contextSettingsKey(def->id, key.key()), key.value().toString(QKeySequence::PortableText));
        }
      }
    }
  }
  refreshShortcuts();
}

void CommandRegistry::reloadShortcuts() {
  int saved = 0;
  {
    const QSettings settings;
    for (const QString& key : settings.allKeys()) {
      if (key.startsWith(kShortcutGroup + QLatin1Char('/')) || key.startsWith(kShortcutGroup + QLatin1Char('.'))) {
        ++saved;
      }
    }
  }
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
                        << m_shortcutWarnings.join(QLatin1Char('\n'));
  }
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
  // A Model command that also runs in a sketch (inSketch: Edit Parameters,
  // mitcad#2951) is enabled there, unlike the other Model commands whose
  // actions carry their keys disabled: outside its contexts it installs
  // none, so a sketch command's same key stays the sketch command's alone.
  if (def.inSketch && (contextsOf(def) & m_context) == 0) {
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
