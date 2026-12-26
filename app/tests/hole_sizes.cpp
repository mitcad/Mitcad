// SPDX-License-Identifier: MIT
// The Hole panel's fields that follow a screw size (mitcad#980), with a
// model that answers the `hole_sizes` query as core/model-leaves/data/
// hole_sizes.json has it (M6, M8, M10, M20, M24): a tapped hole's
// counterbore and counterdrill come from DIN 974-1 for its thread's screw
// (M6: 11 mm, 6.4 deep) as a clearance hole's do; a typed field (or one
// holding an expression) is kept and marked, Reset to size makes it follow
// again; M24, which has no countersink, leaves none of M20's but an empty,
// marked field; an untyped Depth is raised to fit a counterdrill, a typed
// one is kept. Inch screws (mitcad#3034): Screw Standard Inch offers #10
// and 1/4, fills 1/4's ASME values with the 82° countersink, keeps a typed
// field, and Metric goes back to M6.
#include "UnitTests.hpp"
#include "commands/HoleSizes.hpp"
#include "framework/LengthUnits.hpp"

#include <cmath>
#include <cstdio>
#include <memory>
#include <stdexcept>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "hole_sizes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandContext;
using mitcad::CommandState;
using mitcad::FieldMark;
using mitcad::cmd::fillSized;
using mitcad::cmd::followSizeAgain;
using mitcad::cmd::holeSizeFamily;
using mitcad::cmd::holeSizeFamilyOf;
using mitcad::cmd::holeSizeName;
using mitcad::cmd::kClearance;
using mitcad::cmd::loadScrewSize;
using mitcad::cmd::markLoaded;
using mitcad::cmd::savedScrewSize;
using mitcad::cmd::kFit;
using mitcad::cmd::kMetric;
using mitcad::cmd::kScrewFamily;
using mitcad::cmd::kScrewSize;
using mitcad::cmd::screwSizeChoices;
using mitcad::cmd::startScrewFamily;
using mitcad::cmd::markDepthTyped;
using mitcad::cmd::markTyped;
using mitcad::cmd::resetToSize;
using mitcad::cmd::sizeMark;
using mitcad::cmd::insertSizeChoices;
using mitcad::cmd::kInsert;
using mitcad::cmd::markApplied;
using mitcad::cmd::startInsert;
using mitcad::cmd::kRivetNut;
using mitcad::cmd::rivetNutSizeChoices;
using mitcad::cmd::startRivetNut;

constexpr double kDegree = 3.14159265358979323846 / 180.0;

// The log lines the code under test writes.
QStringList logged;

void keepLog(QtMsgType, const QMessageLogContext&, const QString& message) { logged << message; }

QJsonObject screw(const char* size, double d, QJsonArray clearance, double bore, double boreDepth, double sink) {
  QJsonObject entry{{QStringLiteral("size"), QString::fromLatin1(size)},
                    {QStringLiteral("diameter"), d},
                    {QStringLiteral("clearance"),
                     QJsonObject{{QStringLiteral("fine"), clearance.at(0)},
                                 {QStringLiteral("normal"), clearance.at(1)},
                                 {QStringLiteral("coarse"), clearance.at(2)}}},
                    {QStringLiteral("counterbore"),
                     QJsonObject{{QStringLiteral("diameter"), bore}, {QStringLiteral("depth"), boreDepth}}},
                    {QStringLiteral("counterdrill"), QJsonObject{{QStringLiteral("diameter"), bore},
                                                                 {QStringLiteral("depth"), boreDepth},
                                                                 {QStringLiteral("angle"), 90.0}}}};
  if (sink > 0.0) {
    entry.insert(QStringLiteral("countersink"),
                 QJsonObject{{QStringLiteral("diameter"), sink}, {QStringLiteral("angle"), 90.0}});
  }
  return entry;
}

// An inch size (mitcad#3034), in mm as the model gives it: its flat head's
// countersink at 82 degrees.
QJsonObject inchScrew(const char* size, double d, QJsonArray clearance, double bore, double boreDepth, double sink) {
  QJsonObject entry = screw(size, d, clearance, bore, boreDepth, 0.0);
  entry.insert(QStringLiteral("family"), QStringLiteral("inch"));
  entry.insert(QStringLiteral("countersink"),
               QJsonObject{{QStringLiteral("diameter"), sink}, {QStringLiteral("angle"), 82.0}});
  return entry;
}

// A size of the heat-set insert series (mitcad#3865): its hole of each
// fit, 0.1 mm tighter and looser than the published one, and its depth.
QJsonObject withInsert(QJsonObject entry, double hole, double depth) {
  entry.insert(QStringLiteral("insert"),
               QJsonObject{{QStringLiteral("diameter"), hole},
                           {QStringLiteral("depth"), depth},
                           {QStringLiteral("length"), depth - 1.0},
                           {QStringLiteral("fits"), QJsonObject{{QStringLiteral("fine"), hole - 0.1},
                                                                {QStringLiteral("normal"), hole},
                                                                {QStringLiteral("coarse"), hole + 0.1}}}});
  return entry;
}

// A size with a blind rivet nut (mitcad#4346): its mounting hole.
QJsonObject withRivetNut(QJsonObject entry, double hole) {
  entry.insert(QStringLiteral("rivet_nut"), QJsonObject{{QStringLiteral("hole"), hole}, {QStringLiteral("body"), hole}});
  return entry;
}

