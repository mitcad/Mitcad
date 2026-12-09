// SPDX-License-Identifier: MIT
// The Hole panel's user presets (mitcad#3865, commands/HolePresets.hpp):
// - the fields a preset keeps are the panel's choices, checks and values
//   but those left out (the placement, the bodies cut), in the panel's
//   order;
// - a state's preset holds physical values with their units (mm,
//   degrees), not the texts or expressions typed; an empty field is left
//   out;
// - applied in another state it sets only its fields (the placement, the
//   picked items and the bodies stay), the lengths shown in the design's
//   unit (inches) at the same physical length;
// - two presets saved, read back by another settings object on the same
//   file (another design, after a restart), renamed and deleted, in the
//   order saved; a hole's own values do not depend on the preset;
// - a name that is empty, too long, reserved or another preset's (case
//   ignored) is refused in words;
// - the User Preset row's "None" is translated, a preset's name never,
//   also one that is a translated choice word (mitcad#3934).
#include "UnitTests.hpp"

#include <cmath>
#include <cstdio>
#include <limits>
#include <memory>
#include <stdexcept>
#include <utility>

#include <QCoreApplication>
#include <QJsonObject>
#include <QPair>
#include <QSet>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QTranslator>
#include <QVector>

#include "commands/HolePresets.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "hole_presets.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandContext;
using mitcad::CommandState;
using mitcad::InputDef;
using mitcad::ValueKind;
using mitcad::cmd::applyHolePreset;
using mitcad::cmd::HolePresetField;
using mitcad::cmd::holePresetFields;
using mitcad::cmd::holePresetNameProblem;
using mitcad::cmd::holePresetOf;
using mitcad::cmd::HolePresetStore;

constexpr double kDegree = 3.14159265358979323846 / 180.0;

bool same(double a, double b) { return std::abs(a - b) < 1e-9; }

// A design in a length unit; it answers no query.
class UnitModel : public CommandContext {
public:
  explicit UnitModel(QString unit) : m_unit(std::move(unit)) {}
  QJsonValue query(const QJsonObject&) const override { throw std::runtime_error("not answered"); }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const mitcad::SelectionItem&) const override { return {}; }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return {}; }
  QString lengthUnit() const override { return m_unit; }

private:
  QString m_unit;
};

// A few of the Hole panel's inputs, as holeCommand has them.
QVector<InputDef> holeInputs() {
  return {
      mitcad::choiceInput(QStringLiteral("hole_preset"), QStringLiteral("User Preset"), {}, QStringLiteral("__none")),
      mitcad::choiceInput(QStringLiteral("placement"), QStringLiteral("Placement"), {}, QStringLiteral("face")),
      mitcad::selectionInput(QStringLiteral("at"), QStringLiteral("Place On"), mitcad::SelectKind::Face, 1, 1),
      mitcad::choiceInput(QStringLiteral("tap"), QStringLiteral("Hole Tap Type"), {}, QStringLiteral("simple")),
      mitcad::choiceInput(QStringLiteral("clearance_size"), QStringLiteral("Screw Size"), {}, QStringLiteral("M6")),
      mitcad::choiceInput(QStringLiteral("clearance_fit"), QStringLiteral("Fit"), {}, QStringLiteral("normal")),
      mitcad::valueInput(QStringLiteral("diameter"), QStringLiteral("Diameter"), ValueKind::Length,
                         QStringLiteral("6 mm")),
      mitcad::valueInput(QStringLiteral("depth"), QStringLiteral("Depth"), ValueKind::Length, QStringLiteral("10 mm")),
      mitcad::valueInput(QStringLiteral("tip_angle"), QStringLiteral("Drill Point Angle"), ValueKind::Angle,
                         QStringLiteral("118 deg")),
      mitcad::valueInput(QStringLiteral("taper"), QStringLiteral("Taper Angle"), ValueKind::Angle,
                         QStringLiteral("0 deg")),
      mitcad::checkInput(QStringLiteral("modeled"), QStringLiteral("Modeled")),
      mitcad::selectionInput(QStringLiteral("objects"), QStringLiteral("Objects to Cut"), mitcad::SelectKind::Body, 0,
                             0),
  };
}

