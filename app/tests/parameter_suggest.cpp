// SPDX-License-Identifier: MIT
// Parameter suggestions of expression fields (mitcad#567, mitcad#568): the
// name at the caret, what matches it and in what order, what a choice does
// to the text, the choices a field cannot take, new names; and on a plain
// field of a window on the offscreen platform, the list's keys (Enter puts
// the reference in without the field's own Enter, Esc only closes the
// list), the fx browser searching comments, and `name = …`; Edit
// Formula… keeping the `name =` (mitcad#755), and the context menu acting
// on the field's caret and selection (mitcad#756); Up and Down stepping a
// plain value with the list closed (mitcad#1254), and not while the model
// computes (mitcad#1360); the step buttons at a stepping field's right end
// (mitcad#2327); Remove Name in the browser and the menu (mitcad#1577).
#include "UnitTests.hpp"
#include "framework/FormulaEditor.hpp"
#include "framework/ModelBusy.hpp"
#include "framework/ParameterField.hpp"
#include "framework/ParameterSuggest.hpp"
#include "framework/Theme.hpp"
#include "framework/ValueStep.hpp"
#include "framework/WindowStyle.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <vector>

#include <QAction>
#include <QApplication>
#include <QClipboard>
#include <QColor>
#include <QContextMenuEvent>
#include <QEvent>
#include <QEventLoop>
#include <QFocusEvent>
#include <QFontMetrics>
#include <QGuiApplication>
#include <QHelpEvent>
#include <QImage>
#include <QItemSelectionModel>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLineEdit>
#include <QList>
#include <QMenu>
#include <QModelIndex>
#include <QMouseEvent>
#include <QPainter>
#include <QPalette>
#include <QPlainTextEdit>
#include <QPoint>
#include <QPointF>
#include <QProxyStyle>
#include <QRect>
#include <QString>
#include <QStringList>
#include <QStyle>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QTimer>
#include <QToolButton>
#include <QToolTip>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QWheelEvent>
#include <QWidget>
#include <QtLogging>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "parameter_suggest.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject parameter(const char* name, const char* expression, const char* text, const char* unit,
                      const char* kind, const char* comment, const QStringList& uses = {},
                      const char* owner = "") {
  return {{QStringLiteral("name"), QString::fromUtf8(name)},
          {QStringLiteral("expression"), QString::fromUtf8(expression)},
          {QStringLiteral("text"), QString::fromUtf8(text)},
          {QStringLiteral("unit"), QString::fromUtf8(unit)},
          {QStringLiteral("kind"), QString::fromUtf8(kind)},
          {QStringLiteral("comment"), QString::fromUtf8(comment)},
          {QStringLiteral("owner"), QString::fromUtf8(owner)},
          {QStringLiteral("dependencies"), QJsonArray::fromStringList(uses)}};
}

// A small design's parameters, as the `parameters` query gives them: three
// user parameters (two lengths, an angle), model parameters of which d1
// uses width and d2 uses d1, and Sketch1's (F1) driven reference d3.
QJsonArray designParameters() {
  return {parameter("width", "30 mm", "30 mm", "mm", "user", ""),
          parameter("thickness", "4 mm", "4 mm", "mm", "user", "Wall thickness"),
          parameter("tilt", "15 deg", "15 deg", "deg", "user", ""),
          parameter("d1", "width + 5 mm", "35 mm", "mm", "model", "Extrude1 distance", {QStringLiteral("width")},
                    "F2"),
          parameter("d10", "2 mm", "2 mm", "mm", "model", "Fillet1 radius", {}, "F3"),
          parameter("d2", "d1 * 2", "70 mm", "mm", "model", "Sketch1 length", {QStringLiteral("d1")}, "F1"),
          parameter("d3", "25", "25 mm", "mm", "reference", "Sketch1 length (driven)", {}, "F1")};
}

// A driven dimension of a linked projection's row (mitcad#5756): the linked
// design's parameter it measures and the linked component's name.
QJsonObject linkedParameter(const char* name, const char* comment, const char* owner, const char* source) {
  QJsonObject row = parameter(name, "25.7 mm", "25.7 mm", "mm", "reference", comment, {}, owner);
  if (source != nullptr) {
    row.insert(QStringLiteral("source_parameter"), QString::fromUtf8(source));
    row.insert(QStringLiteral("source_component"), QStringLiteral("CommonThings"));
  }
  return row;
}

// The parameters of a design like cloud report #2286's (mitcad#5898): two
// projected circles measured by driven dimensions d1 and d4 of 25.7 mm,
// both driven by the linked design's Rør_Ydre_Diameter; d7 of the same
// value driven by another parameter there (Rod_Diameter); d8 of the same
// value without a source the model names (unresolved, ambiguous or
// detached); d2 and Extrude2's distance d6 only calculated from d1; and a
// user parameter.
QJsonArray linkedDesignParameters() {
  return {parameter("wall", "2 mm", "2 mm", "mm", "user", "Wall thickness"),
          linkedParameter("d1", "Sketch3 diameter (driven)", "F4", "Rør_Ydre_Diameter"),
          parameter("d2", "d1+8", "33.7 mm", "mm", "model", "Sketch3 diameter", {QStringLiteral("d1")}, "F4"),
          linkedParameter("d4", "Sketch4 diameter (driven)", "F6", "Rør_Ydre_Diameter"),
          parameter("d6", "d1/2+3+d1", "41.55 mm", "mm", "model", "Extrude2 distance", {QStringLiteral("d1")}, "F8"),
          linkedParameter("d7", "Sketch5 diameter (driven)", "F9", "Rod_Diameter"),
          linkedParameter("d8", "Sketch6 diameter (driven)", "F10", nullptr)};
}

// The `formula_help` answer for `d1/2+3+d1` (mitcad#5898) at `cursor`
// (UTF-8 bytes): its tokens, and as selection the first d1 at 0..2, the
// second at 7..9, the number 3 between them.
QJsonObject linkedFormulaHelp(const QJsonObject& asked) {
  const QJsonArray tokens{
      QJsonObject{{QStringLiteral("kind"), QStringLiteral("name")}, {QStringLiteral("start"), 0}, {QStringLiteral("end"), 2}},
      QJsonObject{{QStringLiteral("kind"), QStringLiteral("operator")}, {QStringLiteral("start"), 2}, {QStringLiteral("end"), 3}},
      QJsonObject{{QStringLiteral("kind"), QStringLiteral("number")}, {QStringLiteral("start"), 3}, {QStringLiteral("end"), 4}},
      QJsonObject{{QStringLiteral("kind"), QStringLiteral("operator")}, {QStringLiteral("start"), 4}, {QStringLiteral("end"), 5}},
      QJsonObject{{QStringLiteral("kind"), QStringLiteral("number")}, {QStringLiteral("start"), 5}, {QStringLiteral("end"), 6}},
      QJsonObject{{QStringLiteral("kind"), QStringLiteral("operator")}, {QStringLiteral("start"), 6}, {QStringLiteral("end"), 7}},
      QJsonObject{{QStringLiteral("kind"), QStringLiteral("name")}, {QStringLiteral("start"), 7}, {QStringLiteral("end"), 9}}};
  if (asked.value(QStringLiteral("expression")).toString() != QStringLiteral("d1/2+3+d1")) {
    return QJsonObject();
  }
  const int cursor = asked.value(QStringLiteral("cursor")).toInt();
  QJsonObject selection{{QStringLiteral("start"), 5}, {QStringLiteral("end"), 6}, {QStringLiteral("text"), QStringLiteral("3 mm")}};
  if (cursor <= 2) {
    selection = {{QStringLiteral("start"), 0}, {QStringLiteral("end"), 2}, {QStringLiteral("text"), QStringLiteral("25.7 mm")}};
  } else if (cursor >= 7) {
    selection = {{QStringLiteral("start"), 7}, {QStringLiteral("end"), 9}, {QStringLiteral("text"), QStringLiteral("25.7 mm")}};
  }
  return {{QStringLiteral("tokens"), tokens},
          {QStringLiteral("selection"), selection},
          {QStringLiteral("result"), QJsonObject{{QStringLiteral("text"), QStringLiteral("41.55 mm")}}}};
}

QStringList names(const std::vector<ParameterChoice>& choices) {
  QStringList found;
  for (const ParameterChoice& choice : choices) {
    found << choice.parameter->name;
  }
  return found;
}

const ParameterChoice* choiceOf(const std::vector<ParameterChoice>& choices, const QString& name) {
  for (const ParameterChoice& choice : choices) {
    if (choice.parameter->name == name) {
      return &choice;
    }
  }
  return nullptr;
}

void fragmentTests() {
  // In `width / 2 + thi` the list is for `thi`.
  NameFragment f = nameFragmentAt(QStringLiteral("width / 2 + thi"), 15);
  CHECK(f.active);
  CHECK(f.typed == QStringLiteral("thi"));
  CHECK(f.start == 12 && f.length == 3);
  // In the middle of an expression and of a name: filtered by what is
  // before the caret, the whole name replaced.
  f = nameFragmentAt(QStringLiteral("a + thi * 2"), 6);
  CHECK(f.active && f.typed == QStringLiteral("th") && f.start == 4 && f.length == 3);
  // After an operator: a name.
  CHECK(nameFragmentAt(QStringLiteral("1.5 + x"), 7).active);
  CHECK(nameFragmentAt(QStringLiteral("max(a; wi"), 9).active);
  // Units, numbers, functions: no list.
  CHECK(!nameFragmentAt(QStringLiteral("30 mm"), 5).active);
  CHECK(!nameFragmentAt(QStringLiteral("d1 mm"), 5).active);
  CHECK(!nameFragmentAt(QStringLiteral("(a + b) in"), 10).active);
  CHECK(!nameFragmentAt(QStringLiteral("12mm"), 4).active);
  CHECK(!nameFragmentAt(QStringLiteral("2e3"), 3).active);
  CHECK(!nameFragmentAt(QStringLiteral("ma(1; 2)"), 2).active);
  CHECK(!nameFragmentAt(QStringLiteral("d1 * "), 5).active);
  CHECK(!nameFragmentAt(QString(), 0).active);
  // `name = …` names the field's own parameter: not a reference.
  f = nameFragmentAt(QStringLiteral("width = 3"), 2);
  CHECK(!f.active && f.assigned);
  CHECK(nameFragmentAt(QStringLiteral("wi == 3"), 2).active); // a comparison
  CHECK(nameFragmentAt(QStringLiteral("width = thi"), 11).active);
}

