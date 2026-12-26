// SPDX-License-Identifier: MIT
// The NACA families in an airfoil's profile rows (commands/AirfoilFamilies.hpp,
// mitcad#6187) on a command state, with the model's answers given here: the
// model's own rules are tested in core/sketch/src/airfoil/families_tests.rs
// and core/model-api/src/airfoil_profile.rs.
#include "UnitTests.hpp"
#include "commands/AirfoilFamilies.hpp"
#include "commands/AirfoilInputs.hpp"
#include "framework/Command.hpp"

#include <algorithm>
#include <cstdio>
#include <memory>
#include <stdexcept>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "airfoil_families.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::Built;
using mitcad::CommandContext;
using mitcad::CommandState;
using mitcad::InputDef;
using namespace mitcad::cmd;

QString q(const char* text) { return QString::fromUtf8(text); }

QStringList ids(const char* text) { return q(text).split(QLatin1Char(' ')); }

// A profile of the type `id` with the rows' first values, those `from` has
// instead.
QJsonObject started(const QString& id, const QJsonObject& from) {
  QJsonObject profile{{q("type"), id}};
  for (const AirfoilType& type : airfoilTypes()) {
    if (type.id != id) {
      continue;
    }
    for (const AirfoilField& field : type.fields) {
      if (field.check) {
        profile.insert(field.id, false);
      } else {
        profile.insert(field.id, field.options.empty() && from.contains(field.id) ? from.value(field.id)
                                                                                  : QJsonValue(field.initial));
      }
    }
  }
  return profile;
}

// A model whose only formulas have a letter first, and whose designations
// are 23112 and 2412.
class FamilyModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& query) const override {
    if (query.value(q("query")) == q("parameters")) {
      return QJsonArray{};
    }
    if (query.value(q("query")) != q("airfoil_profile")) {
      throw std::runtime_error("not answered");
    }
    const QJsonObject before = query.value(q("profile")).toObject();
    QJsonObject profile = before;
    const QString code = query.value(q("designation")).toString();
    const QString family = code == q("23112")  ? q("naca_five_digit")
                           : code == q("2412") ? q("naca_four_digit")
                                               : query.value(q("family")).toString();
    if (!code.isEmpty() && family.isEmpty()) {
      throw std::runtime_error("no such code");
    }
    // An airfoil file takes the place of the values, whatever they are.
    const bool file = family == q("file");
    if (!family.isEmpty() && !file) {
      profile = started(family, before);
    }
    QJsonArray kept;
    if (!code.isEmpty()) {
      const QJsonObject preset = started(family, {});
      for (const QString& field : preset.keys()) {
        if (field != q("type") && formula(profile.value(field)) && !query.value(q("replace_formulas")).toBool()) {
          kept.append(QJsonObject{{q("field"), field},
                                  {q("formula"), profile.value(field)},
                                  {q("preset_text"), preset.value(field)}});
        } else {
          profile.insert(field, preset.value(field));
        }
      }
      if (code == q("23112")) {
        profile.insert(q("reflexed"), true);
      }
    }
    QJsonArray dropped;
    for (const QString& field : before.keys()) {
      if ((file || !profile.contains(field)) && formula(before.value(field))) {
        dropped.append(QJsonObject{{q("field"), field}, {q("formula"), before.value(field)}});
      }
    }
    return QJsonObject{{q("profile"), profile},
                       {q("texts"), profile},
                       {q("kept"), kept},
                       {q("dropped"), dropped},
                       {q("designation"), QJsonValue()}};
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const mitcad::SelectionItem&) const override { return {}; }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return {}; }

private:
  static bool formula(const QJsonValue& value) {
    const QString text = value.toString();
    return !text.isEmpty() && text.front().isLetter();
  }
};

const InputDef& row(const QVector<InputDef>& rows, const char* id) {
  const auto found = std::find_if(rows.begin(), rows.end(), [id](const InputDef& input) { return input.id == q(id); });
  if (found == rows.end()) {
    throw std::runtime_error(id);
  }
  return *found;
}

void start(CommandState& state, const QVector<InputDef>& rows) {
  for (const InputDef& input : rows) {
    if (input.type == InputDef::Type::Choice) {
      state.setChoice(input.id, input.defaultChoice);
    } else if (input.type == InputDef::Type::Check) {
      state.setChecked(input.id, input.defaultChecked);
    } else if (input.type != InputDef::Type::Note) {
      state.setText(input.id, input.defaultText);
    }
  }
}

