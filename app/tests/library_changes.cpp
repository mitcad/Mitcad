// SPDX-License-Identifier: MIT
// What a design's copy of a library item changes from it (mitcad#7111), as
// the settings form shows it: the names bold and ↺ of the changed settings
// only, a tab's number, the line on top, Changed only and Reset All; ↺ goes
// back to the library's value; a drop-down's Slicer default clears; an item
// without a library item looks as before. The changes are the model's
// (`library_items`), so the test gives them.
#include "UnitTests.hpp"
#include "print/LibraryChanges.hpp"

#include <cstdio>

#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QDialog>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QList>
#include <QObject>
#include <QPushButton>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTabBar>
#include <QTimer>
#include <QToolButton>
#include <QVariant>
#include <QWidget>

#include "print/PrintKeys.hpp"
#include "print/ProfilePickerRows.hpp"
#include "print/SettingField.hpp"
#include "print/SettingsForm.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "library_changes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::LibraryChanges;
using mitcad::SettingField;
using mitcad::SettingsForm;

QString text(const char* latin) { return QString::fromLatin1(latin); }

QJsonObject key(const char* name, const char* plain, const char* kind, const char* category, bool advanced) {
  return QJsonObject{{text("key"), text(name)},         {text("set"), text("process")},
                     {text("name"), text(plain)},       {text("kind"), text(kind)},
                     {text("unit"), QString()},         {text("category"), text(category)},
                     {text("group"), text("group")},    {text("advanced"), advanced}};
}

mitcad::PrintKeyTable table() {
  QJsonObject seam = key("seam_position", "Seam position", "choice", "quality", false);
  seam.insert(text("choices"),
              QJsonArray{QJsonObject{{text("value"), text("aligned")}, {text("name"), text("Aligned")}},
                         QJsonObject{{text("value"), text("nearest")}, {text("name"), text("Nearest")}}});
  QJsonObject preset = key("filament_settings_id", "Filament preset", "text", "others", true);
  preset.insert(text("per_dialect"), true);
  preset.insert(text("dialects"),
                QJsonArray{QJsonObject{{text("dialect"), text("bambu_studio")}, {text("key"), text("a")}},
                           QJsonObject{{text("dialect"), text("prusaslicer")}, {text("key"), text("b")}}});
  const QJsonArray keys{seam,
                        key("layer_height", "Layer height", "number", "quality", false),
                        key("perimeters", "Walls", "integer", "strength", false),
                        key("thin_walls", "Thin walls", "boolean", "strength", true),
                        key("fill_density", "Infill", "percent", "strength", false),
                        preset};
  return mitcad::PrintKeyTable(QJsonObject{{text("keys"), keys}});
}

QJsonObject change(const char* name, const QJsonValue& value, const QJsonValue& library,
                   const char* slicer = nullptr) {
  QJsonObject made{{text("key"), text(name)}, {text("value"), value}, {text("library"), library}};
  if (slicer != nullptr) {
    made.insert(text("slicer"), text(slicer));
  }
  return made;
}

// The line of `lines` that starts with `what`.
QString lineOf(const QStringList& lines, const char* what) {
  for (const QString& line : lines) {
    if (line.startsWith(text(what) + text(": "))) {
      return line.mid(text(what).size() + 2);
    }
  }
  return text("(no line)");
}

SettingField* fieldOf(const SettingsForm& form, const char* name, const char* slicer = "") {
  for (SettingField* field : form.findChildren<SettingField*>()) {
    if (field->key().key == text(name) && field->slicer() == text(slicer)) {
      return field;
    }
  }
  return nullptr;
}

