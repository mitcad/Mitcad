// SPDX-License-Identifier: MIT
// View › Full Screen's F11 (mitcad#3100, GitHub mitcad/Mitcad#937) gives way
// to a key the user bound (CommandDef::defaultKeyYields): with F11 saved as
// another command's own key, that command keeps it, Full Screen has no key,
// nothing clashes and no warning is given; Keyboard Shortcuts' OK (every
// command's keys as the dialog shows them) does not save Full Screen's key
// as cleared, and once the other key is changed, F11 is Full Screen's
// again. A key sequence that starts with F11 takes it as well; a key the
// user gave Full Screen itself is kept; a default that does not give way
// still wins over a saved key as before.
#include "UnitTests.hpp"
#include "framework/CommandRegistry.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QHash>
#include <QKeySequence>
#include <QList>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "full_screen_key.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const QString kFull = QStringLiteral("view.full_screen");
const QString kPanel = QStringLiteral("view.toolbar_panel");
const QString kFit = QStringLiteral("view.fit");

mitcad::CommandDef action(const QString& id, const QKeySequence& key, bool yields) {
  mitcad::CommandDef def;
  def.id = id;
  def.name = id;
  def.kind = mitcad::CommandDef::Kind::Action;
  def.mode = mitcad::CommandDef::Mode::Any;
  def.duringCommands = true;
  def.shortcut = key;
  def.defaultKeyYields = yields;
  return def;
}

// The registry of the window's three view commands: Full Screen (F11,
// giving way), Toolbar Panel (Ctrl+F1) and Fit (F6), with the settings as
// they are now.
void fill(mitcad::CommandRegistry& registry) {
  registry.add(action(kFull, QKeySequence(Qt::Key_F11), true));
  registry.add(action(kPanel, QKeySequence(Qt::CTRL | Qt::Key_F1), false));
  registry.add(action(kFit, QKeySequence(Qt::Key_F6), false));
  registry.reloadShortcuts();
}

void save(const QString& key, const QString& value) {
  QSettings settings;
  settings.setValue(key, value);
  settings.sync();
}

void clearSettings() {
  QSettings settings;
  settings.clear();
  settings.sync();
}

// Keyboard Shortcuts' OK without a change: every command's keys as it
// shows them (ShortcutDialog::showSet, accept).
void acceptDialogUnchanged(mitcad::CommandRegistry& registry) {
  QHash<QString, mitcad::ContextShortcuts> keys;
  for (const auto& def : registry.commands()) {
    keys.insert(def->id, registry.shortcuts(def->id));
  }
  CHECK(registry.shortcutConflicts(keys).isEmpty());
  registry.setShortcuts(keys);
}