void insertionTests() {
  // Only the name typed is replaced; the rest of the expression stays.
  Insertion in = insertParameter(QStringLiteral("width / 2 + thi"), 15, -1, 0, QStringLiteral("thickness"));
  CHECK(in.text == QStringLiteral("width / 2 + thickness"));
  CHECK(in.caret == 21);
  CHECK(in.from == 12 && in.length == 3);
  in = insertParameter(QStringLiteral("a + thi * 2"), 6, -1, 0, QStringLiteral("thickness"));
  CHECK(in.text == QStringLiteral("a + thickness * 2"));
  CHECK(in.caret == 13);
  // At the caret after an operator, and into an empty field.
  in = insertParameter(QStringLiteral("d1 * "), 5, -1, 0, QStringLiteral("width"));
  CHECK(in.text == QStringLiteral("d1 * width") && in.caret == 10);
  CHECK(insertParameter(QString(), 0, -1, 0, QStringLiteral("width")).text == QStringLiteral("width"));
  // A selection (a value not edited yet) is replaced.
  CHECK(insertParameter(QStringLiteral("10 mm"), 5, 0, 5, QStringLiteral("width")).text == QStringLiteral("width"));
  // At the caret where no name is; never in place of a unit.
  CHECK(insertParameter(QStringLiteral("2 * 3 mm"), 3, -1, 0, QStringLiteral("w")).text ==
        QStringLiteral("2 *w 3 mm"));
  CHECK(insertParameter(QStringLiteral("2 * 3 mm"), 8, -1, 0, QStringLiteral("w")).text ==
        QStringLiteral("2 * 3 mmw"));
  CHECK(expressionPart(QStringLiteral("width = d1 * 2")) == QStringLiteral("d1 * 2"));
  CHECK(expressionPart(QStringLiteral(" w=3")) == QStringLiteral("3"));
  CHECK(expressionPart(QStringLiteral("d1 == 2")) == QStringLiteral("d1 == 2"));
  // Where the expression starts: after the `name =` the match found, not
  // where its text first occurs (mitcad#755).
  CHECK(expressionStart(QStringLiteral("t2 = 2")) == 5);
  CHECK(expressionStart(QStringLiteral("width = w")) == 8);
  CHECK(expressionStart(QStringLiteral("depth = ")) == 8);
  CHECK(expressionStart(QStringLiteral(" w=3")) == 3);
  CHECK(expressionStart(QStringLiteral("d1 == 2")) == 0);
  CHECK(expressionStart(QStringLiteral("  2 * d1")) == 2);
  // The leading name and automatic names (mitcad#1577).
  CHECK(namedPrefix(QStringLiteral("width = 20 mm")) == QStringLiteral("width"));
  CHECK(namedPrefix(QStringLiteral(" w=3")) == QStringLiteral("w"));
  CHECK(namedPrefix(QStringLiteral("20 mm")).isEmpty());
  CHECK(namedPrefix(QStringLiteral("d1 == 2")).isEmpty());
  CHECK(isAutomaticName(QStringLiteral("d1")));
  CHECK(isAutomaticName(QStringLiteral("d120")));
  CHECK(!isAutomaticName(QStringLiteral("d")));
  CHECK(!isAutomaticName(QStringLiteral("d01")));
  CHECK(!isAutomaticName(QStringLiteral("d1a")));
  CHECK(!isAutomaticName(QStringLiteral("width")));
  CHECK(!isAutomaticName(QStringLiteral("D1")));
}

void nameTests() {
  CHECK(isValidParameterName(QStringLiteral("width")));
  CHECK(isValidParameterName(QStringLiteral("_a1")));
  CHECK(isValidParameterName(QStringLiteral("breite_ä")));
  CHECK(!isValidParameterName(QStringLiteral("1a")));
  CHECK(!isValidParameterName(QStringLiteral("a b")));
  CHECK(!isValidParameterName(QString()));
  // Units, functions and constants are reserved.
  CHECK(!isValidParameterName(QStringLiteral("mm")));
  CHECK(!isValidParameterName(QStringLiteral("deg")));
  CHECK(!isValidParameterName(QStringLiteral("sin")));
  CHECK(!isValidParameterName(QStringLiteral("PI")));
  // Functions and PI in any case (mitcad#663); units and E only as written.
  CHECK(!isValidParameterName(QStringLiteral("pi")));
  CHECK(!isValidParameterName(QStringLiteral("Max")));
  CHECK(!isValidParameterName(QStringLiteral("SUM")));
  CHECK(!isValidParameterName(QStringLiteral("value")));
  CHECK(isValidParameterName(QStringLiteral("MM")));
  CHECK(isValidParameterName(QStringLiteral("e")));
  CHECK(isValidParameterName(QStringLiteral("maximum")));
  CHECK(kindOfUnit(QString()) == ParameterKind::Unitless);
  CHECK(kindOfUnit(QStringLiteral("deg")) == ParameterKind::Angle);
  CHECK(kindOfUnit(QStringLiteral("rad")) == ParameterKind::Angle);
  CHECK(kindOfUnit(QStringLiteral("mm")) == ParameterKind::Length);
  CHECK(kindOfUnit(QStringLiteral("in")) == ParameterKind::Length);
  CHECK(naturalLess(QStringLiteral("d2"), QStringLiteral("d10")));
  CHECK(!naturalLess(QStringLiteral("d10"), QStringLiteral("d2")));
  CHECK(naturalLess(QStringLiteral("a"), QStringLiteral("B")));
  CHECK(naturalLess(QStringLiteral("d1"), QStringLiteral("d1a")));
  CHECK(kindProblem(ParameterKind::Length, ParameterKind::Unitless).isEmpty());
  CHECK(kindProblem(ParameterKind::Angle, ParameterKind::Angle).isEmpty());
  CHECK(!kindProblem(ParameterKind::Angle, ParameterKind::Length).isEmpty());
  CHECK(!kindProblem(ParameterKind::Unitless, ParameterKind::Length).isEmpty());
  // Texts (mitcad#664): a text field takes texts only, a number field no text.
  CHECK(kindOfUnit(QStringLiteral("Text")) == ParameterKind::Text);
  CHECK(kindProblem(ParameterKind::Text, ParameterKind::Text).isEmpty());
  CHECK(!kindProblem(ParameterKind::Text, ParameterKind::Unitless).isEmpty());
  CHECK(!kindProblem(ParameterKind::Length, ParameterKind::Text).isEmpty());
  CHECK(!kindProblem(ParameterKind::Unitless, ParameterKind::Text).isEmpty());
  CHECK(isValidParameterName(QStringLiteral("Left")));
  CHECK(isValidParameterName(QStringLiteral("len")));
  CHECK(numberWithUnit(QStringLiteral("30"), QStringLiteral("mm")) == QStringLiteral("30 mm"));
  CHECK(numberWithUnit(QStringLiteral("2,5"), QStringLiteral("mm")) == QStringLiteral("2.5 mm"));
  CHECK(numberWithUnit(QStringLiteral("d1 * 2"), QStringLiteral("mm")) == QStringLiteral("d1 * 2"));
  CHECK(numberWithUnit(QStringLiteral("4"), QString()) == QStringLiteral("4"));
}

void matchTests() {
  const std::vector<SuggestedParameter> parameters = suggestedParameters(designParameters());
  CHECK(parameters.size() == 7);
  CHECK(parameters[0].group == SuggestedParameter::Group::User);
  CHECK(parameters[3].group == SuggestedParameter::Group::Model);
  CHECK(parameters[6].reference);
  CHECK(parameters[2].kind == ParameterKind::Angle);
  const auto whole = [](const QString& name) { return name; };
  SuggestContext length;
  // Names that start with the text first, then those that contain it.
  CHECK(names(matchParameters(parameters, QStringLiteral("th"), false, length, whole)) ==
        QStringList({QStringLiteral("thickness"), QStringLiteral("width")}));
  // User parameters first, then the model's in natural order.
  CHECK(names(matchParameters(parameters, QStringLiteral("d"), false, length, whole)) ==
        QStringList({QStringLiteral("width"), QStringLiteral("d1"), QStringLiteral("d2"), QStringLiteral("d3"),
                     QStringLiteral("d10")}));
  // Case-insensitive; similar names all listed, the exact one first.
  CHECK(names(matchParameters(parameters, QStringLiteral("D1"), false, length, whole)) ==
        QStringList({QStringLiteral("d1"), QStringLiteral("d10")}));
  // No match.
  CHECK(matchParameters(parameters, QStringLiteral("xyz"), false, length, whole).empty());
  // Comments only in the browser's search.
  CHECK(matchParameters(parameters, QStringLiteral("wall"), false, length, whole).empty());
  CHECK(names(matchParameters(parameters, QStringLiteral("wall"), true, length, whole)) ==
        QStringList({QStringLiteral("thickness")}));
  // Everything for an empty filter.
  CHECK(matchParameters(parameters, QString(), true, length, whole).size() == 7);

  // An angle as a length field's whole expression is explained, not
  // offered as valid; inside an expression it is fine.
  std::vector<ParameterChoice> choices = matchParameters(parameters, QStringLiteral("ti"), false, length, whole);
  CHECK(choices.size() == 1 && !choices.front().problem.isEmpty());
  const auto inside = [](const QString& name) { return QStringLiteral("d1 * tan(%1)").arg(name); };
  choices = matchParameters(parameters, QStringLiteral("ti"), false, length, inside);
  CHECK(choices.size() == 1 && choices.front().problem.isEmpty());
  SuggestContext angle;
  angle.kind = ParameterKind::Angle;
  choices = matchParameters(parameters, QStringLiteral("t"), false, angle, whole);
  CHECK(choiceOf(choices, QStringLiteral("tilt")) && choiceOf(choices, QStringLiteral("tilt"))->problem.isEmpty());
  CHECK(choiceOf(choices, QStringLiteral("thickness")) &&
        !choiceOf(choices, QStringLiteral("thickness"))->problem.isEmpty());

  // The field's own parameter is not offered; those that use it would
  // make a cycle.
  SuggestContext own;
  own.own = QStringLiteral("d1");
  choices = matchParameters(parameters, QStringLiteral("d"), false, own, whole);
  CHECK(!choiceOf(choices, QStringLiteral("d1")));
  CHECK(choiceOf(choices, QStringLiteral("d2")) && !choiceOf(choices, QStringLiteral("d2"))->problem.isEmpty());
  CHECK(choiceOf(choices, QStringLiteral("d10")) && choiceOf(choices, QStringLiteral("d10"))->problem.isEmpty());
  CHECK(dependentsOf(parameters, QStringLiteral("width")) == QStringList({QStringLiteral("d1"), QStringLiteral("d2")}));
  // A sketch dimension keeps its own parameter as a user parameter when its
  // value uses it (mitcad#1535): those that use it are no cycle there.
  own.keepOwn = true;
  choices = matchParameters(parameters, QStringLiteral("d"), false, own, whole);
  CHECK(!choiceOf(choices, QStringLiteral("d1")));
  CHECK(choiceOf(choices, QStringLiteral("d2")) && choiceOf(choices, QStringLiteral("d2"))->problem.isEmpty());
  own.keepOwn = false;
  // A sketch cannot use what its own driven dimensions measure.
  SuggestContext sketch;
  sketch.sketch = QStringLiteral("F1");
  choices = matchParameters(parameters, QStringLiteral("d3"), false, sketch, whole);
  CHECK(choices.size() == 1 && !choices.front().problem.isEmpty());
  sketch.sketch = QStringLiteral("F4");
  choices = matchParameters(parameters, QStringLiteral("d3"), false, sketch, whole);
  CHECK(choices.size() == 1 && choices.front().problem.isEmpty());

  // New names: taken, reserved, invalid, free.
  const SuggestedParameter* existing = nullptr;
  CHECK(!newNameProblem(parameters, QStringLiteral("width"), &existing).isEmpty());
  CHECK(existing != nullptr && existing->name == QStringLiteral("width"));
  CHECK(!newNameProblem(parameters, QStringLiteral("mm"), &existing).isEmpty() && existing == nullptr);
  CHECK(!newNameProblem(parameters, QStringLiteral("1x")).isEmpty());
  CHECK(!newNameProblem(parameters, QString()).isEmpty());
  CHECK(newNameProblem(parameters, QStringLiteral("depth")).isEmpty());
}

