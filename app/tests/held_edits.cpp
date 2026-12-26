// SPDX-License-Identifier: MIT
// The edits of a design's form held until they are applied together
// (forms/HeldEdits, mitcad#6708), against a stand-in for the model's `form`
// query with values to try: ten edits give one `configure` with all of
// them; a later edit takes the place of the one held for its parameter; a
// value that is the design's own is no change, except where a rule moves
// something for the values; an edit the model cannot try is not held and
// the one before it comes back, the others staying; values a rule refuses
// stay held; a parameter that left the form, or is by formula there, is no
// longer held.
#include "UnitTests.hpp"
#include "forms/FormData.hpp"
#include "forms/HeldEdits.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "held_edits.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A form of lengths by name, their values as expressions.
QJsonObject formOf(const QJsonObject& lengths) {
  QJsonArray fields;
  for (auto it = lengths.constBegin(); it != lengths.constEnd(); ++it) {
    fields.append(QJsonObject{{QStringLiteral("name"), it.key()},
                              {QStringLiteral("type"), QStringLiteral("number")},
                              {QStringLiteral("unit"), QStringLiteral("mm")},
                              {QStringLiteral("widget"), QStringLiteral("field")},
                              {QStringLiteral("expression"), it.value()},
                              {QStringLiteral("text"), it.value()},
                              {QStringLiteral("visible"), true}});
  }
  return QJsonObject{{QStringLiteral("fields"), fields}, {QStringLiteral("sections"), QJsonArray()}};
}

// The model's part: the design's lengths with the values tried. "bad" is no
// value; a null is the formula, 1 mm.
struct Model {
  QJsonObject lengths;
  QJsonValue refused = QJsonValue(QJsonValue::Null);
  QJsonArray moves;
  int asked = 0;

  QJsonObject form() const { return formOf(lengths); }
  forms::HeldEdits::Try tries() {
    return [this](const QJsonObject& values, QString* problem) {
      ++asked;
      QJsonObject shown = lengths;
      for (auto it = values.constBegin(); it != values.constEnd(); ++it) {
        if (it.value() == QJsonValue(QStringLiteral("bad"))) {
          *problem = QStringLiteral("%1: bad is no value").arg(it.key());
          return QJsonObject();
        }
        shown.insert(it.key(), it.value().isNull() ? QJsonValue(QStringLiteral("1 mm")) : it.value());
      }
      QJsonObject answer = formOf(shown);
      answer.insert(QStringLiteral("moves"), moves);
      answer.insert(QStringLiteral("refused"), refused);
      return answer;
    };
  }
};

QJsonObject edit(const QString& name, const QJsonValue& value) { return forms::configureCommand(name, value); }

QString shown(const forms::HeldEdits::Answer& answer, const QString& name) {
  const forms::Form form = forms::readForm(answer.form);
  const forms::Field* field = form.field(name);
  return field != nullptr ? field->text : QStringLiteral("none");
}

void tenEditsAreOneCommand() {
  Model model;
  for (int i = 0; i < 10; ++i) {
    model.lengths.insert(QStringLiteral("L%1").arg(i), QStringLiteral("10 mm"));
  }
  forms::HeldEdits held;
  CHECK(held.isEmpty());
  // Nothing held: the design's own form, and nothing tried.
  CHECK(held.tryOn(model.form(), model.tries()).form == model.form());
  CHECK(model.asked == 0);
  QJsonObject wanted;
  for (int i = 0; i < 10; ++i) {
    const QString name = QStringLiteral("L%1").arg(i);
    const QString value = QStringLiteral("%1 mm").arg(20 + i);
    held.hold(edit(name, value));
    const forms::HeldEdits::Answer answer = held.tryOn(model.form(), model.tries());
    CHECK(answer.problem.isEmpty() && shown(answer, name) == value);
    wanted.insert(name, value);
  }
  CHECK(held.count() == 10 && model.asked == 10);
  CHECK(held.command() == QJsonObject({{QStringLiteral("cmd"), QStringLiteral("configure")},
                                       {QStringLiteral("values"), wanted}}));
  held.clear();
  CHECK(held.isEmpty() && held.count() == 0);
  CHECK(shown(held.tryOn(model.form(), model.tries()), QStringLiteral("L0")) == QStringLiteral("10 mm"));
}

