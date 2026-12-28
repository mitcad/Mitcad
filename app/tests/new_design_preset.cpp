// SPDX-License-Identifier: MIT
// The preset of a new design (mitcad#3547): the question's message box (its
// texts, buttons, default, Esc and the check box Remember my choice) with
// each answer, the setting documents/newDesignPreset read back (an unknown
// value read as Ask every time) and the remembered preset with the UI tests'
// MITCAD_DESIGN_PRESET.
#include "UnitTests.hpp"
#include "files/NewDesignPreset.hpp"
#include "framework/AppSettings.hpp"
#include "view/PreferencePages.hpp"

#include <cstdio>
#include <optional>

#include <QApplication>
#include <QCheckBox>
#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QMessageBox>
#include <QPushButton>
#include <QSettings>
#include <QStringList>
#include <QTemporaryDir>
#include <QTimer>
#include <QtGlobal>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "new_design_preset.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// What the test does with the box: press a button, or Esc.
enum class Press { Hybrid, Assembly, Component, DrawingOnly, Cancel, Escape };

std::optional<NewDesignPresetAnswer> answerWith(Press press, bool remember) {
  bool seen = false;
  QTimer::singleShot(0, [&seen, press, remember] {
    auto* box = qobject_cast<QMessageBox*>(QApplication::activeModalWidget());
    CHECK(box != nullptr);
    if (box == nullptr) {
      return;
    }
    seen = true;
    CHECK(box->objectName() == QStringLiteral("newDesignPresetQuestion"));
#ifndef Q_OS_MACOS
    // QMessageBox ignores window titles on macOS.
    CHECK(box->windowTitle() == QStringLiteral("New Design"));
#endif
    CHECK(box->icon() == QMessageBox::Question);
    CHECK(box->text() == QStringLiteral("Choose a design preset."));
    CHECK(box->informativeText().contains(QStringLiteral("Root")));
    QPushButton* hybrid = box->findChild<QPushButton*>(QStringLiteral("newDesignPresetHybrid"));
    QPushButton* assembly = box->findChild<QPushButton*>(QStringLiteral("newDesignPresetAssembly"));
    QPushButton* component = box->findChild<QPushButton*>(QStringLiteral("newDesignPresetComponent"));
    QAbstractButton* cancel = box->button(QMessageBox::Cancel);
    CHECK(hybrid != nullptr && hybrid->text() == QStringLiteral("&Hybrid"));
    CHECK(assembly != nullptr && assembly->text() == QStringLiteral("&Assembly"));
    CHECK(component != nullptr && component->text() == QStringLiteral("&Component"));
    QPushButton* drawingOnly = box->findChild<QPushButton*>(QStringLiteral("newDesignPresetDrawingOnly"));
    CHECK(drawingOnly != nullptr && drawingOnly->text() == QStringLiteral("&Drawing Only"));
    CHECK(box->informativeText().contains(QStringLiteral("Drawing Only holds drawings")));
    CHECK(cancel != nullptr);
    CHECK(box->buttons().size() == 5);
    // Hybrid selected at first.
    CHECK(box->defaultButton() == hybrid);
    CHECK(box->escapeButton() == cancel);
    QCheckBox* again = box->checkBox();
    CHECK(again != nullptr && again->text() == QStringLiteral("&Remember my choice"));
    CHECK(again != nullptr && !again->isChecked());
    // The tooltip names the page the preference is on (mitcad#6454).
    const PreferencePage* page = findPreferencePage(preferencePageOfRow(QStringLiteral("newDesignPreset")));
    CHECK(page != nullptr);
    CHECK(again != nullptr && page != nullptr &&
          again->toolTip() ==
              QStringLiteral("Default design preset on the %1 page of Tools › Preferences asks again")
                  .arg(QLatin1String(page->name)));
    if (again != nullptr) {
      again->setChecked(remember);
    }
    QAbstractButton* pressed = nullptr;
    switch (press) {
    case Press::Hybrid:
      pressed = hybrid;
      break;
    case Press::Assembly:
      pressed = assembly;
      break;
    case Press::Component:
      pressed = component;
      break;
    case Press::DrawingOnly:
      pressed = drawingOnly;
      break;
    case Press::Cancel:
      pressed = cancel;
      break;
    case Press::Escape:
      box->reject();
      return;
    }
    if (pressed != nullptr) {
      pressed->click();
    }
  });
  const std::optional<NewDesignPresetAnswer> answer = askNewDesignPreset(nullptr);
  CHECK(seen);
  return answer;
}