// Why a name cannot be a parameter's (mitcad#6560, GitHub
// mitcad/Mitcad#1916): the model's words (core/expr/src/names.rs, the same
// names in its test), and what Make Parameter's field holds.
void nameProblemTests() {
  const auto problem = [](const char* name) { return parameterNameProblem(QString::fromUtf8(name)); };
  CHECK(problem("Pattern Extent") ==
        QStringLiteral("Pattern Extent is not a parameter name: a name has no spaces, use letters, digits and _"));
  CHECK(problem("1a") == QStringLiteral("1a is not a parameter name: a name starts with a letter or _"));
  CHECK(problem("Pattern-Extent 2") ==
        QStringLiteral("Pattern-Extent 2 is not a parameter name: a name has no “-”, use letters, digits and _"));
  CHECK(problem("mm") == QStringLiteral("mm is a unit, not a parameter name"));
  CHECK(problem("Max") == QStringLiteral("Max is a function, not a parameter name"));
  CHECK(problem("pi") == QStringLiteral("pi is a constant, not a parameter name"));
  CHECK(problem("E") == QStringLiteral("E is a constant, not a parameter name"));
  CHECK(problem("random") == QStringLiteral("random is a reserved word, not a parameter name"));
  CHECK(!problem("").isEmpty());
  for (const char* name : {"PatternExtent", "_a1", "breite_ä", "MM", "Left", "Index"}) {
    CHECK(problem(name).isEmpty());
  }

  const QSet<QString> taken{QStringLiteral("PatternExtent"), QStringLiteral("distance1")};
  CHECK(parameterNameProblem(QStringLiteral("PatternExtent"), taken) ==
        QStringLiteral("PatternExtent is taken: give another name"));
  CHECK(parameterNameProblem(QStringLiteral("patternextent"), taken).isEmpty()); // case counts
  TypedParameterName typed = typedParameterName(QStringLiteral(" gap = 12 mm"), taken);
  CHECK(typed.isUsable() && typed.name == QStringLiteral("gap")); // the value part is not read
  typed = typedParameterName(QStringLiteral("Pattern Extent = 12 mm"), taken);
  CHECK(!typed.isUsable() && typed.problem == problem("Pattern Extent"));
  typed = typedParameterName(QStringLiteral("  "), taken);
  CHECK(!typed.isUsable() && typed.problem.isEmpty()); // not typed yet
}

// Linked parameters (mitcad#5898, cloud report #2286): the query's two
// fields read into the suggestions, the text beside the name and the
// sentence, only for a driven dimension the model names a source of; the
// name a formula's inspected part refers to, by its token, never by value.
void linkedSourceTests() {
  const std::vector<SuggestedParameter> parameters = suggestedParameters(linkedDesignParameters());
  CHECK(parameters.size() == 7);
  const SuggestedParameter* d1 = parameterNamed(parameters, QStringLiteral("d1"));
  const SuggestedParameter* d4 = parameterNamed(parameters, QStringLiteral("d4"));
  const SuggestedParameter* d7 = parameterNamed(parameters, QStringLiteral("d7"));
  CHECK(d1 != nullptr && d4 != nullptr && d7 != nullptr);
  if (d1 == nullptr || d4 == nullptr || d7 == nullptr) {
    return;
  }
  CHECK(d1->sourceParameter == QStringLiteral("Rør_Ydre_Diameter"));
  CHECK(d1->sourceComponent == QStringLiteral("CommonThings"));
  CHECK(linkedSourceLabel(*d1) == QStringLiteral("from Rør_Ydre_Diameter"));
  CHECK(linkedSourceLabel(*d4) == QStringLiteral("from Rør_Ydre_Diameter"));
  CHECK(linkedSourceSentence(*d1) == QStringLiteral("d1 measures Rør_Ydre_Diameter of the linked component CommonThings"));
  CHECK(linkedSourceSentence(*d4) == QStringLiteral("d4 measures Rør_Ydre_Diameter of the linked component CommonThings"));
  // The same value, another driver: its own source.
  CHECK(linkedSourceLabel(*d7) == QStringLiteral("from Rod_Diameter"));
  // No source named (d8), calculated from d1 (d2, d6), a user parameter:
  // nothing beside them, nothing guessed from the equal value.
  for (const char* name : {"d8", "d2", "d6", "wall"}) {
    const SuggestedParameter* other = parameterNamed(parameters, QString::fromLatin1(name));
    CHECK(other != nullptr && other->sourceParameter.isEmpty() && linkedSourceLabel(*other).isEmpty() &&
          linkedSourceSentence(*other).isEmpty());
  }
  // The ordinary design's parameters have none.
  for (const SuggestedParameter& p : suggestedParameters(designParameters())) {
    CHECK(linkedSourceLabel(p).isEmpty());
  }
  // A linked skeleton's parameter (mitcad#6566): among the user parameters,
  // with its component beside its name.
  QJsonObject skeleton = parameter("Common_Width", "400 mm", "400 mm", "mm", "linked", "Frame width");
  skeleton.insert(QStringLiteral("source_parameter"), QStringLiteral("Width"));
  skeleton.insert(QStringLiteral("source_component"), QStringLiteral("Common"));
  QJsonArray skeletonRows;
  skeletonRows.append(skeleton);
  const std::vector<SuggestedParameter> fromSkeleton = suggestedParameters(skeletonRows);
  CHECK(fromSkeleton.size() == 1 && fromSkeleton.front().linked && !fromSkeleton.front().reference);
  CHECK(fromSkeleton.front().group == SuggestedParameter::Group::User);
  CHECK(linkedSourceName(fromSkeleton.front()) == QStringLiteral("Common"));
  CHECK(linkedSourceLabel(fromSkeleton.front()) == QStringLiteral("from Common"));
  CHECK(linkedSourceSentence(fromSkeleton.front()) ==
        QStringLiteral("Common_Width follows Width of the linked component Common"));
  CHECK(parameterNamed(parameters, QStringLiteral("D1")) == nullptr); // names are case-sensitive
  CHECK(parameterNamed(parameters, QString()) == nullptr);
  // Search, sorting and the list's choices as before: the names alone.
  SuggestContext own;
  own.own = QStringLiteral("d6");
  CHECK(names(matchParameters(parameters, QStringLiteral("d"), false, own, nullptr)) ==
        QStringList({QStringLiteral("d1"), QStringLiteral("d2"), QStringLiteral("d4"), QStringLiteral("d7"),
                     QStringLiteral("d8")}));
  CHECK(names(matchParameters(parameters, QStringLiteral("Ydre"), true, own, nullptr)).isEmpty());

  // The inspected part: each d1 of `d1/2+3+d1` is the name d1; the number
  // between them is none.
  const QString formula = QStringLiteral("d1/2+3+d1");
  const auto at = [&formula](int cursor) {
    return linkedFormulaHelp({{QStringLiteral("expression"), formula}, {QStringLiteral("cursor"), cursor}});
  };
  CHECK(inspectedName(formula, at(0)) == QStringLiteral("d1"));
  CHECK(inspectedName(formula, at(8)) == QStringLiteral("d1"));
  CHECK(inspectedName(formula, at(5)).isEmpty());
  // Byte ranges after a two-byte character: `Længde + d1`, d1 at 10..12.
  const QString wide = QStringLiteral("Længde + d1");
  const QJsonObject wideHelp{
      {QStringLiteral("selection"), QJsonObject{{QStringLiteral("start"), 10}, {QStringLiteral("end"), 12},
                                                {QStringLiteral("text"), QStringLiteral("25.7 mm")}}},
      {QStringLiteral("tokens"),
       QJsonArray{QJsonObject{{QStringLiteral("kind"), QStringLiteral("name")}, {QStringLiteral("start"), 0},
                              {QStringLiteral("end"), 7}},
                  QJsonObject{{QStringLiteral("kind"), QStringLiteral("operator")}, {QStringLiteral("start"), 8},
                              {QStringLiteral("end"), 9}},
                  QJsonObject{{QStringLiteral("kind"), QStringLiteral("name")}, {QStringLiteral("start"), 10},
                              {QStringLiteral("end"), 12}}}}};
  CHECK(inspectedName(wide, wideHelp) == QStringLiteral("d1"));
  // A LET's own d1 (`local`), a name no parameter has (`unknown`), a
  // selection wider than one token, an error, no tokens: no name.
  const auto withKind = [](const char* kind) {
    return QJsonObject{
        {QStringLiteral("selection"),
         QJsonObject{{QStringLiteral("start"), 0}, {QStringLiteral("end"), 2}, {QStringLiteral("text"), QStringLiteral("2 mm")}}},
        {QStringLiteral("tokens"), QJsonArray{QJsonObject{{QStringLiteral("kind"), QString::fromLatin1(kind)},
                                                          {QStringLiteral("start"), 0},
                                                          {QStringLiteral("end"), 2}}}}};
  };
  CHECK(inspectedName(QStringLiteral("d1 * 2"), withKind("local")).isEmpty());
  CHECK(inspectedName(QStringLiteral("d1 * 2"), withKind("unknown")).isEmpty());
  CHECK(inspectedName(QStringLiteral("d1 * 2"), withKind("name")) == QStringLiteral("d1"));
  QJsonObject wider = linkedFormulaHelp({{QStringLiteral("expression"), formula}, {QStringLiteral("cursor"), 0}});
  wider.insert(QStringLiteral("selection"), QJsonObject{{QStringLiteral("start"), 0}, {QStringLiteral("end"), 4},
                                                        {QStringLiteral("text"), QStringLiteral("12.85 mm")}});
  CHECK(inspectedName(formula, wider).isEmpty());
  QJsonObject failed = withKind("name");
  failed.insert(QStringLiteral("selection"),
                QJsonObject{{QStringLiteral("start"), 0}, {QStringLiteral("end"), 2},
                            {QStringLiteral("error"), QStringLiteral("Something is wrong")}});
  CHECK(inspectedName(QStringLiteral("d1 * 2"), failed).isEmpty());
  CHECK(inspectedName(formula, QJsonObject{{QStringLiteral("selection"), at(0).value(QStringLiteral("selection"))}})
            .isEmpty());
  CHECK(inspectedName(formula, QJsonObject()).isEmpty());
}

// Sends a key to the field as typing does: its shortcut override first
// (the window's Enter and Esc shortcuts only fire when it is not
// accepted), then the press. Returns whether the override was accepted.
bool press(QLineEdit& edit, int key, const QString& text = QString()) {
  QKeyEvent override(QEvent::ShortcutOverride, key, Qt::NoModifier, text);
  override.ignore();
  QApplication::sendEvent(&edit, &override);
  const bool taken = override.isAccepted();
  QKeyEvent down(QEvent::KeyPress, key, Qt::NoModifier, text);
  QApplication::sendEvent(&edit, &down);
  QKeyEvent up(QEvent::KeyRelease, key, Qt::NoModifier, text);
  QApplication::sendEvent(&edit, &up);
  return taken;
}

// Letters, spaces and `+`, as typed.
void type(QLineEdit& edit, const QString& text) {
  for (const QChar c : text) {
    int key = static_cast<int>(Qt::Key_Space);
    if (c.isLetter()) {
      key = static_cast<int>(Qt::Key_A) + (static_cast<int>(c.toUpper().unicode()) - static_cast<int>('A'));
    } else if (c == QLatin1Char('+')) {
      key = static_cast<int>(Qt::Key_Plus);
    }
    press(edit, key, QString(c));
  }
}

