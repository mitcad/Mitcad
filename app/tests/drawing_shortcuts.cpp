// SPDX-License-Identifier: MIT
// An open drawing is a shortcut context of its own (mitcad#6800): the
// drawing's Dimension and the 3D view's Dimension may both have D, saved
// without a conflict, and each has it where it works, also with both actions
// enabled; a command that runs in both places (Undo) keeps clashing with
// either, and its message tells the drawing's command from another of the
// same name. A key saved for the 3D view before the drawing had a context
// stays the drawing's too. A shortcut of several keys of a command that
// would leave the drawing is not installed while one is open (mitcad#7189).
#include "UnitTests.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/ShortcutBindings.hpp"

#include <cstdio>

#include <QAction>
#include <QCoreApplication>
#include <QHash>
#include <QKeySequence>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_shortcuts.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandDef;
using mitcad::CommandRegistry;
using mitcad::ContextShortcuts;
using mitcad::DrawingShortcutContext;
using mitcad::ModelShortcutContext;
using mitcad::ShortcutConflict;
using mitcad::SketchShortcutContext;

using Keys = QList<QKeySequence>;

const QString kModel = QStringLiteral("make.dimension");
const QString kDrawing = QStringLiteral("drawing.dimension");
const QString kSketch = QStringLiteral("sketch.dimension");
const QString kUndo = QStringLiteral("edit.undo");
const QString kFillet = QStringLiteral("solid.fillet");

QKeySequence keys(const char* text) {
  return QKeySequence(QString::fromLatin1(text), QKeySequence::PortableText);
}

// The settings of the test's own, as the registry reads and writes the
// application's default ones.
struct OwnSettings {
  QTemporaryDir directory;
  QString organization = QCoreApplication::organizationName();
  QString application = QCoreApplication::applicationName();
  QSettings::Format format = QSettings::defaultFormat();
  OwnSettings() {
    QCoreApplication::setOrganizationName(QStringLiteral("MitcadDrawingKeysTest"));
    QCoreApplication::setApplicationName(QStringLiteral("MitcadDrawingKeysTest"));
    QSettings::setDefaultFormat(QSettings::IniFormat);
    QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
    clear();
  }
  ~OwnSettings() {
    QCoreApplication::setOrganizationName(organization);
    QCoreApplication::setApplicationName(application);
    QSettings::setDefaultFormat(format);
  }
  OwnSettings(const OwnSettings&) = delete;
  OwnSettings& operator=(const OwnSettings&) = delete;
  static void clear() {
    QSettings settings;
    settings.clear();
    settings.sync();
  }
};

CommandDef command(const QString& id, const char* name, CommandDef::Mode mode, const QKeySequence& key) {
  CommandDef def;
  def.id = id;
  def.name = QString::fromUtf8(name);
  def.kind = CommandDef::Kind::Action;
  def.mode = mode;
  def.shortcut = key;
  def.icon = QStringLiteral("dimension");
  if (id.startsWith(QStringLiteral("drawing.")) || id.startsWith(QStringLiteral("drafting."))) {
    def.inDrawing = CommandDef::InDrawing::Only;
  }
  return def;
}

// The commands of the report as the window registers them: Undo alone runs
// beside an open drawing.
void fill(CommandRegistry& registry) {
  registry.add(command(kSketch, "Sketch Dimension", CommandDef::Mode::Sketch, keys("D")));
  registry.add(command(kModel, "Dimension", CommandDef::Mode::Model, QKeySequence()));
  registry.add(command(kDrawing, "Dimension", CommandDef::Mode::Model, keys("D")));
  registry.add(command(kUndo, "Undo", CommandDef::Mode::Any, keys("Ctrl+Z")));
  registry.add(command(kFillet, "Fillet", CommandDef::Mode::Model, keys("F")));
  registry.noteDrawingCommands([](const CommandDef& def) { return def.id == kUndo; });
}