QJsonArray fits(const char* fine, const char* coarse) {
  return {QJsonObject{{QStringLiteral("fit"), QStringLiteral("fine")}, {QStringLiteral("title"), QString::fromLatin1(fine)}},
          QJsonObject{{QStringLiteral("fit"), QStringLiteral("normal")}, {QStringLiteral("title"), QStringLiteral("Normal")}},
          QJsonObject{{QStringLiteral("fit"), QStringLiteral("coarse")},
                      {QStringLiteral("title"), QString::fromLatin1(coarse)}}};
}

// The model's `hole_sizes` query for a few sizes (core/model-api's
// hole_sizes.rs).
class SizeModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& request) const override {
    if (request.value(QStringLiteral("query")).toString() != QStringLiteral("hole_sizes")) {
      throw std::runtime_error("not answered by the test's model");
    }
    // M3, M6, M8 and M10 with their heat-set inserts (mitcad#3865).
    // M6, M8 and M10 with their blind rivet nuts (mitcad#4346).
    const QJsonArray metric{withInsert(screw("M3", 3, {3.2, 3.4, 3.6}, 6.5, 3.4, 6.72), 4.0, 6.7),
                            withRivetNut(withInsert(screw("M6", 6, {6.4, 6.6, 7.0}, 11, 6.4, 13.44), 8.0, 13.7), 9.0),
                            withRivetNut(withInsert(screw("M8", 8, {8.4, 9.0, 10.0}, 15, 8.6, 17.92), 9.6, 13.7), 11.0),
                            withRivetNut(withInsert(screw("M10", 10, {10.5, 11.0, 12.0}, 18, 10.6, 22.4), 12.0, 13.7),
                                         13.0),
                            screw("M20", 20, {21.0, 22.0, 24.0}, 33, 20.6, 40.32),
                            screw("M24", 24, {25.0, 26.0, 28.0}, 40, 24.8, 0.0)};
    QJsonArray sizes = metric;
    QJsonObject answer{{QStringLiteral("default_fit"), QStringLiteral("normal")},
                       {QStringLiteral("default_size"), QStringLiteral("M6")}};
    // Both standards (mitcad#3034): #10 and 1/4 as ASME B18.2.8 and B18.3
    // have them, in mm; 1 1/8 (mitcad#3078), which B18.3's socket head
    // counterbores lack.
    QJsonObject oneEighth = inchScrew("1 1/8", 28.575, {29.3624, 30.9626, 33.3248}, 0.0, 0.0, 55.5752);
    oneEighth.remove(QStringLiteral("counterbore"));
    oneEighth.remove(QStringLiteral("counterdrill"));
    const QJsonArray inch{inchScrew("#10", 4.826, {5.2324, 5.6134, 6.0452}, 9.525, 4.826, 10.4394),
                          withInsert(inchScrew("1/4", 6.35, {6.7564, 7.1374, 7.5438}, 11.1125, 6.35, 13.4874), 8.0,
                                     13.7),
                          oneEighth};
    // One size as written (mitcad#3078): the model reads `1/4-20` as the
    // 1/4 screw (a size is the screw's whatever its pitch) and refuses a
    // size it lacks. (A tapped hole's query names M6 beside its thread.)
    const QString wanted = request.value(QStringLiteral("size")).toString();
    if (!wanted.isEmpty() && !request.contains(QStringLiteral("thread")) && !request.contains(QStringLiteral("major"))) {
      const QString name = wanted.section(QLatin1Char('-'), 0, 0).trimmed();
      for (const QJsonArray& family : {metric, inch}) {
        for (const QJsonValue& value : family) {
          if (value.toObject().value(QStringLiteral("size")).toString() == name) {
            answer.insert(QStringLiteral("sizes"), QJsonArray{value});
            answer.insert(QStringLiteral("family"),
                          value.toObject().value(QStringLiteral("family")).toString(QStringLiteral("metric")));
            return answer;
          }
        }
      }
      throw std::runtime_error("no clearance hole for the screw size");
    }
    if (request.value(QStringLiteral("family")).toString() == QStringLiteral("all")) {
      for (const QJsonValue& value : inch) {
        sizes.append(value);
      }
      answer.insert(QStringLiteral("families"),
                    QJsonArray{QJsonObject{{QStringLiteral("family"), QStringLiteral("metric")},
                                           {QStringLiteral("title"), QStringLiteral("Metric")},
                                           {QStringLiteral("fits"), fits("Fine", "Coarse")},
                                           {QStringLiteral("default_size"), QStringLiteral("M6")}},
                               QJsonObject{{QStringLiteral("family"), QStringLiteral("inch")},
                                           {QStringLiteral("title"), QStringLiteral("Inch")},
                                           {QStringLiteral("fits"), fits("Close", "Loose")},
                                           {QStringLiteral("default_size"), QStringLiteral("1/4")}}});
    }
    answer.insert(QStringLiteral("sizes"), sizes);
    const QJsonObject thread = request.value(QStringLiteral("thread")).toObject();
    double major = request.value(QStringLiteral("major")).toDouble(0.0);
    if (!thread.isEmpty()) {
      const QString size = thread.value(QStringLiteral("size")).toString();
      major = size.toDouble();
      // ISO 261's 5.5 has no screw of the table.
      for (const QJsonValue& value : sizes) {
        if (thread.value(QStringLiteral("standard")).toString() == QStringLiteral("iso_metric") &&
            value.toObject().value(QStringLiteral("diameter")).toDouble() == major) {
          answer.insert(QStringLiteral("thread_size"), value);
        }
      }
      if (thread.value(QStringLiteral("designation")).toString() == QStringLiteral("M6x1")) {
        answer.insert(QStringLiteral("thread_bore"), 4.917468);
      }
    }
    if (major > 0.0) {
      // Just over the major diameter: 1.1 times it, to 0.1 mm.
      answer.insert(QStringLiteral("tapped_countersink"),
                    QJsonObject{{QStringLiteral("diameter"), std::round(major * 11.0) / 10.0},
                                {QStringLiteral("angle"), 90.0}});
    }
    return answer;
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const mitcad::SelectionItem&) const override { return {}; }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return {}; }
  QString lengthUnit() const override { return QStringLiteral("mm"); }
};