void fieldTests() {
  QWidget window;
  window.resize(640, 480);
  int added = 0;
  setParameterSource(&window, {[] { return designParameters(); },
                               [&added](const QJsonObject&, QString*) {
                                 ++added;
                                 return true;
                               },
                               [] { return QStringLiteral("mm"); }});
  auto* edit = new QLineEdit(&window);
  edit->setGeometry(20, 20, 200, 24);
  ParameterFieldOptions options;
  options.label = QStringLiteral("test distance");
  options.create = false; // no modal dialog in a unit test
  ParameterField* field = ParameterField::attach(edit, options);
  CHECK(field != nullptr && ParameterField::of(edit) == field);
  CHECK(ParameterField::attach(edit, options) == field); // once per field
  CHECK(parameterSourceOf(edit) != nullptr);
  int returns = 0;
  int edits = 0;
  QString edited;
  QObject::connect(edit, &QLineEdit::returnPressed, [&returns] { ++returns; });
  QObject::connect(edit, &QLineEdit::textEdited, [&edits, &edited](const QString& text) {
    ++edits;
    edited = text;
  });
  window.show();

  // Completion after an operator: Enter puts the reference in place of
  // the name typed, and is not the field's Enter.
  edit->setText(QStringLiteral("width / 2 + "));
  edit->setCursorPosition(static_cast<int>(edit->text().size()));
  type(*edit, QStringLiteral("thi"));
  CHECK(field->isOpen());
  edits = 0;
  CHECK(press(*edit, Qt::Key_Return));
  CHECK(edit->text() == QStringLiteral("width / 2 + thickness"));
  CHECK(edit->cursorPosition() == 21);
  CHECK(!field->isOpen());
  CHECK(returns == 0);
  CHECK(edits == 1 && edited == QStringLiteral("width / 2 + thickness")); // the field's reactions follow
  // With the list closed, Enter is the field's (and the window's) again.
  CHECK(!press(*edit, Qt::Key_Return));
  CHECK(returns == 1);

  // Esc closes the list only: the text stays as typed.
  type(*edit, QStringLiteral(" + w"));
  CHECK(field->isOpen());
  CHECK(press(*edit, Qt::Key_Escape));
  CHECK(!field->isOpen());
  CHECK(edit->text() == QStringLiteral("width / 2 + thickness + w"));
  CHECK(!press(*edit, Qt::Key_Escape)); // the window's Esc again

  // In the middle of an expression; Down moves to the next choice.
  edit->setText(QStringLiteral("2 *  + 1"));
  edit->setCursorPosition(4);
  type(*edit, QStringLiteral("d"));
  CHECK(field->isOpen()); // width (contains d), d1, d2, d3, d10
  CHECK(press(*edit, Qt::Key_Down));
  CHECK(press(*edit, Qt::Key_Return));
  CHECK(edit->text() == QStringLiteral("2 * d1 + 1"));

  // A choice the field cannot take is explained, not put in.
  edit->clear();
  type(*edit, QStringLiteral("ti"));
  CHECK(field->isOpen());
  press(*edit, Qt::Key_Return);
  CHECK(edit->text() == QStringLiteral("ti"));
  CHECK(field->isOpen());
  press(*edit, Qt::Key_Escape);

  // Exactly the one name typed: no list, Enter is the field's.
  edit->clear();
  type(*edit, QStringLiteral("width"));
  CHECK(!field->isOpen());

  // No match: the list says so.
  edit->clear();
  type(*edit, QStringLiteral("xyz"));
  CHECK(field->isOpen());
  press(*edit, Qt::Key_Escape);
  // A unit: no list.
  edit->setText(QStringLiteral("30 "));
  edit->setCursorPosition(3);
  type(*edit, QStringLiteral("mm"));
  CHECK(!field->isOpen());

  // The fx browser: what is typed searches names and comments, the field
  // keeps its text until a choice.
  edit->setText(QStringLiteral("2 * "));
  edit->setCursorPosition(4);
  field->openBrowser();
  CHECK(field->isOpen());
  type(*edit, QStringLiteral("wall"));
  CHECK(edit->text() == QStringLiteral("2 * "));
  CHECK(field->isOpen());
  CHECK(press(*edit, Qt::Key_Return));
  CHECK(edit->text() == QStringLiteral("2 * thickness"));
  // Opened on an empty field: the first choice it can take.
  edit->clear();
  field->openBrowser();
  CHECK(field->isOpen());
  press(*edit, Qt::Key_Return);
  CHECK(edit->text() == QStringLiteral("thickness"));
  // fx again closes it.
  field->openBrowser();
  field->openBrowser();
  CHECK(!field->isOpen());

  // The fx button on a plain value the user has not selected (mitcad#7365,
  // cloud report #2620: "Stopkant0 mm"): the number and its unit are
  // selected and the choice replaces them in one edit, after a `name = `
  // too. Esc leaves the text, the field's undo brings the value back. A
  // selection of the user's and an expression's caret stay where they are,
  // and so does the caret in a field of any kind (a condition).
  struct FxCase {
    const char* text;
    int caret;
    int selected; // characters the user selected from the caret on
    ParameterKind kind;
    bool anyKind;
    const char* shown; // selected while the list is open
    const char* after; // with the list's first choice
  };
  const FxCase fxCases[] = {
      {"0 mm", 0, 0, ParameterKind::Length, false, "0 mm", "thickness"},
      {"25.5 mm", 3, 0, ParameterKind::Length, false, "25.5 mm", "thickness"},
      {"0 deg", 0, 0, ParameterKind::Angle, false, "0 deg", "tilt"},
      {"depth = 30 mm", 0, 0, ParameterKind::Length, false, "30 mm", "depth = thickness"},
      {"0 mm", 0, 1, ParameterKind::Length, false, "0", "thickness mm"},
      {"2 * ", 4, 0, ParameterKind::Length, false, "", "2 * thickness"},
      {"5", 0, 0, ParameterKind::Unitless, true, "", "thickness5"},
  };
  for (const FxCase& each : fxCases) {
    QLineEdit value(&window);
    value.setGeometry(20, 100, 200, 24);
    ParameterFieldOptions valueOptions;
    valueOptions.label = QStringLiteral("test value");
    valueOptions.create = false;
    valueOptions.kind = each.kind;
    valueOptions.anyKind = each.anyKind;
    ParameterField* valueField = ParameterField::attach(&value, valueOptions);
    value.show();
    const QString text = QString::fromLatin1(each.text);
    value.setText(text);
    value.setCursorPosition(each.caret);
    if (each.selected > 0) {
      value.setSelection(each.caret, each.selected);
    }
    int changes = 0;
    QObject::connect(&value, &QLineEdit::textEdited, [&changes](const QString&) { ++changes; });
    valueField->activateFx();
    CHECK(valueField->isOpen());
    CHECK(value.selectedText() == QString::fromLatin1(each.shown));
    CHECK(press(value, Qt::Key_Escape));
    CHECK(!valueField->isOpen());
    CHECK(value.text() == text && changes == 0);
    valueField->activateFx();
    CHECK(press(value, Qt::Key_Return));
    CHECK(value.text() == QString::fromLatin1(each.after));
    CHECK(changes == 1);
    value.undo();
    CHECK(value.text() == text);
  }

  // The field's own parameter is not offered (mitcad#231 fields): nothing
  // matches, and Enter puts nothing in.
  field->setOwnParameter(QStringLiteral("width"));
  edit->clear();
  type(*edit, QStringLiteral("wid"));
  CHECK(field->isOpen());
  press(*edit, Qt::Key_Return);
  CHECK(edit->text() == QStringLiteral("wid"));
  press(*edit, Qt::Key_Escape);
  CHECK(!field->isOpen());
  field->setOwnParameter(QString());

  // `name = …` (mitcad#568): a new name typed first is offered as the
  // field's own parameter's name.
  auto* named = new QLineEdit(&window);
  named->setGeometry(20, 60, 200, 24);
  ParameterFieldOptions naming;
  naming.label = QStringLiteral("test dimension");
  naming.naming = true;
  naming.create = false;
  ParameterField* namedField = ParameterField::attach(named, naming);
  named->show();
  type(*named, QStringLiteral("depth"));
  CHECK(namedField->isOpen()); // no match, and the action
  press(*named, Qt::Key_Return);
  CHECK(named->text() == QStringLiteral("depth = "));
  CHECK(!namedField->isOpen());
  // On a value: its parameter's name before it, selected to type over.
  named->setText(QStringLiteral("30 mm"));
  namedField->setOwnParameter(QStringLiteral("d4"));
  namedField->startNaming();
  CHECK(named->text() == QStringLiteral("d4 = 30 mm"));
  CHECK(named->selectedText() == QStringLiteral("d4"));
  CHECK(added == 0);

  // Linked parameters (mitcad#5898, cloud report #2286): Extrude2's
  // Distance (its own d6) typed as `d1/2+3+d…`. Both projections' rows show
  // Rør_Ydre_Diameter beside their local names before a choice, d7 its
  // other driver, the rest nothing; a choice puts exactly its local name in
  // at the caret; the list's columns make room for the source in a wide
  // and in a narrow window alike.
  for (const int windowWidth : {900, 320}) {
    QWidget linkedWindow;
    linkedWindow.resize(windowWidth, 480);
    setParameterSource(&linkedWindow, {[] { return linkedDesignParameters(); },
                                       [](const QJsonObject&, QString*) { return true; },
                                       [] { return QStringLiteral("mm"); }});
    auto* distance = new QLineEdit(&linkedWindow);
    distance->setGeometry(10, 20, windowWidth > 600 ? 600 : 200, 24);
    ParameterFieldOptions extrude;
    extrude.label = QStringLiteral("Extrude2 Distance");
    extrude.create = false;
    extrude.own = QStringLiteral("d6");
    ParameterField* linkedField = ParameterField::attach(distance, extrude);
    linkedWindow.show();
    const auto rowOf = [&linkedWindow](const char* name) -> QTreeWidgetItem* {
      auto* list = linkedWindow.findChild<QTreeWidget*>(QStringLiteral("parameterList"));
      if (list == nullptr) {
        return nullptr;
      }
      for (int i = 0; i < list->topLevelItemCount(); ++i) {
        if (list->topLevelItem(i)->data(0, Qt::UserRole).toString() == QString::fromLatin1(name)) {
          return list->topLevelItem(i);
        }
      }
      return nullptr;
    };
    distance->setText(QStringLiteral("d1/2+3+"));
    distance->setCursorPosition(7);
    type(*distance, QStringLiteral("d"));
    CHECK(linkedField->isOpen());
    for (const char* name : {"d1", "d4"}) {
      QTreeWidgetItem* row = rowOf(name);
      CHECK(row != nullptr);
      if (row != nullptr) {
        CHECK(row->text(0) == QString::fromLatin1(name)); // the local name alone is its text
        CHECK(row->data(0, kSuggestionSourceRole).toString() == QStringLiteral("from Rør_Ydre_Diameter"));
        CHECK(row->toolTip(0).contains(
            QStringLiteral("%1 measures Rør_Ydre_Diameter of the linked component CommonThings").arg(name)));
        CHECK(row->text(1) == QStringLiteral("25.7 mm"));
      }
    }
    QTreeWidgetItem* other = rowOf("d7");
    CHECK(other != nullptr && other->data(0, kSuggestionSourceRole).toString() == QStringLiteral("from Rod_Diameter"));
    for (const char* name : {"d2", "d8"}) {
      QTreeWidgetItem* row = rowOf(name);
      CHECK(row != nullptr && row->data(0, kSuggestionSourceRole).toString().isEmpty() &&
            !row->toolTip(0).contains(QStringLiteral("measures")));
    }
    CHECK(rowOf("d6") == nullptr); // the field's own
    // The name's column counts the source in, up to just over half the
    // list: whole in the wide window, cut in the narrow one.
    auto* list = linkedWindow.findChild<QTreeWidget*>(QStringLiteral("parameterList"));
    auto* popup = linkedWindow.findChild<QWidget*>(QStringLiteral("parameterSuggestions"));
    CHECK(list != nullptr && popup != nullptr);
    if (list != nullptr && popup != nullptr) {
      const QFontMetrics metrics(list->font());
      const int whole = metrics.horizontalAdvance(QStringLiteral("d1")) +
                        2 * metrics.horizontalAdvance(QLatin1Char(' ')) +
                        metrics.horizontalAdvance(QStringLiteral("from Rør_Ydre_Diameter"));
      CHECK(list->columnWidth(0) >= std::min(whole, popup->width() * 55 / 100));
      CHECK(list->columnWidth(0) <= popup->width() * 55 / 100);
      CHECK(list->columnWidth(0) + list->columnWidth(1) < popup->width());
    }
    // The first choice is d1; two rows down d4: exactly that name at the
    // caret.
    CHECK(press(*distance, Qt::Key_Down));
    CHECK(press(*distance, Qt::Key_Down));
    CHECK(press(*distance, Qt::Key_Return));
    CHECK(distance->text() == QStringLiteral("d1/2+3+d4"));
    CHECK(distance->cursorPosition() == 9);
    // In the middle of the formula, d1.
    distance->setText(QStringLiteral("d1/2++d1"));
    distance->setCursorPosition(5);
    type(*distance, QStringLiteral("d"));
    CHECK(linkedField->isOpen());
    CHECK(press(*distance, Qt::Key_Return));
    CHECK(distance->text() == QStringLiteral("d1/2+d1+d1"));
    CHECK(distance->cursorPosition() == 7);
    CHECK(!linkedField->isOpen());
  }
}