void contextTests() {
  OwnSettings own;
  CommandRegistry registry;
  fill(registry);
  CHECK(registry.shortcutContexts(kDrawing) == unsigned(DrawingShortcutContext));
  CHECK(registry.shortcutContexts(kModel) == unsigned(ModelShortcutContext));
  CHECK(registry.shortcutContexts(kSketch) == unsigned(SketchShortcutContext));
  CHECK(registry.shortcutContexts(kUndo) ==
        unsigned(ModelShortcutContext | SketchShortcutContext | DrawingShortcutContext));
  // The reserved keys stay reserved for a drawing's command.
  for (const mitcad::ShortcutBinding& reserved : mitcad::fixedShortcutBindings()) {
    CHECK((reserved.contexts & ModelShortcutContext) == 0 || (reserved.contexts & DrawingShortcutContext) != 0);
  }
  // Every context has a name and a phrase of its own.
  QStringList names;
  QStringList phrases;
  for (const unsigned context : mitcad::shortcutContextList(mitcad::EveryShortcutContext)) {
    names.append(mitcad::shortcutContextName(context));
    phrases.append(mitcad::shortcutContextPhrase(context));
  }
  CHECK(names.size() == 5 && names.removeDuplicates() == 0);
  CHECK(phrases.size() == 5 && phrases.removeDuplicates() == 0);
  CHECK(mitcad::shortcutContextName(DrawingShortcutContext) == QStringLiteral("Drawing"));
  CHECK(mitcad::shortcutContextPhrase(DrawingShortcutContext) == QStringLiteral("in a drawing"));
}

// D for the 3D view's Dimension beside the drawing's default D: saved, and
// each has it in its own place.
void sharedKeyTests() {
  OwnSettings own;
  CommandRegistry registry;
  fill(registry);
  QWidget owner;
  QStringList ran;
  registry.createActions(&owner, [&ran](const QString& id) { ran.append(id); });
  const QAction* model = registry.action(kModel);
  const QAction* drawing = registry.action(kDrawing);
  const QAction* fillet = registry.action(kFillet);
  CHECK(registry.defaultShortcutConflicts().isEmpty());
  QHash<QString, ContextShortcuts> proposal;
  proposal[kModel].insert(ModelShortcutContext, keys("D"));
  proposal[kFillet].insert(ModelShortcutContext, keys("D, F"));
  CHECK(registry.shortcutConflicts(proposal).isEmpty());
  registry.setShortcuts(proposal);
  CHECK(registry.shortcutWarnings().isEmpty());
  CHECK(registry.shortcut(kModel) == keys("D") && registry.shortcut(kDrawing) == keys("D"));

  // The 3D view: its Dimension has D and Fillet D, F. The drawing's action
  // carries its key too, disabled there by its command.
  CHECK(model->shortcuts() == Keys{keys("D")});
  CHECK(fillet->shortcuts() == Keys{keys("D, F")});
  // In a drawing the commands that would leave it are enabled as well: D is
  // the drawing's alone, and D, F, which it starts, is no one's.
  registry.setShortcutContext(DrawingShortcutContext);
  registry.setDrawingOpen(true);
  CHECK(drawing->isEnabled() && model->isEnabled());
  CHECK(drawing->shortcuts() == Keys{keys("D")});
  CHECK(model->shortcuts().isEmpty());
  CHECK(fillet->shortcuts().isEmpty());
  CHECK(registry.startsShortcut(keys("D"), DrawingShortcutContext));
  // A key only the model's commands have stays theirs, for the drawing to
  // keep from them.
  registry.setShortcut(kFillet, keys("F"));
  CHECK(fillet->shortcuts() == Keys{keys("F")});
  CHECK(!registry.startsShortcut(keys("F"), DrawingShortcutContext));
  // A sketch open on the sheet: its keys are the sketch's, and the model's
  // still not D.
  registry.setShortcutContext(SketchShortcutContext);
  CHECK(model->shortcuts().isEmpty());
  registry.setShortcutContext(DrawingShortcutContext);
  // The start of a sequence is the drawing's too.
  registry.setShortcut(kDrawing, keys("G, L"));
  registry.setShortcut(kModel, keys("G"));
  CHECK(registry.shortcutWarnings().isEmpty());
  CHECK(model->shortcuts().isEmpty());
  CHECK(registry.startsShortcut(keys("G"), DrawingShortcutContext));
  // Not while its command is off (a cut sheet has no Dimension).
  registry.action(kDrawing)->setEnabled(false);
  CHECK(!registry.startsShortcut(keys("G"), DrawingShortcutContext));
  // Back in the 3D view.
  registry.setShortcutContext(ModelShortcutContext);
  registry.setDrawingOpen(false);
  CHECK(model->shortcuts() == Keys{keys("G")});
  CHECK(ran.isEmpty());
}