void type(CommandState& state, const char* id, const char* text) {
  state.setText(q(id), q(text));
  state.setExpression(q(id), q(text));
}

void choose(CommandState& state, const QVector<InputDef>& rows, const char* family, const CommandContext& model) {
  state.setChoice(q("profile_type"), q(family));
  row(rows, "profile_type").onChange(state, model);
}

QStringList shownRows(const CommandState& state, const QVector<InputDef>& rows) {
  QStringList shown;
  for (const InputDef& input : rows) {
    if (input.type != InputDef::Type::Note && input.visible(state)) {
      shown << input.id;
    }
  }
  return shown;
}

QJsonObject built(const CommandState& state) {
  QJsonObject def;
  Built result;
  CHECK(addAirfoilProfile(def, state, QString(), result));
  return def.value(q("profile")).toObject();
}

// Each family's rows, in its own order, and what they send.
void rowTests() {
  const FamilyModel model;
  const QVector<InputDef> rows = airfoilProfileInputs(QString());
  CommandState state;
  start(state, rows);
  CHECK(shownRows(state, rows) == ids("profile_type designation camber_ratio camber_position_ratio thickness_ratio"));
  choose(state, rows, "naca_five_digit", model);
  CHECK(shownRows(state, rows) ==
        ids("profile_type designation design_lift_coefficient camber_position_ratio reflexed thickness_ratio"));
  state.setChecked(q("reflexed"), true);
  type(state, "design_lift_coefficient", "0.45");
  CHECK(built(state).value(q("reflexed")) == QJsonValue(true));
  CHECK(built(state).value(q("design_lift_coefficient")) == q("0.45"));
  choose(state, rows, "naca_four_digit_modified", model);
  CHECK(shownRows(state, rows) == ids("profile_type designation camber_ratio camber_position_ratio thickness_ratio "
                                      "leading_edge_index thickness_position_ratio"));
  choose(state, rows, "naca_six_series", model);
  CHECK(shownRows(state, rows) ==
        ids("profile_type designation series design_lift_coefficient uniform_load_ratio thickness_ratio"));
  const InputDef& series = row(rows, "series");
  CHECK(series.choicesIn(state).size() == 4 && state.choice(q("series")) == q("63"));
  state.setChoice(q("series"), q("65"));
  CHECK(built(state).value(q("series")) == q("65"));
  // The row is the 6A-series' too, with that one's options.
  choose(state, rows, "naca_six_a_series", model);
  CHECK(shownRows(state, rows) == ids("profile_type designation series design_lift_coefficient thickness_ratio"));
  CHECK(series.choicesIn(state).size() == 3 && state.choice(q("series")) == q("63A"));
  CHECK(built(state).keys() == ids("design_lift_coefficient series thickness_ratio type"));
}

// A formula both families have a row for stays; the other one is named and
// comes back with its row.
void formulaTests() {
  const FamilyModel model;
  const QVector<InputDef> rows = airfoilProfileInputs(QString());
  CommandState state;
  start(state, rows);
  type(state, "camber_ratio", "Bend / 2");
  type(state, "thickness_ratio", "Thick");
  choose(state, rows, "naca_five_digit", model);
  CHECK(state.text(q("thickness_ratio")) == q("Thick"));
  const InputDef& note = row(rows, "kept_formulas");
  CHECK(note.visible(state));
  CHECK(note.noteFor(state).text == q("NACA 5-Digit does not use Camber: its formula Bend / 2 is left out."));
  CHECK(note.noteFor(state).actions.isEmpty());
  // Through a third family the formula is not lost.
  choose(state, rows, "naca_six_series", model);
  CHECK(note.noteFor(state).text.startsWith(q("NACA 6-Series does not use Camber")));
  choose(state, rows, "naca_four_digit_modified", model);
  CHECK(!note.visible(state));
  CHECK(state.text(q("camber_ratio")) == q("Bend / 2"));
  CHECK(built(state).value(q("camber_ratio")) == q("Bend / 2"));
}