// A new hole's state: its Depth 10 mm into a face, its drill point 118°.
CommandState newHole(const QString& tap, const QString& type) {
  CommandState state;
  state.setChoice(QStringLiteral("tap"), tap);
  state.setChoice(QStringLiteral("type"), type);
  state.setChoice(QStringLiteral("extent"), QStringLiteral("distance"));
  state.setChoice(QStringLiteral("drill"), QStringLiteral("angle"));
  state.setText(QStringLiteral("depth"), QStringLiteral("10 mm"));
  state.setValue(QStringLiteral("depth"), 10.0);
  state.setValue(QStringLiteral("tip_angle"), 118.0 * kDegree);
  state.setChoice(QStringLiteral("standard"), QStringLiteral("iso_metric"));
  state.setChoice(QStringLiteral("size"), QStringLiteral("6"));
  state.setChoice(QStringLiteral("designation"), QStringLiteral("M6x1"));
  state.setChoice(kScrewSize, QStringLiteral("M6"));
  state.setChoice(kFit, QStringLiteral("normal"));
  return state;
}

// A value typed in a field, as the panel's onChange sees it.
void type(CommandState& state, const char* id, const char* text, double value, const SizeModel& model) {
  const QString field = QString::fromLatin1(id);
  state.setText(field, QString::fromLatin1(text));
  state.setValue(field, value);
  markTyped(field)(state, model);
}

bool same(double a, double b) { return std::abs(a - b) < 1e-9; }

void tappedTests(const SizeModel& model) {
  // Tapped, Counterbore, M6x1: the counterbore of M6's screw, DIN 974-1's
  // 11 mm, 6.4 deep, the counterdrill's too, the countersink 6.6 mm.
  CommandState state = newHole(QStringLiteral("tapped"), QStringLiteral("counterbore"));
  followSizeAgain(state, model);
  CHECK(state.text(QStringLiteral("cb_diameter")) == QStringLiteral("11 mm"));
  CHECK(same(state.value(QStringLiteral("cb_diameter")), 11.0));
  CHECK(state.text(QStringLiteral("cb_depth")) == QStringLiteral("6.4 mm"));
  CHECK(state.text(QStringLiteral("cd_diameter")) == QStringLiteral("11 mm"));
  CHECK(state.text(QStringLiteral("cs_diameter")) == QStringLiteral("6.6 mm"));
  const QString degrees(QChar(0x00B0));
  CHECK(logged.contains(QStringLiteral("Hole sizes for M6x1: cb_diameter 11 mm, cb_depth 6.4 mm, cs_diameter 6.6 mm, "
                                       "cs_angle 90%1, cd_diameter 11 mm, cd_depth 6.4 mm, cd_angle 90%1")
                            .arg(degrees)));
  // They follow the size: no marks; the 10 mm hole is deeper than 6.4.
  CHECK(sizeMark(state, QStringLiteral("cb_diameter")).isEmpty());
  CHECK(state.text(QStringLiteral("depth")) == QStringLiteral("10 mm"));

  // A Countersink Diameter typed (5) stays at M8 and is marked; the rest
  // follows M8 (its counterbore 15).
  type(state, "cs_diameter", "5 mm", 5.0, model);
  CHECK(logged.contains(QStringLiteral("Hole cs_diameter typed: kept when the size changes")));
  state.setChoice(QStringLiteral("size"), QStringLiteral("8"));
  state.setChoice(QStringLiteral("designation"), QStringLiteral("M8x1.25"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("cs_diameter")) == QStringLiteral("5 mm"));
  CHECK(state.text(QStringLiteral("cb_diameter")) == QStringLiteral("15 mm"));
  const FieldMark typed = sizeMark(state, QStringLiteral("cs_diameter"));
  CHECK(typed.tooltip == QStringLiteral("Typed: does not follow the size"));
  CHECK(typed.action == QStringLiteral("Reset to size"));
  CHECK(sizeMark(state, QStringLiteral("cb_diameter")).isEmpty());
  // Reset to size: it follows M8 again, 8.8 mm.
  resetToSize(QStringLiteral("cs_diameter"), state, model);
  CHECK(logged.contains(QStringLiteral("Hole cs_diameter reset: follows the size")));
  CHECK(state.text(QStringLiteral("cs_diameter")) == QStringLiteral("8.8 mm"));
  CHECK(same(state.value(QStringLiteral("cs_diameter")), 8.8));
  CHECK(sizeMark(state, QStringLiteral("cs_diameter")).isEmpty());

  // An expression is never replaced: kept and marked too.
  state.setText(QStringLiteral("cb_depth"), QStringLiteral("d1 * 2"));
  state.setChoice(QStringLiteral("size"), QStringLiteral("6"));
  state.setChoice(QStringLiteral("designation"), QStringLiteral("M6x1"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("cb_depth")) == QStringLiteral("d1 * 2"));
  CHECK(state.text(QStringLiteral("cb_diameter")) == QStringLiteral("11 mm"));
  CHECK(!sizeMark(state, QStringLiteral("cb_depth")).isEmpty());

  // ISO 261's 5.5 has no screw: the counterbore stays as it is, unmarked;
  // the countersink follows its major diameter.
  state.setChoice(QStringLiteral("size"), QStringLiteral("5.5"));
  state.setChoice(QStringLiteral("designation"), QStringLiteral("M5.5x0.9"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("cb_diameter")) == QStringLiteral("11 mm"));
  CHECK(sizeMark(state, QStringLiteral("cb_diameter")).isEmpty());
  CHECK(state.text(QStringLiteral("cs_diameter")) == QStringLiteral("6.1 mm"));
}

