// SPDX-License-Identifier: MIT
// An airfoil's profile rows (commands/AirfoilInputs.hpp, mitcad#6184) on a
// command state, with the model's answers given here: the model's own rules
// are tested in core/model-api/src/airfoil_profile.rs. A profile from a file
// (mitcad#6186) with files written here.
#include "UnitTests.hpp"
#include "commands/AirfoilInputs.hpp"
#include "framework/Command.hpp"

#include <cstdio>
#include <memory>
#include <stdexcept>

#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "airfoil_inputs.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::Built;
using mitcad::CommandContext;
using mitcad::CommandState;
using mitcad::InputDef;
using mitcad::ValueKind;
using namespace mitcad::cmd;

QString q(const char* text) { return QString::fromUtf8(text); }

// A model that knows NACA 2412 and a formula "Thick / 2" of 10 %.
class AirfoilModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& query) const override {
    const QString name = query.value(q("query")).toString();
    if (name == q("evaluate")) {
      const QString text = query.value(q("expression")).toString();
      return QJsonObject{{q("expression"), text == q("0.12") ? q("12 %") : text == q("0.02") ? q("2 %") : text}};
    }
    if (name == q("parameters")) {
      return QJsonArray{
          QJsonObject{{q("name"), q("d1")}, {q("owner"), q("F1")}, {q("expression"), q("0.02")}},
          QJsonObject{{q("name"), q("d2")}, {q("owner"), q("F1")}, {q("expression"), q("Thick / 2")}},
          QJsonObject{{q("name"), q("Place")}, {q("expression"), q("0.4")}}};
    }
    if (name != q("airfoil_profile")) {
      throw std::runtime_error("not answered");
    }
    if (query.contains(q("file"))) {
      return readFile(query.value(q("file")).toString());
    }
    const QJsonObject profile = query.value(q("profile")).toObject();
    const QString thickness = profile.value(q("thickness_ratio")).toString();
    if (!query.contains(q("designation"))) {
      const bool named = thickness == q("12 %") && profile.value(q("camber_ratio")) == q("2 %");
      return QJsonObject{{q("designation"), named ? QJsonValue(q("NACA 2412")) : QJsonValue()}};
    }
    if (query.value(q("designation")) != q("2412")) {
      throw std::runtime_error("a four-digit NACA code is four digits");
    }
    const bool formula = thickness.contains(q("Thick")) && !query.value(q("replace_formulas")).toBool();
    QJsonArray kept;
    if (formula) {
      kept.append(QJsonObject{{q("field"), q("thickness_ratio")},
                              {q("formula"), thickness},
                              {q("text"), q("10 %")},
                              {q("preset_text"), q("12 %")}});
    }
    return QJsonObject{{q("texts"), QJsonObject{{q("camber_ratio"), q("2 %")},
                                                {q("camber_position_ratio"), q("40 %")},
                                                {q("thickness_ratio"), formula ? thickness : q("12 %")}}},
                       {q("kept"), kept}};
  }
  // A section of 13 points called as the text's first line, unless the line
  // is no name.
  static QJsonObject readFile(const QString& text) {
    if (text.contains(q("0 5"))) {
      throw std::runtime_error("the file is not an airfoil: it is not closed");
    }
    const QString line = text.section(QLatin1Char('\n'), 0, 0);
    const QJsonValue name = line.contains(q("SECTION")) ? QJsonValue(line) : QJsonValue();
    QJsonObject profile{{q("type"), q("file")}, {q("points"), 13}, {q("deviation"), 1.2e-5},
                        {q("upper"), QJsonArray{line}}, {q("lower"), QJsonArray{}}};
    if (!name.isNull()) {
      profile.insert(q("name"), name);
    }
    return {{q("profile"), profile},
            {q("file"), QJsonObject{{q("name"), name},
                                    {q("points"), 13},
                                    {q("deviation"), 1.2e-5},
                                    {q("warnings"), text.contains(q("#")) ? QJsonArray{q("1 line was skipped")}
                                                                          : QJsonArray{}}}}};
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const mitcad::SelectionItem&) const override { return {}; }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return {}; }
};

