// SPDX-License-Identifier: MIT
// A list whose rows are edited one at a time (framework/EditedRows.hpp,
// mitcad#7196) on a command state: the inputs of the panel show the current
// row, the others keep theirs.
#include "UnitTests.hpp"
#include "framework/Command.hpp"
#include "framework/EditedRows.hpp"

#include <cmath>
#include <cstdio>
#include <memory>
#include <stdexcept>
#include <vector>

#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

#include <gp_Pnt.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "edited_rows.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandContext;
using mitcad::CommandState;
using mitcad::EditedRows;
using mitcad::InputDef;
using mitcad::ValueKind;

QString q(const char* text) { return QString::fromUtf8(text); }

// A model that reads "<number> mm", a bare number as millimetres and the
// parameter "Reach" of 70 mm.
class LengthModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& query) const override {
    const QString text = query.value(q("expression")).toString();
    if (query.value(q("query")) != q("evaluate") || query.value(q("kind")) != q("length")) {
      throw std::runtime_error("not answered");
    }
    bool number = false;
    const double value = text == q("Reach") ? 70.0 : text.section(QLatin1Char(' '), 0, 0).toDouble(&number);
    if (!number && text != q("Reach")) {
      throw std::runtime_error("no such parameter");
    }
    return QJsonObject{{q("expression"), text}, {q("value"), value}, {q("text"), QString::number(value) + q(" mm")}};
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const mitcad::SelectionItem&) const override { return {}; }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return {}; }
};

QVector<InputDef> inputs() {
  return {mitcad::textInput(q("section_name"), q("Name")),
          mitcad::valueInput(q("span"), q("Span"), ValueKind::Length, q("100 mm")),
          mitcad::choiceInput(q("profile"), q("Profile"), {{q("previous"), q("Same")}, {q("own"), q("Own")}},
                              q("previous")),
          mitcad::valueInput(q("chord"), q("Chord"), ValueKind::Length, q("50 mm"))
              .withVisible([](const CommandState& state) { return state.choice(q("profile")) == q("own"); }),
          mitcad::checkInput(q("open"), q("Open"))};
}

EditedRows sections() { return EditedRows(q("sections"), q("Section"), inputs(), {q("section_id"), q("tip_*")}); }

// The panel's defaults, as the session sets them.
CommandState started(const EditedRows& rows) {
  CommandState state;
  for (const InputDef& input : inputs()) {
    if (input.type == InputDef::Type::Choice) {
      state.setChoice(input.id, input.defaultChoice);
    } else if (input.type != InputDef::Type::Check) {
      state.setText(input.id, input.defaultText);
    }
  }
  state.setText(q("outside"), q("kept"));
  rows.start(state);
  return state;
}

// A value as the session keeps a typed one.
void type(CommandState& state, const char* id, const char* text, double value) {
  state.setText(q(id), q(text));
  state.setExpression(q(id), q(text));
  state.setValue(q(id), value);
}

QStringList names(const EditedRows& rows, const CommandState& state) {
  QStringList result;
  for (int row = 0; row < rows.count(state); ++row) {
    result << rows.at(state, row).text(q("section_name"));
  }
  return result;
}

// Three rows: Inner, Middle and Outer, Outer the current one.
CommandState three(const EditedRows& rows) {
  CommandState state = started(rows);
  const char* const called[] = {"Inner", "Middle", "Outer"};
  for (int row = 0; row < 3; ++row) {
    rows.add(state, row);
    state.setText(q("section_name"), q(called[row]));
    state.setText(q("section_id"), q("p") + QString::number(row + 1));
    type(state, "span", row == 0 ? "400 mm" : row == 1 ? "350 mm" : "250 mm", row == 0 ? 400 : row == 1 ? 350 : 250);
  }
  return state;
}