void questionTests() {
  const std::optional<NewDesignPresetAnswer> hybrid = answerWith(Press::Hybrid, false);
  CHECK(hybrid && hybrid->preset == QStringLiteral("hybrid") && !hybrid->remember);
  const std::optional<NewDesignPresetAnswer> assembly = answerWith(Press::Assembly, false);
  CHECK(assembly && assembly->preset == QStringLiteral("assembly") && !assembly->remember);
  const std::optional<NewDesignPresetAnswer> component = answerWith(Press::Component, true);
  CHECK(component && component->preset == QStringLiteral("part") && component->remember);
  const std::optional<NewDesignPresetAnswer> drawingOnly = answerWith(Press::DrawingOnly, false);
  CHECK(drawingOnly && drawingOnly->preset == QStringLiteral("drawing") && !drawingOnly->remember);
  // Cancel and Esc make nothing, whatever the check box.
  CHECK(!answerWith(Press::Cancel, true).has_value());
  CHECK(!answerWith(Press::Escape, false).has_value());
}

// Own presets (mitcad#4973), in the settings settingTests made its own: the
// ids and labels, the remembered one, the question offering them, and what a
// project's design policy offers (soft: every preset, its default the
// default button, no Remember my choice; enforced: the allowed ones, one of
// them without the question).
void ownPresetTests() {
  const QJsonObject sealed{{QStringLiteral("components"), false}, {QStringLiteral("reference_others"), false}};
  writeOwnDesignPresets({{QStringLiteral("Sealed parts"), sealed}});
  CHECK(ownDesignPresets().size() == 1);
  CHECK((newDesignPresetIds() == QStringList{QStringLiteral("ask"), QStringLiteral("hybrid"),
                                             QStringLiteral("assembly"), QStringLiteral("part"),
                                             QStringLiteral("drawing"), QStringLiteral("Sealed parts")}));
  CHECK(isDesignPresetId(QStringLiteral("sealed parts")));
  CHECK(!isBuiltInDesignPresetId(QStringLiteral("Sealed parts")));
  CHECK(newDesignPresetLabel(QStringLiteral("Sealed parts")) == QStringLiteral("Sealed parts"));
  // Remembered by its name, read back after a restart.
  GeneralSettings general = GeneralSettings::load();
  general.newDesignPreset = QStringLiteral("Sealed parts");
  general.save();
  CHECK(GeneralSettings::load().newDesignPreset == QStringLiteral("Sealed parts"));
  CHECK(rememberedDesignPreset() == std::optional<QString>(QStringLiteral("Sealed parts")));

  // The question offers it after the built-in ones.
  bool seen = false;
  QTimer::singleShot(0, [&seen] {
    auto* box = qobject_cast<QMessageBox*>(QApplication::activeModalWidget());
    CHECK(box != nullptr);
    if (box == nullptr) {
      return;
    }
    seen = true;
    QPushButton* own = box->findChild<QPushButton*>(QStringLiteral("newDesignPresetOwn"));
    CHECK(own != nullptr && own->text() == QStringLiteral("Sealed parts"));
    CHECK(box->buttons().size() == 6);
    if (own != nullptr) {
      own->click();
    }
  });
  const std::optional<NewDesignPresetAnswer> answer = askNewDesignPreset(nullptr);
  CHECK(seen);
  CHECK(answer && answer->preset == QStringLiteral("Sealed parts"));

  // A project's soft policy: every preset, its default the default button.
  const auto policyOf = [](const QJsonObject& policy) {
    return projectDesignPolicyOf(QJsonObject{{QStringLiteral("design_policy"), policy}});
  };
  CHECK(!projectDesignPolicyOf(QJsonObject{}).present);
  QString chosen;
  const ProjectDesignPolicy soft = policyOf({{QStringLiteral("default"), QStringLiteral("assembly")}});
  CHECK(soft.present && !soft.enforced);
  std::optional<NewDesignPresetOffer> offer = projectPresetOffer(soft, &chosen);
  CHECK(offer.has_value() && chosen.isEmpty());
  if (offer) {
    CHECK(offer->presets.size() == 5);
    CHECK(offer->defaultPreset == QStringLiteral("assembly"));
    CHECK(!offer->remember);
    seen = false;
    QTimer::singleShot(0, [&seen] {
      auto* box = qobject_cast<QMessageBox*>(QApplication::activeModalWidget());
      if (box == nullptr) {
        return;
      }
      seen = true;
      CHECK(box->checkBox() == nullptr);
      CHECK(box->defaultButton() == box->findChild<QPushButton*>(QStringLiteral("newDesignPresetAssembly")));
      CHECK(box->informativeText().contains(QStringLiteral("starts new designs as Assembly")));
      box->defaultButton()->click();
    });
    const std::optional<NewDesignPresetAnswer> asked = askNewDesignPreset(nullptr, *offer);
    CHECK(seen);
    CHECK(asked && asked->preset == QStringLiteral("assembly") && !asked->remember);
  }
  // Enforced with two: only those.
  const ProjectDesignPolicy two = policyOf({{QStringLiteral("default"), QStringLiteral("part")},
                                            {QStringLiteral("enforced"), true},
                                            {QStringLiteral("allowed"),
                                             QJsonArray{QStringLiteral("part"), QStringLiteral("Sealed parts")}}});
  offer = projectPresetOffer(two, &chosen);
  CHECK(offer.has_value());
  if (offer) {
    CHECK((offer->presets == QStringList{QStringLiteral("part"), QStringLiteral("Sealed parts")}));
    CHECK(offer->defaultPreset == QStringLiteral("part"));
    CHECK(offer->note.contains(QStringLiteral("Component, Sealed parts")));
  }
  // Enforced with one: no question.
  const ProjectDesignPolicy one = policyOf({{QStringLiteral("default"), QStringLiteral("part")},
                                            {QStringLiteral("enforced"), true}});
  CHECK(!projectPresetOffer(one, &chosen).has_value());
  CHECK(chosen == QStringLiteral("part"));

  // Deleted: the remembered name asks again.
  writeOwnDesignPresets({});
  CHECK(!isDesignPresetId(QStringLiteral("Sealed parts")));
  CHECK(!rememberedDesignPreset().has_value());
  CHECK(GeneralSettings::load().newDesignPreset == QStringLiteral("ask"));
}