const InputDef* row(const QVector<InputDef>& rows, const char* id) {
  for (const InputDef& input : rows) {
    if (input.id == q(id)) {
      return &input;
    }
  }
  return nullptr;
}

void start(CommandState& state, const QVector<InputDef>& rows) {
  for (const InputDef& input : rows) {
    if (input.type == InputDef::Type::Choice) {
      state.setChoice(input.id, input.defaultChoice);
    } else if (input.type != InputDef::Type::Note) {
      state.setText(input.id, input.defaultText);
    }
  }
}

// A value as the session keeps a typed one: its text and its expression.
void type(CommandState& state, const char* id, const char* text) {
  state.setText(q(id), q(text));
  state.setExpression(q(id), q(text));
}

void designationTests() {
  const AirfoilModel model;
  const QVector<InputDef> rows = airfoilProfileInputs(QString(), q("Profile"));
  CommandState state;
  start(state, rows);
  const InputDef* designation = row(rows, "designation");
  const InputDef* thickness = row(rows, "thickness_ratio");
  const InputDef* note = row(rows, "kept_formulas");
  CHECK(designation != nullptr && thickness != nullptr && note != nullptr);
  if (designation == nullptr || thickness == nullptr || note == nullptr) {
    return;
  }
  CHECK(thickness->valueKind == ValueKind::Ratio);
  // The heading is on the first row, and the types are to choose from.
  CHECK(rows.first().id == q("profile_type") && rows.first().heading == q("Profile"));
  CHECK(rows.first().visible(state) && designation->visible(state));

  // A formula stays, named with what it gives and what the code has.
  type(state, "camber_ratio", "0 %");
  type(state, "thickness_ratio", "Thick / 2");
  state.setText(q("designation"), q("2412"));
  designation->onChange(state, model);
  CHECK(state.text(q("camber_ratio")) == q("2 %"));
  CHECK(state.text(q("thickness_ratio")) == q("Thick / 2"));
  CHECK(note->visible(state));
  const mitcad::InputNote kept = note->noteFor(state);
  CHECK(kept.text == q("Thickness keeps its formula Thick / 2: 10\u00a0%, not the 12\u00a0% of 2412."));
  CHECK(kept.actions.size() == 1);
  // Its button puts the code's value in its place.
  note->onNoteEdit(0, state, model);
  CHECK(state.text(q("thickness_ratio")) == q("12 %"));
  CHECK(!note->visible(state));

  // A value changed by hand is no code's, and one again when it is back.
  type(state, "thickness_ratio", "12.5 %");
  thickness->onChange(state, model);
  CHECK(state.text(q("designation")).isEmpty());
  type(state, "thickness_ratio", "12 %");
  thickness->onChange(state, model);
  CHECK(state.text(q("designation")) == q("NACA 2412"));

  // A code that is none changes nothing and is not taken.
  state.setText(q("designation"), q("24"));
  designation->onChange(state, model);
  CHECK(state.text(q("thickness_ratio")) == q("12 %"));
  QJsonObject def;
  Built result;
  CHECK(!addAirfoilProfile(def, state, QString(), result));
  CHECK(result.input == q("designation"));
}

