// SPDX-License-Identifier: MIT
// Disabled shortcuts found and said (mitcad#3804, GitHub mitcad/Mitcad#1282),
// on the reported case: A saved for Origins (every context) while A is the
// sketch's default key of Hide/Show Constraints and Dimensions. The two
// meet in a sketch only; the saved key gives way (conflictingShortcutIds),
// so Origins has no key anywhere. disabledShortcutConflicts finds that
// conflict for A where Origins' key would work (the 3D view too), not for
// another key, and a disabled key's start (G of G, L) as such; the words
// name both commands and the context; Keyboard Shortcuts shows them in the
// sketch's context. The registry: the warning, the key disabled, and once
// Hide/Show Constraints and Dimensions' sketch key is cleared, no warning
// and A Origins' again. Keys in contexts that do not meet stay valid. The
// key watcher, from synthetic key events as the application delivers them:
// A in the view tells, once per press however many widgets Qt gives it
// to; a text field, another window and a held key tell nothing; G, L
// tells after its second key, G then X drops G; a shortcut that runs gives
// the keys so far up. With a Russian layout (mitcad#5001) the Cyrillic
// letters at G's and L's places tell G, L.
#include "UnitTests.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/DisabledShortcutNotice.hpp"
#include "framework/KeyPosition.hpp"
#include "framework/ShortcutBindings.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QEvent>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLineEdit>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "disabled_shortcut_notice.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::ShortcutBinding;
using mitcad::ShortcutConflict;

QKeySequence keys(const char* text) { return QKeySequence(QString::fromLatin1(text), QKeySequence::PortableText); }

const QString kOrigins = QStringLiteral("view.show_origins");
const QString kAnnotations = QStringLiteral("sketch.toggle_annotations");
const QString kWords = QStringLiteral("A is used by both Hide/Show Constraints and Dimensions and Origins in a sketch. "
                                      "Change one of them.");

// Hide/Show Constraints and Dimensions: A by default, in sketches; Origins:
// A saved by the user, in the 3D view, sketches and command panels.
ShortcutBinding annotations() {
  return {kAnnotations, QStringLiteral("Hide/Show Constraints and Dimensions"), mitcad::SketchShortcutContext,
          keys("A"), keys("A"), {}, false};
}

ShortcutBinding origins(unsigned contexts = mitcad::AllShortcutContexts, const char* key = "A") {
  return {kOrigins, QStringLiteral("Origins"), contexts, keys(key), QKeySequence(), {}, false};
}