void clearanceTests(const SizeModel& model) {
  // Clearance, Countersink, M20: 40.32; M24 has none: the field is
  // emptied and marked, never M20's.
  CommandState state = newHole(kClearance, QStringLiteral("countersink"));
  state.setChoice(kScrewSize, QStringLiteral("M20"));
  followSizeAgain(state, model);
  CHECK(state.text(QStringLiteral("cs_diameter")) == QStringLiteral("40.32 mm"));
  state.setChoice(kScrewSize, QStringLiteral("M24"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("cs_diameter")).isEmpty());
  CHECK(std::isnan(state.value(QStringLiteral("cs_diameter"))));
  CHECK(logged.contains(QStringLiteral("Hole cs_diameter: no standard value for M24")));
  const FieldMark none = sizeMark(state, QStringLiteral("cs_diameter"));
  CHECK(none.tooltip == QStringLiteral("No standard value for M24"));
  CHECK(none.action.isEmpty());
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("26 mm"));
  // Back at M20 it follows again.
  state.setChoice(kScrewSize, QStringLiteral("M20"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("cs_diameter")) == QStringLiteral("40.32 mm"));
  CHECK(sizeMark(state, QStringLiteral("cs_diameter")).isEmpty());
  // A Simple hole's fields follow no size: no marks.
  type(state, "cb_diameter", "12 mm", 12.0, model);
  state.setChoice(QStringLiteral("tap"), QStringLiteral("simple"));
  followSizeAgain(state, model);
  CHECK(sizeMark(state, QStringLiteral("cb_diameter")).isEmpty());
}

void depthTests(const SizeModel& model) {
  // Clearance, Counterdrill, M10 Normal, Depth 10 not typed: the
  // counterdrill (18 mm, 10.6 deep, its 90° cone down to the 11 mm hole at
  // 14.1) and the drill point (3.3 mm at 118°) need 17.5 mm.
  CommandState state = newHole(kClearance, QStringLiteral("counterdrill"));
  state.setChoice(kScrewSize, QStringLiteral("M10"));
  followSizeAgain(state, model);
  CHECK(state.text(QStringLiteral("cd_diameter")) == QStringLiteral("18 mm"));
  CHECK(state.text(QStringLiteral("depth")) == QStringLiteral("17.5 mm"));
  CHECK(same(state.value(QStringLiteral("depth")), 17.5));
  CHECK(logged.contains(QStringLiteral("Hole depth 17.5 mm: fits the counterdrill")));

  // A typed Depth is kept (the model's error stays).
  CommandState typed = newHole(kClearance, QStringLiteral("counterdrill"));
  typed.setChoice(kScrewSize, QStringLiteral("M10"));
  markDepthTyped(typed, model);
  followSizeAgain(typed, model);
  CHECK(typed.text(QStringLiteral("depth")) == QStringLiteral("10 mm"));
  CHECK(logged.contains(QStringLiteral("Hole depth typed: kept, the counterdrill reaches it")));

  // Through all: no Depth to raise.
  CommandState through = newHole(kClearance, QStringLiteral("counterbore"));
  through.setChoice(kScrewSize, QStringLiteral("M10"));
  through.setChoice(QStringLiteral("extent"), QStringLiteral("through_all"));
  followSizeAgain(through, model);
  CHECK(through.text(QStringLiteral("depth")) == QStringLiteral("10 mm"));
}

// The size model in a design in inches.
class InchModel : public SizeModel {
public:
  QString lengthUnit() const override { return QStringLiteral("in"); }
};