void resetValues() {
  const QJsonObject names{{text("bambu_studio"), text("Generic PLA")}, {text("prusaslicer"), text("Mine")}};
  const LibraryChanges changes = mitcad::libraryChangesOf(
      QJsonArray{change("perimeters", 3, 2), change("fill_density", 20, QJsonValue()),
                 change("filament_settings_id", text("Mine"), QJsonValue(), "prusaslicer")},
      text("user"), text("Shop"));
  CHECK(changes.compared && changes.changes.size() == 3);
  CHECK(changes.find(text("perimeters")) != nullptr && changes.find(text("layer_height")) == nullptr);
  CHECK(changes.find(text("filament_settings_id")) == nullptr);
  CHECK(changes.find(text("filament_settings_id"), text("prusaslicer")) != nullptr);
  const QHash<QString, QStringList> dialects{
      {text("filament_settings_id"), {text("bambu_studio"), text("prusaslicer")}}};
  const QJsonObject reset = changes.resetValues(QJsonObject{{text("filament_settings_id"), names}}, dialects);
  CHECK(reset.size() == 3);
  CHECK(reset.value(text("perimeters")) == QJsonValue(2));
  CHECK(reset.contains(text("fill_density")) && reset.value(text("fill_density")).isNull());
  // The other slicer's name stays.
  CHECK(reset.value(text("filament_settings_id")) ==
        QJsonValue(QJsonObject{{text("bambu_studio"), text("Generic PLA")}}));
  // A plain text was every slicer's name.
  const QJsonObject plain = changes.resetValues(QJsonObject{{text("filament_settings_id"), text("Mine")}}, dialects);
  CHECK(plain.value(text("filament_settings_id")) == QJsonValue(QJsonObject{{text("bambu_studio"), text("Mine")}}));
  CHECK(mitcad::changedItemName(text("Shop"), true) == text("* Shop"));
  CHECK(mitcad::changedItemName(text("Shop"), false) == text("Shop"));
}

bool saysNoChanges(const SettingsForm& form) {
  const auto* line = form.findChild<QLabel*>(text("settingsNoChanges"));
  return line != nullptr && line->isVisibleTo(&form);
}

// Each place in a sentence of its own.
void sentencesNameThePlace() {
  const auto of = [](const char* place, const QJsonArray& changes) {
    return mitcad::libraryChangesOf(changes, text(place), text("Generic PLA"));
  };
  const QJsonArray two{change("perimeters", 3, 2), change("fill_density", 20, QJsonValue())};
  // The plural is the language's, so only the number and the rest are read.
  const LibraryChanges own = of("user", two);
  CHECK(own.summary().startsWith(text("2 change")) &&
        own.summary().endsWith(text("from My library's Generic PLA")));
  CHECK(own.resetText(text("2")) == text("Back to My library's value: 2"));
  CHECK(own.note(text("2")) == text("My library: 2"));
  const LibraryChanges project = of("project", two);
  CHECK(project.summary().startsWith(text("2 change")) &&
        project.summary().endsWith(text("from this project's Generic PLA")));
  CHECK(project.resetText(text("2")) == text("Back to this project's value: 2"));
  CHECK(project.note(text("2")) == text("This project: 2"));
  const LibraryChanges builtIn = of("mitcad", two);
  CHECK(builtIn.summary().startsWith(text("2 change")) &&
        builtIn.summary().endsWith(text("from the built-in Generic PLA")));
  CHECK(builtIn.resetText(text("2")) == text("Back to the built-in value: 2"));
  CHECK(builtIn.note(text("2")) == text("Built-in: 2"));
  CHECK(of("mitcad", QJsonArray()).summary().isEmpty());
}