// The rows' marks in the view, and a click on one.
void viewTests() {
  const EditedRows rows = sections();
  const LengthModel model;
  CommandState state = three(rows);
  rows.choose(state, 0);
  // Two places of the last row, one of a row there is not.
  const InputDef table = rows.inView(
      rows.table(q("Sections"), {q("Section")},
                 [](const CommandState& row, int) { return QStringList{row.text(q("section_name"))}; }),
      [](const CommandState&, const CommandContext&) {
        return std::vector<EditedRows::Place>{{0, gp_Pnt(0, 0, 1), {}},
                                              {2, gp_Pnt(0, 0, 3), q("R3")},
                                              {2, gp_Pnt(0, 0, 4), q("R3"), gp_Dir(0, 1, 0)},
                                              {2, gp_Pnt(0, 0, 5), q("R3"), gp_Dir(0, 1, 0), 1},
                                              {3, gp_Pnt(0, 0, 9), {}}};
      });
  CHECK(table.id == q("sections") && table.fittedRows && table.togglesUnpreviewed);
  const std::vector<mitcad::Manipulator> marks = table.toggles(state, model, {});
  CHECK(marks.size() == 4);
  if (marks.size() == 4) {
    CHECK(marks[0].kind == mitcad::Manipulator::Kind::Toggle && marks[0].element == 1 && marks[0].on);
    CHECK(marks[0].text == q("1") && marks[0].origin.Z() == 1.0);
    CHECK(marks[1].element == 3 && !marks[1].on && marks[1].text == q("R3"));
    CHECK(marks[2].element == 3 && marks[2].origin.Z() == 4.0);
    // Off its place only where the place says which way.
    CHECK(marks[1].standOff == 0.0 && marks[2].standOff > 0.0 && marks[2].direction.Y() == 1.0);
    // A longer line by more than a dot of three characters, 32 pixels.
    CHECK(marks[3].standOff > marks[2].standOff + 32.0);

    // A click shows the mark's row and says that the rows changed, which
    // the session follows; one on the current row's, or on none's, nothing.
    const int before = state.rowsRevision();
    table.onToggle(marks[1].element, state);
    CHECK(rows.current(state) == 2 && state.choice(q("sections")) == q("3") && state.rowsRevision() != before);
    CHECK(table.toggles(state, model, {}).at(1).on && !table.toggles(state, model, {}).at(0).on);
    const int chosen = state.rowsRevision();
    table.onToggle(3, state);
    table.onToggle(4, state);
    CHECK(rows.current(state) == 2 && rows.count(state) == 3 && state.rowsRevision() == chosen);
  }
}

void keepTests() {
  const EditedRows rows = sections();
  CommandState state = three(rows);
  CHECK(rows.count(state) == 3 && rows.current(state) == 2);
  CHECK(names(rows, state) == QStringList({q("Inner"), q("Middle"), q("Outer")}));

  // A row keeps everything it has while another one is shown.
  rows.choose(state, 1);
  state.setParameterName(q("span"), q("d7"));
  state.setChoice(q("profile"), q("own"));
  state.setChecked(q("open"), true);
  state.setObject(q("tip_preset"), QJsonObject{{q("type"), q("naca4")}});
  type(state, "span", "Reach * 5", 350);
  rows.choose(state, 0);
  CHECK(state.text(q("section_name")) == q("Inner") && state.text(q("section_id")) == q("p1"));
  CHECK(state.text(q("span")) == q("400 mm") && state.value(q("span")) == 400.0);
  CHECK(state.parameterName(q("span")).isEmpty() && state.choice(q("profile")) == q("previous"));
  CHECK(!state.checked(q("open")) && state.object(q("tip_preset")).isEmpty());
  CHECK(state.choice(q("sections")) == q("1") && state.text(q("outside")) == q("kept"));
  rows.choose(state, 1);
  CHECK(state.expression(q("span")) == q("Reach * 5") && state.parameterName(q("span")) == q("d7"));
  CHECK(state.choice(q("profile")) == q("own") && state.checked(q("open")));
  CHECK(state.object(q("tip_preset")).value(q("type")) == q("naca4"));
  // The current row is read as it is now, not as it was stored.
  state.setText(q("section_name"), q("Center"));
  CHECK(names(rows, state) == QStringList({q("Inner"), q("Center"), q("Outer")}));

  // A place that is none changes nothing, no revision either.
  const int revision = state.rowsRevision();
  rows.choose(state, 7);
  rows.choose(state, 1);
  rows.move(state, 0, 3);
  CHECK(state.rowsRevision() == revision && rows.current(state) == 1);
}