void bindingTests() {
  const QList<ShortcutConflict> conflicts = mitcad::shortcutConflicts({annotations(), origins()});
  CHECK(conflicts.size() == 1);
  if (conflicts.isEmpty()) return;
  CHECK(conflicts.front().contexts == mitcad::SketchShortcutContext);
  CHECK(conflicts.front().description() == kWords);
  // The default wins: only the saved key is disabled.
  const QSet<QString> disabled = mitcad::conflictingShortcutIds(conflicts);
  CHECK(disabled == QSet<QString>{kOrigins});
  // A where Origins' key would work: in a sketch, and in the 3D view too,
  // where nothing else takes A.
  for (const unsigned active : {unsigned(mitcad::ModelShortcutContext), unsigned(mitcad::SketchShortcutContext),
                                unsigned(mitcad::CommandShortcutContext)}) {
    bool longer = true;
    const QList<ShortcutConflict> found =
        mitcad::disabledShortcutConflicts(conflicts, disabled, keys("A"), active, &longer);
    CHECK(found.size() == 1);
    CHECK(!longer);
  }
  // Not where Origins has no key, not for another key, nothing without a
  // key.
  CHECK(mitcad::disabledShortcutConflicts(conflicts, disabled, keys("A"), mitcad::Sketch3dToolShortcutContext, nullptr)
            .isEmpty());
  CHECK(mitcad::disabledShortcutConflicts(conflicts, disabled, keys("B"), mitcad::ModelShortcutContext, nullptr)
            .isEmpty());
  CHECK(mitcad::disabledShortcutConflicts(conflicts, disabled, QKeySequence(), mitcad::ModelShortcutContext, nullptr)
            .isEmpty());
  // A command that is not disabled says nothing about its own key.
  CHECK(mitcad::disabledShortcutConflicts(conflicts, {}, keys("A"), mitcad::SketchShortcutContext, nullptr).isEmpty());
  // Keyboard Shortcuts shows them where they meet: the sketch.
  CHECK(mitcad::shortcutConflictContext(conflicts, mitcad::ModelShortcutContext) == mitcad::SketchShortcutContext);
  CHECK(mitcad::disabledShortcutMessage(keys("A"), conflicts + conflicts) ==
        QStringLiteral("The shortcut A is disabled because it conflicts: ") + kWords);

  // A disabled sequence's start waits for its next key.
  const ShortcutBinding line{QStringLiteral("x.line"), QStringLiteral("Line"), mitcad::ModelShortcutContext,
                             keys("G, L"), QKeySequence(), {}, false};
  const ShortcutBinding guide{QStringLiteral("x.guide"), QStringLiteral("Guide"), mitcad::ModelShortcutContext,
                              keys("G, L"), QKeySequence(), {}, false};
  const QList<ShortcutConflict> pair = mitcad::shortcutConflicts({line, guide});
  const QSet<QString> both = mitcad::conflictingShortcutIds(pair);
  CHECK(both.size() == 2);
  bool longer = false;
  CHECK(mitcad::disabledShortcutConflicts(pair, both, keys("G"), mitcad::ModelShortcutContext, &longer).isEmpty());
  CHECK(longer);
  CHECK(mitcad::disabledShortcutConflicts(pair, both, keys("G, L"), mitcad::ModelShortcutContext, &longer).size() == 1);
  CHECK(!longer);
  // Where they meet in several contexts: the window's context when it is
  // one of them, else all of them.
  const ShortcutBinding fit{QStringLiteral("x.fit"), QStringLiteral("Fit"), mitcad::AllShortcutContexts, keys("F"),
                            QKeySequence(), {}, false};
  const ShortcutBinding flip{QStringLiteral("x.flip"), QStringLiteral("Flip"), mitcad::AllShortcutContexts, keys("F"),
                             QKeySequence(), {}, false};
  const QList<ShortcutConflict> everywhere = mitcad::shortcutConflicts({fit, flip});
  CHECK(mitcad::shortcutConflictContext(everywhere, mitcad::SketchShortcutContext) == mitcad::SketchShortcutContext);
  CHECK(mitcad::shortcutConflictContext(everywhere, mitcad::Sketch3dToolShortcutContext) ==
        mitcad::EveryShortcutContext);

  // Unchanged: the same key in contexts that do not meet is no conflict.
  CHECK(mitcad::shortcutConflicts({annotations(), origins(mitcad::ModelShortcutContext)}).isEmpty());
}

// The settings of the test's own, as the registry reads and writes the
// application's default ones.
struct OwnSettings {
  QTemporaryDir directory;
  QString organization = QCoreApplication::organizationName();
  QString application = QCoreApplication::applicationName();
  QSettings::Format format = QSettings::defaultFormat();
  OwnSettings() {
    QCoreApplication::setOrganizationName(QStringLiteral("MitcadDisabledShortcutTest"));
    QCoreApplication::setApplicationName(QStringLiteral("MitcadDisabledShortcutTest"));
    QSettings::setDefaultFormat(QSettings::IniFormat);
    QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
    QSettings settings;
    settings.clear();
    settings.sync();
  }
  ~OwnSettings() {
    QCoreApplication::setOrganizationName(organization);
    QCoreApplication::setApplicationName(application);
    QSettings::setDefaultFormat(format);
  }
  OwnSettings(const OwnSettings&) = delete;
  OwnSettings& operator=(const OwnSettings&) = delete;
};

mitcad::CommandDef command(const QString& id, const char* name, mitcad::CommandDef::Mode mode,
                           const QKeySequence& key, bool duringCommands) {
  mitcad::CommandDef def;
  def.id = id;
  def.name = QString::fromLatin1(name);
  def.kind = mitcad::CommandDef::Kind::Action;
  def.mode = mode;
  def.duringCommands = duringCommands;
  def.shortcut = key;
  return def;
}