void formMarksChanges() {
  SettingsForm form;
  form.setSlicerKeys({text("filament_settings_id")});
  form.setKeys(table(), text("process"));
  const QJsonObject values{
      {text("layer_height"), 0.2}, {text("perimeters"), 3}, {text("seam_position"), text("nearest")}};
  // Without a library item: ↺ on each set value clears it, nothing marked.
  form.setValues(values);
  auto* only = form.findChild<QCheckBox*>(text("settingsChangedOnly"));
  auto* resetAll = form.findChild<QPushButton*>(text("settingsResetAll"));
  CHECK(only != nullptr && !only->isVisibleTo(&form));
  CHECK(resetAll != nullptr && !resetAll->isVisibleTo(&form));
  CHECK(form.changeLines().isEmpty());
  SettingField* walls = fieldOf(form, "perimeters");
  SettingField* layer = fieldOf(form, "layer_height");
  SettingField* seam = fieldOf(form, "seam_position");
  SettingField* thin = fieldOf(form, "thin_walls");
  SettingField* infill = fieldOf(form, "fill_density");
  if (only == nullptr || resetAll == nullptr || walls == nullptr || layer == nullptr || seam == nullptr ||
      thin == nullptr || infill == nullptr) {
    CHECK(false);
    return;
  }
  CHECK(walls->clearWidget() != nullptr && walls->clearWidget()->toolTip() == text("Reset"));
  auto* seams = seam->findChild<QComboBox*>();
  CHECK(seams != nullptr && seams->count() == 2 && seams->currentText() == text("Nearest"));
  CHECK(!form.keyShown(text("thin_walls"))); // advanced and unset

  // A copy with a changed, an added and a cleared (advanced) setting.
  const LibraryChanges changes = mitcad::libraryChangesOf(
      QJsonArray{change("seam_position", text("nearest"), QJsonValue()), change("perimeters", 3, 2),
                 change("thin_walls", QJsonValue(), true)},
      text("user"), text("Shop"));
  form.setValues(values, changes);
  QStringList lines = form.changeLines();
  CHECK(lineOf(lines, "marked") == text("seam_position, perimeters, thin_walls"));
  // The plural is the language's, so only the number and the item are read.
  CHECK(lineOf(lines, "header").startsWith(text("3 change")));
  CHECK(lineOf(lines, "header").endsWith(text("from My library's Shop")));
  CHECK(lineOf(lines, "tabs").startsWith(text("Quality (1) | Strength (2)")));
  CHECK(lineOf(lines, "notes") == text("none"));
  CHECK(resetAll->isVisibleTo(&form) && only->isVisibleTo(&form));
  CHECK(layer->clearWidget() == nullptr); // set, and as the library's
  CHECK(walls->clearWidget() != nullptr && walls->clearWidget()->toolTip() == text("Back to My library's value: 2"));
  CHECK(seam->clearWidget() != nullptr &&
        seam->clearWidget()->toolTip() == text("Back to My library's value: Slicer default"));

  // ↺ gives the library's value; Slicer default in a drop-down clears.
  QString committedKey;
  QJsonValue committed;
  QObject::connect(&form, &SettingsForm::valueChanged, &form, [&](const QString& name, const QJsonValue& value) {
    committedKey = name;
    committed = value;
  });
  static_cast<QToolButton*>(walls->clearWidget())->click();
  CHECK(committedKey == text("perimeters") && committed == QJsonValue(2));
  static_cast<QToolButton*>(thin->clearWidget())->click();
  CHECK(committedKey == text("thin_walls") && committed == QJsonValue(true));
  CHECK(seams->count() == 3 && seams->itemText(0) == text("Slicer default"));
  CHECK(seams->currentText() == text("Nearest"));
  emit seams->activated(0);
  CHECK(committedKey == text("seam_position") && committed.isNull());
  auto* yesNo = thin->findChild<QComboBox*>();
  CHECK(yesNo != nullptr && yesNo->count() == 3 && yesNo->currentIndex() == -1); // cleared here
  committedKey.clear();
  if (yesNo != nullptr) {
    emit yesNo->activated(0); // unset already: nothing to clear
    CHECK(committedKey.isEmpty() && yesNo->currentIndex() == -1);
    emit yesNo->activated(2);
    CHECK(committedKey == text("thin_walls") && committed == QJsonValue(false));
  }

  // Changed only: the changed rows of the tab, with the library's values.
  only->setChecked(true);
  CHECK(form.keyShown(text("seam_position")) && !form.keyShown(text("layer_height")));
  lines = form.changeLines();
  CHECK(lineOf(lines, "tabs") == text("Quality (1) | Strength (2)"));
  CHECK(lineOf(lines, "listed") == text("seam_position"));
  CHECK(lineOf(lines, "notes") == text("seam_position = My library: Slicer default; perimeters = My library: 2; "
                                       "thin_walls = My library: Yes"));
  // The tab's last change reset: on to the next tab with changes.
  QJsonObject after = values;
  after.remove(text("seam_position"));
  form.setValues(after, mitcad::libraryChangesOf(QJsonArray{change("perimeters", 3, 2)}, text("user"),
                                                 text("Shop")));
  lines = form.changeLines();
  CHECK(lineOf(lines, "listed") == text("perimeters"));
  CHECK(lineOf(lines, "tabs") == text("Strength (1)"));
  CHECK(seam->clearWidget() == nullptr);
  // The last one reset: nothing left to list, and an undo brings it back.
  form.setValues(after, mitcad::libraryChangesOf(QJsonArray(), text("user"), text("Shop")));
  lines = form.changeLines();
  CHECK(lineOf(lines, "listed") == text("none") && lineOf(lines, "header") == text("none"));
  CHECK(only->isVisibleTo(&form) && !resetAll->isVisibleTo(&form));
  CHECK(lineOf(lines, "tabs") == text("Strength")); // which says so
  CHECK(saysNoChanges(form));
  form.setValues(values, changes);
  CHECK(lineOf(form.changeLines(), "listed") == text("perimeters, thin_walls"));
  CHECK(!saysNoChanges(form));

  // Reset All: every change's library value at once.
  QJsonObject all;
  QObject::connect(&form, &SettingsForm::resetAllRequested, &form, [&all](const QJsonObject& given) { all = given; });
  resetAll->click();
  CHECK(all.size() == 3 && all.value(text("perimeters")) == QJsonValue(2));
  CHECK(all.value(text("seam_position")).isNull() && all.value(text("thin_walls")) == QJsonValue(true));

  // An item without a library item again: all of its settings, as before.
  form.setValues(values);
  CHECK(!only->isVisibleTo(&form) && form.changeLines().isEmpty());
  CHECK(seams->count() == 2 && seams->currentText() == text("Nearest"));
  CHECK(form.keyShown(text("layer_height")) || form.keyShown(text("perimeters")));
  CHECK(walls->clearWidget() != nullptr && walls->clearWidget()->toolTip() == text("Reset"));
}