void theDesignsOwnValueIsNoChange() {
  Model model;
  model.lengths = QJsonObject{{QStringLiteral("Height"), QStringLiteral("10 mm")}, {QStringLiteral("Wall"), QStringLiteral("1 mm")}};
  forms::HeldEdits held;
  held.hold(edit(QStringLiteral("Height"), QStringLiteral("30 mm")));
  held.tryOn(model.form(), model.tries());
  CHECK(held.names() == QStringList{QStringLiteral("Height")});
  held.hold(edit(QStringLiteral("Height"), QStringLiteral("10 mm")));
  CHECK(held.tryOn(model.form(), model.tries()).form == model.form());
  CHECK(held.isEmpty());
  // The formula back where it is the expression already.
  held.hold(edit(QStringLiteral("Wall"), QJsonValue(QJsonValue::Null)));
  held.tryOn(model.form(), model.tries());
  CHECK(held.isEmpty());
  // A rule moves something for the values: the value given stays, as the
  // rule may not move it.
  model.moves.append(QJsonObject{{QStringLiteral("option"), QStringLiteral("Wall")}});
  held.hold(edit(QStringLiteral("Height"), QStringLiteral("10 mm")));
  held.tryOn(model.form(), model.tries());
  CHECK(held.names() == QStringList{QStringLiteral("Height")});
}

void whatIsNoValueIsNotHeld() {
  Model model;
  model.lengths = QJsonObject{{QStringLiteral("Height"), QStringLiteral("10 mm")}, {QStringLiteral("Width"), QStringLiteral("10 mm")}};
  forms::HeldEdits held;
  held.hold(edit(QStringLiteral("Height"), QStringLiteral("30 mm")));
  held.tryOn(model.form(), model.tries());
  // The value held before it comes back, and the reason is told; an edit
  // held with it stays.
  held.hold(edit(QStringLiteral("Height"), QStringLiteral("bad")));
  held.hold(edit(QStringLiteral("Width"), QStringLiteral("40 mm")));
  const forms::HeldEdits::Answer answer = held.tryOn(model.form(), model.tries());
  CHECK(answer.problem == QStringLiteral("Height: bad is no value"));
  CHECK(shown(answer, QStringLiteral("Height")) == QStringLiteral("30 mm"));
  CHECK(shown(answer, QStringLiteral("Width")) == QStringLiteral("40 mm"));
  CHECK(held.count() == 2);
  // Alone, nothing is held and the design's form shows.
  held.clear();
  held.hold(edit(QStringLiteral("Width"), QStringLiteral("bad")));
  const forms::HeldEdits::Answer alone = held.tryOn(model.form(), model.tries());
  CHECK(!alone.problem.isEmpty() && held.isEmpty());
  CHECK(alone.form == model.form());
}

void refusedValuesStay() {
  Model model;
  model.lengths = QJsonObject{{QStringLiteral("Height"), QStringLiteral("10 mm")}, {QStringLiteral("Wall"), QStringLiteral("2 mm")}};
  model.refused = QJsonObject{{QStringLiteral("rule"), QStringLiteral("High needs a wall")}};
  forms::HeldEdits held;
  held.hold(edit(QStringLiteral("Height"), QStringLiteral("30 mm")));
  held.hold(edit(QStringLiteral("Wall"), QStringLiteral("2 mm")));
  const forms::HeldEdits::Answer answer = held.tryOn(model.form(), model.tries());
  CHECK(answer.problem.isEmpty());
  CHECK(answer.form.value(QStringLiteral("refused")).isObject());
  CHECK(held.count() == 2);
}

void theDesignChangedMeanwhile() {
  Model model;
  model.lengths = QJsonObject{{QStringLiteral("Height"), QStringLiteral("10 mm")},
                   {QStringLiteral("Wall"), QStringLiteral("2 mm")},
                   {QStringLiteral("Width"), QStringLiteral("10 mm")}};
  forms::HeldEdits held;
  for (const QString& name : {QStringLiteral("Height"), QStringLiteral("Wall"), QStringLiteral("Width")}) {
    held.hold(edit(name, QStringLiteral("30 mm")));
  }
  held.tryOn(model.form(), model.tries());
  CHECK(held.count() == 3);
  // Wall left the form, Width got a formula, Height is as it was.
  model.lengths.remove(QStringLiteral("Wall"));
  QJsonObject design = model.form();
  QJsonArray fields = design.value(QStringLiteral("fields")).toArray();
  for (qsizetype i = 0; i < fields.size(); ++i) {
    QJsonObject field = fields.at(i).toObject();
    if (field.value(QStringLiteral("name")).toString() == QStringLiteral("Width")) {
      field.insert(QStringLiteral("driven"), true);
      fields.replace(i, field);
    }
  }
  design.insert(QStringLiteral("fields"), fields);
  held.tryOn(design, model.tries());
  CHECK(held.names() == QStringList{QStringLiteral("Height")});
  // The design got the value itself.
  model.lengths = QJsonObject{{QStringLiteral("Height"), QStringLiteral("30 mm")}};
  held.tryOn(model.form(), model.tries());
  CHECK(held.isEmpty());
}

} // namespace

int heldEditsTests() {
  failures = 0;
  tenEditsAreOneCommand();
  theDesignsOwnValueIsNoChange();
  whatIsNoValueIsNotHeld();
  refusedValuesStay();
  theDesignChangedMeanwhile();
  return failures;
}
MITCAD_UNIT_TEST(heldEditsTests);