// G, L of a command that would leave an open drawing is installed in the 3D
// view alone; the drawing's own sequences, those of a command that runs
// beside it and the single keys the drawing keeps are as they were
// (mitcad#7189).
void sequenceTests() {
  OwnSettings own;
  CommandRegistry registry;
  fill(registry);
  QWidget owner;
  registry.createActions(&owner, [](const QString&) {});
  const QAction* model = registry.action(kModel);
  const QAction* drawing = registry.action(kDrawing);
  const QAction* undo = registry.action(kUndo);
  const QAction* fillet = registry.action(kFillet);
  const auto open = [&registry](bool on) {
    registry.setShortcutContext(on ? DrawingShortcutContext : ModelShortcutContext);
    registry.setDrawingOpen(on);
  };
  // No key of the drawing starts as the model's G, L does.
  registry.setShortcut(kModel, keys("G, L"));
  CHECK(registry.shortcutWarnings().isEmpty());
  CHECK(model->shortcuts() == Keys{keys("G, L")});
  open(true);
  CHECK(model->isEnabled() && model->shortcuts().isEmpty());
  CHECK(fillet->shortcuts() == Keys{keys("F")});
  CHECK(drawing->shortcuts() == Keys{keys("D")});
  // Its key is still G, L, for Keyboard Shortcuts and the hints.
  CHECK(registry.shortcut(kModel) == keys("G, L"));
  // Three keys, given while the drawing is open.
  registry.setShortcut(kModel, keys("G, L, X"));
  CHECK(model->shortcuts().isEmpty());
  // Sequences with the same first key that work in the drawing.
  registry.setShortcut(kDrawing, keys("G, N"));
  registry.setShortcut(kUndo, keys("G, U"));
  CHECK(registry.shortcutWarnings().isEmpty());
  CHECK(drawing->shortcuts() == Keys{keys("G, N")});
  CHECK(undo->shortcuts() == Keys{keys("G, U")});
  CHECK(model->shortcuts().isEmpty());
  // A sketch open on the sheet leaves the model's out as well.
  registry.setShortcutContext(SketchShortcutContext);
  CHECK(model->shortcuts().isEmpty());
  CHECK(undo->shortcuts() == Keys{keys("G, U")});
  open(false);
  CHECK(model->shortcuts() == Keys{keys("G, L, X")});
  CHECK(undo->shortcuts() == Keys{keys("G, U")});
}

// A command that runs in both clashes with either, in words that tell the
// two Dimensions apart.
void clashTests() {
  OwnSettings own;
  CommandRegistry registry;
  fill(registry);
  QHash<QString, ContextShortcuts> proposal;
  proposal[kUndo].insert(DrawingShortcutContext, keys("D"));
  QList<ShortcutConflict> conflicts = registry.shortcutConflicts(proposal);
  CHECK(conflicts.size() == 1);
  CHECK(!conflicts.isEmpty() &&
        conflicts.front().description() ==
            QStringLiteral("D is used by both Dimension (Drawing) and Undo in a drawing. Change one of them."));
  proposal.clear();
  proposal[kUndo].insert(ModelShortcutContext, keys("D"));
  CHECK(registry.shortcutConflicts(proposal).isEmpty());
  proposal[kModel].insert(ModelShortcutContext, keys("D"));
  conflicts = registry.shortcutConflicts(proposal);
  CHECK(conflicts.size() == 1);
  CHECK(!conflicts.isEmpty() &&
        conflicts.front().description() ==
            QStringLiteral("D is used by both Dimension and Undo in the 3D view. Change one of them."));
}