// With a window's own tab (Materials' General) the last change's reset
// leaves the print settings' tab too, which says that nothing is changed.
void changedOnlyBesideAGeneralTab() {
  SettingsForm form;
  form.setGeneralPage(new QWidget, text("General"));
  form.setKeys(table(), text("process"));
  const QJsonObject values{{text("perimeters"), 3}};
  const LibraryChanges none = mitcad::libraryChangesOf(QJsonArray(), text("mitcad"), text("Shop"));
  form.setValues(values,
                 mitcad::libraryChangesOf(QJsonArray{change("perimeters", 3, 2)}, text("mitcad"), text("Shop")));
  auto* only = form.findChild<QCheckBox*>(text("settingsChangedOnly"));
  auto* tabs = form.findChild<QTabBar*>();
  CHECK(only != nullptr && tabs != nullptr);
  if (only == nullptr || tabs == nullptr) {
    return;
  }
  only->setChecked(true);
  CHECK(lineOf(form.changeLines(), "tabs") == text("General | Strength (1)"));
  CHECK(lineOf(form.changeLines(), "listed") == text("perimeters"));
  form.setValues(values, none);
  CHECK(lineOf(form.changeLines(), "tabs") == text("General | Strength"));
  CHECK(tabs->currentIndex() == 1 && saysNoChanges(form));
  // General has its own fields; the switch goes to the line from there.
  tabs->setCurrentIndex(0);
  CHECK(!saysNoChanges(form));
  only->setChecked(false);
  CHECK(tabs->currentIndex() == 0 && !saysNoChanges(form));
  only->setChecked(true);
  CHECK(tabs->currentIndex() == 1 && saysNoChanges(form));
  only->setChecked(false);
  CHECK(!saysNoChanges(form) && form.keyShown(text("perimeters")));
}

// Clicks `opener` and, in the dialog it runs, Slicer default; false when the
// dialog has none (it is then closed).
bool chooseSlicerDefault(QPushButton* opener) {
  bool found = false;
  QTimer::singleShot(0, [&found] {
    auto* dialog = qobject_cast<QDialog*>(QApplication::activeModalWidget());
    if (dialog == nullptr) {
      return;
    }
    if (auto* button = dialog->findChild<QPushButton*>(text("slicerDefault"))) {
      found = true;
      button->click();
    } else {
      dialog->reject();
    }
  });
  opener->click();
  return found;
}