void tests() {
  const QKeySequence f11(Qt::Key_F11);
  // A fresh profile: F11 is Full Screen's.
  clearSettings();
  {
    mitcad::CommandRegistry registry;
    fill(registry);
    CHECK(registry.shortcutWarnings().isEmpty());
    CHECK(registry.shortcut(kFull) == f11);
    CHECK(registry.effectiveShortcuts(kFull) == QList<QKeySequence>{f11});
    CHECK(registry.defaultShortcutConflicts().isEmpty());
  }
  // F11 bound to Toolbar Panel by the user before Full Screen came: it
  // stays Toolbar Panel's, Full Screen has no key, nothing is disabled.
  clearSettings();
  save(QStringLiteral("shortcuts/") + kPanel, QStringLiteral("F11"));
  {
    mitcad::CommandRegistry registry;
    fill(registry);
    CHECK(registry.shortcutWarnings().isEmpty());
    CHECK(registry.shortcutConflicts().isEmpty());
    CHECK(registry.effectiveShortcuts(kPanel) == QList<QKeySequence>{f11});
    CHECK(registry.shortcut(kFull).isEmpty());
    CHECK(registry.effectiveShortcuts(kFull).isEmpty());
    CHECK(registry.defaultShortcut(kFull) == f11);
    // Keyboard Shortcuts' OK keeps Full Screen at its default, not cleared.
    acceptDialogUnchanged(registry);
    CHECK(!QSettings().contains(QStringLiteral("shortcuts/") + kFull));
    CHECK(registry.effectiveShortcuts(kPanel) == QList<QKeySequence>{f11});
    CHECK(registry.effectiveShortcuts(kFull).isEmpty());
    // The user's key changed: F11 is Full Screen's again.
    registry.setShortcut(kPanel, QKeySequence(Qt::CTRL | Qt::Key_F2));
    CHECK(registry.shortcutWarnings().isEmpty());
    CHECK(registry.effectiveShortcuts(kFull) == QList<QKeySequence>{f11});
    CHECK(!QSettings().contains(QStringLiteral("shortcuts/") + kFull));
  }
  // The user's key in one context only (the 3D view's): Full Screen gives
  // way there and keeps F11 in the other contexts.
  clearSettings();
  save(QStringLiteral("shortcuts.model/") + kFit, QStringLiteral("F11"));
  {
    mitcad::CommandRegistry registry;
    fill(registry);
    CHECK(registry.shortcutWarnings().isEmpty());
    CHECK(registry.shortcutConflicts().isEmpty());
    CHECK(registry.shortcut(kFull, mitcad::ModelShortcutContext).isEmpty());
    CHECK(registry.shortcut(kFull, mitcad::SketchShortcutContext) == f11);
    CHECK(registry.shortcut(kFit, mitcad::ModelShortcutContext) == f11);
  }
  // A sequence that starts with F11 takes it as well.
  clearSettings();
  save(QStringLiteral("shortcuts/") + kFit, QStringLiteral("F11, X"));
  {
    mitcad::CommandRegistry registry;
    fill(registry);
    CHECK(registry.shortcutWarnings().isEmpty());
    CHECK(registry.effectiveShortcuts(kFull).isEmpty());
    CHECK(registry.effectiveShortcuts(kFit) ==
          QList<QKeySequence>{QKeySequence(QStringLiteral("F11, X"), QKeySequence::PortableText)});
  }
  // A key saved for Full Screen itself is its own, as any command's.
  clearSettings();
  save(QStringLiteral("shortcuts/") + kFull, QStringLiteral("Shift+F11"));
  save(QStringLiteral("shortcuts/") + kPanel, QStringLiteral("F11"));
  {
    mitcad::CommandRegistry registry;
    fill(registry);
    CHECK(registry.shortcutWarnings().isEmpty());
    CHECK(registry.effectiveShortcuts(kFull) == QList<QKeySequence>{QKeySequence(Qt::SHIFT | Qt::Key_F11)});
    CHECK(registry.effectiveShortcuts(kPanel) == QList<QKeySequence>{f11});
  }
  // A command's saved key equal to its own default is no key of the user's:
  // Full Screen keeps F11 beside Fit's default F6.
  clearSettings();
  save(QStringLiteral("shortcuts/") + kFit, QStringLiteral("F6"));
  {
    mitcad::CommandRegistry registry;
    fill(registry);
    CHECK(registry.effectiveShortcuts(kFull) == QList<QKeySequence>{f11});
  }
  // A default that does not give way still wins over a saved key, as
  // before (conflictingShortcutIds): Fit's F6 against the user's F6 for
  // Toolbar Panel disables Toolbar Panel's.
  clearSettings();
  save(QStringLiteral("shortcuts/") + kPanel, QStringLiteral("F6"));
  {
    mitcad::CommandRegistry registry;
    fill(registry);
    CHECK(registry.shortcutWarnings().size() == 1);
    CHECK(registry.effectiveShortcuts(kPanel).isEmpty());
    CHECK(registry.effectiveShortcuts(kFit) == QList<QKeySequence>{QKeySequence(Qt::Key_F6)});
    CHECK(registry.effectiveShortcuts(kFull) == QList<QKeySequence>{f11});
  }
  clearSettings();
}

} // namespace

int fullScreenKeyTests() {
  failures = 0;
  // The settings of the test's own: the registry reads and writes the
  // application's default ones.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadFullScreenKeyTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadFullScreenKeyTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  tests();
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(fullScreenKeyTests);