// An M3 heat-set insert's hole as the panel fills it: 4 mm, 6.7 deep,
// the Coarse fit typed as 4.1 mm through a parameter.
CommandState insertState() {
  CommandState state;
  state.setChoice(QStringLiteral("hole_preset"), QStringLiteral("__none"));
  state.setChoice(QStringLiteral("placement"), QStringLiteral("face"));
  state.setChoice(QStringLiteral("tap"), QStringLiteral("insert"));
  state.setChoice(QStringLiteral("clearance_size"), QStringLiteral("M3"));
  state.setChoice(QStringLiteral("clearance_fit"), QStringLiteral("coarse"));
  state.setText(QStringLiteral("diameter"), QStringLiteral("insert_hole"));
  state.setValue(QStringLiteral("diameter"), 4.1);
  state.setText(QStringLiteral("depth"), QStringLiteral("6.7 mm"));
  state.setValue(QStringLiteral("depth"), 6.7);
  state.setText(QStringLiteral("tip_angle"), QStringLiteral("118 deg"));
  state.setValue(QStringLiteral("tip_angle"), 118.0 * kDegree);
  // An empty field: no value.
  state.setText(QStringLiteral("taper"), QString());
  state.setValue(QStringLiteral("taper"), std::numeric_limits<double>::quiet_NaN());
  state.setChecked(QStringLiteral("modeled"), false);
  return state;
}

void fieldTests() {
  const QSet<QString> leftOut{QStringLiteral("hole_preset"), QStringLiteral("placement")};
  const QVector<HolePresetField> fields = holePresetFields(holeInputs(), leftOut);
  QStringList ids;
  for (const HolePresetField& field : fields) {
    ids << field.id;
  }
  CHECK(ids == QStringList({QStringLiteral("tap"), QStringLiteral("clearance_size"), QStringLiteral("clearance_fit"),
                            QStringLiteral("diameter"), QStringLiteral("depth"), QStringLiteral("tip_angle"),
                            QStringLiteral("taper"), QStringLiteral("modeled")}));
  CHECK(fields.at(5).kind == ValueKind::Angle);
}

void presetTests() {
  const QVector<HolePresetField> fields =
      holePresetFields(holeInputs(), {QStringLiteral("hole_preset"), QStringLiteral("placement")});
  const QJsonObject preset = holePresetOf(insertState(), fields);
  const QJsonObject choices = preset.value(QStringLiteral("choices")).toObject();
  const QJsonObject values = preset.value(QStringLiteral("values")).toObject();
  CHECK(choices.value(QStringLiteral("tap")).toString() == QStringLiteral("insert"));
  CHECK(choices.value(QStringLiteral("clearance_fit")).toString() == QStringLiteral("coarse"));
  CHECK(!choices.contains(QStringLiteral("placement")));
  // The parameter's value, 4.1 mm, not its name; the angle in degrees.
  CHECK(values.value(QStringLiteral("diameter")).toObject() ==
        QJsonObject({{QStringLiteral("value"), 4.1}, {QStringLiteral("unit"), QStringLiteral("mm")}}));
  CHECK(same(values.value(QStringLiteral("tip_angle")).toObject().value(QStringLiteral("value")).toDouble(), 118.0));
  CHECK(values.value(QStringLiteral("tip_angle")).toObject().value(QStringLiteral("unit")).toString() ==
        QStringLiteral("deg"));
  CHECK(!values.contains(QStringLiteral("taper")));
  CHECK(preset.value(QStringLiteral("checks")).toObject().value(QStringLiteral("modeled")) == QJsonValue(false));

  // Applied in a design in inches, to a hole placed on a face with bodies
  // picked: those stay; the lengths at the same physical length.
  const UnitModel inches(QStringLiteral("in"));
  CommandState other;
  other.setChoice(QStringLiteral("placement"), QStringLiteral("sketch"));
  other.setChoice(QStringLiteral("tap"), QStringLiteral("simple"));
  mitcad::SelectionItem face;
  face.kind = mitcad::SelectKind::Face;
  face.name = QStringLiteral("F1:top");
  other.setItems(QStringLiteral("at"), {face});
  mitcad::SelectionItem body;
  body.kind = mitcad::SelectKind::Body;
  body.name = QStringLiteral("F1.b0");
  other.setItems(QStringLiteral("objects"), {body});
  const QStringList set = applyHolePreset(preset, fields, other, inches);
  CHECK(set.contains(QStringLiteral("tap")) && set.contains(QStringLiteral("diameter")));
  CHECK(!set.contains(QStringLiteral("taper")));
  CHECK(other.choice(QStringLiteral("placement")) == QStringLiteral("sketch"));
  CHECK(other.items(QStringLiteral("at")).size() == 1 &&
        other.items(QStringLiteral("at")).first().name == QStringLiteral("F1:top"));
  CHECK(other.items(QStringLiteral("objects")).size() == 1);
  CHECK(other.choice(QStringLiteral("tap")) == QStringLiteral("insert"));
  CHECK(other.choice(QStringLiteral("clearance_size")) == QStringLiteral("M3"));
  CHECK(other.choice(QStringLiteral("clearance_fit")) == QStringLiteral("coarse"));
  // 4.1 mm is 0.161417 in; 6.7 mm 0.263780 in; the value in mm.
  CHECK(other.text(QStringLiteral("diameter")) == QStringLiteral("0.161417 in"));
  CHECK(other.expression(QStringLiteral("diameter")) == QStringLiteral("0.161417 in"));
  CHECK(same(other.value(QStringLiteral("diameter")), 4.1));
  CHECK(other.text(QStringLiteral("depth")) == QStringLiteral("0.26378 in"));
  CHECK(same(other.value(QStringLiteral("depth")), 6.7));
  CHECK(other.text(QStringLiteral("tip_angle")) == QStringLiteral("118") + QChar(0x00B0));
  CHECK(same(other.value(QStringLiteral("tip_angle")), 118.0 * kDegree));

  // In millimetres as stored; a unit not known is left alone.
  const UnitModel mm(QStringLiteral("mm"));
  CommandState metric;
  QJsonObject odd = preset;
  QJsonObject oddValues = values;
  oddValues.insert(QStringLiteral("depth"),
                   QJsonObject{{QStringLiteral("value"), 3.0}, {QStringLiteral("unit"), QStringLiteral("furlong")}});
  odd.insert(QStringLiteral("values"), oddValues);
  applyHolePreset(odd, fields, metric, mm);
  CHECK(metric.text(QStringLiteral("diameter")) == QStringLiteral("4.1 mm"));
  CHECK(metric.text(QStringLiteral("depth")).isEmpty());
}