// The color picker's and the outline dialog's Slicer default clear.
void dialogsOfferSlicerDefault() {
  const mitcad::PrintKeyTable keys(
      QJsonObject{{text("keys"), QJsonArray{key("shade", "Shade", "color", "quality", false),
                                            key("bed", "Bed", "points", "strength", false)}}});
  const QJsonArray bed{QJsonArray{0, 0}, QJsonArray{200, 0}, QJsonArray{200, 180}, QJsonArray{0, 180}};
  const QJsonObject values{{text("shade"), text("#102030")}, {text("bed"), bed}};
  SettingsForm form;
  form.setKeys(keys, text("process"));
  int commits = 0;
  QString committedKey;
  QJsonValue committed;
  QObject::connect(&form, &SettingsForm::valueChanged, &form, [&](const QString& name, const QJsonValue& value) {
    ++commits;
    committedKey = name;
    committed = value;
  });
  SettingField* shade = fieldOf(form, "shade");
  SettingField* outline = fieldOf(form, "bed");
  auto* swatch = shade != nullptr ? shade->findChild<QPushButton*>() : nullptr;
  auto* edit = outline != nullptr ? outline->findChild<QPushButton*>() : nullptr;
  CHECK(swatch != nullptr && edit != nullptr);
  if (swatch == nullptr || edit == nullptr) {
    return;
  }
  // Without a library item ↺ clears, and the dialog has no such button.
  form.setValues(values);
  CHECK(!chooseSlicerDefault(edit) && commits == 0);
  // Set as in the library: each is cleared in the copy.
  form.setValues(values, mitcad::libraryChangesOf(QJsonArray(), text("user"), text("Shop")));
  CHECK(chooseSlicerDefault(edit));
  CHECK(commits == 1 && committedKey == text("bed") && committed.isNull());
  CHECK(chooseSlicerDefault(swatch));
  CHECK(commits == 2 && committedKey == text("shade") && committed.isNull());
}

void slicerRowsGoBackToTheirOwnName() {
  SettingsForm form;
  form.setSlicerKeys({text("filament_settings_id")});
  form.setKeys(table(), text("process"));
  const QJsonObject names{{text("bambu_studio"), text("Generic PLA")}, {text("prusaslicer"), text("Mine")}};
  form.setValues(QJsonObject{{text("filament_settings_id"), names}},
                 mitcad::libraryChangesOf(
                     QJsonArray{change("filament_settings_id", text("Mine"), text("Theirs"), "prusaslicer")},
                     text("user"), text("Shop")));
  CHECK(lineOf(form.changeLines(), "marked") == text("filament_settings_id.prusaslicer"));
  SettingField* prusa = fieldOf(form, "filament_settings_id", "prusaslicer");
  CHECK(prusa != nullptr && prusa->clearWidget() != nullptr);
  if (prusa == nullptr || prusa->clearWidget() == nullptr) {
    return;
  }
  CHECK(prusa->clearWidget()->toolTip() == text("Back to My library's value: Theirs"));
  QJsonValue committed;
  QObject::connect(&form, &SettingsForm::valueChanged, &form,
                   [&committed](const QString&, const QJsonValue& value) { committed = value; });
  static_cast<QToolButton*>(prusa->clearWidget())->click();
  CHECK(committed == QJsonValue(QJsonObject{{text("bambu_studio"), text("Generic PLA")},
                                            {text("prusaslicer"), text("Theirs")}}));
}

void pickersKnowAChangedCopy() {
  mitcad::LibraryItem copy;
  copy.kind = text("process");
  copy.place = text("user");
  copy.id = text("shop");
  copy.name = text("Shop");
  copy.changes = mitcad::libraryChangesOf(QJsonArray{change("perimeters", 3, 2)}, text("user"), text("Shop"));
  mitcad::LibraryItem same = copy;
  same.id = text("same");
  same.name = text("Zeta");
  same.changes = mitcad::libraryChangesOf(QJsonArray(), text("user"), text("Zeta"));
  const auto rows = mitcad::profilePickerRows({copy, same}, text("process"));
  CHECK(rows.size() == 2);
  if (rows.size() == 2) {
    CHECK(rows.at(0).name == text("Shop") && rows.at(0).changed); // the name as stored
    CHECK(rows.at(1).name == text("Zeta") && !rows.at(1).changed);
    mitcad::ProfilePickerRow reset = rows.at(0);
    reset.changed = false;
    CHECK(!(reset == rows.at(0)));
  }
}

} // namespace

int libraryChangesTests() {
  const QVariant advanced = QSettings().value(text("print/advancedSettings"));
  QSettings().setValue(text("print/advancedSettings"), false);
  resetValues();
  sentencesNameThePlace();
  formMarksChanges();
  changedOnlyBesideAGeneralTab();
  dialogsOfferSlicerDefault();
  slicerRowsGoBackToTheirOwnName();
  pickersKnowAChangedCopy();
  if (advanced.isValid()) {
    QSettings().setValue(text("print/advancedSettings"), advanced);
  } else {
    QSettings().remove(text("print/advancedSettings"));
  }
  return failures;
}
MITCAD_UNIT_TEST(libraryChangesTests);