void twoProfileTests() {
  // A root and a tip side by side: no id of one is the other's.
  QVector<InputDef> rows = airfoilProfileInputs(q("root_"), q("Root"));
  const auto own = [](const CommandState& s) { return s.checked(q("own_tip")); };
  rows += airfoilProfileInputs(q("tip_"), q("Tip"), own);
  rows += airfoilTrailingEdgeInputs(QString());
  QStringList ids;
  for (const InputDef& input : rows) {
    CHECK(!ids.contains(input.id));
    ids << input.id;
  }
  CommandState state;
  start(state, rows);
  const InputDef* tip = row(rows, "tip_thickness_ratio");
  const InputDef* root = row(rows, "root_thickness_ratio");
  const InputDef* edge = row(rows, "trailing_edge_thickness");
  CHECK(tip != nullptr && root != nullptr && edge != nullptr);
  if (tip == nullptr || root == nullptr || edge == nullptr) {
    return;
  }
  CHECK(!tip->visible(state) && root->visible(state) && !edge->visible(state));
  state.setChecked(q("own_tip"), true);
  state.setChoice(q("trailing_edge"), q("custom"));
  CHECK(tip->visible(state) && edge->visible(state));
  type(state, "tip_thickness_ratio", "9 %");

  QJsonObject rootDef;
  QJsonObject tipDef;
  Built result;
  CHECK(addAirfoilProfile(rootDef, state, q("root_"), result));
  CHECK(addAirfoilProfile(tipDef, state, q("tip_"), result));
  const QJsonObject profile{{q("type"), q("naca_four_digit")},
                            {q("camber_ratio"), q("2 %")},
                            {q("camber_position_ratio"), q("40 %")},
                            {q("thickness_ratio"), q("12 %")}};
  CHECK(rootDef.value(q("profile")).toObject() == profile);
  CHECK(tipDef.value(q("profile")).toObject().value(q("thickness_ratio")) == q("9 %"));
  // One trailing edge for both, in the wing's own definition.
  CHECK(!rootDef.contains(q("trailing_edge")) && !tipDef.contains(q("trailing_edge")));
  QJsonObject wing;
  CHECK(addAirfoilTrailingEdge(wing, state, QString(), result));
  CHECK((wing.value(q("trailing_edge")).toObject() ==
         QJsonObject{{q("type"), q("custom")}, {q("thickness"), q("1 mm")}}));
}

void loadTests() {
  const AirfoilModel model;
  CommandState state;
  const QJsonObject stored{{q("profile"), QJsonObject{{q("type"), q("naca_four_digit")},
                                                      {q("camber_ratio"), q("d1")},
                                                      {q("camber_position_ratio"), q("Place")},
                                                      {q("thickness_ratio"), q("d2")}}},
                           {q("trailing_edge"), QJsonObject{{q("type"), q("sharp")}}}};
  loadAirfoilProfile(state, QString(), stored, q("F1"), model);
  loadAirfoilTrailingEdge(state, QString(), stored, q("F1"), model);
  // The sketch's own parameters by their expressions, in percent, with
  // their names; another's by its name.
  CHECK(state.text(q("camber_ratio")) == q("2 %"));
  CHECK(state.parameterName(q("camber_ratio")) == q("d1"));
  CHECK(state.text(q("camber_position_ratio")) == q("Place"));
  CHECK(state.parameterName(q("camber_position_ratio")).isEmpty());
  CHECK(state.text(q("thickness_ratio")) == q("Thick / 2"));
  CHECK(state.choice(q("trailing_edge")) == q("sharp"));
  CHECK(state.text(q("designation")).isEmpty());
}