// A designation chooses its family, leaves the formulas and names both
// kinds; its button replaces those kept.
void designationTests() {
  const FamilyModel model;
  const QVector<InputDef> rows = airfoilProfileInputs(QString());
  CommandState state;
  start(state, rows);
  type(state, "camber_ratio", "Bend / 2");
  type(state, "thickness_ratio", "Thick");
  state.setText(q("designation"), q("23112"));
  row(rows, "designation").onChange(state, model);
  CHECK(state.choice(q("profile_type")) == q("naca_five_digit"));
  CHECK(state.checked(q("reflexed")));
  CHECK(state.text(q("design_lift_coefficient")) == q("0.3"));
  CHECK(state.text(q("thickness_ratio")) == q("Thick"));
  const InputDef& note = row(rows, "kept_formulas");
  CHECK(note.noteFor(state).text == q("NACA 5-Digit does not use Camber: its formula Bend / 2 is left out.\n"
                                      "Thickness keeps its formula Thick, not the 12\u00a0% of 23112."));
  CHECK(note.noteFor(state).actions.size() == 1);
  note.onNoteEdit(0, state, model);
  CHECK(state.text(q("thickness_ratio")) == q("12 %"));
  CHECK(note.noteFor(state).actions.isEmpty());
  // Back to a four-digit code: the camber's formula is there again, kept.
  state.setText(q("designation"), q("2412"));
  row(rows, "designation").onChange(state, model);
  CHECK(state.choice(q("profile_type")) == q("naca_four_digit"));
  CHECK(state.text(q("camber_ratio")) == q("Bend / 2"));
  CHECK(note.noteFor(state).text == q("Camber keeps its formula Bend / 2, not the 2\u00a0% of 2412."));
}

// An airfoil file has no rows for values: every formula is named before OK,
// one a family had no row for too, and all are there again on the way back.
void fileTests() {
  const FamilyModel model;
  const QVector<InputDef> rows = airfoilProfileInputs(QString());
  CommandState state;
  start(state, rows);
  const InputDef& note = row(rows, "kept_formulas");
  // Numbers go without a word.
  choose(state, rows, "file", model);
  CHECK(!note.visible(state));
  choose(state, rows, "naca_four_digit", model);
  type(state, "camber_ratio", "Bend / 2");
  type(state, "thickness_ratio", "Thick");
  choose(state, rows, "naca_five_digit", model);
  choose(state, rows, "file", model);
  CHECK(note.visible(state));
  CHECK(note.noteFor(state).text == q("Airfoil File does not use Camber: its formula Bend / 2 is left out.\n"
                                      "Airfoil File does not use Thickness: its formula Thick is left out."));
  CHECK(note.noteFor(state).actions.isEmpty());
  choose(state, rows, "naca_four_digit", model);
  CHECK(!note.visible(state));
  CHECK(built(state).value(q("camber_ratio")) == q("Bend / 2"));
  CHECK(built(state).value(q("thickness_ratio")) == q("Thick"));
}

// A stored profile's choice and check mark are in their rows.
void loadTests() {
  const FamilyModel model;
  CommandState state;
  const QVector<InputDef> rows = airfoilProfileInputs(q("tip_"));
  start(state, rows);
  loadAirfoilProfile(state, q("tip_"),
                     {{q("profile"), QJsonObject{{q("type"), q("naca_six_a_series")},
                                                 {q("series"), q("64A")},
                                                 {q("design_lift_coefficient"), q("Lift")},
                                                 {q("thickness_ratio"), q("Thick")}}}},
                     QString(), model);
  CHECK(state.choice(q("tip_profile_type")) == q("naca_six_a_series"));
  CHECK(state.choice(q("tip_series")) == q("64A"));
  CHECK(state.text(q("tip_design_lift_coefficient")) == q("Lift"));
  // Its family is the one a change starts from.
  state.setChoice(q("tip_profile_type"), q("naca_four_digit"));
  row(rows, "tip_profile_type").onChange(state, model);
  CHECK(state.text(q("tip_thickness_ratio")) == q("Thick"));
  CHECK(row(rows, "tip_kept_formulas").noteFor(state).text ==
        q("NACA 4-Digit does not use Design Lift Coefficient: its formula Lift is left out."));
}

} // namespace

int airfoilFamiliesTests() {
  failures = 0;
  try {
    rowTests();
    formulaTests();
    designationTests();
    fileTests();
    loadTests();
  } catch (const std::exception& e) {
    std::fprintf(stderr, "airfoil_families.cpp: %s\n", e.what());
    ++failures;
  }
  if (failures == 0) {
    std::printf("airfoil families tests passed\n");
  }
  return failures;
}
MITCAD_UNIT_TEST(airfoilFamiliesTests);