void settingTests() {
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QByteArray environment = qgetenv("MITCAD_DESIGN_PRESET");
  qunsetenv("MITCAD_DESIGN_PRESET");
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("new_design_preset"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir folder;
  CHECK(folder.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, folder.path());

  // Ask every time by default: nothing remembered.
  CHECK(GeneralSettings::load().newDesignPreset == QStringLiteral("ask"));
  CHECK(!rememberedDesignPreset().has_value());
  // Each preset read back as saved and remembered (after a restart: a new
  // load of the settings).
  for (const QString& id : {QStringLiteral("hybrid"), QStringLiteral("assembly"), QStringLiteral("part")}) {
    GeneralSettings general = GeneralSettings::load();
    general.newDesignPreset = id;
    general.save();
    CHECK(QSettings().value(QStringLiteral("documents/newDesignPreset")).toString() == id);
    CHECK(GeneralSettings::load().newDesignPreset == id);
    CHECK(rememberedDesignPreset() == std::optional<QString>(id));
  }
  // Ask every time puts the question back.
  GeneralSettings general = GeneralSettings::load();
  general.newDesignPreset = QStringLiteral("ask");
  general.save();
  CHECK(!rememberedDesignPreset().has_value());
  // An unknown value (an edited settings file) is the question.
  QSettings().setValue(QStringLiteral("documents/newDesignPreset"), QStringLiteral("component"));
  CHECK(GeneralSettings::load().newDesignPreset == QStringLiteral("ask"));
  CHECK(!rememberedDesignPreset().has_value());
  // The defaults (Restore Defaults saves them) ask again.
  QSettings().setValue(QStringLiteral("documents/newDesignPreset"), QStringLiteral("part"));
  GeneralSettings{}.save();
  CHECK(GeneralSettings::load().newDesignPreset == QStringLiteral("ask"));
  // The UI tests' start stands in for the preference; "ask" there asks.
  QSettings().setValue(QStringLiteral("documents/newDesignPreset"), QStringLiteral("assembly"));
  qputenv("MITCAD_DESIGN_PRESET", "hybrid");
  CHECK(rememberedDesignPreset() == std::optional<QString>(QStringLiteral("hybrid")));
  qputenv("MITCAD_DESIGN_PRESET", "ask");
  CHECK(!rememberedDesignPreset().has_value());
  qputenv("MITCAD_DESIGN_PRESET", "other");
  CHECK(rememberedDesignPreset() == std::optional<QString>(QStringLiteral("assembly")));
  qunsetenv("MITCAD_DESIGN_PRESET");

  ownPresetTests();

  if (environment.isNull()) {
    qunsetenv("MITCAD_DESIGN_PRESET");
  } else {
    qputenv("MITCAD_DESIGN_PRESET", environment);
  }
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
}

} // namespace

int newDesignPresetTests() {
  failures = 0;
  questionTests();
  settingTests();
  return failures;
}
MITCAD_UNIT_TEST(newDesignPresetTests);