void plainDefaultTests() {
  // A plain hole's Diameter and recess sizes (mitcad#3032): their defaults
  // are shown in the design's unit at their own length (6 mm is
  // 0.2362204724 in), not rounded to a usual size of the unit as Depth's.
  const mitcad::InputDef diameter = mitcad::cmd::sizedValueInput(
      QStringLiteral("diameter"), QStringLiteral("Diameter"), mitcad::ValueKind::Length, QStringLiteral("6 mm"));
  CHECK(diameter.sameLengthDefault && !diameter.exactDefault);
  CHECK(mitcad::sameLengthText(diameter.defaultText, QStringLiteral("in")) == QStringLiteral("0.2362204724 in"));
  CHECK(mitcad::sameLengthText(diameter.defaultText, QStringLiteral("mm")) == QStringLiteral("6 mm"));
  const mitcad::InputDef depth = mitcad::cmd::sizedValueInput(
      QStringLiteral("cb_depth"), QStringLiteral("Counterbore Depth"), mitcad::ValueKind::Length,
      QStringLiteral("3 mm"));
  CHECK(mitcad::sameLengthText(depth.defaultText, QStringLiteral("in")) == QStringLiteral("0.118110236 in"));

  // A Simple counterbored hole in inches as its panel starts: no size
  // fills its fields, which keep those lengths, unmarked.
  const InchModel inches;
  CommandState state = newHole(QStringLiteral("simple"), QStringLiteral("counterbore"));
  state.setText(QStringLiteral("diameter"), QStringLiteral("0.2362204724 in"));
  state.setValue(QStringLiteral("diameter"), 6.0);
  state.setText(QStringLiteral("cb_diameter"), QStringLiteral("0.3937007874 in"));
  state.setValue(QStringLiteral("cb_diameter"), 10.0);
  state.setText(QStringLiteral("cb_depth"), QStringLiteral("0.118110236 in"));
  state.setValue(QStringLiteral("cb_depth"), 3.0);
  followSizeAgain(state, inches);
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("0.2362204724 in"));
  CHECK(state.text(QStringLiteral("cb_diameter")) == QStringLiteral("0.3937007874 in"));
  CHECK(sizeMark(state, QStringLiteral("diameter")).isEmpty());
  CHECK(sizeMark(state, QStringLiteral("cb_diameter")).isEmpty());

  // Clearance for M6, Normal: the size fills them, in inches, as before; the
  // defaults are plain values, not typed ones.
  state.setChoice(QStringLiteral("tap"), kClearance);
  fillSized(state, inches);
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("0.2598 in"));
  CHECK(same(state.value(QStringLiteral("diameter")), 6.6));
  CHECK(state.text(QStringLiteral("cb_diameter")) == QStringLiteral("0.4331 in"));
  CHECK(same(state.value(QStringLiteral("cb_diameter")), 11.0));
  CHECK(sizeMark(state, QStringLiteral("diameter")).isEmpty());
  CHECK(sizeMark(state, QStringLiteral("cb_diameter")).isEmpty());
  // A typed override is kept and marked; Reset to size restores the size's.
  type(state, "cb_diameter", "0.5", 12.7, inches);
  state.setChoice(kScrewSize, QStringLiteral("M8"));
  fillSized(state, inches);
  CHECK(state.text(QStringLiteral("cb_diameter")) == QStringLiteral("0.5"));
  CHECK(!sizeMark(state, QStringLiteral("cb_diameter")).action.isEmpty());
  resetToSize(QStringLiteral("cb_diameter"), state, inches);
  CHECK(state.text(QStringLiteral("cb_diameter")) == QStringLiteral("0.5906 in"));
  CHECK(same(state.value(QStringLiteral("cb_diameter")), 15.0));
  CHECK(sizeMark(state, QStringLiteral("cb_diameter")).isEmpty());
}

void inchTests(const SizeModel& model) {
  // mitcad#3034: Screw Standard Inch offers the inch sizes only, starts at
  // 1/4 and fills the hole 0.281 in (Normal), the socket head's
  // counterbore 7/16 in, 1/4 in deep.
  CommandState state = newHole(kClearance, QStringLiteral("counterbore"));
  state.setChoice(kScrewFamily, kMetric);
  followSizeAgain(state, model);
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("6.6 mm"));
  state.setChoice(kScrewFamily, QStringLiteral("inch"));
  startScrewFamily(state, model);
  CHECK(state.choice(kScrewSize) == QStringLiteral("1/4"));
  CHECK(logged.contains(QStringLiteral("Hole screw standard inch: size 1/4")));
  QStringList offered;
  for (const auto& option : screwSizeChoices(state, model)) {
    offered << option.first;
  }
  CHECK(offered == QStringList({QStringLiteral("#10"), QStringLiteral("1/4"), QStringLiteral("1 1/8")}));
  CHECK(holeSizeFamilyOf(model, QStringLiteral("1/4")) == QStringLiteral("inch"));
  CHECK(holeSizeFamilyOf(model, QStringLiteral("M6")) == kMetric);
  const auto& inchFits = holeSizeFamily(model, QStringLiteral("inch")).fits;
  CHECK(inchFits.size() == 3 && inchFits.at(0).second == QStringLiteral("Close") &&
        inchFits.at(2).second == QStringLiteral("Loose"));
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("7.1374 mm"));
  CHECK(state.text(QStringLiteral("cb_diameter")) == QStringLiteral("11.1125 mm"));
  CHECK(state.text(QStringLiteral("cb_depth")) == QStringLiteral("6.35 mm"));
  // The flat head's countersink at 82 degrees.
  const QString degrees(QChar(0x00B0));
  CHECK(state.text(QStringLiteral("cs_diameter")) == QStringLiteral("13.4874 mm"));
  CHECK(state.text(QStringLiteral("cs_angle")) == QStringLiteral("82") + degrees);
  CHECK(same(state.value(QStringLiteral("cs_angle")), 82.0 * kDegree));
  // Close (stored as fine): 0.266 in.
  state.setChoice(kFit, QStringLiteral("fine"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("6.7564 mm"));
  CHECK(logged.contains(QStringLiteral("Hole sizes for 1/4 fine: diameter 6.7564 mm, cb_diameter 11.1125 mm, "
                                       "cb_depth 6.35 mm, cs_diameter 13.4874 mm, cs_angle 82%1, "
                                       "cd_diameter 11.1125 mm, cd_depth 6.35 mm, cd_angle 90%1")
                            .arg(degrees)));
  // A typed counterbore (1/2 in) stays at #10, marked; the rest follows.
  type(state, "cb_diameter", "12.7 mm", 12.7, model);
  state.setChoice(kScrewSize, QStringLiteral("#10"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("cb_diameter")) == QStringLiteral("12.7 mm"));
  CHECK(!sizeMark(state, QStringLiteral("cb_diameter")).isEmpty());
  CHECK(state.text(QStringLiteral("cb_depth")) == QStringLiteral("4.826 mm"));
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("5.2324 mm"));
  // An inch size is kept by Inch again; Metric goes back to M6 and 90°,
  // the typed counterbore still kept.
  startScrewFamily(state, model);
  CHECK(state.choice(kScrewSize) == QStringLiteral("#10"));
  state.setChoice(kScrewFamily, kMetric);
  startScrewFamily(state, model);
  CHECK(state.choice(kScrewSize) == QStringLiteral("M6"));
  CHECK(state.text(QStringLiteral("cs_angle")) == QStringLiteral("90") + degrees);
  CHECK(state.text(QStringLiteral("cb_diameter")) == QStringLiteral("12.7 mm"));
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("6.4 mm"));
}