void storeTests() {
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString file = directory.filePath(QStringLiteral("presets.ini"));
  const QVector<HolePresetField> fields = holePresetFields(holeInputs(), {});
  const QJsonObject insert = holePresetOf(insertState(), fields);
  CommandState clearance = insertState();
  clearance.setChoice(QStringLiteral("tap"), QStringLiteral("clearance"));
  clearance.setChoice(QStringLiteral("clearance_size"), QStringLiteral("M6"));
  const QJsonObject screw = holePresetOf(clearance, fields);
  {
    QSettings settings(file, QSettings::IniFormat);
    HolePresetStore store(settings);
    CHECK(store.names().isEmpty());
    store.save(QStringLiteral("M3 insert, loose"), insert);
    store.save(QStringLiteral("M6 clearance"), screw);
  }
  {
    // Another design, after a restart: the same file read again.
    QSettings settings(file, QSettings::IniFormat);
    HolePresetStore store(settings);
    CHECK(store.names() == QStringList({QStringLiteral("M3 insert, loose"), QStringLiteral("M6 clearance")}));
    CHECK(store.preset(QStringLiteral("M3 insert, loose")) == insert);
    CHECK(store.preset(QStringLiteral("M6 clearance")) == screw);
    CHECK(store.preset(QStringLiteral("M4")).isEmpty());
    // Renamed in its place; not onto another's name.
    CHECK(store.rename(QStringLiteral("M3 insert, loose"), QStringLiteral("Printed M3")));
    CHECK(!store.rename(QStringLiteral("Printed M3"), QStringLiteral("M6 clearance")));
    CHECK(!store.rename(QStringLiteral("M4"), QStringLiteral("M5")));
    CHECK(store.names() == QStringList({QStringLiteral("Printed M3"), QStringLiteral("M6 clearance")}));
    CHECK(store.preset(QStringLiteral("Printed M3")) == insert);
    // Saved again under its name: replaced in its place.
    store.save(QStringLiteral("Printed M3"), screw);
    CHECK(store.names() == QStringList({QStringLiteral("Printed M3"), QStringLiteral("M6 clearance")}));
    CHECK(store.preset(QStringLiteral("Printed M3")) == screw);
    store.save(QStringLiteral("Printed M3"), insert);
    // A hole made from it keeps its own values: applying copies them.
    CommandState hole;
    applyHolePreset(store.preset(QStringLiteral("Printed M3")), fields, hole, UnitModel(QStringLiteral("mm")));
    CHECK(store.remove(QStringLiteral("Printed M3")));
    CHECK(!store.remove(QStringLiteral("Printed M3")));
    CHECK(same(hole.value(QStringLiteral("diameter")), 4.1));
    CHECK(hole.text(QStringLiteral("depth")) == QStringLiteral("6.7 mm"));
  }
  {
    QSettings settings(file, QSettings::IniFormat);
    CHECK(HolePresetStore(settings).names() == QStringList({QStringLiteral("M6 clearance")}));
  }
}

