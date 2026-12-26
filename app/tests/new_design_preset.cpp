// SPDX-License-Identifier: MIT
// The preset of a new design (mitcad#3547): the preference's stored ids and
// texts, the question's message box (its texts, buttons, default, Esc and
// the check box Remember my choice) with each answer, the setting
// documents/newDesignPreset read back (an unknown value read as Ask every
// time) and the remembered preset with the UI tests' MITCAD_DESIGN_PRESET;
// and the presets' icons and names as the design lists and the Browser's
// Root row show them, their drawings told apart with the colours muted.
#include "UnitTests.hpp"
#include "files/DesignPresetIcons.hpp"
#include "files/NewDesignPreset.hpp"
#include "framework/AppSettings.hpp"
#include "framework/Icons.hpp"
#include "view/PreferencePages.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdio>
#include <optional>
#include <vector>

#include <QApplication>
#include <QCheckBox>
#include <QCoreApplication>
#include <QFile>
#include <QIcon>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QMessageBox>
#include <QPixmap>
#include <QPushButton>
#include <QSettings>
#include <QSize>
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

void idTests() {
  CHECK((newDesignPresetIds() == QStringList{QStringLiteral("ask"), QStringLiteral("hybrid"),
                                             QStringLiteral("assembly"), QStringLiteral("part"),
                                             QStringLiteral("drawing")}));
  CHECK(isDesignPresetId(QStringLiteral("hybrid")));
  // Drawing Only (mitcad#5815).
  CHECK(isDesignPresetId(QStringLiteral("drawing")));
  CHECK(isBuiltInDesignPresetId(QStringLiteral("drawing")));
  CHECK(newDesignPresetLabel(QStringLiteral("drawing")) == QStringLiteral("Drawing Only"));
  CHECK(isDesignPresetId(QStringLiteral("assembly")));
  CHECK(isDesignPresetId(QStringLiteral("part")));
  CHECK(!isDesignPresetId(QStringLiteral("ask")));
  CHECK(!isDesignPresetId(QStringLiteral("component")));
  CHECK(!isDesignPresetId(QString()));
  CHECK(newDesignPresetLabel(QStringLiteral("ask")) == QStringLiteral("Ask every time"));
  CHECK(newDesignPresetLabel(QStringLiteral("hybrid")) == QStringLiteral("Hybrid"));
  CHECK(newDesignPresetLabel(QStringLiteral("assembly")) == QStringLiteral("Assembly"));
  CHECK(newDesignPresetLabel(QStringLiteral("part")) == QStringLiteral("Component"));
}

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

// Ground first component (mitcad#6033): off by default, read back as saved
// beside the preset, and off again with the defaults (Restore Defaults).
void groundFirstTests() {
  QSettings().remove(QStringLiteral("documents/groundFirstComponent"));
  CHECK(!GeneralSettings::load().groundFirstComponent);
  CHECK(!GeneralSettings{}.groundFirstComponent);
  GeneralSettings general = GeneralSettings::load();
  general.groundFirstComponent = true;
  general.newDesignPreset = QStringLiteral("hybrid");
  general.save();
  CHECK(QSettings().value(QStringLiteral("documents/groundFirstComponent")).toBool());
  const GeneralSettings read = GeneralSettings::load();
  CHECK(read.groundFirstComponent);
  CHECK(read.newDesignPreset == QStringLiteral("hybrid"));
  // Each other general setting keeps it.
  GeneralSettings other = GeneralSettings::load();
  other.newDesignPreset = QStringLiteral("ask");
  other.save();
  CHECK(GeneralSettings::load().groundFirstComponent);
  GeneralSettings{}.save();
  CHECK(!GeneralSettings::load().groundFirstComponent);
  CHECK(!QSettings().value(QStringLiteral("documents/groundFirstComponent")).toBool());
}

// Default material (mitcad#6570): Steel by default and with the defaults
// (Restore Defaults), a built-in material or one of My library read back as
// saved, another place's (an edited settings file) read as Steel.
void defaultMaterialTests() {
  const QString key = QStringLiteral("documents/newDesignMaterial");
  const QString steel = GeneralSettings::steelMaterial();
  QSettings().remove(key);
  CHECK(GeneralSettings::load().newDesignMaterial == steel);
  for (const QString& material : {QStringLiteral("user/shop_pla"), QStringLiteral("user/acme/petg"),
                                  QStringLiteral("mitcad/pla")}) {
    GeneralSettings general = GeneralSettings::load();
    general.newDesignMaterial = material;
    general.save();
    CHECK(QSettings().value(key).toString() == material);
    CHECK(GeneralSettings::load().newDesignMaterial == material);
  }
  for (const QString& other : {QStringLiteral("project/shop_pla"), QStringLiteral("design/custom1"),
                               QStringLiteral("user/"), QStringLiteral("pla"), QString()}) {
    QSettings().setValue(key, other);
    CHECK(GeneralSettings::load().newDesignMaterial == steel);
  }
  QSettings().setValue(key, QStringLiteral("mitcad/pla"));
  GeneralSettings{}.save();
  CHECK(GeneralSettings::load().newDesignMaterial == steel);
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
  groundFirstTests();
  defaultMaterialTests();

  if (environment.isNull()) {
    qunsetenv("MITCAD_DESIGN_PRESET");
  } else {
    qputenv("MITCAD_DESIGN_PRESET", environment);
  }
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
}