void pitchWrittenTests(const SizeModel& model) {
  // mitcad#3078: a clearance hole saved as `1/4-20` (the model takes a
  // size with its pitch) opens as Inch, 1/4, its fit kept; its stored
  // values are 1/4's, none counted as typed; saved unchanged it names
  // `1/4-20` again, another size as chosen.
  CHECK(holeSizeName(model, QStringLiteral("1/4-20")) == QStringLiteral("1/4"));
  CHECK(holeSizeName(model, QStringLiteral("1/4")) == QStringLiteral("1/4"));
  CHECK(holeSizeName(model, QStringLiteral("M6")) == QStringLiteral("M6"));
  CHECK(holeSizeName(model, QStringLiteral("M7")) == QStringLiteral("M7"));
  CommandState state = newHole(kClearance, QStringLiteral("counterbore"));
  state.setChoice(kFit, QStringLiteral("fine"));
  loadScrewSize(QStringLiteral("1/4-20"), state, model);
  CHECK(state.choice(kScrewFamily) == QStringLiteral("inch"));
  CHECK(state.choice(kScrewSize) == QStringLiteral("1/4"));
  CHECK(state.choice(kFit) == QStringLiteral("fine"));
  CHECK(logged.contains(QStringLiteral("Hole screw size 1/4-20: inch 1/4")));
  const QJsonObject feature{
      {QStringLiteral("diameter"), 6.7564},
      {QStringLiteral("kind"), QJsonObject{{QStringLiteral("type"), QStringLiteral("counterbore")},
                                           {QStringLiteral("diameter"), 11.1125},
                                           {QStringLiteral("depth"), 6.35}}},
      {QStringLiteral("clearance"),
       QJsonObject{{QStringLiteral("size"), QStringLiteral("1/4-20")}, {QStringLiteral("fit"), QStringLiteral("fine")}}}};
  markLoaded(feature, state, model);
  CHECK(sizeMark(state, QStringLiteral("diameter")).isEmpty());
  CHECK(sizeMark(state, QStringLiteral("cb_diameter")).isEmpty());
  CHECK(sizeMark(state, QStringLiteral("cb_depth")).isEmpty());
  CHECK(savedScrewSize(state) == QStringLiteral("1/4-20"));
  state.setChoice(kScrewSize, QStringLiteral("#10"));
  CHECK(savedScrewSize(state) == QStringLiteral("#10"));
  state.setChoice(kScrewSize, QStringLiteral("1/4"));
  CHECK(savedScrewSize(state) == QStringLiteral("1/4-20"));
  // A size as the table names it, and a new hole, save as chosen.
  CommandState metric = newHole(kClearance, QStringLiteral("counterbore"));
  loadScrewSize(QStringLiteral("M6"), metric, model);
  CHECK(metric.choice(kScrewFamily) == kMetric && metric.choice(kScrewSize) == QStringLiteral("M6"));
  CHECK(savedScrewSize(metric) == QStringLiteral("M6"));
  CHECK(savedScrewSize(newHole(kClearance, QStringLiteral("simple"))) == QStringLiteral("M6"));

  // A size over 1 in written with its pitch, `1 1/8-7`: Inch, 1 1/8, its
  // hole 1.219 in (Normal) and flat head countersink 2.188 in; B18.3's
  // socket head counterbores lack it, so the counterbore is empty and
  // marked, never 1/4's.
  CommandState large = newHole(kClearance, QStringLiteral("counterbore"));
  loadScrewSize(QStringLiteral("1 1/8-7"), large, model);
  CHECK(large.choice(kScrewFamily) == QStringLiteral("inch"));
  CHECK(large.choice(kScrewSize) == QStringLiteral("1 1/8"));
  followSizeAgain(large, model);
  CHECK(large.text(QStringLiteral("diameter")) == QStringLiteral("30.9626 mm"));
  CHECK(large.text(QStringLiteral("cs_diameter")) == QStringLiteral("55.5752 mm"));
  CHECK(large.text(QStringLiteral("cb_diameter")).isEmpty());
  CHECK(!sizeMark(large, QStringLiteral("cb_diameter")).isEmpty());
  CHECK(savedScrewSize(large) == QStringLiteral("1 1/8-7"));
}