// Runs `opener`, which shows a modal dialog or a menu and returns once it
// closes, with `act` given the dialog or menu as soon as it shows; a
// watchdog closes it when `act` did not.
void whileOpen(const std::function<void()>& opener, const std::function<void(QWidget*)>& act) {
  QTimer watchdog;
  watchdog.setSingleShot(true);
  QObject::connect(&watchdog, &QTimer::timeout, [] {
    check(false, "the dialog or menu is closed by the test's action", __LINE__);
    if (QWidget* popup = QApplication::activePopupWidget()) {
      popup->close();
    } else if (QWidget* modal = QApplication::activeModalWidget()) {
      modal->close();
    }
  });
  watchdog.start(3000);
  QObject alive; // the action is not run after this returns
  QTimer::singleShot(0, &alive, [&act] {
    QWidget* shown = QApplication::activePopupWidget();
    if (shown == nullptr) {
      shown = QApplication::activeModalWidget();
    }
    CHECK(shown != nullptr);
    if (shown != nullptr) {
      act(shown);
    }
  });
  opener();
  watchdog.stop();
}

// Chooses the menu's action whose text starts with `name` (without its
// `&` and shortcut) as a user does: made current, then Enter.
void choose(QMenu* menu, const QString& name) {
  CHECK(menu != nullptr);
  if (menu == nullptr) {
    return;
  }
  QAction* found = nullptr;
  const QList<QAction*> actions = menu->actions();
  for (QAction* action : actions) {
    if (action->text().remove(QLatin1Char('&')).startsWith(name)) {
      found = action;
      break;
    }
  }
  CHECK(found != nullptr && found->isEnabled());
  if (found == nullptr) {
    return;
  }
  menu->setActiveAction(found);
  QKeyEvent enter(QEvent::KeyPress, Qt::Key_Return, Qt::NoModifier);
  QApplication::sendEvent(menu, &enter);
}

// The field's context menu, as a right click opens it.
void openContextMenu(QLineEdit* edit) {
  const QPoint at(5, edit->height() / 2);
  QContextMenuEvent request(QContextMenuEvent::Mouse, at, edit->mapToGlobal(at));
  QApplication::sendEvent(edit, &request);
}

// What a command panel does as its value field loses the keyboard
// (CommandPanel::eventFilter).
class PanelFocus : public QObject {
public:
  explicit PanelFocus(QLineEdit* edit) : QObject(edit), m_edit(edit) { edit->installEventFilter(this); }
  int leftAt = -1;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == m_edit && event->type() == QEvent::FocusOut) {
      const auto& focus = *static_cast<QFocusEvent*>(event);
      // The offscreen platform the unit tests run on activates a menu's
      // own window and, as the menu closes, leaves no window active: the
      // field then loses the keyboard once more (ActiveWindowFocusReason)
      // after the menu gave it back. A desktop's menu takes no activation,
      // so that loss is not the user's and is ignored here.
      if (focus.reason() == Qt::ActiveWindowFocusReason &&
          QGuiApplication::platformName() == QLatin1String("offscreen")) {
        return true;
      }
      const int was = leaveValueField(m_edit, focus);
      if (was >= 0) {
        leftAt = was;
      }
    }
    return QObject::eventFilter(watched, event);
  }

private:
  QLineEdit* m_edit;
};

// Edit Formula… keeps the field's `name =` where the expression's text
// also occurs in the name (mitcad#755).
void formulaPrefixTests() {
  QWidget window;
  window.resize(640, 480);
  setParameterSource(&window, {[] { return designParameters(); },
                               [](const QJsonObject&, QString*) { return true; },
                               [] { return QStringLiteral("mm"); },
                               [](const QJsonObject&) { return QJsonObject(); }});
  auto* edit = new QLineEdit(&window);
  edit->setGeometry(20, 20, 200, 24);
  ParameterFieldOptions options;
  options.label = QStringLiteral("test dimension");
  options.naming = true;
  options.create = false;
  ParameterField* field = ParameterField::attach(edit, options);
  window.show();
  // The field's text after the editor's OK, with `formula` typed in it
  // (left as it opened when empty).
  const auto apply = [edit, field](const QString& text, const QString& formula) {
    edit->setText(text);
    whileOpen([field] { field->openFormulaEditor(); },
              [&formula](QWidget* shown) {
                auto* dialog = dynamic_cast<FormulaEditor*>(shown);
                CHECK(dialog != nullptr);
                if (dialog == nullptr) {
                  shown->close();
                  return;
                }
                auto* input = dialog->findChild<QPlainTextEdit*>(QStringLiteral("formulaText"));
                CHECK(input != nullptr);
                if (input != nullptr && !formula.isEmpty()) {
                  input->setPlainText(formula);
                }
                dialog->accept();
              });
    return edit->text();
  };
  CHECK(apply(QStringLiteral("t2 = 2"), QString()) == QStringLiteral("t2 = 2"));
  CHECK(apply(QStringLiteral("t2 = 2"), QStringLiteral("3")) == QStringLiteral("t2 = 3"));
  CHECK(apply(QStringLiteral("width = w"), QString()) == QStringLiteral("width = w"));
  CHECK(apply(QStringLiteral("width = w"), QStringLiteral("w * 2")) == QStringLiteral("width = w * 2"));
  CHECK(apply(QStringLiteral("20 + 5"), QStringLiteral("25")) == QStringLiteral("25"));
}

// A field's own tooltip (its parameter's name, expression and comment,
// mitcad#250) shows where the formula help has nothing to say; the
// value of the part under the pointer where it has (mitcad#761).
void tooltipTests() {
  QWidget window;
  window.resize(640, 480);
  setParameterSource(&window, {[] { return designParameters(); },
                               [](const QJsonObject&, QString*) { return true; },
                               [] { return QStringLiteral("mm"); },
                               [](const QJsonObject& asked) {
                                 if (!asked.value(QStringLiteral("expression")).toString().contains(
                                         QStringLiteral("d1"))) {
                                   return QJsonObject();
                                 }
                                 return QJsonObject{
                                     {QStringLiteral("selection"),
                                      QJsonObject{{QStringLiteral("text"), QStringLiteral("d1 = 35 mm")}}}};
                               }});
  auto* edit = new QLineEdit(&window);
  edit->setGeometry(20, 20, 200, 24);
  edit->setToolTip(QStringLiteral("own tip"));
  ParameterFieldOptions options;
  options.label = QStringLiteral("test distance");
  options.create = false;
  ParameterField::attach(edit, options);
  window.show();
  const QPoint at(5, edit->height() / 2);
  edit->setText(QStringLiteral("20 + 5"));
  QHelpEvent plain(QEvent::ToolTip, at, edit->mapToGlobal(at));
  QApplication::sendEvent(edit, &plain);
  CHECK(QToolTip::text() == QStringLiteral("own tip"));
  edit->setText(QStringLiteral("d1 * 2"));
  QHelpEvent onPart(QEvent::ToolTip, at, edit->mapToGlobal(at));
  QApplication::sendEvent(edit, &onPart);
  CHECK(QToolTip::text() == QStringLiteral("d1 = 35 mm"));
  QToolTip::hideText();

  // Linked parameters (mitcad#5898): each d1 of Extrude2's `d1/2+3+d1` under
  // the pointer names Rør_Ydre_Diameter after its value, with the list
  // closed (the number between them names nothing: linkedSourceTests); a
  // parameter only calculated from d1 names nothing.
  QWidget linkedWindow;
  linkedWindow.resize(640, 480);
  setParameterSource(&linkedWindow, {[] { return linkedDesignParameters(); },
                                     [](const QJsonObject&, QString*) { return true; },
                                     [] { return QStringLiteral("mm"); },
                                     [](const QJsonObject& asked) {
                                       if (asked.value(QStringLiteral("expression")).toString() ==
                                           QStringLiteral("d2 * 2")) {
                                         return QJsonObject{
                                             {QStringLiteral("selection"),
                                              QJsonObject{{QStringLiteral("start"), 0},
                                                          {QStringLiteral("end"), 2},
                                                          {QStringLiteral("text"), QStringLiteral("33.7 mm")}}},
                                             {QStringLiteral("tokens"),
                                              QJsonArray{QJsonObject{{QStringLiteral("kind"), QStringLiteral("name")},
                                                                     {QStringLiteral("start"), 0},
                                                                     {QStringLiteral("end"), 2}}}}};
                                       }
                                       return linkedFormulaHelp(asked);
                                     }});
  auto* distance = new QLineEdit(&linkedWindow);
  distance->setGeometry(20, 20, 200, 24);
  distance->setToolTip(QStringLiteral("own tip"));
  ParameterFieldOptions extrude;
  extrude.label = QStringLiteral("Extrude2 Distance");
  extrude.create = false;
  extrude.own = QStringLiteral("d6");
  ParameterField* linkedField = ParameterField::attach(distance, extrude);
  linkedWindow.show();
  distance->setText(QStringLiteral("d1/2+3+d1"));
  CHECK(!linkedField->isOpen());
  const QString named = QStringLiteral("25.7 mm\nd1 measures Rør_Ydre_Diameter of the linked component CommonThings");
  QHelpEvent onFirst(QEvent::ToolTip, at, distance->mapToGlobal(at));
  QApplication::sendEvent(distance, &onFirst);
  CHECK(QToolTip::text() == named);
  // Past the text's end: the second d1.
  const QPoint end(distance->width() - 5, distance->height() / 2);
  QHelpEvent onSecond(QEvent::ToolTip, end, distance->mapToGlobal(end));
  QApplication::sendEvent(distance, &onSecond);
  CHECK(QToolTip::text() == named);
  // A parameter calculated from d1: its value, no source.
  distance->setText(QStringLiteral("d2 * 2"));
  QHelpEvent onCalculated(QEvent::ToolTip, at, distance->mapToGlobal(at));
  QApplication::sendEvent(distance, &onCalculated);
  CHECK(QToolTip::text() == QStringLiteral("33.7 mm"));
  // Kept as written: inspecting changes nothing.
  CHECK(distance->text() == QStringLiteral("d2 * 2"));
  QToolTip::hideText();
}

// A value field's context menu acts on the caret and the selection the
// field had: opening it does not take the field back to its start
// (mitcad#756), leaving the field for good does (mitcad#656).
void fieldMenuTests() {
  QWidget window;
  window.resize(640, 480);
  setParameterSource(&window, {[] { return designParameters(); },
                               [](const QJsonObject&, QString*) { return true; },
                               [] { return QStringLiteral("mm"); }});
  auto* edit = new QLineEdit(&window);
  edit->setGeometry(20, 20, 200, 24);
  ParameterFieldOptions options;
  options.label = QStringLiteral("test distance");
  options.create = false;
  ParameterField* field = ParameterField::attach(edit, options);
  auto* panel = new PanelFocus(edit);
  window.show();
  window.activateWindow();
  QApplication::processEvents();
  edit->setFocus(Qt::OtherFocusReason);
  QApplication::processEvents();
  CHECK(edit->hasFocus()); // else the menu would take no focus from it

  // "20" of "20 + 5" selected: Copy copies it.
  edit->setText(QStringLiteral("20 + 5"));
  edit->setSelection(0, 2);
  QApplication::clipboard()->setText(QStringLiteral("nothing"));
  whileOpen([edit] { openContextMenu(edit); },
            [edit](QWidget* shown) {
              CHECK(edit->selectedText() == QStringLiteral("20"));
              CHECK(edit->cursorPosition() == 2);
              choose(qobject_cast<QMenu*>(shown), QStringLiteral("Copy"));
            });
  CHECK(QApplication::clipboard()->text() == QStringLiteral("20"));
  CHECK(edit->selectedText() == QStringLiteral("20"));
  CHECK(panel->leftAt == -1);

  // The caret at the end of "2 * ": Insert Parameter… puts the choice there.
  edit->setText(QStringLiteral("2 * "));
  edit->setCursorPosition(4);
  whileOpen([edit] { openContextMenu(edit); },
            [edit](QWidget* shown) {
              CHECK(edit->cursorPosition() == 4);
              choose(qobject_cast<QMenu*>(shown), QStringLiteral("Insert Parameter"));
            });
  QApplication::processEvents(); // the browser opens after the menu
  CHECK(field->isOpen());
  type(*edit, QStringLiteral("wall"));
  CHECK(press(*edit, Qt::Key_Return));
  CHECK(edit->text() == QStringLiteral("2 * thickness"));

  // Leaving the field otherwise shows it from its start again and keeps
  // where the caret was.
  edit->setCursorPosition(4);
  QFocusEvent away(QEvent::FocusOut, Qt::MouseFocusReason);
  QApplication::sendEvent(edit, &away);
  CHECK(panel->leftAt == 4);
  CHECK(edit->cursorPosition() == 0);
}

