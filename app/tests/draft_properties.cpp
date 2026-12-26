// SPDX-License-Identifier: MIT
// The 2D drafting Properties section's rows (mitcad#5217): from the
// model's `drafting_properties` answer, a selection of one kind's `rows`
// (else one entity's `geometry`) shown as a value only (read only,
// worked out, or on a locked layer), a choice of its list (Yes and No in
// words, a value its list lacks offered too) or a field to type in;
// labels translated where the app knows them, an attribute's tag as the
// model has it; field names without the key's colons and spaces; and
// the change a row typed or chosen asks for (none for what it shows or
// for nothing typed where the entities differ). The model's side is
// tested in core/model-tests/api/src/drafting_properties_5217_tests.rs.
#include "UnitTests.hpp"
#include "drawings/DraftLayerList.hpp"

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

#include <cstdio>

namespace {

QJsonObject probeRow(const QString& key, const QString& label, const QString& shown, bool editable,
                     const QStringList& choices = QStringList()) {
  QJsonObject row{{QStringLiteral("key"), key},
                  {QStringLiteral("label"), label},
                  {QStringLiteral("kind"), QStringLiteral("text")},
                  {QStringLiteral("shown"), shown},
                  {QStringLiteral("editable"), editable}};
  if (!choices.isEmpty()) {
    row.insert(QStringLiteral("choices"), QJsonArray::fromStringList(choices));
  }
  return row;
}

} // namespace

int draftPropertiesTests() {
  using namespace mitcad;
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_properties: %s\n", message);
      ++failures;
    }
  };

  // A hatch's rows: a choice, a typed value, a read-only one, a value its
  // list lacks; a block reference's attribute and dynamic property.
  const QJsonArray rows{
      probeRow(QStringLiteral("pattern"), QStringLiteral("Pattern Name"), QStringLiteral("ANSI31"), true,
               {QStringLiteral("SOLID"), QStringLiteral("ANSI31")}),
      probeRow(QStringLiteral("pattern_scale"), QStringLiteral("Scale"), QStringLiteral("1"), true),
      probeRow(QStringLiteral("associative"), QStringLiteral("Associative"), QStringLiteral("No"), false,
               {QStringLiteral("Yes"), QStringLiteral("No")}),
      probeRow(QStringLiteral("text_style"), QStringLiteral("Style"), QStringLiteral("Gone"), true,
               {QStringLiteral("Standard")}),
      probeRow(QStringLiteral("attribute:NUMBER"), QStringLiteral("NUMBER"), QStringLiteral("D7"), true),
      probeRow(QStringLiteral("dynamic:Visibility State"), QStringLiteral("Visibility State"), QString(), true,
               {QStringLiteral("Open"), QStringLiteral("Closed")}),
  };
  const QJsonObject answer{{QStringLiteral("count"), 2},
                           {QStringLiteral("rows"), rows},
                           {QStringLiteral("geometry"), QJsonArray{probeRow(QStringLiteral("radius"),
                                                                            QStringLiteral("Radius"),
                                                                            QStringLiteral("5"), true)}}};
  const QList<DraftPropertyRow> shown = draftPropertyRows(answer, false);
  check(shown.size() == 6, "the answer's rows are taken before its geometry");
  if (shown.size() == 6) {
    check(shown.at(0).field == DraftPropertyRow::Field::Choice && shown.at(0).choices.size() == 2,
          "a row with a list is a choice of it");
    check(shown.at(0).label == QStringLiteral("Pattern Name"), "a known label is the app's");
    check(shown.at(1).field == DraftPropertyRow::Field::Typed, "a row without a list is typed");
    check(shown.at(2).field == DraftPropertyRow::Field::Shown, "a row that cannot be set is shown only");
    check(shown.at(3).choices.contains(QStringLiteral("Gone")), "a value its list lacks is offered too");
    check(shown.at(4).label == QStringLiteral("NUMBER") &&
              shown.at(4).fieldName == QStringLiteral("draftGeometry_attribute_NUMBER"),
          "an attribute's row is labelled by its tag, its field named without the colon");
    check(shown.at(5).fieldName == QStringLiteral("draftGeometry_dynamic_Visibility_State"),
          "a dynamic property's field is named without spaces");
    check(shown.at(5).shown.isEmpty() && shown.at(5).choices.size() == 2,
          "a value the entities differ in shows none, its list kept");

    // What a row typed or chosen asks for.
    check(draftRowChange(shown.at(1), QStringLiteral("1")).isEmpty(), "the value it shows changes nothing");
    const QJsonObject scale = draftRowChange(shown.at(1), QStringLiteral("2"));
    check(scale.value(QStringLiteral("pattern_scale")).toString() == QStringLiteral("2"),
          "a typed scale is set by its key");
    check(draftRowChange(shown.at(5), QString()).isEmpty(), "nothing typed where they differ changes nothing");
    const QJsonObject state = draftRowChange(shown.at(5), QStringLiteral("Closed"));
    check(state.value(QStringLiteral("dynamic:Visibility State")).toString() == QStringLiteral("Closed"),
          "a dynamic property is set by its row's key");
    const QJsonObject value = draftRowChange(shown.at(4), QStringLiteral("D8"));
    check(value.value(QStringLiteral("attribute:NUMBER")).toString() == QStringLiteral("D8"),
          "an attribute's value is set by its row's key");
  }

  // On a locked layer every row is there, shown only.
  const QList<DraftPropertyRow> locked = draftPropertyRows(answer, true);
  bool allShown = true;
  for (const DraftPropertyRow& row : locked) {
    allShown = allShown && row.field == DraftPropertyRow::Field::Shown;
  }
  check(locked.size() == 6 && allShown, "a locked layer's rows are shown only");

  // One entity of an answer without rows: its geometry.
  const QJsonObject one{{QStringLiteral("count"), 1},
                        {QStringLiteral("geometry"), QJsonArray{probeRow(QStringLiteral("radius"),
                                                                         QStringLiteral("Radius"),
                                                                         QStringLiteral("5"), true)}}};
  const QList<DraftPropertyRow> geometry = draftPropertyRows(one, false);
  check(geometry.size() == 1 && geometry.first().key == QStringLiteral("radius") &&
            geometry.first().field == DraftPropertyRow::Field::Typed,
        "an answer without rows shows one entity's geometry");

  check(draftChoiceText(QStringLiteral("Yes")) == QStringLiteral("Yes") &&
            draftChoiceText(QStringLiteral("ANSI31")) == QStringLiteral("ANSI31"),
        "choices are shown in words, names as they are");
  check(draftRowLabel(QStringLiteral("Cell A1")) == QStringLiteral("Cell A1"), "an unknown label stays the model's");
  return failures;
}

MITCAD_UNIT_TEST(draftPropertiesTests);