void nameTests() {
  OwnSettings own;
  CommandRegistry registry;
  fill(registry);
  const auto add = [&registry](const char* id, const char* name, CommandDef::Mode mode) {
    registry.add(command(QString::fromLatin1(id), name, mode, QKeySequence()));
  };
  add("sketch.line", "Line", CommandDef::Mode::Sketch);
  add("drawing.line", "Line", CommandDef::Mode::Model);
  add("drafting.line", "Line", CommandDef::Mode::Model);
  add("drawing.balloon", "Balloon", CommandDef::Mode::Model);
  add("sketch.export_symbol", "Export as Symbol…", CommandDef::Mode::Sketch);
  add("drafting.export_symbol", "Export as Symbol…", CommandDef::Mode::Model);
  const auto name = [&registry](const char* id) {
    const CommandDef* def = registry.find(QString::fromLatin1(id));
    return def != nullptr ? registry.shortcutName(*def) : QString();
  };
  CHECK(name("make.dimension") == QStringLiteral("Dimension"));
  CHECK(name("drawing.dimension") == QStringLiteral("Dimension (Drawing)"));
  CHECK(name("sketch.line") == QStringLiteral("Line"));
  CHECK(name("drawing.line") == QStringLiteral("Line (Drawing)"));
  CHECK(name("drafting.line") == QStringLiteral("Line (Drafting)"));
  // No other Balloon: its name alone.
  CHECK(name("drawing.balloon") == QStringLiteral("Balloon"));
  CHECK(name("drafting.export_symbol") == QString::fromUtf8("Export as Symbol (Drafting)…"));
}

// The same names where a quick-access button or row stands without its
// toolbar group (QuickAccessGroup).
void shownNameTests() {
  OwnSettings own;
  CommandRegistry registry;
  fill(registry);
  QWidget owner;
  registry.createActions(&owner, [](const QString&) {});
  const auto shown = [&registry](const QString& id) { return registry.shownName(*registry.find(id)); };
  CHECK(shown(kModel) == QStringLiteral("Dimension"));
  CHECK(shown(kDrawing) == QStringLiteral("Dimension (Drawing)"));
  // An action that says what it does for now keeps its words.
  registry.action(kDrawing)->setText(QStringLiteral("Stop Dimension"));
  CHECK(shown(kDrawing) == QStringLiteral("Stop Dimension"));
}

// The keys saved before the drawing had a context, and those of one.
void settingsTests() {
  OwnSettings own;
  const QString model = QStringLiteral("shortcuts.model/") + kUndo;
  const QString drawing = QStringLiteral("shortcuts.drawing/") + kUndo;
  {
    // Undo's key of the 3D view was the drawing's; the drawing's own command
    // saved its key alone.
    QSettings settings;
    settings.setValue(model, QStringLiteral("F7"));
    settings.setValue(QStringLiteral("shortcuts/") + kDrawing, QStringLiteral("F8"));
    settings.sync();
  }
  CommandRegistry registry;
  fill(registry);
  registry.reloadShortcuts();
  CHECK(registry.shortcut(kUndo, ModelShortcutContext) == keys("F7"));
  CHECK(registry.shortcut(kUndo, DrawingShortcutContext) == keys("F7"));
  CHECK(registry.shortcut(kUndo, SketchShortcutContext) == keys("Ctrl+Z"));
  CHECK(registry.shortcut(kDrawing) == keys("F8"));
  // OK without a change keeps them.
  QHash<QString, ContextShortcuts> same;
  same.insert(kUndo, registry.shortcuts(kUndo));
  registry.setShortcuts(same);
  CHECK(QSettings().value(model).toString() == QStringLiteral("F7") && !QSettings().contains(drawing));
  // The default in the drawing alone is a key of its own beside the 3D
  // view's F7.
  registry.setShortcut(kUndo, DrawingShortcutContext, keys("Ctrl+Z"));
  CHECK(QSettings().value(drawing).toString() == QStringLiteral("Ctrl+Z"));
  CHECK(registry.shortcut(kUndo, DrawingShortcutContext) == keys("Ctrl+Z"));
  CHECK(registry.shortcut(kUndo, ModelShortcutContext) == keys("F7"));
  // One key everywhere again: nothing of a context is left.
  registry.setShortcut(kUndo, keys("Ctrl+Z"));
  CHECK(!QSettings().contains(model) && !QSettings().contains(drawing));
}

} // namespace

int drawingShortcutTests() {
  failures = 0;
  contextTests();
  sharedKeyTests();
  sequenceTests();
  clashTests();
  nameTests();
  shownNameTests();
  settingsTests();
  return failures;
}
MITCAD_UNIT_TEST(drawingShortcutTests);