// The sketch's Hide/Show Constraints and Dimensions (A) and View › Show's
// Origins (no key of its own) as the window registers them.
void fill(mitcad::CommandRegistry& registry) {
  registry.add(command(kAnnotations, "Hide/Show Constraints and Dimensions", mitcad::CommandDef::Mode::Sketch,
                       keys("A"), false));
  registry.add(command(kOrigins, "Origins", mitcad::CommandDef::Mode::Any, QKeySequence(), true));
  registry.reloadShortcuts();
}

// A key as the application delivers it to a widget: pressed (given again
// to its parent when `propagated`, as Qt does while no widget accepts it)
// and released. True when it was told.
bool press(mitcad::DisabledShortcutNotice& notice, QWidget* widget, Qt::Key code, bool autoRepeat = false,
           bool propagated = false) {
  QKeyEvent down(QEvent::KeyPress, code, Qt::NoModifier, QString(), autoRepeat);
  const bool told = notice.handle(widget, &down);
  if (propagated && widget->parentWidget() != nullptr) {
    CHECK(!notice.handle(widget->parentWidget(), &down));
  }
  QKeyEvent up(QEvent::KeyRelease, code, Qt::NoModifier, QString(), autoRepeat);
  notice.handle(widget, &up);
  return told;
}

// The Cyrillic letter a Russian layout types at the place of `latin`, with
// this platform's native codes of that place, pressed and released.
bool pressRussian(mitcad::DisabledShortcutNotice& notice, QWidget* widget, Qt::Key latin) {
  const int code = mitcad::russianLetterAt(latin);
  const mitcad::NativeKeyCode native = mitcad::nativeCodeOf(mitcad::platformNativeKeyCodes(), latin);
  const QString typed(QChar(static_cast<char16_t>(code + 0x20)));
  QKeyEvent down(QEvent::KeyPress, code, Qt::NoModifier, native.scanCode, native.virtualKey, 0, typed);
  const bool told = notice.handle(widget, &down);
  QKeyEvent up(QEvent::KeyRelease, code, Qt::NoModifier, native.scanCode, native.virtualKey, 0, typed);
  notice.handle(widget, &up);
  return told;
}

void registryTests() {
  OwnSettings own;
  {
    QSettings settings;
    settings.setValue(QStringLiteral("shortcuts/") + kOrigins, QStringLiteral("A"));
    settings.sync();
  }
  mitcad::CommandRegistry registry;
  fill(registry);
  CHECK(registry.shortcutWarnings() == QStringList{kWords});
  CHECK(registry.effectiveShortcuts(kOrigins).isEmpty());
  registry.setShortcutContext(mitcad::ModelShortcutContext);
  CHECK(registry.disabledShortcutConflicts(keys("A")).size() == 1);
  CHECK(registry.disabledShortcutConflicts(keys("B")).isEmpty());

  // The window's key watcher on the registry.
  QWidget window;
  auto* view = new QWidget(&window);
  auto* field = new QLineEdit(&window);
  QWidget other;
  QStringList told;
  mitcad::DisabledShortcutNotice::Hooks hooks;
  hooks.conflicts = [&registry](const QKeySequence& typed, bool* longer) {
    return registry.disabledShortcutConflicts(typed, longer);
  };
  hooks.takesKeysOf = [&window](const QWidget* widget) { return widget != nullptr && widget->window() == &window; };
  hooks.notify = [&told](const QKeySequence& typed, const QList<ShortcutConflict>& conflicts) {
    told << mitcad::disabledShortcutMessage(typed, conflicts);
  };
  mitcad::DisabledShortcutNotice notice(hooks, nullptr);
  CHECK(press(notice, view, Qt::Key_A, false, true));
  CHECK(told == QStringList{QStringLiteral("The shortcut A is disabled because it conflicts: ") + kWords});
  CHECK(!press(notice, field, Qt::Key_A));
  CHECK(!press(notice, &other, Qt::Key_A));
  CHECK(!press(notice, view, Qt::Key_A, true));
  CHECK(!press(notice, view, Qt::Key_B));
  CHECK(told.size() == 1);

  // Hide/Show Constraints and Dimensions' sketch key cleared: no warning,
  // A is Origins' again, and nothing is said for it.
  registry.setShortcut(kAnnotations, mitcad::SketchShortcutContext, QKeySequence());
  CHECK(registry.shortcutWarnings().isEmpty());
  CHECK(registry.effectiveShortcuts(kOrigins) == QList<QKeySequence>{keys("A")});
  CHECK(registry.disabledShortcutConflicts(keys("A")).isEmpty());
  CHECK(!press(notice, view, Qt::Key_A));
  CHECK(told.size() == 1);
}