// Tables (mitcad#667): `Screws.` and its columns, as `formula_help` gives
// them.
QJsonArray designTables() {
  const auto column = [](const char* name, const char* unit) {
    return QJsonObject{{QStringLiteral("name"), QString::fromUtf8(name)},
                       {QStringLiteral("unit"), QString::fromUtf8(unit)}};
  };
  return {QJsonObject{{QStringLiteral("name"), QStringLiteral("Screws")},
                      {QStringLiteral("comment"), QStringLiteral("Socket head cap screws")},
                      {QStringLiteral("columns"), QJsonArray{column("Size", "Text"), column("d", "mm"),
                                                             column("dk", "mm"), column("k", "mm")}}},
          QJsonObject{{QStringLiteral("name"), QStringLiteral("Coins")},
                      {QStringLiteral("columns"), QJsonArray{column("Name", "Text"), column("Dia", "mm")}}}};
}

void tableTests() {
  const std::vector<SuggestedTable> tables = suggestedTables(designTables());
  CHECK(tables.size() == 2 && tables.front().columns.size() == 4);
  CHECK(tableNamed(tables, QStringLiteral("Screws")) == &tables.front());
  CHECK(tableNamed(tables, QStringLiteral("screws")) == nullptr); // names are case-sensitive
  CHECK(columnLabel(tables.front().columns.front()) == QStringLiteral("Size [Text]"));

  // After the dot, also before anything is typed.
  ColumnFragment f = columnFragmentAt(QStringLiteral("XLOOKUP(Size; Screws."), 21);
  CHECK(f.active && f.table == QStringLiteral("Screws") && f.start == 21 && f.length == 0 && f.typed.isEmpty());
  f = columnFragmentAt(QStringLiteral("INDEX(Screws.dk; 2)"), 14);
  CHECK(f.active && f.table == QStringLiteral("Screws") && f.start == 13 && f.length == 2 &&
        f.typed == QStringLiteral("d"));
  // A number's decimal point, a chain, a name without a dot: none.
  CHECK(!columnFragmentAt(QStringLiteral("2.5"), 3).active);
  CHECK(!columnFragmentAt(QStringLiteral("a.b.c"), 5).active);
  CHECK(!columnFragmentAt(QStringLiteral("Screws"), 6).active);
  CHECK(!columnFragmentAt(QStringLiteral("Screws.5"), 8).active);
  // The column's name is no parameter's name being typed.
  CHECK(!nameFragmentAt(QStringLiteral("Screws.dk"), 9).active);
  // The lookup functions are reserved names.
  CHECK(isReservedName(QStringLiteral("XLOOKUP")) && isReservedName(QStringLiteral("match")) &&
        isReservedName(QStringLiteral("Index")));

  // Columns starting with the filter first, then containing it.
  std::vector<SuggestedTable::Column> columns = matchColumns(tables.front(), QStringLiteral("d"));
  CHECK(columns.size() == 2 && columns[0].name == QStringLiteral("d") && columns[1].name == QStringLiteral("dk"));
  columns = matchColumns(tables.front(), QStringLiteral("k"));
  CHECK(columns.size() == 2 && columns[0].name == QStringLiteral("k") && columns[1].name == QStringLiteral("dk"));
  CHECK(matchColumns(tables.front(), QString()).size() == 4);
  // Tables by name; with comments, by their comments too.
  CHECK(matchTables(tables, QStringLiteral("scr"), false).size() == 1);
  CHECK(matchTables(tables, QStringLiteral("cap"), false).empty());
  CHECK(matchTables(tables, QStringLiteral("cap"), true).size() == 1);

  // A field: `Scr` offers the table, choosing it puts `Screws.` in and the
  // list goes on with its columns; `d` and Down choose dk.
  QWidget window;
  window.resize(640, 480);
  ParameterSource source{[] { return designParameters(); }, nullptr, [] { return QStringLiteral("mm"); }};
  source.query = [](const QJsonObject&) {
    return QJsonObject{{QStringLiteral("functions"), QJsonArray()}, {QStringLiteral("tables"), designTables()}};
  };
  setParameterSource(&window, source);
  auto* edit = new QLineEdit(&window);
  edit->setGeometry(20, 20, 300, 24);
  ParameterFieldOptions options;
  options.label = QStringLiteral("table test");
  options.create = false;
  options.anyKind = true;
  ParameterField* field = ParameterField::attach(edit, options);
  window.show();
  edit->setFocus();
  edit->setText(QStringLiteral("XLOOKUP(Size; "));
  edit->setCursorPosition(static_cast<int>(edit->text().size()));
  type(*edit, QStringLiteral("Scr"));
  CHECK(field->isOpen());
  CHECK(press(*edit, Qt::Key_Return));
  QApplication::processEvents(); // the columns are listed from a queued call
  CHECK(edit->text() == QStringLiteral("XLOOKUP(Size; Screws."));
  CHECK(field->isOpen());
  type(*edit, QStringLiteral("d"));
  CHECK(field->isOpen());
  CHECK(press(*edit, Qt::Key_Down));
  CHECK(press(*edit, Qt::Key_Return));
  CHECK(edit->text() == QStringLiteral("XLOOKUP(Size; Screws.dk"));
  CHECK(!field->isOpen());
}

} // namespace

namespace {

// What the field logs while a step is tried.
QStringList& stepLog() {
  static QStringList messages;
  return messages;
}

void keepStepLog(QtMsgType, const QMessageLogContext&, const QString& message) {
  stepLog() << message;
}

} // namespace

// A key with modifiers, as press() sends one: whether the field took its
// shortcut override.
bool pressWith(QLineEdit& edit, int key, Qt::KeyboardModifiers modifiers) {
  QKeyEvent override(QEvent::ShortcutOverride, key, modifiers);
  override.ignore();
  QApplication::sendEvent(&edit, &override);
  const bool taken = override.isAccepted();
  QKeyEvent down(QEvent::KeyPress, key, modifiers);
  QApplication::sendEvent(&edit, &down);
  QKeyEvent up(QEvent::KeyRelease, key, modifiers);
  QApplication::sendEvent(&edit, &up);
  return taken;
}

// Up and Down step a plain value with the list closed (mitcad#1254): the
// new text as typed (textEdited), Shift by 10, the fine modifier by 0.1,
// the minimum, an expression left alone, a field that does not step; the
// wheel over a field without the keyboard is not the field's; the
// tooltip's line.
void stepTests() {
#ifdef Q_OS_MACOS
  const bool macKeys = true;
  const Qt::KeyboardModifier fine = Qt::AltModifier;
#else
  const bool macKeys = false;
  const Qt::KeyboardModifier fine = Qt::ControlModifier;
#endif
  QWidget window;
  window.resize(640, 480);
  setParameterSource(&window, {[] { return designParameters(); },
                               [](const QJsonObject&, QString*) { return true; },
                               [] { return QStringLiteral("mm"); }});
  auto* edit = new QLineEdit(&window);
  edit->setGeometry(20, 20, 200, 24);
  ParameterFieldOptions options;
  options.kind = ParameterKind::Unitless;
  options.label = QStringLiteral("test quantity");
  options.create = false;
  options.steps = true;
  options.stepLimit.minimum = 1.0;
  ParameterField* field = ParameterField::attach(edit, options);
  int edits = 0;
  QString edited;
  QObject::connect(edit, &QLineEdit::textEdited, [&edits, &edited](const QString& text) {
    ++edits;
    edited = text;
  });
  auto* other = new QLineEdit(&window);
  other->setGeometry(20, 60, 200, 24);
  window.show();

  edit->setText(QStringLiteral("4"));
  CHECK(pressWith(*edit, Qt::Key_Up, Qt::NoModifier)); // the field's key, not a shortcut
  CHECK(edit->text() == QStringLiteral("5"));
  CHECK(edits == 1 && edited == QStringLiteral("5"));
  CHECK(!field->isOpen());
  CHECK(pressWith(*edit, Qt::Key_Up, Qt::ShiftModifier));
  CHECK(edit->text() == QStringLiteral("15"));
  CHECK(pressWith(*edit, Qt::Key_Down, Qt::ShiftModifier));
  CHECK(edit->text() == QStringLiteral("5"));
  // Down stops at the minimum: 5 - 10 is 1, and 1 stays.
  CHECK(pressWith(*edit, Qt::Key_Down, Qt::ShiftModifier));
  CHECK(edit->text() == QStringLiteral("1"));
  edits = 0;
  CHECK(pressWith(*edit, Qt::Key_Down, Qt::NoModifier));
  CHECK(edit->text() == QStringLiteral("1") && edits == 0);
  CHECK(pressWith(*edit, Qt::Key_Up, fine));
  CHECK(edit->text() == QStringLiteral("1.1"));
  // A modifier that does not step leaves the value as it is.
  pressWith(*edit, Qt::Key_Up, Qt::MetaModifier);
  CHECK(edit->text() == QStringLiteral("1.1"));
  // An expression is not stepped; the keys do nothing.
  edit->setText(QStringLiteral("d1*2"));
  edits = 0;
  CHECK(pressWith(*edit, Qt::Key_Up, Qt::NoModifier));
  CHECK(edit->text() == QStringLiteral("d1*2") && edits == 0);

  // A length in the unit it shows.
  auto* length = new QLineEdit(&window);
  length->setGeometry(20, 100, 200, 24);
  ParameterFieldOptions lengthOptions;
  lengthOptions.label = QStringLiteral("test distance");
  lengthOptions.create = false;
  lengthOptions.steps = true;
  ParameterField::attach(length, lengthOptions);
  length->setText(QStringLiteral("10 mm"));
  CHECK(pressWith(*length, Qt::Key_Up, Qt::ShiftModifier));
  CHECK(length->text() == QStringLiteral("20 mm"));

  // A length while a job computes the model (mitcad#1360): the source's
  // unit cannot be read, Up does nothing and says why; nothing escapes the
  // key's handling (it ended the application on Windows).
  {
    QWidget busyWindow;
    setParameterSource(&busyWindow, {[]() -> QJsonArray { throw ModelBusy(); },
                                     [](const QJsonObject&, QString*) { return false; },
                                     []() -> QString { throw ModelBusy(); }});
    auto* busy = new QLineEdit(&busyWindow);
    ParameterFieldOptions busyOptions;
    busyOptions.label = QStringLiteral("test busy distance");
    busyOptions.create = false;
    busyOptions.steps = true;
    ParameterField::attach(busy, busyOptions);
    busy->setText(QStringLiteral("10 mm"));
    stepLog().clear();
    const QtMessageHandler previous = qInstallMessageHandler(keepStepLog);
    bool escaped = false;
    try {
      CHECK(pressWith(*busy, Qt::Key_Up, Qt::NoModifier)); // still the field's key
    } catch (...) {
      escaped = true;
    }
    qInstallMessageHandler(previous);
    CHECK(!escaped);
    CHECK(busy->text() == QStringLiteral("10 mm"));
    CHECK(stepLog().contains(
        QStringLiteral("Value field test busy distance: Up not stepped: the model is busy computing")));
  }

  // A field that does not step (a table's cell): Up leaves its value.
  ParameterFieldOptions plainOptions;
  plainOptions.label = QStringLiteral("test cell");
  plainOptions.create = false;
  ParameterField::attach(other, plainOptions);
  other->setText(QStringLiteral("4"));
  pressWith(*other, Qt::Key_Up, Qt::NoModifier);
  CHECK(other->text() == QStringLiteral("4"));

  // The wheel over a field without the keyboard changes nothing.
  edit->setText(QStringLiteral("4"));
  edits = 0;
  other->setFocus(Qt::OtherFocusReason);
  CHECK(!edit->hasFocus());
  {
    const QPointF at(5, 12);
    QWheelEvent wheel(at, edit->mapToGlobal(at), QPoint(), QPoint(0, 120), Qt::NoButton, Qt::NoModifier,
                      Qt::NoScrollPhase, false);
    QApplication::sendEvent(edit, &wheel);
    CHECK(edit->text() == QStringLiteral("4") && edits == 0);
  }

  // The tooltip: the field's own, and how the value steps.
  edit->setToolTip(QStringLiteral("own tip"));
  const QPoint at(5, edit->height() / 2);
  QHelpEvent help(QEvent::ToolTip, at, edit->mapToGlobal(at));
  QApplication::sendEvent(edit, &help);
  CHECK(QToolTip::text() == QStringLiteral("own tip\n") + valueStepHint(macKeys));
  QToolTip::hideText();
}