QStringList offeredSizes(const CommandState& state, const SizeModel& model) {
  QStringList offered;
  for (const auto& option : insertSizeChoices(state, model)) {
    offered << option.first;
  }
  return offered;
}

void insertTests(const SizeModel& model) {
  // mitcad#3865: Hole Tap Type Heat-Set Insert on a counterbore hole of
  // M20 (no insert): a simple hole, the standard's M6, its insert's 8 mm
  // hole 13.7 deep; only the sizes with an insert offered.
  CommandState state = newHole(kInsert, QStringLiteral("counterbore"));
  state.setChoice(kScrewFamily, kMetric);
  state.setChoice(kScrewSize, QStringLiteral("M20"));
  CHECK(offeredSizes(state, model) ==
        QStringList({QStringLiteral("M3"), QStringLiteral("M6"), QStringLiteral("M8"), QStringLiteral("M10")}));
  startInsert(state, model);
  followSizeAgain(state, model);
  CHECK(state.choice(QStringLiteral("type")) == QStringLiteral("simple"));
  CHECK(state.choice(kScrewSize) == QStringLiteral("M6"));
  CHECK(logged.contains(QStringLiteral("Hole insert size M6")));
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("8 mm"));
  CHECK(state.text(QStringLiteral("depth")) == QStringLiteral("13.7 mm"));
  CHECK(same(state.value(QStringLiteral("depth")), 13.7));
  CHECK(logged.contains(QStringLiteral("Hole sizes for insert M6 normal: diameter 8 mm, depth 13.7 mm")));
  // The M3 baseline: 4 mm, 6.7 deep; Fine and Coarse 0.1 mm tighter and
  // looser.
  state.setChoice(kScrewSize, QStringLiteral("M3"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("4 mm"));
  CHECK(state.text(QStringLiteral("depth")) == QStringLiteral("6.7 mm"));
  state.setChoice(kFit, QStringLiteral("fine"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("3.9 mm"));
  state.setChoice(kFit, QStringLiteral("coarse"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("4.1 mm"));
  // M10, the largest metric size: 12 mm Normal.
  state.setChoice(kFit, QStringLiteral("normal"));
  state.setChoice(kScrewSize, QStringLiteral("M10"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("12 mm"));
  CHECK(sizeMark(state, QStringLiteral("depth")).isEmpty());
  // A typed Depth is kept at M8 and marked; Reset to size takes M8's.
  type(state, "depth", "20 mm", 20.0, model);
  state.setChoice(kScrewSize, QStringLiteral("M8"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("depth")) == QStringLiteral("20 mm"));
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("9.6 mm"));
  CHECK(sizeMark(state, QStringLiteral("depth")).action == QStringLiteral("Reset to size"));
  resetToSize(QStringLiteral("depth"), state, model);
  CHECK(state.text(QStringLiteral("depth")) == QStringLiteral("13.7 mm"));
  // Inch: 1/4 only, its insert's 8 mm hole.
  state.setChoice(kScrewFamily, QStringLiteral("inch"));
  CHECK(offeredSizes(state, model) == QStringList({QStringLiteral("1/4")}));
  startScrewFamily(state, model);
  CHECK(state.choice(kScrewSize) == QStringLiteral("1/4"));
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("8 mm"));
  // In a design in inches: 9.6 mm shows as 0.378 in, 13.7 mm as 0.5394 in.
  const InchModel inches;
  CommandState inch = newHole(kInsert, QStringLiteral("simple"));
  inch.setChoice(kScrewFamily, kMetric);
  inch.setChoice(kScrewSize, QStringLiteral("M8"));
  followSizeAgain(inch, inches);
  CHECK(inch.text(QStringLiteral("diameter")) == QStringLiteral("0.378 in"));
  CHECK(inch.text(QStringLiteral("depth")) == QStringLiteral("0.5394 in"));
  CHECK(same(inch.value(QStringLiteral("diameter")), 9.6));

  // A hole saved before the fits (M6, no fit: Normal) opens with its own
  // values, none counted as typed; one whose Diameter differs keeps it.
  CommandState saved = newHole(kInsert, QStringLiteral("simple"));
  loadScrewSize(QStringLiteral("M6"), saved, model);
  const QJsonObject older{{QStringLiteral("diameter"), 8.0},
                          {QStringLiteral("extent"), QJsonObject{{QStringLiteral("type"), QStringLiteral("distance")},
                                                                 {QStringLiteral("depth"), 13.7}}},
                          {QStringLiteral("insert"), QJsonObject{{QStringLiteral("size"), QStringLiteral("M6")}}}};
  markLoaded(older, saved, model);
  CHECK(sizeMark(saved, QStringLiteral("diameter")).isEmpty());
  CHECK(sizeMark(saved, QStringLiteral("depth")).isEmpty());
  QJsonObject own = older;
  own.insert(QStringLiteral("diameter"), 7.9);
  markLoaded(own, saved, model);
  CHECK(!sizeMark(saved, QStringLiteral("diameter")).isEmpty());
  CHECK(sizeMark(saved, QStringLiteral("depth")).isEmpty());

  // A preset applied (HolePresets.hpp): its Diameter 4.1 mm for M3 Normal
  // is its own (kept and marked), its Depth M3's (follows the size).
  CommandState applied = newHole(kInsert, QStringLiteral("simple"));
  applied.setChoice(kScrewFamily, kMetric);
  applied.setChoice(kScrewSize, QStringLiteral("M3"));
  applied.setText(QStringLiteral("diameter"), QStringLiteral("4.1 mm"));
  applied.setValue(QStringLiteral("diameter"), 4.1);
  applied.setText(QStringLiteral("depth"), QStringLiteral("6.7 mm"));
  applied.setValue(QStringLiteral("depth"), 6.7);
  markApplied(applied, model);
  CHECK(!sizeMark(applied, QStringLiteral("diameter")).isEmpty());
  CHECK(sizeMark(applied, QStringLiteral("depth")).isEmpty());
  CHECK(logged.contains(QStringLiteral("Hole preset values kept from the size: diameter")));
  applied.setChoice(kScrewSize, QStringLiteral("M8"));
  fillSized(applied, model);
  CHECK(applied.text(QStringLiteral("diameter")) == QStringLiteral("4.1 mm"));
  CHECK(applied.text(QStringLiteral("depth")) == QStringLiteral("13.7 mm"));

  // Back to Clearance: the Depth no longer follows a size, unmarked.
  state.setChoice(QStringLiteral("tap"), kClearance);
  followSizeAgain(state, model);
  CHECK(sizeMark(state, QStringLiteral("depth")).isEmpty());
}

void rivetNutTests(const SizeModel& model) {
  // mitcad#4346: Hole Tap Type Rivet Nut on a counterbore hole of an inch
  // size: a simple metric hole, M6 (the metric standard's first size), its
  // rivet nut's 9 mm mounting hole; only the sizes with a rivet nut
  // offered, and the Depth not filled.
  CommandState state = newHole(kRivetNut, QStringLiteral("counterbore"));
  state.setChoice(kScrewFamily, QStringLiteral("inch"));
  state.setChoice(kScrewSize, QStringLiteral("1/4"));
  QStringList offered;
  for (const auto& option : rivetNutSizeChoices(model)) {
    offered << option.first;
  }
  CHECK(offered == QStringList({QStringLiteral("M6"), QStringLiteral("M8"), QStringLiteral("M10")}));
  startRivetNut(state, model);
  followSizeAgain(state, model);
  CHECK(state.choice(QStringLiteral("type")) == QStringLiteral("simple"));
  CHECK(state.choice(kScrewFamily) == kMetric);
  CHECK(state.choice(kScrewSize) == QStringLiteral("M6"));
  CHECK(logged.contains(QStringLiteral("Hole rivet nut size M6")));
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("9 mm"));
  CHECK(same(state.value(QStringLiteral("diameter")), 9.0));
  CHECK(state.text(QStringLiteral("depth")) == QStringLiteral("10 mm"));
  CHECK(logged.contains(QStringLiteral("Hole sizes for rivet nut M6: diameter 9 mm")));
  // M10: 13 mm; a typed Diameter is kept at M8 and marked, Reset to size
  // takes M8's 11 mm.
  state.setChoice(kScrewSize, QStringLiteral("M10"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("13 mm"));
  type(state, "diameter", "13.1 mm", 13.1, model);
  state.setChoice(kScrewSize, QStringLiteral("M8"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("13.1 mm"));
  CHECK(sizeMark(state, QStringLiteral("diameter")).action == QStringLiteral("Reset to size"));
  resetToSize(QStringLiteral("diameter"), state, model);
  CHECK(state.text(QStringLiteral("diameter")) == QStringLiteral("11 mm"));
  // A size already with a rivet nut stays when Rivet Nut is chosen again.
  startRivetNut(state, model);
  CHECK(state.choice(kScrewSize) == QStringLiteral("M8"));
  // A size without one (a hole saved with M3): no standard value, marked.
  state.setChoice(kScrewSize, QStringLiteral("M3"));
  fillSized(state, model);
  CHECK(state.text(QStringLiteral("diameter")).isEmpty());
  CHECK(!sizeMark(state, QStringLiteral("diameter")).isEmpty());
  // A saved rivet nut hole of M8 at 11 mm opens with its own value, not
  // counted as typed; one at 11.1 mm keeps it.
  CommandState saved = newHole(kRivetNut, QStringLiteral("simple"));
  loadScrewSize(QStringLiteral("M8"), saved, model);
  QJsonObject feature{{QStringLiteral("diameter"), 11.0},
                      {QStringLiteral("rivet_nut"), QJsonObject{{QStringLiteral("size"), QStringLiteral("M8")}}}};
  markLoaded(feature, saved, model);
  CHECK(sizeMark(saved, QStringLiteral("diameter")).isEmpty());
  feature.insert(QStringLiteral("diameter"), 11.1);
  markLoaded(feature, saved, model);
  CHECK(!sizeMark(saved, QStringLiteral("diameter")).isEmpty());
  CHECK(savedScrewSize(saved) == QStringLiteral("M8"));
}

} // namespace

int holeSizesTests() {
  failures = 0;
  logged.clear();
  const QtMessageHandler previous = qInstallMessageHandler(keepLog);
  const SizeModel model;
  tappedTests(model);
  clearanceTests(model);
  depthTests(model);
  plainDefaultTests();
  inchTests(model);
  pitchWrittenTests(model);
  insertTests(model);
  rivetNutTests(model);
  qInstallMessageHandler(previous);
  if (failures == 0) {
    std::printf("hole sizes tests passed\n");
  }
  return failures;
}
MITCAD_UNIT_TEST(holeSizesTests);
