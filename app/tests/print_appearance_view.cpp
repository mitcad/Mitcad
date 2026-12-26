// SPDX-License-Identifier: MIT
// The Print Appearance card without its window (mitcad#6169): whole bodies
// and faces clicked on and off, the setting and the queries they give and a
// stored setting shown again, an appearance set on what is picked, the
// answers of several bodies in one report with its words, and the relief
// drawn over the bodies with its legend.
#include "UnitTests.hpp"
#include "commands/PrintAnalysis.hpp"
#include "commands/PrintAppearanceView.hpp"

#include <cmath>
#include <cstdio>

#include <QColor>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QLocale>
#include <QStringList>
#include <QVector>

namespace {

using namespace mitcad;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "print_appearance_view.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

SelectionItem body(const char* uid) { return SelectionItem{SelectKind::Body, QLatin1String(uid), QString(), QString()}; }
SelectionItem face(const char* uid, const char* name, const char* occurrence = "") {
  return SelectionItem{SelectKind::Face, QLatin1String(uid), QLatin1String(name), QStringLiteral("plane"),
                       QLatin1String(occurrence)};
}

void pickTests() {
  // A body stands for all its faces; one of them clicked is left out, and
  // clicked again is back.
  Selection picks = normalizedPrintPicks({body("F1.b0"), face("F1.b0", "F1:top")});
  CHECK(picks.size() == 2 && leftOutOfBody(picks.at(1), picks) && !leftOutOfBody(picks.at(0), picks));
  QVector<PrintPick> bodies = printPicksOf(picks);
  CHECK(bodies.size() == 1 && bodies.first().whole && bodies.first().faces == QStringList(QStringLiteral("F1:top")));
  // The same face at another place of the component: the same one.
  CHECK(normalizedPrintPicks({body("F1.b0"), face("F1.b0", "F1:top"), face("F1.b0", "F1:top", "O1")}).size() == 1);

  // Faces alone are themselves; the body picked after them takes them in.
  picks = normalizedPrintPicks({face("F1.b0", "F1:top"), face("F2.b0", "F2:top"), face("F1.b0", "F1:side0")});
  bodies = printPicksOf(picks);
  CHECK(bodies.size() == 2 && !bodies.at(0).whole && bodies.at(0).faces.size() == 2 && !bodies.at(1).whole);
  CHECK(!leftOutOfBody(picks.first(), picks));
  picks.append(body("F1.b0"));
  bodies = printPicksOf(normalizedPrintPicks(picks));
  CHECK(bodies.size() == 2 && bodies.at(0).body == QLatin1String("F2.b0"));
  CHECK(bodies.at(1).whole && bodies.at(1).faces.isEmpty());

  const QHash<QString, QString> names{{QStringLiteral("F1.b0"), QStringLiteral("Plate")},
                                      {QStringLiteral("F2.b0"), QStringLiteral("Knob")}};
  CHECK(printPicksText({body("F1.b0")}, names) == QLatin1String("Plate"));
  const QString words = printPicksText({body("F1.b0"), face("F1.b0", "F1:top"), face("F2.b0", "F2:top")}, names);
  CHECK(words.contains(QLatin1String("Plate")) && words.contains(QLatin1String("Knob")));
  CHECK(!words.contains(QLatin1String("F1")) && !words.contains(QLatin1String("F2")));
}

void settingTests() {
  PrintAppearanceValues values;
  values.depth = 0.8;
  values.exclude = QStringList{QStringLiteral("holes"), QStringLiteral("emboss")};
  const PrintPick allBut{QStringLiteral("F1.b0"), true, {QStringLiteral("F1:top")}};
  const QJsonObject setting = printAppearanceSetting(allBut, values);
  CHECK(setting == QJsonObject({{QStringLiteral("depth"), 0.8},
                                {QStringLiteral("detail"), 0.4},
                                {QStringLiteral("scope"), QStringLiteral("all_but")},
                                {QStringLiteral("faces"), QJsonArray{QStringLiteral("F1:top")}},
                                {QStringLiteral("exclude"), QJsonArray{QStringLiteral("holes"), QStringLiteral("emboss")}}}));
  // Shown again as it was given.
  Selection shown = printPicksOfSetting(QStringLiteral("F1.b0"), QStringLiteral("O1"), setting);
  CHECK(shown.size() == 2 && shown.at(0).kind == SelectKind::Body && shown.at(0).occurrence == QLatin1String("O1"));
  CHECK(printAppearanceSetting(printPicksOf(shown).first(), values) == setting);
  const PrintPick only{QStringLiteral("F1.b0"), false, {QStringLiteral("F1:side0")}};
  const QJsonObject some = printAppearanceSetting(only, values);
  CHECK(some.value(QStringLiteral("scope")).toString() == QLatin1String("only"));
  shown = printPicksOfSetting(QStringLiteral("F1.b0"), QString(), some);
  CHECK(shown.size() == 1 && shown.first().kind == SelectKind::Face);

  // The view's triangles are shared by the bodies; without any the numbers
  // alone are asked for.
  QVector<QJsonObject> queries =
      printAppearanceQueries({allBut, only}, values, QStringLiteral("oak"), QStringLiteral("/designs"), 80000);
  CHECK(queries.size() == 2);
  CHECK(queries.at(0).value(QStringLiteral("query")).toString() == QLatin1String("print_appearance"));
  CHECK(queries.at(0).value(QStringLiteral("mesh")).toInt() == 40000);
  CHECK(queries.at(0).value(QStringLiteral("appearance")).toString() == QLatin1String("oak"));
  CHECK(queries.at(1).value(QStringLiteral("design_folder")).toString() == QLatin1String("/designs"));
  // Whether the print can have it: the same questions without the view's
  // triangles (mitcad#6519).
  const QVector<QJsonObject> checks = printAppearanceChecks(queries);
  CHECK(checks.size() == 2);
  for (qsizetype i = 0; i < checks.size(); ++i) {
    CHECK(checks.at(i).value(QStringLiteral("check")).toBool());
    CHECK(!checks.at(i).contains(QStringLiteral("mesh")));
    CHECK(checks.at(i).value(QStringLiteral("setting")) == queries.at(i).value(QStringLiteral("setting")));
    CHECK(checks.at(i).value(QStringLiteral("appearance")) == queries.at(i).value(QStringLiteral("appearance")));
  }
  queries = printAppearanceQueries({allBut}, values, QString(), QString(), 0);
  CHECK(queries.first().size() == 3);
  CHECK(printAppearanceQueries({}, values, QString(), QString(), 100).isEmpty());

  // The first five kinds stay smooth at first.
  const QVector<PrintSmoothKind> kinds = printSmoothKinds();
  CHECK(kinds.size() == 7);
  for (qsizetype i = 0; i < kinds.size(); ++i) {
    CHECK(kinds.at(i).checked == (i < 5));
  }
  CHECK(printSmoothLabel(QStringLiteral("Holes"), 0) == QLatin1String("Holes"));
  CHECK(printSmoothLabel(QStringLiteral("Holes"), 3) == QLatin1String("Holes (3)"));
}

void lookTests() {
  const QString oak = QStringLiteral("oak");
  const QJsonObject row{
      {QStringLiteral("uid"), QStringLiteral("F1.b0")},
      {QStringLiteral("face_appearances"),
       QJsonArray{QJsonObject{{QStringLiteral("face"), QStringLiteral("F1:side0")},
                              {QStringLiteral("appearance"), QStringLiteral("red")},
                              {QStringLiteral("faces"), QJsonArray{QStringLiteral("F1:side0")}}},
                  QJsonObject{{QStringLiteral("feature"), QStringLiteral("F2")},
                              {QStringLiteral("appearance"), QStringLiteral("blue")},
                              {QStringLiteral("faces"), QJsonArray{QStringLiteral("F2:side")}}}}}};
  const QJsonArray faces{QJsonObject{{QStringLiteral("names"), QJsonArray{QStringLiteral("F1:top")}}},
                         QJsonObject{{QStringLiteral("names"),
                                      QJsonArray{QStringLiteral("F1:side0"), QStringLiteral("F3:side0")}}},
                         QJsonObject{{QStringLiteral("names"), QJsonArray{QStringLiteral("F2:side")}}}};
  // All of the body: the body's, and its faces' own no longer in the way.
  QJsonArray commands = printAppearanceLookCommands({QStringLiteral("F1.b0"), true, {}}, oak, row, faces);
  CHECK(commands.size() == 3);
  CHECK(commands.at(0).toObject().value(QStringLiteral("cmd")).toString() == QLatin1String("set_body_appearance"));
  CHECK(commands.at(1).toObject().value(QStringLiteral("appearance")).isNull());
  CHECK(commands.at(1).toObject().value(QStringLiteral("faces")).toArray() == QJsonArray{QStringLiteral("F1:side0")});
  CHECK(commands.at(2).toObject().value(QStringLiteral("appearance")).toString() == oak);
  CHECK(commands.at(2).toObject().value(QStringLiteral("faces")).toArray() == QJsonArray{QStringLiteral("F2:side")});
  // All but one, named by its other name: the others, the body's kept.
  commands = printAppearanceLookCommands({QStringLiteral("F1.b0"), true, {QStringLiteral("F3:side0")}}, oak, row, faces);
  CHECK(commands.size() == 1);
  CHECK(commands.at(0).toObject().value(QStringLiteral("faces")).toArray() ==
        (QJsonArray{QStringLiteral("F1:top"), QStringLiteral("F2:side")}));
  // Only some.
  commands = printAppearanceLookCommands({QStringLiteral("F1.b0"), false, {QStringLiteral("F1:top")}}, oak, row, {});
  CHECK(commands.size() == 1);
  CHECK(commands.at(0).toObject().value(QStringLiteral("faces")).toArray() == QJsonArray{QStringLiteral("F1:top")});
}

QJsonObject look(const char* id, const char* name) {
  return {{QStringLiteral("appearance"), QLatin1String(id)}, {QStringLiteral("name"), QLatin1String(name)}};
}

void reportTests() {
  QJsonObject amount = look("oak", "Oak");
  amount.insert(QStringLiteral("amount"), 0.3);
  const QJsonObject first{{QStringLiteral("picked"), 9},
                          {QStringLiteral("relief"), 5},
                          {QStringLiteral("left_out"), 3},
                          {QStringLiteral("curved"), 1},
                          {QStringLiteral("kinds"), QJsonObject{{QStringLiteral("holes"), 2},
                                                                {QStringLiteral("print_bed_face"), 1}}},
                          {QStringLiteral("amounts"), QJsonArray{amount}},
                          {QStringLiteral("triangles"), 124998}};
  PrintAppearanceReport report = printAppearanceReport({first});
  CHECK(printAppearanceLog(report) ==
        QLatin1String("relief on 5 of 9 faces, 3 left out, 1 curved, 0 without an image, 0 flat; 124998 triangles; "
                      "kinds holes 2, print_bed_face 1"));
  CHECK(report.amount && *report.amount == 0.3 && report.looks.size() == 1);
  CHECK(printTrianglesText(report).contains(QLocale().toString(125000)));
  CHECK(printTrianglesWarning(report).isEmpty());
  CHECK(!printCurvedText(report).isEmpty() && printNoImageText(report).isEmpty());

  // A second body: summed, the warning by the one body with the most.
  const QJsonObject second{{QStringLiteral("picked"), 2},
                           {QStringLiteral("no_image"), 2},
                           {QStringLiteral("kinds"), QJsonObject{{QStringLiteral("holes"), 1}}},
                           {QStringLiteral("without_image"), QJsonArray{look("red", "Red Plastic")}},
                           {QStringLiteral("triangles"), 1900000}};
  report = printAppearanceReport({first, second});
  CHECK(report.picked == 11 && report.kinds.value(QStringLiteral("holes")) == 3);
  CHECK(report.triangles == 2024998 && printTrianglesWarning(report).isEmpty());
  CHECK(printNoImageText(report).contains(QLatin1String("Red Plastic")) && report.looks.size() == 2);
  QJsonObject large = second;
  large.insert(QStringLiteral("triangles"), 2000001);
  CHECK(!printTrianglesWarning(printAppearanceReport({large})).isEmpty());

  // A face without an appearance, and an image of one height.
  const QJsonObject bare{{QStringLiteral("without_image"), QJsonArray{look("", "")}},
                         {QStringLiteral("flat_images"), QJsonArray{look("chrome", "Chrome")}}};
  const QString words = printNoImageText(printAppearanceReport({bare}));
  CHECK(words.contains(QLatin1String("Chrome")) && words.count(QLatin1Char('\n')) == 1);
}

QJsonObject group(const char* state, const QJsonArray& positions) {
  return {{QStringLiteral("state"), QLatin1String(state)},
          {QStringLiteral("color"), QJsonArray{1.0, 0.5, 0.0}},
          {QStringLiteral("positions"), positions}};
}

void overlayTests() {
  CHECK(printAppearanceOverlayJson({QJsonObject{{QStringLiteral("picked"), 1}}}).isEmpty());
  // One triangle facing up with relief, one down that stays smooth and one
  // not picked, shown at two places 10 mm apart.
  const QJsonArray up{0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.0, 1.0, 1.0};
  const QJsonArray down{0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0};
  const QJsonArray here{1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0};
  const QJsonArray there{1.0, 0.0, 0.0, 10.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0};
  const QJsonObject mesh{
      {QStringLiteral("placements"), QJsonArray{QJsonValue(here), QJsonValue(there)}},
      {QStringLiteral("groups"), QJsonArray{group("relief", up), group("smooth", down), group("not_picked", up)}}};
  const QJsonObject json = printAppearanceOverlayJson({QJsonObject{{QStringLiteral("mesh"), mesh}}});
  PrintOverlay overlay;
  const QColor gray(128, 128, 128);
  addPrintAppearanceOverlay(json, gray, overlay);
  CHECK(overlay.surface && overlay.printAppearance && !overlay.isEmpty());
  CHECK(overlay.shaded.size() == 4 * 9 && overlay.shadedColors.size() == 4 * 3);
  if (overlay.shaded.size() == 36 && overlay.shadedColors.size() == 12) {
    CHECK(overlay.shaded[0] == 0.0F && overlay.shaded[9] == 10.0F && overlay.shaded[2] == 1.0F);
    // The face's color, lighter up than down.
    CHECK(qRed(overlay.shadedColors[0]) > 200 && qBlue(overlay.shadedColors[0]) == 0);
    CHECK(qRed(overlay.shadedColors[6]) < 128 && qRed(overlay.shadedColors[6]) == qBlue(overlay.shadedColors[6]));
  }
  CHECK(overlay.legend.size() == 2 && overlay.legend.back().first == gray);
  CHECK(printOverlayLog(overlay).contains(QLatin1String(", relief 4 triangle(s)")));

  PrintOverlay none;
  addPrintAppearanceOverlay({}, gray, none);
  CHECK(none.isEmpty() && !none.printAppearance);
}

} // namespace

int printAppearanceViewTests() {
  failures = 0;
  pickTests();
  settingTests();
  lookTests();
  reportTests();
  overlayTests();
  return failures;
}
MITCAD_UNIT_TEST(printAppearanceViewTests);
