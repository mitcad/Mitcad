// SPDX-License-Identifier: MIT
// Keys in the interface's texts (mitcad#7257):
//   1. the hints and labels that name Extrude or Construction have the key
//      the command has now: its default, another one after a change in
//      Keyboard Shortcuts, no parentheses without one; a label that stays
//      shown (the Sketch Palette's box) follows the change;
//   2. the main Enter key and the keypad's have one name, which a list of
//      both has once;
//   3. a modifier has its name without a key.
#include "UnitTests.hpp"
#include "framework/CommandKeyTexts.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/KeyNames.hpp"
#include "framework/Language.hpp"

#include <cstdio>
#include <memory>

#include <QAction>
#include <QCheckBox>
#include <QCoreApplication>
#include <QKeySequence>
#include <QList>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QTranslator>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "command_key_texts.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

void expectText(const QString& text, const QString& expected, int line) {
  if (text != expected) {
    std::fprintf(stderr, "command_key_texts.cpp:%d: \"%s\", expected \"%s\"\n", line, qPrintable(text),
                 qPrintable(expected));
    ++failures;
  }
}

#define TEXT(text, expected) expectText((text), (expected), __LINE__)

// The settings of this test alone, on every platform.
struct OwnSettings {
  QTemporaryDir directory;
  QString organization = QCoreApplication::organizationName();
  QString application = QCoreApplication::applicationName();
  QSettings::Format format = QSettings::defaultFormat();
  OwnSettings() {
    QCoreApplication::setOrganizationName(QStringLiteral("MitcadKeyTextsTest"));
    QCoreApplication::setApplicationName(QStringLiteral("MitcadKeyTextsTest"));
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

CommandDef command(const char* id, const char* name, CommandDef::Mode mode, Qt::Key key) {
  CommandDef def;
  def.id = QString::fromLatin1(id);
  def.name = QString::fromLatin1(name);
  def.kind = CommandDef::Kind::Action;
  def.mode = mode;
  def.shortcut = QKeySequence(key);
  def.icon = QStringLiteral("extrude");
  return def;
}

// Every text with the commands as they stand in it: Extrude with its key, and
// Construction's key alone, " (X)". Construction's whole label is put
// together here: written as one text it would count as one the application
// still looks up (tools/translations/check-lookups.py).
void expectTexts(const CommandRegistry& registry, const QString& extrude, const QString& aside, int line) {
  const QString construction = QStringLiteral("Construction") + aside;
  const QString plate = QStringLiteral("plate.dxf");
  expectText(sketchFinishedHint(registry), extrude + QStringLiteral(" a profile, or create another sketch."), line);
  expectText(insertedSketchHint(registry, plate),
             QStringLiteral("Inserted plate.dxf. ") + extrude + QStringLiteral(" a profile of it."), line);
  expectText(insertedLayersHint(registry, plate, 1),
             QStringLiteral("Inserted plate.dxf into a sketch of its layer. ") + extrude +
                 QStringLiteral(" a profile of it."),
             line);
  expectText(insertedLayersHint(registry, plate, 3),
             QStringLiteral("Inserted plate.dxf into 3 sketches, one per layer. ") + extrude +
                 QStringLiteral(" a profile of them."),
             line);
  expectText(insertedRegionsHint(registry, plate),
             QStringLiteral("Inserted plate.dxf: its filled regions are selected. ") + extrude +
                 QStringLiteral(" them."),
             line);
  expectText(insertedProfileHint(registry, plate),
             QStringLiteral("Inserted plate.dxf: its profile is selected. ") + extrude + QStringLiteral(" it."), line);
  expectText(constructionLabel(registry), construction, line);
  expectText(constructionModeHint(registry, true),
             QStringLiteral("New geometry is construction geometry") + aside + QLatin1Char('.'), line);
  expectText(constructionModeHint(registry, false),
             QStringLiteral("New geometry is normal geometry") + aside + QLatin1Char('.'), line);
  expectText(projectConstructionHint(registry, true),
             QStringLiteral("Project: the next picks are construction geometry") + aside + QLatin1Char('.'), line);
  expectText(projectConstructionHint(registry, false),
             QStringLiteral("Project: the next picks are normal geometry") + aside + QLatin1Char('.'), line);
  expectText(
      keepSelectionTooltip(registry),
      QStringLiteral("Keep the selected geometry selected after a constraint, for the next constraint or ") +
          construction,
      line);
}

#define EXPECT_TEXTS(extrude, aside) expectTexts(registry, QStringLiteral(extrude), QStringLiteral(aside), __LINE__)

void commandKeyTests() {
  OwnSettings own;
  CHECK(own.directory.isValid());
  const QString extrude = QStringLiteral("solid.extrude");
  const QString construction = QStringLiteral("sketch.construction");
  CommandRegistry registry;
  registry.add(command("solid.extrude", "Extrude", CommandDef::Mode::Model, Qt::Key_E));
  registry.add(command("sketch.construction", "Construction", CommandDef::Mode::Sketch, Qt::Key_X));
  QWidget owner;
  registry.createActions(&owner, [](const QString&) {});
  // The Sketch Palette's box, as the palette has it.
  auto* box = new QCheckBox(&owner);
  int updates = 0;
  followCommandKeys(registry, construction, box, [&registry, &updates, box] {
    ++updates;
    box->setText(constructionLabel(registry));
  });
  CHECK(updates == 1);
  EXPECT_TEXTS("Extrude (E)", " (X)");
  TEXT(box->text(), QStringLiteral("Construction") + QStringLiteral(" (X)"));

  registry.setShortcut(extrude, QKeySequence(Qt::Key_U));
  EXPECT_TEXTS("Extrude (U)", " (X)");
  CHECK(updates == 1); // another command's key
  registry.setShortcut(construction, QKeySequence(Qt::Key_J));
  EXPECT_TEXTS("Extrude (U)", " (J)");
  TEXT(box->text(), QStringLiteral("Construction (J)"));
  CHECK(updates == 2);
  // The action changed, its key not.
  registry.action(construction)->setEnabled(!registry.action(construction)->isEnabled());
  CHECK(updates == 2);

  registry.setShortcut(extrude, QKeySequence());
  registry.setShortcut(construction, QKeySequence());
  EXPECT_TEXTS("Extrude", "");
  TEXT(box->text(), QStringLiteral("Construction"));
  CHECK(updates == 3);

  // The label gone, a change finds nothing to write.
  delete box;
  registry.setShortcut(construction, QKeySequence(Qt::Key_X));
  CHECK(updates == 3);
}

// With the translator the application installs at its start, removed again
// for the other tests.
void enterTests() {
  const QKeySequence finish(Qt::CTRL | Qt::Key_Return);
  // OK and Share with AI's keys, as Keyboard Shortcuts lists them.
  const QList<QKeySequence> share{QKeySequence(Qt::ALT | Qt::Key_Return), QKeySequence(Qt::ALT | Qt::Key_Enter)};
  const std::unique_ptr<QTranslator> translator = enterKeyTranslator();
  CHECK(QCoreApplication::installTranslator(translator.get()));
#ifdef Q_OS_MACOS
  TEXT(nativeKeyText(Qt::Key_Return), QString(QChar(0x21A9)));
  CHECK(nativeKeyTexts(share).size() == 2); // each key has its own sign
#else
  CHECK(nativeKeyTexts(share) == QStringList{QStringLiteral("Alt+Enter")});
  TEXT(nativeKeyText(Qt::Key_Return), QStringLiteral("Enter"));
  TEXT(nativeKeyText(Qt::Key_Enter), QStringLiteral("Enter"));
  TEXT(nativeKeyText(Qt::SHIFT | Qt::Key_Return), QStringLiteral("Shift+Enter"));
  TEXT(nativeKeyText(finish), QStringLiteral("Ctrl+Enter"));
  // Typed in Keyboard Shortcuts' search, it is the main key.
  CHECK(QKeySequence::fromString(QStringLiteral("Ctrl+Enter"), QKeySequence::NativeText) == finish);
#endif
  CHECK((nativeKeyTexts({QKeySequence(Qt::Key_F3), QKeySequence(Qt::Key_F2)}) ==
         QStringList{QStringLiteral("F3"), QStringLiteral("F2")}));
  TEXT(nativeKeyText(Qt::Key_Home), QKeySequence(Qt::Key_Home).toString(QKeySequence::NativeText));
  // What the settings keep stays as it was.
  TEXT(finish.toString(QKeySequence::PortableText), QStringLiteral("Ctrl+Return"));
  CHECK(QCoreApplication::removeTranslator(translator.get()));
}

void modifierTests() {
#ifdef Q_OS_MACOS
  TEXT(nativeModifierText(Qt::ShiftModifier), QString(QChar(0x21E7)));
  TEXT(nativeModifierText(Qt::ControlModifier), QString(QChar(0x2318)));
  TEXT(nativeModifierText(Qt::AltModifier), QString(QChar(0x2325)));
#else
  TEXT(nativeModifierText(Qt::ShiftModifier), QStringLiteral("Shift"));
  TEXT(nativeModifierText(Qt::ControlModifier), QStringLiteral("Ctrl"));
  TEXT(nativeModifierText(Qt::AltModifier), QStringLiteral("Alt"));
  TEXT(nativeModifierText(Qt::ControlModifier | Qt::ShiftModifier), QStringLiteral("Ctrl+Shift"));
#endif
}

} // namespace

int commandKeyTextsTests() {
  failures = 0;
  commandKeyTests();
  enterTests();
  modifierTests();
  return failures;
}
MITCAD_UNIT_TEST(commandKeyTextsTests);