// A left click at `at` in `widget` with the modifiers held.
void clickAt(QWidget* widget, const QPoint& at, Qt::KeyboardModifiers modifiers) {
  const QPointF local(at);
  const QPointF global(widget->mapToGlobal(at));
  QMouseEvent press(QEvent::MouseButtonPress, local, global, Qt::LeftButton, Qt::LeftButton, modifiers);
  QApplication::sendEvent(widget, &press);
  QMouseEvent release(QEvent::MouseButtonRelease, local, global, Qt::LeftButton, Qt::NoButton, modifiers);
  QApplication::sendEvent(widget, &release);
}

// The step buttons' repeat delay and rate, shorter than the platform's
// (500 ms and 150 ms offscreen; as in step_button_hold.cpp): the buttons
// read both from their own style.
class QuickRepeatStyle : public QProxyStyle {
public:
  int styleHint(StyleHint hint, const QStyleOption* option = nullptr, const QWidget* widget = nullptr,
                QStyleHintReturn* returnData = nullptr) const override {
    if (hint == SH_SpinBox_ClickAutoRepeatThreshold) {
      return 200;
    }
    if (hint == SH_SpinBox_ClickAutoRepeatRate) {
      return 50;
    }
    return QProxyStyle::styleHint(hint, option, widget, returnData);
  }
};

// The event loop run for `ms` milliseconds (a held button's repeats).
void runFor(int ms) {
  QEventLoop loop;
  QTimer::singleShot(ms, &loop, &QEventLoop::quit);
  loop.exec();
}