QByteArray iconSource(const QString& name) {
  QFile file(QStringLiteral(":/icons/%1.svg").arg(name));
  return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

// The drawn pixels of an icon at the rows' 16 with the colours muted (the
// disabled drawing): at least half the most opaque pixel's alpha.
std::vector<bool> outline(const QString& name, IconBackdrop backdrop) {
  const QImage image =
      themeIcon(name, backdrop).pixmap(QSize(16, 16), 1.0, QIcon::Disabled).toImage().convertToFormat(
          QImage::Format_ARGB32);
  int most = 0;
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      most = std::max(most, image.pixelColor(x, y).alpha());
    }
  }
  std::vector<bool> mask;
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      const int alpha = image.pixelColor(x, y).alpha();
      mask.push_back(alpha > 0 && 2 * alpha >= most);
    }
  }
  return mask;
}

double sameOutline(const std::vector<bool>& a, const std::vector<bool>& b) {
  int both = 0;
  int either = 0;
  for (std::size_t i = 0; i < a.size() && i < b.size(); ++i) {
    both += (a[i] && b[i]) ? 1 : 0;
    either += (a[i] || b[i]) ? 1 : 0;
  }
  return either == 0 ? 1.0 : double(both) / double(either);
}

void iconTests() {
  CHECK(designPresetIcon(QStringLiteral("hybrid")) == QStringLiteral("design-hybrid"));
  CHECK(designPresetIcon(QStringLiteral("assembly")) == QStringLiteral("design-assembly"));
  CHECK(designPresetIcon(QStringLiteral("part")) == QStringLiteral("design-component"));
  CHECK(designPresetIcon(QString()) == QStringLiteral("design"));
  CHECK(designPresetName(QStringLiteral("hybrid")) == QStringLiteral("Hybrid design"));
  CHECK(designPresetName(QStringLiteral("assembly")) == QStringLiteral("Assembly design"));
  CHECK(designPresetName(QStringLiteral("part")) == QStringLiteral("Component design"));
  // Drawing Only (mitcad#5815): the drawing's page.
  CHECK(designPresetIcon(QStringLiteral("drawing")) == QStringLiteral("drawing"));
  CHECK(designPresetName(QStringLiteral("drawing")) == QStringLiteral("Drawing Only design"));
  CHECK(!iconSource(QStringLiteral("drawing")).isEmpty());
  CHECK(designPresetName(QString()) == QStringLiteral("Custom design"));
  CHECK(designPresetName(QString(), false) == QStringLiteral("Design"));
  // Four drawings, each its own; none the project symbol's.
  const QStringList names{QStringLiteral("design-hybrid"), QStringLiteral("design-component"),
                          QStringLiteral("design-assembly"), QStringLiteral("design"),
                          QStringLiteral("project")};
  for (qsizetype i = 0; i < names.size(); ++i) {
    CHECK(!iconSource(names.at(i)).isEmpty());
    for (qsizetype j = i + 1; j < names.size(); ++j) {
      CHECK(iconSource(names.at(i)) != iconSource(names.at(j)));
    }
  }
  // Told apart by their shapes with the colours muted, at the rows' size.
  for (const IconBackdrop backdrop : {IconBackdrop::Light, IconBackdrop::Dark}) {
    std::vector<std::vector<bool>> masks;
    for (qsizetype i = 0; i < 4; ++i) {
      masks.push_back(outline(names.at(i), backdrop));
    }
    for (std::size_t i = 0; i < masks.size(); ++i) {
      for (std::size_t j = i + 1; j < masks.size(); ++j) {
        const double same = sameOutline(masks[i], masks[j]);
        if (same >= 0.9) {
          std::fprintf(stderr, "%s and %s: %.2f of their outlines in common\n",
                       qPrintable(names.at(static_cast<qsizetype>(i))), qPrintable(names.at(static_cast<qsizetype>(j))),
                       same);
          CHECK(false);
        }
      }
    }
  }
}

} // namespace

int newDesignPresetTests() {
  failures = 0;
  idTests();
  questionTests();
  settingTests();
  iconTests();
  return failures;
}
MITCAD_UNIT_TEST(newDesignPresetTests);