void editTests() {
  const EditedRows rows = sections();
  // Added in the middle with the defaults, the ones after it shifted.
  CommandState state = three(rows);
  rows.add(state, 1);
  CHECK(rows.current(state) == 1 && state.text(q("span")) == q("100 mm"));
  CHECK(state.text(q("section_id")).isEmpty());
  state.setText(q("section_name"), q("New"));
  CHECK(names(rows, state) == QStringList({q("Inner"), q("New"), q("Middle"), q("Outer")}));
  CHECK(rows.at(state, 3).value(q("span")) == 250.0);

  // Moved, the current row stays the same one.
  rows.move(state, 1, 3);
  CHECK(names(rows, state) == QStringList({q("Inner"), q("Middle"), q("Outer"), q("New")}));
  CHECK(rows.current(state) == 3 && state.text(q("section_name")) == q("New"));
  rows.move(state, 0, 2);
  CHECK(names(rows, state) == QStringList({q("Middle"), q("Outer"), q("Inner"), q("New")}));
  CHECK(rows.current(state) == 3);
  rows.choose(state, 1);
  rows.move(state, 3, 0);
  CHECK(names(rows, state) == QStringList({q("New"), q("Middle"), q("Outer"), q("Inner")}));
  CHECK(rows.current(state) == 2 && state.text(q("section_name")) == q("Outer"));

  // Removed: another row, then the current one, then the last.
  rows.remove(state, 0);
  CHECK(rows.current(state) == 1 && state.choice(q("sections")) == q("2"));
  CHECK(names(rows, state) == QStringList({q("Middle"), q("Outer"), q("Inner")}));
  rows.remove(state, 1);
  CHECK(rows.current(state) == 1 && state.text(q("section_name")) == q("Inner"));
  rows.remove(state, 1);
  CHECK(rows.current(state) == 0 && state.text(q("section_name")) == q("Middle"));
  CHECK(state.value(q("span")) == 350.0);
  rows.remove(state, 0);
  CHECK(rows.count(state) == 0 && rows.current(state) == -1 && state.text(q("span")) == q("100 mm"));

  // A copy's values are parameters of its own.
  state = three(rows);
  rows.choose(state, 0);
  type(state, "span", "Inner_span = 400 mm", 400);
  state.setParameterName(q("span"), q("d1"));
  rows.duplicate(state, 0);
  CHECK(rows.current(state) == 1 && rows.count(state) == 4);
  CHECK(state.text(q("span")) == q("400 mm") && state.expression(q("span")) == q("400 mm"));
  CHECK(state.parameterName(q("span")).isEmpty());
  CHECK(rows.at(state, 0).parameterName(q("span")) == q("d1"));
  CHECK(rows.at(state, 0).expression(q("span")) == q("Inner_span = 400 mm"));
  CHECK(rows.at(state, 2).text(q("section_name")) == q("Middle"));

  rows.clear(state);
  CHECK(rows.count(state) == 0 && state.text(q("section_name")).isEmpty());
}

void tableTests() {
  const EditedRows rows = sections();
  const LengthModel model;
  CommandState state = three(rows);
  const InputDef table = rows.table(q("Sections"), {q("Section"), q("Span")}, [](const CommandState& row, int index) {
    return QStringList{QString::number(index + 1) + QLatin1Char(' ') + row.text(q("section_name")),
                       row.text(q("span"))};
  });
  CHECK(table.id == q("sections") && table.fittedRows && table.notRepeated);
  CHECK(table.choicesIn(state).size() == 3);
  CHECK(table.choicesIn(state).at(1).first == q("2") && table.choicesIn(state).at(1).second == q("2 Middle\t350 mm"));
  // Choosing a line shows its row.
  state.setChoice(q("sections"), q("2"));
  table.onChange(state, model);
  CHECK(rows.current(state) == 1 && state.text(q("section_name")) == q("Middle"));

  // A value the model cannot read is told of in its row, once another one
  // is shown; a hidden one is not asked for.
  CHECK(!rows.invalid(state).has_value());
  type(state, "span", "Reach +", std::nan(""));
  CHECK(!rows.invalid(state).has_value()); // the field shows its own error
  rows.choose(state, 0);
  const auto invalid = rows.invalid(state);
  CHECK(invalid.has_value() && invalid->row == 1 && invalid->label == q("Span"));
  CHECK(table.choicesIn(state).at(1).second.startsWith(QChar(0x26A0)));
  // Named by its own name where the command gives one, else by its number.
  CHECK(rows.nameOf(state, 1).isEmpty());
  const EditedRows named(q("sections"), q("Section"), inputs(), {q("section_id"), q("tip_*")},
                         [](const CommandState& row) { return row.text(q("section_name")); });
  CHECK(named.nameOf(state, 1) == q("Middle") && named.nameOf(state, 0) == q("Inner"));
  CHECK(named.nameOf(state, 3).isEmpty());

  // The rows not shown are evaluated: a formula, a bare number's unit.
  rows.choose(state, 1);
  state.setText(q("span"), q("Reach"));
  rows.choose(state, 2);
  state.setText(q("span"), q("wing_span = 25"));
  rows.choose(state, 0);
  rows.evaluate(state, model, true);
  CHECK(rows.at(state, 1).value(q("span")) == 70.0);
  CHECK(rows.at(state, 2).value(q("span")) == 25.0);
  CHECK(rows.at(state, 2).expression(q("span")) == q("wing_span = 25 mm"));
  CHECK(!rows.invalid(state).has_value());

  // A renamed parameter goes into their texts.
  rows.renameParameter(state, q("Reach"), q("Length"));
  CHECK(rows.at(state, 1).text(q("span")) == q("Length"));
}