// The step buttons (mitcad#2327): in a field that steps only, the
// rightmost of its trailing buttons (after its fx) within its height, one
// trailing button's room wide; a click on the up button steps as Up does
// (Shift ×10, the fine modifier ×0.1), the down button as Down, as typed
// (textEdited) and logged; a held press repeats after the spin box delay
// and stops when let go; an expression shows them disabled and a click
// changes nothing; a field that no longer steps hides them and its fx is
// at its end again.
void stepButtonTests() {
#ifdef Q_OS_MACOS
  const Qt::KeyboardModifier fine = Qt::AltModifier;
  const bool macKeys = true;
#else
  const Qt::KeyboardModifier fine = Qt::ControlModifier;
  const bool macKeys = false;
#endif
  QuickRepeatStyle quickRepeat; // before the window: its buttons use it
  QWidget window;
  window.resize(640, 480);
  setParameterSource(&window, {[] { return designParameters(); },
                               [](const QJsonObject&, QString*) { return true; },
                               [] { return QStringLiteral("mm"); }});
  auto* edit = new QLineEdit(&window);
  edit->setGeometry(20, 20, 200, 24);
  ParameterFieldOptions options;
  options.label = QStringLiteral("test step distance");
  options.create = false;
  options.steps = true;
  options.stepLimit.minimum = 0.0;
  options.stepLimit.above = true;
  ParameterField* field = ParameterField::attach(edit, options);
  auto* other = new QLineEdit(&window);
  other->setGeometry(20, 60, 200, 24);
  ParameterFieldOptions cellOptions;
  cellOptions.label = QStringLiteral("test step cell");
  cellOptions.create = false;
  ParameterField* cell = ParameterField::attach(other, cellOptions);
  int edits = 0;
  QObject::connect(edit, &QLineEdit::textEdited, [&edits](const QString&) { ++edits; });
  edit->setText(QStringLiteral("10 mm"));
  window.show();

  QWidget* buttons = field->stepButtons();
  CHECK(buttons != nullptr);
  CHECK(cell->stepButtons() == nullptr);
  if (buttons == nullptr) {
    return;
  }
  CHECK(buttons->isVisible() && buttons->isEnabled());
  CHECK(buttons->focusPolicy() == Qt::NoFocus);
  CHECK(buttons->toolTip() == valueStepButtonHint(macKeys));
  // The rightmost trailing button, after the fx, inside the field.
  const QToolButton* fx = nullptr;
  for (const QToolButton* button : edit->findChildren<QToolButton*>()) {
    if (button->defaultAction() != nullptr &&
        button->defaultAction()->objectName() == QStringLiteral("parameterFx")) {
      fx = button;
    }
  }
  CHECK(fx != nullptr && fx->isVisible());
  const QRect place = buttons->geometry();
  CHECK(place.right() < edit->width() && place.top() >= 0 && place.bottom() < edit->height());
  if (fx != nullptr) {
    CHECK(fx->geometry().right() < place.left());
    // One trailing button's room: what a narrow field adds for them.
    CHECK(place.left() - fx->geometry().left() == ParameterField::stepButtonsRoom(edit));
  }
  // The field without the buttons: its fx at its end.
  const QToolButton* cellFx = nullptr;
  for (const QToolButton* button : other->findChildren<QToolButton*>()) {
    if (button->defaultAction() != nullptr &&
        button->defaultAction()->objectName() == QStringLiteral("parameterFx")) {
      cellFx = button;
    }
  }
  CHECK(cellFx != nullptr && cellFx->geometry().left() == place.left());

  const QPoint up = ParameterField::stepButtonCentre(buttons, true);
  const QPoint down = ParameterField::stepButtonCentre(buttons, false);
  CHECK(up.y() < down.y() && buttons->rect().contains(up) && buttons->rect().contains(down));

  // Another field has the keyboard before the first click.
  window.activateWindow();
  QApplication::processEvents();
  other->setFocus(Qt::OtherFocusReason);
  CHECK(other->hasFocus());

  stepLog().clear();
  const QtMessageHandler previous = qInstallMessageHandler(keepStepLog);
  clickAt(buttons, up, Qt::NoModifier);
  CHECK(edit->text() == QStringLiteral("11 mm") && edits == 1);
  CHECK(edit->hasFocus()); // the field takes the keyboard on the first click
  clickAt(buttons, up, Qt::ShiftModifier);
  CHECK(edit->text() == QStringLiteral("21 mm"));
  clickAt(buttons, down, fine);
  CHECK(edit->text() == QStringLiteral("20.9 mm"));
  clickAt(buttons, down, Qt::NoModifier);
  CHECK(edit->text() == QStringLiteral("19.9 mm") && edits == 4);
  CHECK(stepLog().contains(QStringLiteral("Value field test step distance: Up button stepped 10 mm to 11 mm")));
  CHECK(stepLog().contains(QStringLiteral("Value field test step distance: Shift+Up button stepped 11 mm to 21 mm")));
  CHECK(stepLog().contains(QStringLiteral("Value field test step distance: Down button stepped 20.9 mm to 19.9 mm")));

  // Held: a step at once, then repeats after the delay until let go.
  buttons->setStyle(&quickRepeat);
  edit->setText(QStringLiteral("10 mm"));
  const int delay = buttons->style()->styleHint(QStyle::SH_SpinBox_ClickAutoRepeatThreshold, nullptr, buttons);
  const int rate = buttons->style()->styleHint(QStyle::SH_SpinBox_ClickAutoRepeatRate, nullptr, buttons);
  const QPointF local(down);
  const QPointF global(buttons->mapToGlobal(down));
  QMouseEvent press(QEvent::MouseButtonPress, local, global, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
  QApplication::sendEvent(buttons, &press);
  CHECK(edit->text() == QStringLiteral("9 mm"));
  runFor(delay + 2 * rate + 100);
  QMouseEvent release(QEvent::MouseButtonRelease, local, global, Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
  QApplication::sendEvent(buttons, &release);
  const double held = edit->text().section(QLatin1Char(' '), 0, 0).toDouble();
  CHECK(held <= 8.0 && held >= 1.0);
  CHECK(stepLog().contains(QStringLiteral("Value field test step distance: Down button held stepped 9 mm to 8 mm")));
  const QString letGo = edit->text();
  runFor(2 * rate + 50);
  CHECK(edit->text() == letGo); // no repeat once let go

  // An expression: the buttons disabled, a click changes nothing.
  edit->setText(QStringLiteral("d1*2"));
  CHECK(!buttons->isEnabled());
  edits = 0;
  clickAt(buttons, up, Qt::NoModifier);
  CHECK(edit->text() == QStringLiteral("d1*2") && edits == 0);
  CHECK(stepLog().contains(QStringLiteral("Step buttons test step distance off: d1*2")));
  edit->setText(QStringLiteral("5 mm"));
  CHECK(buttons->isEnabled());
  CHECK(stepLog().contains(QStringLiteral("Step buttons test step distance on")));
  qInstallMessageHandler(previous);

  // A field that no longer steps: no buttons, its fx at its end again.
  options.steps = false;
  ParameterField::attach(edit, options);
  CHECK(field->stepButtons() == nullptr && !buttons->isVisible());
  if (fx != nullptr) {
    CHECK(fx->geometry().left() == place.left());
  }
}

// Remove Name (mitcad#1577): a field that may take its `name =` off offers
// it in the fx browser and the right-click menu while its text has one; the
// value stays alone, as typed.
void removeNameTests() {
  QWidget window;
  window.resize(640, 480);
  setParameterSource(&window, {[] { return designParameters(); },
                               [](const QJsonObject&, QString*) { return true; },
                               [] { return QStringLiteral("mm"); }});
  auto* edit = new QLineEdit(&window);
  edit->setGeometry(20, 20, 200, 24);
  ParameterFieldOptions options;
  options.label = QStringLiteral("test dimension");
  options.own = QStringLiteral("gap");
  options.naming = true;
  options.removeName = true;
  options.create = false;
  ParameterField* field = ParameterField::attach(edit, options);
  int edits = 0;
  QObject::connect(edit, &QLineEdit::textEdited, edit, [&edits] { ++edits; });
  window.show();
  window.activateWindow();
  QApplication::processEvents();
  edit->setFocus(Qt::OtherFocusReason);
  QApplication::processEvents();

  // Directly: the value stays, as typed.
  edit->setText(QStringLiteral("gap = 20 mm"));
  CHECK(field->removeName());
  CHECK(edit->text() == QStringLiteral("20 mm"));
  CHECK(edits > 0);
  // Nothing to take off.
  CHECK(!field->removeName());
  CHECK(edit->text() == QStringLiteral("20 mm"));

  // The fx browser's action, highlighted and taken with Enter.
  edit->setText(QStringLiteral("gap = width / 2"));
  field->openBrowser();
  CHECK(field->isOpen());
  QTreeWidgetItem* action = nullptr;
  const QList<QTreeWidget*> lists = window.findChildren<QTreeWidget*>();
  for (QTreeWidget* list : lists) {
    for (int i = 0; i < list->topLevelItemCount(); ++i) {
      if (list->topLevelItem(i)->text(0) == QStringLiteral("Remove Name")) {
        action = list->topLevelItem(i);
        list->setCurrentItem(action);
      }
    }
  }
  CHECK(action != nullptr);
  CHECK(press(*edit, Qt::Key_Return));
  CHECK(edit->text() == QStringLiteral("width / 2"));
  CHECK(!field->isOpen());

  // The right-click menu's.
  edit->setText(QStringLiteral("gap = 7"));
  whileOpen([edit] { openContextMenu(edit); },
            [](QWidget* shown) { choose(qobject_cast<QMenu*>(shown), QStringLiteral("Remove Name")); });
  QApplication::processEvents(); // the menu's choice runs after it closes
  CHECK(edit->text() == QStringLiteral("7"));

  // Backspace (mitcad#1614): the first over the selected value deletes the
  // value, the next takes the whole `name = ` off, as typed; the field's
  // undo brings the name back.
  edit->setText(QStringLiteral("gap = 20 mm"));
  edit->setSelection(6, 5);
  press(*edit, Qt::Key_Backspace);
  CHECK(edit->text() == QStringLiteral("gap = "));
  const int before = edits;
  press(*edit, Qt::Key_Backspace);
  CHECK(edit->text().isEmpty());
  CHECK(edits > before);
  CHECK(field->nameRemovedByBackspace());
  pressWith(*edit, Qt::Key_Z, Qt::ControlModifier);
  CHECK(edit->text() == QStringLiteral("gap = "));
  // The name back: no longer taken off by Backspace.
  CHECK(!field->nameRemovedByBackspace());
  // A value left, or the caret inside the name: the field's own Backspace.
  edit->setText(QStringLiteral("gap = 2"));
  edit->setCursorPosition(7);
  press(*edit, Qt::Key_Backspace);
  CHECK(edit->text() == QStringLiteral("gap = "));
  edit->setCursorPosition(3);
  press(*edit, Qt::Key_Backspace);
  CHECK(edit->text() == QStringLiteral("ga = "));
  field->close(); // `ga` typed opened the list
  // Without the `=` the text is a value, not a name.
  edit->setText(QStringLiteral("gap"));
  edit->setCursorPosition(3);
  press(*edit, Qt::Key_Backspace);
  CHECK(edit->text() == QStringLiteral("ga"));

  // The tooltip says so while a name shows, and only then.
  edit->setToolTip(QStringLiteral("own tip"));
  const QPoint at(5, edit->height() / 2);
  edit->setText(QStringLiteral("gap = 20 mm"));
  QHelpEvent named(QEvent::ToolTip, at, edit->mapToGlobal(at));
  QApplication::sendEvent(edit, &named);
  const QString hint = QStringLiteral("%1 on an empty value removes the name")
                           .arg(QKeySequence(Qt::Key_Backspace).toString(QKeySequence::NativeText));
  CHECK(QToolTip::text() == QStringLiteral("own tip\n") + hint);
  CHECK(ParameterField::removeNameHint() == hint);
  QToolTip::hideText();
  edit->setText(QStringLiteral("20 mm"));
  QHelpEvent plain(QEvent::ToolTip, at, edit->mapToGlobal(at));
  QApplication::sendEvent(edit, &plain);
  CHECK(QToolTip::text() == QStringLiteral("own tip"));
  QToolTip::hideText();
  edit->setToolTip(QString());

  // Not offered without a name, nor in a field that does not take it off.
  const auto offered = [edit] {
    bool found = false;
    whileOpen([edit] { openContextMenu(edit); },
              [&found](QWidget* shown) {
                auto* menu = qobject_cast<QMenu*>(shown);
                CHECK(menu != nullptr);
                if (menu == nullptr) {
                  shown->close();
                  return;
                }
                const QList<QAction*> actions = menu->actions();
                for (QAction* entry : actions) {
                  found = found || entry->text() == QStringLiteral("Remove Name");
                }
                menu->close();
              });
    return found;
  };
  CHECK(!offered());
  edit->setText(QStringLiteral("gap = 7"));
  options.removeName = false;
  ParameterField::attach(edit, options);
  CHECK(!offered());
  // Nor does Backspace take a name off there (mitcad#1614).
  edit->setText(QStringLiteral("gap = "));
  edit->setCursorPosition(6);
  press(*edit, Qt::Key_Backspace);
  CHECK(edit->text() == QStringLiteral("gap ="));
}

// One row of the suggestion list painted by its delegate as the view
// paints it, in `state`, over white: the colour beyond the first column's
// text, inside the row's band.
QColor paintedRow(QTreeWidget* list, int row, QStyle::State state) {
  const QModelIndex index = list->model()->index(row, 0);
  const int width = list->viewport()->width();
  const int height = std::max(list->visualRect(index).height(), list->sizeHintForRow(row));
  QImage image(width, height, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::white);
  QStyleOptionViewItem option;
  option.initFrom(list);
  option.state = QStyle::State_Enabled | QStyle::State_Active | state;
  option.rect = QRect(0, 0, list->columnWidth(0), height);
  option.widget = list;
  QPainter painter(&image);
  list->itemDelegate()->paint(&painter, option, index);
  painter.end();
  return image.pixelColor(width - mitcad::panel::kRowInset - 4, height / 2);
}

bool closeTo(const QColor& a, const QColor& b, int tolerance) {
  return std::abs(a.red() - b.red()) <= tolerance && std::abs(a.green() - b.green()) <= tolerance &&
         std::abs(a.blue() - b.blue()) <= tolerance;
}

// The list's selected and hovered rows (mitcad#2086, GitHub
// mitcad/Mitcad#485): Down selects the next row, which paints the panels'
// accent band (Action, translucent); a hovered row that is not selected
// paints HoverFill; the two differ. The style's own marks are transparent
// and the rows keep the style's height, which the popup is sized by.
void rowLookTests() {
  QWidget window;
  window.resize(640, 480);
  setParameterSource(&window, {[] { return designParameters(); }, [](const QJsonObject&, QString*) { return true; },
                               [] { return QStringLiteral("mm"); }});
  auto* edit = new QLineEdit(&window);
  edit->setGeometry(20, 20, 200, 24);
  ParameterFieldOptions options;
  options.create = false;
  ParameterField* field = ParameterField::attach(edit, options);
  window.show();
  type(*edit, QStringLiteral("d"));
  CHECK(field->isOpen());
  auto* list = window.findChild<QTreeWidget*>(QStringLiteral("parameterList"));
  CHECK(list != nullptr);
  if (list == nullptr) {
    press(*edit, Qt::Key_Escape);
    return;
  }
  const int before = list->currentIndex().row();
  CHECK(press(*edit, Qt::Key_Down));
  const int selected = list->currentIndex().row();
  CHECK(selected > before && selected >= 1);
  CHECK(list->selectionModel()->isSelected(list->model()->index(selected, 0)));
  const int hovered = selected - 1;
  CHECK(!list->selectionModel()->isSelected(list->model()->index(hovered, 0)));

  // No grey and no accent bar of the style's beside the band.
  CHECK(list->palette().color(QPalette::Highlight).alpha() == 0);
  CHECK(list->palette().color(QPalette::Accent).alpha() == 0);

  const QColor band = paintedRow(list, selected, QStyle::State_Selected);
  const QColor hover = paintedRow(list, hovered, QStyle::State_MouseOver);
  const QColor plain = paintedRow(list, hovered, QStyle::State_None);
  const QColor action = actionColor();
  const QColor expected(qRound(action.red() * 0.30 + 255 * 0.70), qRound(action.green() * 0.30 + 255 * 0.70),
                        qRound(action.blue() * 0.30 + 255 * 0.70));
  CHECK(closeTo(band, expected, 3));
  CHECK(closeTo(hover, themeColor(ColorRole::HoverFill), 1));
  CHECK(closeTo(plain, QColor(Qt::white), 1));
  CHECK(!closeTo(band, hover, 8));
  // Selected and hovered at once: the band.
  CHECK(closeTo(paintedRow(list, selected, QStyle::State_Selected | QStyle::State_MouseOver), expected, 3));

  // The style's own row height, not the panels' kRowHeight.
  QStyleOptionViewItem option;
  option.initFrom(list);
  option.widget = list;
  const QModelIndex index = list->model()->index(selected, 0);
  CHECK(list->itemDelegate()->sizeHint(option, index).height() ==
        QStyledItemDelegate().sizeHint(option, index).height());
  press(*edit, Qt::Key_Escape);
  CHECK(!field->isOpen());
}

// A field whose fx opens Edit Formula through its owner (Edit Parameters'
// Expression cells, Add User Parameter's Expression; mitcad#2179,
// mitcad#2290): the fx button and activateFx give the owner the text typed
// so far and never open the list, which a typed name still opens (fx then
// closes it); entering the field opens nothing.
void fxFormulaTests() {
  QWidget window;
  window.resize(640, 480);
  setParameterSource(&window, {[] { return designParameters(); }, {}, [] { return QStringLiteral("mm"); }});
  auto* edit = new QLineEdit(&window);
  edit->setGeometry(20, 20, 200, 24);
  QStringList asked;
  ParameterFieldOptions options;
  options.label = QStringLiteral("test expression");
  options.anyKind = true;
  options.create = false;
  options.formula = [&asked](const QString& text) { asked << text; };
  ParameterField* field = ParameterField::attach(edit, options);
  window.show();
  edit->setFocus(Qt::MouseFocusReason);
  QApplication::processEvents();
  CHECK(!field->isOpen()); // entering the field opens no list

  edit->setText(QStringLiteral("2 * "));
  edit->setCursorPosition(4);
  field->activateFx();
  CHECK(asked == QStringList{QStringLiteral("2 * ")});
  CHECK(!field->isOpen());
  auto* fx = edit->findChild<QAction*>(QStringLiteral("parameterFx"));
  CHECK(fx != nullptr);
  if (fx != nullptr) {
    fx->trigger();
  }
  CHECK(asked.size() == 2);
  CHECK(!field->isOpen());

  // Typing a name lists the parameters; fx closes the list and asks the
  // owner with the text as typed.
  type(*edit, QStringLiteral("thi"));
  CHECK(field->isOpen());
  field->activateFx();
  CHECK(!field->isOpen());
  CHECK(asked.size() == 3 && asked.last() == QStringLiteral("2 * thi"));

  // Without the owner's Edit Formula, fx is the list as before.
  ParameterFieldOptions plain = options;
  plain.formula = nullptr;
  ParameterField::attach(edit, plain);
  edit->clear();
  field->activateFx();
  CHECK(field->isOpen());
  CHECK(asked.size() == 3);
  press(*edit, Qt::Key_Escape);
  CHECK(!field->isOpen());
}

int parameterSuggestTests() {
  failures = 0;
  fragmentTests();
  insertionTests();
  nameTests();
  matchTests();
  nameProblemTests();
  linkedSourceTests();
  fieldTests();
  formulaPrefixTests();
  fieldMenuTests();
  tooltipTests();
  tableTests();
  stepTests();
  stepButtonTests();
  removeNameTests();
  rowLookTests();
  fxFormulaTests();
  return failures;
}
MITCAD_UNIT_TEST(parameterSuggestTests);