void nameTests() {
  const QStringList names{QStringLiteral("Printed M3"), QStringLiteral("M6 clearance")};
  CHECK(holePresetNameProblem(QStringLiteral("M4 insert"), names).isEmpty());
  CHECK(holePresetNameProblem(QStringLiteral("  "), names) == QStringLiteral("Enter a name for the preset"));
  CHECK(holePresetNameProblem(QStringLiteral("printed m3"), names) ==
        QStringLiteral("Another preset has this name; choose another"));
  // Renaming a preset to its own name in other capitals.
  CHECK(holePresetNameProblem(QStringLiteral("Printed M3"), names, QStringLiteral("Printed M3")).isEmpty());
  CHECK(holePresetNameProblem(QStringLiteral("__none"), names) ==
        QStringLiteral("Start the name with a letter or a digit"));
  CHECK(holePresetNameProblem(QString(61, QLatin1Char('x')), names).startsWith(QStringLiteral("Use a shorter name")));
}

// A language that translates every text, in every context, as its source
// in brackets: a label that went through a catalogue shows it.
class BracketTranslator : public QTranslator {
public:
  QString translate(const char* /*context*/, const char* source, const char* /*disambiguation*/,
                    int /*n*/) const override {
    return QStringLiteral("[%1]").arg(QString::fromUtf8(source));
  }
  bool isEmpty() const override { return false; }
};

// mitcad#3934: the User Preset row lists "None" in the interface language
// and each preset under its name exactly as saved, also a name that is a
// translated choice word ("None", "Normal", "Clearance").
void choiceLabelTests() {
  const QString noPreset = QStringLiteral("__none");
  const QStringList names{QStringLiteral("None"), QStringLiteral("Normal"), QStringLiteral("Clearance"),
                          QStringLiteral("M3 insert")};
  using Options = QVector<QPair<QString, QString>>;
  const Options english = mitcad::cmd::holePresetChoices(names, noPreset);
  CHECK(english == Options({{noPreset, QStringLiteral("None")},
                            {QStringLiteral("None"), QStringLiteral("None")},
                            {QStringLiteral("Normal"), QStringLiteral("Normal")},
                            {QStringLiteral("Clearance"), QStringLiteral("Clearance")},
                            {QStringLiteral("M3 insert"), QStringLiteral("M3 insert")}}));

  BracketTranslator language;
  CHECK(QCoreApplication::installTranslator(&language));
  // The language translates these words as choices.
  CHECK(QCoreApplication::translate("Choice", "Normal") == QStringLiteral("[Normal]"));
  CHECK(QCoreApplication::translate("Choice", "Clearance") == QStringLiteral("[Clearance]"));
  const Options shown = mitcad::cmd::holePresetChoices(names, noPreset);
  CHECK(shown.size() == names.size() + 1);
  if (shown.size() == names.size() + 1) {
    // The built-in entry is translated.
    CHECK(shown.at(0).first == noPreset);
    CHECK(shown.at(0).second == QStringLiteral("[None]"));
    // Each preset keeps its value and its label as saved.
    for (int i = 0; i < names.size(); ++i) {
      CHECK(shown.at(i + 1).first == names.at(i));
      CHECK(shown.at(i + 1).second == names.at(i));
    }
  }
  QCoreApplication::removeTranslator(&language);
}

} // namespace

int holePresetsTests() {
  failures = 0;
  fieldTests();
  presetTests();
  storeTests();
  nameTests();
  choiceLabelTests();
  if (failures == 0) {
    std::printf("hole presets tests passed\n");
  }
  return failures;
}
MITCAD_UNIT_TEST(holePresetsTests);