void sequenceTests() {
  OwnSettings own;
  {
    QSettings settings;
    settings.setValue(QStringLiteral("shortcuts/x.line"), QStringLiteral("G, L"));
    settings.setValue(QStringLiteral("shortcuts/x.guide"), QStringLiteral("G, L"));
    settings.sync();
  }
  mitcad::CommandRegistry registry;
  registry.add(command(QStringLiteral("x.line"), "Line", mitcad::CommandDef::Mode::Model, QKeySequence(), false));
  registry.add(command(QStringLiteral("x.guide"), "Guide", mitcad::CommandDef::Mode::Model, QKeySequence(), false));
  registry.reloadShortcuts();
  registry.setShortcutContext(mitcad::ModelShortcutContext);
  CHECK(registry.shortcutWarnings().size() == 1);

  QWidget window;
  auto* view = new QWidget(&window);
  QStringList told;
  mitcad::DisabledShortcutNotice::Hooks hooks;
  hooks.conflicts = [&registry](const QKeySequence& typed, bool* longer) {
    return registry.disabledShortcutConflicts(typed, longer);
  };
  hooks.takesKeysOf = [&window](const QWidget* widget) { return widget != nullptr && widget->window() == &window; };
  hooks.notify = [&told](const QKeySequence& typed, const QList<ShortcutConflict>&) {
    told << typed.toString(QKeySequence::PortableText);
  };
  mitcad::DisabledShortcutNotice notice(hooks, nullptr);
  // G waits; L tells G, L.
  CHECK(!press(notice, view, Qt::Key_G));
  CHECK(notice.pending() == keys("G"));
  CHECK(press(notice, view, Qt::Key_L));
  CHECK(notice.pending().isEmpty());
  CHECK(told == QStringList{QStringLiteral("G, L")});
  // G then X: dropped, nothing told; G again waits.
  CHECK(!press(notice, view, Qt::Key_G));
  CHECK(!press(notice, view, Qt::Key_X));
  CHECK(notice.pending().isEmpty());
  CHECK(!press(notice, view, Qt::Key_G));
  // A shortcut that ran gives G up: L alone tells nothing.
  QEvent shortcut(QEvent::Shortcut);
  notice.handle(view, &shortcut);
  CHECK(notice.pending().isEmpty());
  CHECK(!press(notice, view, Qt::Key_L));
  CHECK(told.size() == 1);
  // With a Russian layout (mitcad#5001): the Cyrillic letters at G's and
  // L's places tell G, L, the Latin keys; at G's and X's places nothing.
  CHECK(!pressRussian(notice, view, Qt::Key_G));
  CHECK(notice.pending() == keys("G"));
  CHECK(pressRussian(notice, view, Qt::Key_L));
  CHECK(told == (QStringList{QStringLiteral("G, L"), QStringLiteral("G, L")}));
  CHECK(!pressRussian(notice, view, Qt::Key_G));
  CHECK(!pressRussian(notice, view, Qt::Key_X));
  CHECK(notice.pending().isEmpty());
  CHECK(told.size() == 2);
}

} // namespace

int disabledShortcutNoticeTests() {
  failures = 0;
  bindingTests();
  registryTests();
  sequenceTests();
  return failures;
}
MITCAD_UNIT_TEST(disabledShortcutNoticeTests);