// A file's path in place of the values: read once, its section the
// definition's, its deviation at the chord the panel has.
void fileTests() {
  const AirfoilModel model;
  const QVector<InputDef> rows = airfoilProfileInputs(q("root_"), q("Root"), nullptr, q("root_chord"));
  CommandState state;
  start(state, rows);
  const InputDef* file = row(rows, "root_file");
  const InputDef* choose = row(rows, "root_choose_file");
  const InputDef* note = row(rows, "root_file_section");
  const InputDef* thickness = row(rows, "root_thickness_ratio");
  const InputDef* designation = row(rows, "root_designation");
  CHECK(file != nullptr && choose != nullptr && note != nullptr && thickness != nullptr && designation != nullptr);
  if (file == nullptr || choose == nullptr || note == nullptr || thickness == nullptr || designation == nullptr) {
    return;
  }
  CHECK(!file->visible(state) && !choose->visible(state));
  state.setChoice(q("root_profile_type"), q("file"));
  CHECK(file->visible(state) && choose->visible(state));
  CHECK(!thickness->visible(state) && !designation->visible(state));
  CHECK(choose->noteFor(state).actions.size() == 1 && note->noteFor(state).isEmpty());
  QJsonObject def;
  Built result;
  // Nothing chosen yet is a step to take, no fault.
  CHECK(!addAirfoilProfile(def, state, q("root_"), result));
  CHECK(result.asks && result.input == q("root_file"));

  const QTemporaryDir folder;
  const auto written = [&folder](const char* name, const char* text) {
    const QString path = folder.filePath(q(name));
    QFile out(path);
    CHECK(out.open(QIODevice::WriteOnly) && out.write(text) > 0);
    return path;
  };
  const auto choosePath = [&](const QString& path) {
    state.setText(q("root_file"), QDir::toNativeSeparators(path));
    file->onChange(state, model);
  };
  choosePath(written("one.dat", "ROOT SECTION\n1 0\n"));
  state.setValue(q("root_chord"), 300.0);
  CHECK(addAirfoilProfile(def, state, q("root_"), result));
  const QJsonObject one = def.value(q("profile")).toObject();
  CHECK(one.value(q("type")) == q("file") && one.value(q("name")) == q("ROOT SECTION"));
  CHECK(!def.value(q("profile")).toObject().contains(q("path")));
  CHECK(note->noteFor(state).text ==
        q("ROOT SECTION: 13 point(s).\nThe curves follow them within 0.0036\u00a0mm, 0.0012\u00a0% of the chord."));
  CHECK(note->noteFor(state).notice.isEmpty());
  CHECK(airfoilProfileText(state, q("root_")) == q("file ROOT SECTION"));
  state.setValue(q("root_chord"), 400.0);
  CHECK(note->noteFor(state).text.contains(q("within 0.0048\u00a0mm")));

  // Without a title the file's name; what the reader skipped is a warning.
  choosePath(written("other wing.dat", "1 0 # end\n0 0\n"));
  CHECK(addAirfoilProfile(def, state, q("root_"), result));
  CHECK(def.value(q("profile")).toObject().value(q("name")) == q("other wing"));
  CHECK(note->noteFor(state).notice.contains(q("skipped")));
  CHECK(note->noteFor(state).noticeLevel == mitcad::NoticeLevel::Warning);

  // A refused and a missing file are told at the path, and take nothing.
  choosePath(written("bad.dat", "0 0\n0 5\n"));
  CHECK(!addAirfoilProfile(def, state, q("root_"), result));
  CHECK(!result.asks && result.input == q("root_file") && result.error.contains(q("not an airfoil")));
  CHECK(note->noteFor(state).isEmpty());
  choosePath(folder.filePath(q("none.dat")));
  CHECK(!addAirfoilProfile(def, state, q("root_"), result));
  CHECK(result.error.startsWith(q("There is no file ")));

  // An edit starts from the stored section, without its file; another file
  // replaces it and clearing the path returns to it.
  loadAirfoilProfile(state, q("root_"), {{q("profile"), one}}, q("F1"), model);
  CHECK(state.choice(q("root_profile_type")) == q("file") && state.text(q("root_file")).isEmpty());
  CHECK(note->noteFor(state).text.startsWith(q("ROOT SECTION: 13 point(s).")));
  CHECK(addAirfoilProfile(def, state, q("root_"), result) && def.value(q("profile")).toObject() == one);
  choosePath(folder.filePath(q("other wing.dat")));
  CHECK(addAirfoilProfile(def, state, q("root_"), result) && def.value(q("profile")).toObject() != one);
  choosePath(QString());
  CHECK(addAirfoilProfile(def, state, q("root_"), result) && def.value(q("profile")).toObject() == one);
}

} // namespace

int airfoilInputsTests() {
  failures = 0;
  designationTests();
  twoProfileTests();
  loadTests();
  fileTests();
  if (failures == 0) {
    std::printf("airfoil inputs tests passed\n");
  }
  return failures;
}
MITCAD_UNIT_TEST(airfoilInputsTests);