// A List input in a row (a rib group's extra ribs): its rows go with the row.
void listInRowTests() {
  const QVector<InputDef> fields = {
      mitcad::textInput(q("section_name"), q("Name")),
      mitcad::checkInput(q("shown"), q("Shown")),
      mitcad::listInput(q("extra"), q("Extra"),
                        {mitcad::textInput(q("extra_id"), q("Id")),
                         mitcad::valueInput(q("place"), q("Place"), ValueKind::Length, q("10 mm"))},
                        q("Add"), q("Extra"), 0)
          .withVisible([](const CommandState& state) { return state.checked(q("shown")); })};
  const EditedRows rows(q("sections"), q("Section"), fields);
  const LengthModel model;
  CHECK(rows.takes(q("extra")) && rows.takes(q("extra.1.place")) && !rows.takes(q("extras.1.place")));
  CommandState state;
  rows.start(state);
  rows.add(state, 0);
  state.setText(q("section_name"), q("Inner"));
  state.setChecked(q("shown"), true);
  state.setRows(q("extra"), 2);
  state.setText(q("extra.0.extra_id"), q("x1"));
  state.setText(q("extra.0.place"), q("rib = 25"));
  state.setText(q("extra.1.extra_id"), q("x2"));
  state.setText(q("extra.1.place"), q("Reach"));
  state.setParameterName(q("extra.0.place"), q("d4"));

  // A new row has none; the first one keeps its two, also once shifted.
  rows.add(state, 1);
  CHECK(state.rows(q("extra")) == 0 && state.text(q("extra.1.place")).isEmpty());
  CHECK(rows.at(state, 0).rows(q("extra")) == 2);
  rows.add(state, 0);
  CHECK(rows.at(state, 1).rows(q("extra")) == 2 && rows.at(state, 0).rows(q("extra")) == 0);
  CHECK(rows.at(state, 1).row(q("extra"), 1).text(q("extra_id")) == q("x2"));

  // Evaluated, renamed and checked as the row's own values.
  rows.evaluate(state, model, true);
  CHECK(rows.at(state, 1).value(q("extra.0.place")) == 25.0);
  CHECK(rows.at(state, 1).expression(q("extra.0.place")) == q("rib = 25 mm"));
  CHECK(rows.at(state, 1).value(q("extra.1.place")) == 70.0);
  CHECK(!rows.invalid(state).has_value());
  rows.renameParameter(state, q("Reach"), q("Length"));
  CHECK(rows.at(state, 1).text(q("extra.1.place")) == q("Length"));
  rows.evaluate(state, model, true); // no such parameter in this model
  const auto invalid = rows.invalid(state);
  CHECK(invalid.has_value() && invalid->row == 1 && invalid->label == q("Place"));

  // A copy has the same rows and no parameter of the first one's.
  rows.duplicate(state, 1);
  CHECK(rows.current(state) == 2 && state.rows(q("extra")) == 2);
  CHECK(state.text(q("extra.0.place")) == q("25") && state.parameterName(q("extra.0.place")).isEmpty());
  CHECK(rows.at(state, 1).parameterName(q("extra.0.place")) == q("d4"));

  // Moved and removed with their row; a hidden list is not asked about.
  rows.move(state, 1, 3);
  CHECK(rows.at(state, 3).rows(q("extra")) == 2 && rows.at(state, 1).rows(q("extra")) == 2);
  rows.remove(state, 1);
  CHECK(rows.count(state) == 3 && rows.at(state, 1).rows(q("extra")) == 0);
  rows.choose(state, 2);
  state.setChecked(q("shown"), false);
  rows.choose(state, 0);
  CHECK(!rows.invalid(state).has_value());
  rows.clear(state);
  CHECK(rows.count(state) == 0 && state.rows(q("extra")) == 0);
}

} // namespace

int editedRowsTests() {
  failures = 0;
  viewTests();
  keepTests();
  editTests();
  tableTests();
  listInRowTests();
  if (failures == 0) {
    std::printf("edited rows tests passed\n");
  }
  return failures;
}
MITCAD_UNIT_TEST(editedRowsTests);
