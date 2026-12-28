// SPDX-License-Identifier: MIT
// Turning in the application (mitcad#1869, docs/cam.md "Turning",
// app/COMMANDS.md "The CNC group"): the turning operations' panels of the
// CNC group on a lathe setup (a setup whose machine is a lathe): Turn
// Facing, Turn Roughing, Turn Finishing, Grooving, Parting Off and
// Threading. Each is an application panel like the milling operations'
// (cam/MainWindowCam.cpp): OK runs the model's cam_operation_add (or
// cam_operation_edit when a Browser row opened it), one undo step; values
// with units go to the model as typed. Generate, Simulate and Post
// Process… work on lathe setups as they do on mills.
//
// Messages a person sees say what is wrong in words; the log lines carry
// the names and numbers UI tests read.
#include "../MainWindow.hpp"
#include "../framework/Json.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <exception>
#include <limits>
#include <memory>
#include <optional>
#include <vector>
#include <initializer_list>
#include <tuple>
#include <utility>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QTimer>
#include <QtLogging>
#include <QtMath>

#include "../commands/CommandSupport.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/PanelDefaults.hpp"
#include "../mcp/LogNames.hpp"
#include "CamThreadMillPanel.hpp"
#include "CamToolpaths.hpp"
#include "CamUnitTexts.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kMainWindowCamTurningChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Bore"),
    QT_TRANSLATE_NOOP("Choice", "Outside"),
    QT_TRANSLATE_NOOP("Choice", "Don't plunge"),
    QT_TRANSLATE_NOOP("Choice", "Tool geometry"),
    QT_TRANSLATE_NOOP("Choice", "Free"),
    QT_TRANSLATE_NOOP("Choice", "Clockwise"),
    QT_TRANSLATE_NOOP("Choice", "Counterclockwise"),
    QT_TRANSLATE_NOOP("Choice", "Flood"),
    QT_TRANSLATE_NOOP("Choice", "Off"),
    // The contour's source and the points profile (mitcad#2766,
    // mitcad#2767).
    QT_TRANSLATE_NOOP("Choice", "From model"),
    QT_TRANSLATE_NOOP("Choice", "New profile"),
    // Threading's Standard typed in (mitcad#2782).
    QT_TRANSLATE_NOOP("Choice", "None"),
    // Turn Drill's Depth to.
    QT_TRANSLATE_NOOP("Choice", "Full Diameter"),
    QT_TRANSLATE_NOOP("Choice", "Tip"),
};

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

// The turning operations by the model's `type`, with their icons.
struct TurningKind {
  const char* type;
  const char* icon;
};

constexpr TurningKind kTurningKinds[] = {
    {"turn_face", "cnc-turn-face"},     {"turn_rough", "cnc-turn-rough"}, {"turn_finish", "cnc-turn-finish"},
    {"turn_groove", "cnc-turn-groove"}, {"turn_part_off", "cnc-turn-part"}, {"turn_thread", "cnc-turn-thread"},
    {"turn_drill", "cnc-turn-drill"},
};

QString turningName(const QString& type) {
  if (type == QStringLiteral("turn_face")) return MainWindow::tr("Turn Facing");
  if (type == QStringLiteral("turn_rough")) return MainWindow::tr("Turn Roughing");
  if (type == QStringLiteral("turn_finish")) return MainWindow::tr("Turn Finishing");
  if (type == QStringLiteral("turn_groove")) return MainWindow::tr("Grooving");
  if (type == QStringLiteral("turn_part_off")) return MainWindow::tr("Parting Off");
  if (type == QStringLiteral("turn_drill")) return MainWindow::tr("Turn Drill");
  return MainWindow::tr("Threading");
}

QString turningTooltip(const QString& type) {
  if (type == QStringLiteral("turn_face")) return MainWindow::tr("Adds facing of the part's front on a lathe");
  if (type == QStringLiteral("turn_rough"))
    return MainWindow::tr("Adds roughing of the outside or the bore on a lathe, in passes along the axis");
  if (type == QStringLiteral("turn_finish"))
    return MainWindow::tr("Adds a finishing pass along the outside or the bore on a lathe");
  if (type == QStringLiteral("turn_groove")) return MainWindow::tr("Adds a groove cut with plunges on a lathe");
  if (type == QStringLiteral("turn_part_off")) return MainWindow::tr("Adds parting the part off at its back on a lathe");
  if (type == QStringLiteral("turn_drill"))
    return MainWindow::tr("Adds a hole drilled on center on a lathe, the part turning");
  return MainWindow::tr("Adds a thread cut in passes on a lathe");
}

bool hasSide(const QString& type) {
  return type == QStringLiteral("turn_rough") || type == QStringLiteral("turn_finish") ||
         type == QStringLiteral("turn_groove") || type == QStringLiteral("turn_thread");
}

bool picksFace(const QString& type) {
  return type == QStringLiteral("turn_groove") || type == QStringLiteral("turn_thread");
}

int idOf(const QJsonObject& object) { return object.value(QStringLiteral("id")).toInt(); }

QJsonObject camData(const CommandState& state) { return state.object(QStringLiteral("cam")); }

QJsonObject setupOf(const QJsonObject& data, int id) {
  for (const QJsonValue& value : data.value(QStringLiteral("setups")).toArray()) {
    if (idOf(value.toObject()) == id) {
      return value.toObject();
    }
  }
  return {};
}

QJsonObject machineOf(const QJsonObject& data, const QString& id) {
  for (const QJsonValue& value : data.value(QStringLiteral("machines")).toArray()) {
    if (str(value.toObject(), "id") == id) {
      return value.toObject();
    }
  }
  return {};
}

bool isLathe(const QJsonObject& data, int setup) {
  return machineOf(data, str(setupOf(data, setup), "machine"))
      .value(QStringLiteral("machine"))
      .toObject()
      .contains(QStringLiteral("lathe"));
}

// Whether a turning panel's setup hands the part over to its lathe's
// sub-spindle (mitcad#2319): its turning may turn the part's back there.
bool handsOver(const CommandState& state) {
  const QJsonObject data = camData(state);
  const QJsonObject setup = setupOf(data, state.choice(QStringLiteral("setup")).toInt());
  const bool sub = machineOf(data, str(setup, "machine"))
                       .value(QStringLiteral("machine"))
                       .toObject()
                       .value(QStringLiteral("lathe"))
                       .toObject()
                       .value(QStringLiteral("axes"))
                       .toObject()
                       .value(QStringLiteral("sub_spindle"))
                       .toBool();
  return sub && setup.value(QStringLiteral("lathe")).toObject().contains(QStringLiteral("hand_over"));
}

QJsonArray toolsOf(const QJsonObject& data, int setup) {
  return machineOf(data, str(setupOf(data, setup), "machine"))
      .value(QStringLiteral("tools"))
      .toObject()
      .value(QStringLiteral("tools"))
      .toArray();
}

// The lathe setups.
Choices latheSetups(const QJsonObject& data) {
  Choices choices;
  for (const QJsonValue& value : data.value(QStringLiteral("setups")).toArray()) {
    const int id = idOf(value.toObject());
    if (isLathe(data, id)) {
      choices.append(qMakePair(QString::number(id), str(value.toObject(), "name")));
    }
  }
  return choices;
}

Choices latheTools(const QJsonObject& data, int setup) {
  Choices choices;
  for (const QJsonValue& value : toolsOf(data, setup)) {
    const QJsonObject tool = value.toObject();
    const int number = tool.value(QStringLiteral("number")).toInt();
    choices.append(qMakePair(QString::number(number), QStringLiteral("%1: %2").arg(number).arg(str(tool, "name"))));
  }
  return choices;
}

// Whether a Turn Drill's panel is on Tapping.
bool tapsOnCenter(const CommandState& state) {
  return state.choice(QStringLiteral("center_cycle")) == QStringLiteral("tapping");
}

// The tool a turning operation starts with: the kind it needs, on the
// side it cuts; `taps`: a Turn Drill's tap.
QString defaultLatheTool(const QJsonObject& data, int setup, const QString& type, const QString& side,
                         bool taps = false) {
  const bool inside = side == QStringLiteral("inside");
  QString want = QStringLiteral("turning");
  if (type == QStringLiteral("turn_groove")) {
    want = QStringLiteral("grooving");
  } else if (type == QStringLiteral("turn_part_off")) {
    want = QStringLiteral("parting");
  } else if (type == QStringLiteral("turn_thread")) {
    want = QStringLiteral("threading");
  } else if (type == QStringLiteral("turn_drill")) {
    want = taps ? QStringLiteral("tap") : QStringLiteral("drill");
  } else if (inside) {
    want = QStringLiteral("boring");
  }
  const QJsonArray tools = toolsOf(data, setup);
  for (const QJsonValue& value : tools) {
    const QJsonObject shape = value.toObject().value(QStringLiteral("shape")).toObject();
    if (str(shape, "kind") == want && shape.value(QStringLiteral("inside")).toBool() == (inside && want != QStringLiteral("boring"))) {
      return QString::number(value.toObject().value(QStringLiteral("number")).toInt());
    }
  }
  for (const QJsonValue& value : tools) {
    if (str(value.toObject().value(QStringLiteral("shape")).toObject(), "kind") == want) {
      return QString::number(value.toObject().value(QStringLiteral("number")).toInt());
    }
  }
  return tools.isEmpty() ? QString()
                         : QString::number(tools.first().toObject().value(QStringLiteral("number")).toInt());
}

// A lathe setup's points profiles (its `lathe.profiles`).
QJsonArray profilesOf(const QJsonObject& data, int setup) {
  return setupOf(data, setup).value(QStringLiteral("lathe")).toObject().value(QStringLiteral("profiles")).toArray();
}

// Where a roughing or finishing takes its contour: the model, or one of
// the setup's points profiles (by id).
Choices geometryChoices(const QJsonObject& data, int setup) {
  // In the interface language: the panel shows this list as it is
  // (mitcad#3938).
  Choices choices{{QStringLiteral("model"), QCoreApplication::translate("Choice", "From model")}};
  for (const QJsonValue& value : profilesOf(data, setup)) {
    const QJsonObject profile = value.toObject();
    choices.append(qMakePair(QString::number(idOf(profile)),
                             MainWindow::tr("Points: %1").arg(str(profile, "name"))));
  }
  return choices;
}

// A lathe setup the panels start with: the current one when it is on a
// lathe, else the first on a lathe.
int latheSetup(const QJsonObject& data, int current) {
  if (isLathe(data, current)) {
    return current;
  }
  const Choices setups = latheSetups(data);
  return setups.isEmpty() ? 0 : setups.first().first.toInt();
}

// A value input as the model takes it (see MainWindowCam.cpp's camValue).
QJsonValue turningValue(const CommandState& state, const QString& id, ValueKind kind, const QString& label, QString* why) {
  if (state.text(id).trimmed().isEmpty()) {
    return QJsonValue(QJsonValue::Null);
  }
  const double value = state.value(id);
  if (!std::isfinite(value)) {
    *why = MainWindow::tr("%1: check the value.").arg(label);
    return QJsonValue(QJsonValue::Null);
  }
  if (kind == ValueKind::Unitless) {
    return value;
  }
  return state.expression(id);
}

void loadTurningValue(CommandState& state, const QString& id, const QJsonValue& value, ValueKind kind,
                      const CommandContext& context) {
  if (value.isString()) {
    state.setText(id, value.toString());
  } else if (value.isDouble()) {
    state.setText(id, kind == ValueKind::Length ? cmd::lengthText(value.toDouble(), context)
                                                : cam::shortNumber(value.toDouble()));
  }
}

// A length in a field, in millimetres, when the field has one.
std::optional<double> typedLength(const CommandState& state, const QString& id) {
  const double mm = state.value(id);
  if (state.text(id).trimmed().isEmpty() || !std::isfinite(mm)) {
    return std::nullopt;
  }
  return mm;
}

// The fields of cam_operation_add's `operation` (and cam_operation_edit's
// changes) of a turning `type` from its panel; empty with `why` when not
// complete. `unit`, the design's length unit, says what Surface Speed is
// typed in (mitcad#6478).
QJsonObject turningFields(const CommandState& state, const QString& type, const QString& unit, QString* why,
                          QString* input) {
  const bool edit = !state.object(QStringLiteral("edited")).isEmpty();
  QJsonObject op;
  const QString name = state.text(QStringLiteral("name")).trimmed();
  if (!name.isEmpty()) {
    op.insert(QStringLiteral("name"), name);
  }
  const auto value = [&](const char* id, ValueKind kind, const QString& label) {
    QString problem;
    const QJsonValue v = turningValue(state, QString::fromLatin1(id), kind, label, &problem);
    if (!problem.isEmpty() && why->isEmpty()) {
      *why = problem;
      *input = QString::fromLatin1(id);
    }
    return v;
  };
  QJsonObject kind{{QStringLiteral("type"), type}};
  if (hasSide(type)) {
    kind.insert(QStringLiteral("side"), state.choice(QStringLiteral("side")));
  }
  // How a finish (mitcad#2503) or a roughing (mitcad#2549) goes into
  // undercuts; left out: not at all.
  if (type == QStringLiteral("turn_finish") || type == QStringLiteral("turn_rough")) {
    const QString plunge = state.choice(QStringLiteral("plunge"));
    if (!plunge.isEmpty() && plunge != QStringLiteral("none")) {
      kind.insert(QStringLiteral("plunge"), plunge);
    }
  }
  const auto kindValue = [&](const char* id, const QString& label) {
    const QJsonValue v = value(id, ValueKind::Length, label);
    if (!v.isNull()) {
      kind.insert(QLatin1String(id), v);
    }
  };
  if (type == QStringLiteral("turn_groove")) {
    kindValue("z_from", MainWindow::tr("Z From"));
    kindValue("z_to", MainWindow::tr("Z To"));
  } else if (type == QStringLiteral("turn_part_off")) {
    kindValue("z", MainWindow::tr("Parting Z"));
  } else if (type == QStringLiteral("turn_drill") && tapsOnCenter(state)) {
    kind.insert(QStringLiteral("cycle"), QStringLiteral("tapping"));
    kindValue("depth", MainWindow::tr("Depth"));
  } else if (type == QStringLiteral("turn_drill")) {
    kindValue("depth", MainWindow::tr("Depth"));
    if (state.choice(QStringLiteral("depth_to")) == QStringLiteral("tip")) {
      kind.insert(QStringLiteral("tip"), true);
    }
    const QString cycle = state.choice(QStringLiteral("peck_cycle"));
    if (!cycle.isEmpty() && cycle != QStringLiteral("auto")) {
      kind.insert(QStringLiteral("peck"), cycle);
    }
  } else if (type == QStringLiteral("turn_thread")) {
    const QJsonValue pitch = value("pitch", ValueKind::Length, MainWindow::tr("Pitch"));
    if (pitch.isNull() && why->isEmpty()) {
      *why = MainWindow::tr("Give the thread's pitch.");
      *input = QStringLiteral("pitch");
    }
    kind.insert(QStringLiteral("pitch"), pitch);
    kindValue("diameter", MainWindow::tr("X1 Start Diameter"));
    kindValue("diameter_end", MainWindow::tr("X2 End Diameter"));
    kindValue("z_start", MainWindow::tr("Z Start"));
    kindValue("z_end", MainWindow::tr("Z End"));
    kindValue("depth", MainWindow::tr("Thread Depth"));
    // The insert's tip radius for this operation (mitcad#3641); left out,
    // the tool's.
    const std::optional<double> tip = typedLength(state, QStringLiteral("tip_radius"));
    if (tip && *tip < 0.0 && why->isEmpty()) {
      *why = MainWindow::tr("The Insert Tip Radius must be zero or more.");
      *input = QStringLiteral("tip_radius");
    }
    kindValue("tip_radius", MainWindow::tr("Insert Tip Radius"));
    // The standard thread it was filled from: its form sets the depth.
    const QString standard = state.choice(QStringLiteral("thread_standard"));
    const QString designation = state.choice(QStringLiteral("thread_size"));
    if (!standard.isEmpty() && standard != QStringLiteral("none") && !designation.isEmpty()) {
      kind.insert(QStringLiteral("thread"), QJsonObject{{QStringLiteral("standard"), standard},
                                                        {QStringLiteral("designation"), designation}});
    }
  }
  op.insert(QStringLiteral("kind"), kind);
  const QString tool = state.choice(QStringLiteral("tool"));
  if (tool.isEmpty()) {
    *why = MainWindow::tr("The lathe has no tools yet: add them with Machines and Tools….");
    *input = QStringLiteral("tool");
    return {};
  }
  op.insert(QStringLiteral("tool"), tool.toInt());
  // A groove's bottom face or a thread's face, each in its occurrence.
  QJsonArray inputs;
  if (picksFace(type)) {
    for (const SelectionItem& item : state.items(QStringLiteral("face"))) {
      QJsonObject face{{QStringLiteral("kind"), QStringLiteral("face")},
                       {QStringLiteral("body"), item.owner},
                       {QStringLiteral("face"), item.name}};
      if (!item.occurrence.isEmpty()) {
        face.insert(QStringLiteral("occurrence"), item.occurrence);
      }
      inputs.append(face);
    }
  }
  if (!inputs.isEmpty() || edit) {
    op.insert(QStringLiteral("inputs"), inputs);
  }
  QJsonObject heights;
  for (const auto& [id, label] : {std::pair<const char*, QString>{"clearance", MainWindow::tr("Clearance")},
                                  std::pair<const char*, QString>{"retract", MainWindow::tr("Retract")}}) {
    const QJsonValue v = value(id, ValueKind::Length, label);
    if (!v.isNull()) {
      heights.insert(QLatin1String(id), v);
    }
  }
  if (!heights.isEmpty() || edit) {
    op.insert(QStringLiteral("heights"), heights);
  }
  QJsonObject cutting;
  const QJsonValue rpm = value("spindle_rpm", ValueKind::Unitless, MainWindow::tr("Spindle Speed (rpm)"));
  if (!rpm.isNull()) {
    cutting.insert(QStringLiteral("spindle_rpm"), rpm);
  }
  if (!cutting.isEmpty() || edit) {
    op.insert(QStringLiteral("cutting"), cutting);
  }
  QJsonObject turning;
  // What a tapping's panel hides stays behind: a value typed for a drill.
  const bool taps = type == QStringLiteral("turn_drill") && tapsOnCenter(state);
  for (const auto& [id, kindOf, label] :
       {std::tuple<const char*, ValueKind, QString>{"surface_speed", ValueKind::Unitless,
                                                    cam::surfaceSpeedLabel(unit)},
        std::tuple<const char*, ValueKind, QString>{"max_rpm", ValueKind::Unitless, MainWindow::tr("Spindle Limit (rpm)")},
        std::tuple<const char*, ValueKind, QString>{"feed_per_rev", ValueKind::Length,
                                                    MainWindow::tr("Feed per Revolution")},
        std::tuple<const char*, ValueKind, QString>{"depth_of_cut", ValueKind::Length, MainWindow::tr("Depth of Cut")},
        std::tuple<const char*, ValueKind, QString>{"peck", ValueKind::Length, MainWindow::tr("Peck")},
        std::tuple<const char*, ValueKind, QString>{"stock_to_leave_z", ValueKind::Length,
                                                    MainWindow::tr("Stock to Leave along Z")},
        // A Turn Roughing's or Turn Finishing's limits along Z (mitcad#2629),
        // named by their side of the work's Z as the panel names them
        // (mitcad#2945, GitHub mitcad/Mitcad#948): Z+ towards the face, Z-
        // towards the chuck.
        std::tuple<const char*, ValueKind, QString>{"limit_from", ValueKind::Length, MainWindow::tr("Limit Z+")},
        std::tuple<const char*, ValueKind, QString>{"limit_to", ValueKind::Length, MainWindow::tr("Limit Z-")},
        // A diameter for roughing, finishing and facing (GitHub mitcad/Mitcad#834).
        std::tuple<const char*, ValueKind, QString>{"limit_x", ValueKind::Length, MainWindow::tr("Limit X")}}) {
    if (taps) {
      break;
    }
    QJsonValue v = value(id, kindOf, label);
    if (v.isDouble() && QLatin1String(id) == QLatin1String("surface_speed")) {
      v = cam::surfaceSpeedOfField(v.toDouble(), unit);
    }
    if (!v.isNull()) {
      turning.insert(QLatin1String(id), v);
    }
  }
  if (state.checked(QStringLiteral("constant_rpm"))) {
    turning.insert(QStringLiteral("constant_rpm"), true);
  }
  // A points profile in place of the model.
  const QString geometry = state.choice(QStringLiteral("geometry"));
  if ((type == QStringLiteral("turn_finish") || type == QStringLiteral("turn_rough")) && !geometry.isEmpty() &&
      geometry != QStringLiteral("model")) {
    turning.insert(QStringLiteral("profile"), geometry.toInt());
  }
  if (!turning.isEmpty()) {
    op.insert(QStringLiteral("turning"), turning);
  } else if (edit) {
    op.insert(QStringLiteral("turning"), QJsonValue(QJsonValue::Null));
  }
  const QJsonValue leave = value("stock_to_leave", ValueKind::Length, MainWindow::tr("Stock to Leave"));
  if (!leave.isNull() || edit) {
    op.insert(QStringLiteral("stock_to_leave"), leave);
  }
  // The part's back on the sub-spindle (mitcad#2319).
  const bool sub = handsOver(state) && state.checked(QStringLiteral("sub_spindle"));
  if (sub || edit) {
    op.insert(QStringLiteral("sub_spindle"), sub);
  }
  op.insert(QStringLiteral("spindle"), state.choice(QStringLiteral("spindle")));
  op.insert(QStringLiteral("coolant"), state.choice(QStringLiteral("coolant")));
  if (!why->isEmpty()) {
    return {};
  }
  return op;
}

// Turn Threading from the thread table and the picked face (mitcad#2782,
// GitHub mitcad/Mitcad#852): the model's thread table (`thread_sizes`) as
// the Standard and Size choices. A size fills Pitch and X1 from
// `cam_thread_standard` and keeps Z Start and Z End; a face picked fills Z
// Start, Z End and X1 from `cam_turn_face` and keeps the size and the
// pitch; every value stays editable and is sent as shown. X2 and the depth
// left empty are worked out as the generation works them out (a taper pipe
// thread's 1:16 from the X1 and the Z span in use, the form's depth), shown
// in their placeholders.
const QJsonObject& threadSizes(const CommandContext& context) {
  static QJsonObject sizes;
  if (sizes.isEmpty()) {
    try {
      sizes = context.queryObject({{QStringLiteral("query"), QStringLiteral("thread_sizes")}});
    } catch (const std::exception&) {
    }
  }
  return sizes;
}

// A standard of internal threads only (Rp, mitcad#6297) is offered inside,
// or while it is the `chosen` one.
Choices threadStandards(const QJsonObject& sizes, bool inside, const QString& chosen) {
  Choices choices{qMakePair(QStringLiteral("none"), QCoreApplication::translate("Choice", "None"))};
  for (const QJsonValue& value : sizes.value(QStringLiteral("standards")).toArray()) {
    const QJsonObject standard = value.toObject();
    if (str(standard, "standard") == QStringLiteral("custom")) {
      continue;
    }
    if (standard.value(QStringLiteral("internal_only")).toBool() && !inside && str(standard, "standard") != chosen) {
      continue;
    }
    choices.append(qMakePair(str(standard, "standard"), str(standard, "title")));
  }
  return choices;
}

// A standard's sizes (`thread_sizes`).
QJsonArray threadSizesOf(const QJsonObject& sizes, const QString& id) {
  for (const QJsonValue& value : sizes.value(QStringLiteral("standards")).toArray()) {
    const QJsonObject standard = value.toObject();
    if (str(standard, "standard") == id) {
      return standard.value(QStringLiteral("sizes")).toArray();
    }
  }
  return {};
}

// A size's designations on a side (mitcad#6312): those of the side where the
// designation names it (ISO 7-1's taper pipe threads, `R 1/2` outside and
// `Rc 1/2` in a bore), else all of them.
QJsonArray designationsOnSide(const QJsonObject& size, bool inside) {
  const QString side = inside ? QStringLiteral("designations_internal") : QStringLiteral("designations_external");
  return size.value(size.contains(side) ? side : QStringLiteral("designations")).toArray();
}

// The designations of a standard on a side, and `saved`, an edited
// operation's own, whichever side it names.
Choices threadDesignations(const QJsonObject& sizes, const QString& id, bool inside, const QString& saved = QString()) {
  Choices choices;
  for (const QJsonValue& value : threadSizesOf(sizes, id)) {
    const QJsonObject size = value.toObject();
    const QJsonArray offered = designationsOnSide(size, inside);
    for (const QJsonValue& designation : size.value(QStringLiteral("designations")).toArray()) {
      if (offered.contains(designation) || designation.toString() == saved) {
        choices.append(qMakePair(designation.toString(), designation.toString()));
      }
    }
  }
  return choices;
}

// The same size's designation on a side: `R 1/2` in a bore is `Rc 1/2`; one
// that goes on the side, or is not in the table, stays.
QString designationOnSide(const QJsonObject& sizes, const QString& id, const QString& designation, bool inside) {
  for (const QJsonValue& value : threadSizesOf(sizes, id)) {
    const QJsonObject size = value.toObject();
    if (!size.value(QStringLiteral("designations")).toArray().contains(designation)) {
      continue;
    }
    const QJsonArray offered = designationsOnSide(size, inside);
    return offered.isEmpty() || offered.contains(designation) ? designation : offered.first().toString();
  }
  return designation;
}

// The chosen threading tool's shape (its angle, a partial-profile insert's
// tip radius); empty when the turret has no such tool.
QJsonObject threadToolShape(const CommandState& state) {
  const QString number = state.choice(QStringLiteral("tool"));
  for (const QJsonValue& value : toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt())) {
    const QJsonObject tool = value.toObject();
    if (QString::number(tool.value(QStringLiteral("number")).toInt()) == number) {
      return tool.value(QStringLiteral("shape")).toObject();
    }
  }
  return {};
}

// Whether a turning panel's tool is a spot drill or a countersink: its
// Depth is its tip's to begin with, not the full diameter's.
bool spotsWithTip(const CommandState& state) {
  const QString kind = str(threadToolShape(state), "kind");
  return kind == QStringLiteral("spot_drill") || kind == QStringLiteral("countersink");
}

// Under a tapping's Tool: the tap's pitch and hand, which set the feed and
// the way the spindle turns.
QString tapWords(const CommandState& state, const CommandContext& context) {
  const QJsonObject shape = threadToolShape(state);
  if (str(shape, "kind") != QStringLiteral("tap")) {
    return {};
  }
  const QString pitch = cmd::lengthText(shape.value(QStringLiteral("pitch")).toDouble(), context);
  return shape.value(QStringLiteral("left_hand")).toBool() ? MainWindow::tr("Pitch %1, left hand.").arg(pitch)
                                                           : MainWindow::tr("Pitch %1, right hand.").arg(pitch);
}

// How far the point of a turning panel's drill stands out in front of its
// full diameter, as the engine has it (turning/drill.rs, point_length).
double drillPoint(const CommandState& state) {
  const QString number = state.choice(QStringLiteral("tool"));
  for (const QJsonValue& value : toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt())) {
    const QJsonObject tool = value.toObject();
    if (QString::number(tool.value(QStringLiteral("number")).toInt()) != number) {
      continue;
    }
    const QJsonObject shape = tool.value(QStringLiteral("shape")).toObject();
    const double angle = shape.value(QStringLiteral("point_angle")).toDouble(shape.value(QStringLiteral("angle")).toDouble());
    const double across =
        tool.value(QStringLiteral("diameter")).toDouble() - shape.value(QStringLiteral("tip_diameter")).toDouble();
    return angle > 0.0 && angle < 180.0 && across > 0.0 ? 0.5 * across / std::tan(qDegreesToRadians(0.5 * angle)) : 0.0;
  }
  return 0.0;
}

// Under a Turn Drill's Depth: how deep the other end of the drill's point
// gets, the tip or the full diameter. Empty without a depth or a point.
QString otherDepth(const CommandState& state, const CommandContext& context) {
  const std::optional<double> depth = typedLength(state, QStringLiteral("depth"));
  const double point = drillPoint(state);
  if (!depth || *depth <= 0.0 || point <= 0.0) {
    return {};
  }
  if (state.choice(QStringLiteral("depth_to")) != QStringLiteral("tip")) {
    return MainWindow::tr("The tip goes to %1.").arg(cmd::lengthText(*depth + point, context));
  }
  return *depth > point ? MainWindow::tr("The full diameter goes to %1.").arg(cmd::lengthText(*depth - point, context))
                        : MainWindow::tr("Only the point goes in: the hole is narrower than the tool.");
}

bool threadInside(const CommandState& state) { return state.choice(QStringLiteral("side")) == QStringLiteral("inside"); }

bool standardChosen(const CommandState& state) {
  const QString standard = state.choice(QStringLiteral("thread_standard"));
  return !standard.isEmpty() && standard != QStringLiteral("none") &&
         !state.choice(QStringLiteral("thread_size")).isEmpty();
}

// Whether the depth left empty without a standard is worked out for a
// partial-profile insert's tip (mitcad#3641, the operation's
// `tip_corrected`): a new operation's is; one made before keeps the depth
// from the pitch alone until a tip radius is typed, so that its program
// does not change.
bool tipCorrected(const CommandState& state) {
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  return edited.isEmpty() ||
         edited.value(QStringLiteral("kind")).toObject().value(QStringLiteral("tip_corrected")).toBool();
}

// The insert's tip radius the depth is worked out for, as the generation
// takes it (the model's `effective_tip`): the one typed in the panel
// (Insert Tip Radius), else the chosen tool's with a standard or on an
// operation that takes up the correction; none for a full-profile insert.
std::optional<double> threadTip(const CommandState& state) {
  if (const std::optional<double> typed = typedLength(state, QStringLiteral("tip_radius"))) {
    return typed;
  }
  const QJsonValue tip = threadToolShape(state).value(QStringLiteral("tip_radius"));
  if (!tip.isDouble() || (!standardChosen(state) && !tipCorrected(state))) {
    return std::nullopt;
  }
  return tip.toDouble();
}

// The chosen standard thread's numbers (`cam_thread_standard`): X1 and the
// pitch as the table has them, its taper, its depth at the pitch in the
// panel for the tool chosen; empty when none is chosen or it is refused.
// With `pitchOnly` and no standard chosen, the depths at the pitch in the
// panel alone (`cam_thread_standard` without a designation, mitcad#3641);
// empty while the pitch is.
QJsonObject standardThread(const CommandState& state, const CommandContext& context, bool pitchOnly = false) {
  const bool chosen = standardChosen(state);
  if (!chosen && !pitchOnly) {
    return {};
  }
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_thread_standard")},
                    {QStringLiteral("inside"), threadInside(state)}};
  if (chosen) {
    asked.insert(QStringLiteral("standard"), state.choice(QStringLiteral("thread_standard")));
    asked.insert(QStringLiteral("designation"), state.choice(QStringLiteral("thread_size")));
  }
  if (const std::optional<double> pitch = typedLength(state, QStringLiteral("pitch")); pitch && *pitch > 0.0) {
    asked.insert(QStringLiteral("pitch"), *pitch);
  } else if (!chosen) {
    return {};
  }
  const QJsonObject shape = threadToolShape(state);
  if (str(shape, "kind") == QStringLiteral("threading")) {
    asked.insert(QStringLiteral("tool_angle"), shape.value(QStringLiteral("angle")).toDouble(60.0));
  }
  if (const std::optional<double> tip = threadTip(state)) {
    asked.insert(QStringLiteral("tip_radius"), *tip);
  }
  try {
    return context.queryObject(asked);
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("CAM thread not in the library: %1")
                             .arg(logname::text(QString::fromUtf8(e.what())));
    return {};
  }
}

// X2 left empty, as the generation works it out: a taper pipe thread's
// 1:16 from the X1 in the panel over its Z span (narrowing into a bore),
// else X1.
QString autoEndDiameter(const CommandState& state, const CommandContext& context) {
  const QJsonObject thread = standardThread(state, context);
  const double taper = thread.value(QStringLiteral("taper")).toDouble(0.0);
  if (taper <= 0.0) {
    return MainWindow::tr("As X1");
  }
  const std::optional<double> x1 = typedLength(state, QStringLiteral("diameter"));
  const std::optional<double> a = typedLength(state, QStringLiteral("z_start"));
  const std::optional<double> b = typedLength(state, QStringLiteral("z_end"));
  if (!x1 || !a || !b) {
    return MainWindow::tr("1:16 from X1");
  }
  const double change = std::abs(*a - *b) * taper;
  return cmd::lengthText(threadInside(state) ? *x1 - change : *x1 + change, context);
}

// The depth left empty, as the generation works it out: the standard's, or
// without one the pitch's, for the insert's tip radius.
QString autoThreadDepth(const CommandState& state, const CommandContext& context) {
  const QJsonObject thread = standardThread(state, context, true);
  if (thread.isEmpty()) {
    return MainWindow::tr("From the pitch");
  }
  if (!thread.contains(QStringLiteral("depth"))) {
    return MainWindow::tr("Not known for this insert");
  }
  return cmd::lengthText(thread.value(QStringLiteral("depth")).toDouble(), context);
}

// The insert's tip radius left empty (mitcad#3641): the chosen tool's with
// its number, so that a full-profile insert (no tip radius) is seen where
// the thread is made; on an operation made before, a tool's tip the depth
// without a standard does not take yet is said to be not applied.
QString autoTipRadius(const CommandState& state, const CommandContext& context) {
  const QJsonObject shape = threadToolShape(state);
  if (str(shape, "kind") != QStringLiteral("threading")) {
    return MainWindow::tr("The tool's");
  }
  const QString tool = QStringLiteral("T%1").arg(state.choice(QStringLiteral("tool")));
  const QJsonValue tip = shape.value(QStringLiteral("tip_radius"));
  if (!tip.isDouble()) {
    return MainWindow::tr("Full profile, %1").arg(tool);
  }
  const QString radius = cmd::lengthText(tip.toDouble(), context);
  if (!standardChosen(state) && !tipCorrected(state)) {
    return MainWindow::tr("%1 not applied, %2").arg(radius, tool);
  }
  return MainWindow::tr("%1, %2").arg(radius, tool);
}

// A length set in a field by the panel: its text, expression and value
// together, as if typed (the panel sends the expression); the value is
// the text's, to the four decimals it shows, so that what the panel works
// out from it is what the model works out from what is sent.
void setLength(CommandState& state, const QString& id, double mm, const CommandContext& context) {
  const QString text = cmd::lengthText(mm, context);
  const double unit = context.unitMillimetres();
  state.setText(id, text);
  state.setExpression(id, text);
  state.setValue(id, std::round(mm / unit * 1e4) / 1e4 * unit);
}

void clearValue(CommandState& state, const QString& id) {
  state.setText(id, QString());
  state.setExpression(id, QString());
  state.setValue(id, std::numeric_limits<double>::quiet_NaN());
}

// The Z the panel itself filled in from a taper pipe thread's standard
// length (`thread_filled`): a field still showing it counts as the
// panel's, worked out again for the next size; any other value counts as
// typed and is kept.
const QString kThreadFilled = QStringLiteral("thread_filled");

// What the panel filled itself (`thread_by_panel`, each field's text) and
// what the user typed or chose (`thread_typed`, each field's id), which a
// pick never overwrites (mitcad#7221).
const QString kThreadByPanel = QStringLiteral("thread_by_panel");
const QString kThreadTyped = QStringLiteral("thread_typed");

bool typedThread(const CommandState& state, const char* id) {
  return state.object(kThreadTyped).contains(QLatin1String(id));
}

void setTypedThread(CommandState& state, const char* id, bool typed) {
  QJsonObject all = state.object(kThreadTyped);
  if (typed) {
    all.insert(QLatin1String(id), true);
  } else {
    all.remove(QLatin1String(id));
  }
  state.setObject(kThreadTyped, all);
}

// The fields' texts as they are now: the panel's own.
void rememberByPanel(CommandState& state) {
  QJsonObject filled;
  for (const char* id : {"z_start", "z_end", "diameter", "pitch"}) {
    filled.insert(QLatin1String(id), state.text(QLatin1String(id)).trimmed());
  }
  state.setObject(kThreadByPanel, filled);
}

// A field left by Tab or Enter: typed when it no longer has the panel's text.
void threadFieldLeft(CommandState& state, const char* id) {
  const QString text = state.text(QLatin1String(id)).trimmed();
  if (text.isEmpty()) {
    setTypedThread(state, id, false);
  } else if (text != state.object(kThreadByPanel).value(QLatin1String(id)).toString()) {
    setTypedThread(state, id, true);
  }
}

// A Threading's thread where it is not the one the model has on its face
// (`cam_operation_auto`'s `thread_notice`, mitcad#7221), asked once for each
// state of the panel's fields.
struct ThreadDiffers {
  QByteArray asked;
  QJsonObject notice;
};

void logThreadValues(const CommandState& state, const QString& from) {
  const auto shown = [&state](const char* id) {
    const QString text = state.text(QString::fromLatin1(id)).trimmed();
    return text.isEmpty() ? QStringLiteral("auto") : text;
  };
  qInfo().noquote() << QStringLiteral("CAM thread from the %1: Z %2 to %3, X1 %4, X2 %5, pitch %6")
                           .arg(from, shown("z_start"), shown("z_end"), shown("diameter"), shown("diameter_end"),
                                shown("pitch"));
}

// A standard size chosen: Pitch and X1 from the table, Z Start and Z End
// kept (a face's or typed); with Z End empty a taper pipe thread's
// standard length from Z Start (0 when empty too). An X2 typed stays.
void fillStandardThread(CommandState& state, const CommandContext& context) {
  QJsonObject filled = state.object(kThreadFilled);
  const auto ours = [&](const char* id) {
    const QString text = state.text(QString::fromLatin1(id)).trimmed();
    return filled.contains(QLatin1String(id)) && text == filled.value(QLatin1String(id)).toString();
  };
  if (ours("z_end")) {
    // The last size's standard length: worked out again for this size.
    clearValue(state, QStringLiteral("z_end"));
    if (ours("z_start")) {
      clearValue(state, QStringLiteral("z_start"));
    }
  }
  filled = {};
  const QJsonObject thread = standardThread(state, context);
  if (thread.isEmpty()) {
    state.setObject(kThreadFilled, filled);
    return;
  }
  setLength(state, QStringLiteral("pitch"), thread.value(QStringLiteral("pitch")).toDouble(), context);
  setLength(state, QStringLiteral("diameter"), thread.value(QStringLiteral("diameter")).toDouble(), context);
  setTypedThread(state, "pitch", false);
  setTypedThread(state, "diameter", false);
  const QJsonValue length = thread.value(QStringLiteral("length"));
  if (length.isDouble() && state.text(QStringLiteral("z_end")).trimmed().isEmpty()) {
    const std::optional<double> typed = typedLength(state, QStringLiteral("z_start"));
    if (!typed) {
      setLength(state, QStringLiteral("z_start"), 0.0, context);
      filled.insert(QStringLiteral("z_start"), state.text(QStringLiteral("z_start")));
    }
    setLength(state, QStringLiteral("z_end"), typed.value_or(0.0) - length.toDouble(), context);
    filled.insert(QStringLiteral("z_end"), state.text(QStringLiteral("z_end")));
  }
  state.setObject(kThreadFilled, filled);
  rememberByPanel(state);
  logThreadValues(state, QStringLiteral("library ") + str(thread, "designation"));
}

// Whether the choices offer an option.
bool offers(const Choices& choices, const QString& id) {
  return std::any_of(choices.cbegin(), choices.cend(), [&id](const auto& choice) { return choice.first == id; });
}

// The standard, the size, the pitch and the hand of the model's thread
// (`cam_turn_face`'s `thread`, mitcad#7221) into the panel; what the user
// typed or chose stays. A thread of several starts is not one Threading cuts.
void fillModelThread(CommandState& state, const QJsonObject& thread, const CommandContext& context) {
  if (thread.value(QStringLiteral("starts")).toInt(1) > 1) {
    return;
  }
  const double pitch = thread.value(QStringLiteral("pitch")).toDouble();
  const std::optional<double> typed = typedLength(state, QStringLiteral("pitch"));
  // A size sets the pitch: not over another one that was typed.
  const bool otherPitch = typedThread(state, "pitch") && (!typed || std::abs(*typed - pitch) > 1e-4);
  if (!otherPitch && !typedThread(state, "thread_standard") && !typedThread(state, "thread_size")) {
    const QJsonObject table = state.object(QStringLiteral("threads"));
    const bool inside = threadInside(state);
    QString standard = str(thread, "standard");
    QString size = designationOnSide(table, standard, str(thread, "designation"), inside);
    // (A size of its own is in no table: its pitch and diameter tell it.)
    if (!offers(threadStandards(table, inside, QString()), standard) ||
        !offers(threadDesignations(table, standard, inside), size)) {
      standard = QStringLiteral("none");
      size.clear();
    }
    state.setChoice(QStringLiteral("thread_standard"), standard);
    state.setChoice(QStringLiteral("thread_size"), size);
    if (!typedThread(state, "pitch")) {
      setLength(state, QStringLiteral("pitch"), pitch, context);
    }
  }
  if (!typedThread(state, "spindle")) {
    // The tool runs towards the chuck: the spindle's way is the hand.
    state.setChoice(QStringLiteral("spindle"),
                    str(thread, "hand") == QStringLiteral("left") ? QStringLiteral("ccw") : QStringLiteral("cw"));
  }
}

// The face picked: Z Start, Z End and X1 from it (`cam_turn_face`, measured
// as the generation measures it), each still to change; the size and the
// pitch kept. A face the model has a thread on gives that thread too: its
// standard, size, pitch, hand and length, and with `picked` its side
// (mitcad#7221). What was typed stays. A size chosen after keeps the Z.
void fillThreadFromFace(CommandState& state, const CommandContext& context, bool picked) {
  const Selection items = state.items(QStringLiteral("face"));
  if (items.isEmpty()) {
    return;
  }
  // A field typed in and not left yet. (Repeat's values are the last
  // operation's, not typed here.)
  if (picked && (state.startsNewFeature() || !state.object(QStringLiteral("edited")).isEmpty())) {
    for (const char* id : {"z_start", "z_end", "diameter", "pitch"}) {
      threadFieldLeft(state, id);
    }
  }
  const SelectionItem& item = items.first();
  QJsonObject input{{QStringLiteral("kind"), QStringLiteral("face")},
                    {QStringLiteral("body"), item.owner},
                    {QStringLiteral("face"), item.name}};
  if (!item.occurrence.isEmpty()) {
    input.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  QJsonObject face;
  try {
    face = context.queryObject({{QStringLiteral("query"), QStringLiteral("cam_turn_face")},
                                {QStringLiteral("setup"), state.choice(QStringLiteral("setup")).toInt()},
                                {QStringLiteral("input"), input},
                                {QStringLiteral("inside"), threadInside(state)},
                                {QStringLiteral("sub_spindle"), handsOver(state) && state.checked(QStringLiteral("sub_spindle"))}});
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("CAM thread face not read: %1").arg(logname::text(QString::fromUtf8(e.what())));
    return;
  }
  QJsonObject thread = face.value(QStringLiteral("thread")).toObject();
  if (!thread.isEmpty() && thread.value(QStringLiteral("inside")).toBool() != threadInside(state)) {
    if (picked && !typedThread(state, "side")) {
      state.setChoice(QStringLiteral("side"), thread.value(QStringLiteral("inside")).toBool() ? QStringLiteral("inside")
                                                                                               : QStringLiteral("outside"));
      state.setChoice(QStringLiteral("tool"),
                      defaultLatheTool(camData(state), state.choice(QStringLiteral("setup")).toInt(),
                                       QStringLiteral("turn_thread"), state.choice(QStringLiteral("side"))));
    } else {
      thread = {};
    }
  }
  if (!thread.isEmpty()) {
    fillModelThread(state, thread, context);
  }
  const QJsonObject& measured = thread.isEmpty() ? face : thread;
  for (const char* id : {"z_start", "z_end", "diameter"}) {
    if (!typedThread(state, id)) {
      setLength(state, QLatin1String(id), measured.value(QLatin1String(id)).toDouble(), context);
    }
  }
  state.setObject(kThreadFilled, {});
  rememberByPanel(state);
  logThreadValues(state, thread.isEmpty() ? QStringLiteral("face") : QStringLiteral("model ") + str(thread, "words"));
}

// The button of a thread that is not the model's: the model's in its place,
// from the changes the model gives (`cam_operation_edit`'s).
void takeModelThread(CommandState& state, const QJsonObject& changes, const CommandContext& context) {
  const QJsonObject kind = changes.value(QStringLiteral("kind")).toObject();
  if (kind.isEmpty()) {
    return;
  }
  const QString side = str(kind, "side");
  if (side != state.choice(QStringLiteral("side"))) {
    state.setChoice(QStringLiteral("side"), side);
    state.setChoice(QStringLiteral("tool"),
                    defaultLatheTool(camData(state), state.choice(QStringLiteral("setup")).toInt(),
                                     QStringLiteral("turn_thread"), side));
  }
  const QJsonObject thread = kind.value(QStringLiteral("thread")).toObject();
  const QJsonObject table = state.object(QStringLiteral("threads"));
  state.setChoice(QStringLiteral("thread_standard"),
                  thread.isEmpty() ? QStringLiteral("none") : str(thread, "standard"));
  state.setChoice(QStringLiteral("thread_size"),
                  designationOnSide(table, str(thread, "standard"), str(thread, "designation"), threadInside(state)));
  setLength(state, QStringLiteral("pitch"), kind.value(QStringLiteral("pitch")).toDouble(), context);
  setLength(state, QStringLiteral("diameter"), kind.value(QStringLiteral("diameter")).toDouble(), context);
  clearValue(state, QStringLiteral("diameter_end"));
  clearValue(state, QStringLiteral("depth"));
  state.setChoice(QStringLiteral("spindle"), str(changes, "spindle"));
  state.setObject(kThreadTyped, {});
  rememberByPanel(state);
  logThreadValues(state, QStringLiteral("model's button"));
}

// A new Threading's made default Standard (right-click > Make Default) and
// its Size (mitcad#6324). The session sets an input's made default before
// `init` reads the thread table, when Standard and Size offer nothing to
// make a default of yet: they are taken here, and Pitch and X1 filled as
// when they are chosen by hand. The size is the made one, or the same one
// of the panel's Side (`R 1/2` made default is `Rc 1/2` in a bore), else
// the side's first.
void startMadeThread(CommandState& state, const CommandContext& context, const QString& command, const QString& name) {
  // Repeat starts from its last OK's settings instead.
  if (!state.startsNewFeature() || !panelDefaultsUsed()) {
    return;
  }
  const QJsonObject table = state.object(QStringLiteral("threads"));
  const bool inside = threadInside(state);
  const QString standard = madeDefault(command, QStringLiteral("thread_standard"));
  if (standard.isEmpty() || standard == QStringLiteral("none") ||
      !offers(threadStandards(table, inside, QString()), standard)) {
    return;
  }
  const Choices sizes = threadDesignations(table, standard, inside);
  QString size = designationOnSide(table, standard, madeDefault(command, QStringLiteral("thread_size")), inside);
  if (!offers(sizes, size)) {
    size = sizes.isEmpty() ? QString() : sizes.first().first;
  }
  state.setChoice(QStringLiteral("thread_standard"), standard);
  state.setChoice(QStringLiteral("thread_size"), size);
  qDebug().noquote() << QStringLiteral("Panel %1 thread_standard: made default %2, size %3").arg(name, standard, size);
  // A made default Z Start is a text only until the panel shows: a taper
  // pipe thread's length is filled from its value.
  if (const QString start = state.text(QStringLiteral("z_start")).trimmed(); !start.isEmpty()) {
    try {
      const QJsonObject answer = context.queryObject({{QStringLiteral("query"), QStringLiteral("evaluate")},
                                                      {QStringLiteral("expression"), start},
                                                      {QStringLiteral("kind"), QStringLiteral("length")}});
      state.setValue(QStringLiteral("z_start"), answer.value(QStringLiteral("value"))
                                                    .toDouble(std::numeric_limits<double>::quiet_NaN()));
    } catch (const std::exception&) {
      // The session took only a default that evaluates here.
    }
  }
  fillStandardThread(state, context);
}
} // namespace

void MainWindow::registerCamTurningCommands() {
  for (const TurningKind& kind : kTurningKinds) {
    m_registry->add(camTurningCommand(QString::fromLatin1(kind.type)));
  }
  m_registry->add(camPointsProfileCommand());
}

// ---------------------------------------------------------------------------
// Points profiles

namespace {

constexpr const char* kPoints = "points";

QString pointKey(int row, const char* id) {
  return CommandState::rowKey(QString::fromLatin1(kPoints), row, QString::fromLatin1(id));
}

// The profile choices of the panel: a new one, or one of the setup's.
Choices profileChoices(const QJsonObject& data, int setup) {
  // A new one in the interface language (mitcad#3938), the setup's under
  // their names.
  Choices choices{{QStringLiteral("new"), QCoreApplication::translate("Choice", "New profile")}};
  for (const QJsonValue& value : profilesOf(data, setup)) {
    const QJsonObject profile = value.toObject();
    choices.append(qMakePair(QString::number(idOf(profile)), str(profile, "name")));
  }
  return choices;
}

// A grid cell's value as the panel shows it: a number in the design's
// length unit (lengths) or degrees, without the unit; an expression as it
// is.
void loadPointValue(CommandState& state, const QString& id, const QJsonValue& value, ValueKind kind,
                    const CommandContext& context) {
  if (value.isString()) {
    // A number in the design's unit or in degrees, as a cell keeps it, by
    // the number alone.
    QString text = value.toString().trimmed();
    for (const QString& unit : kind == ValueKind::Length ? QStringList{context.lengthUnit()}
                                                         : QStringList{QStringLiteral("deg"), QStringLiteral("°")}) {
      if (text.endsWith(unit)) {
        const QString number = text.chopped(unit.size()).trimmed();
        bool ok = false;
        number.toDouble(&ok);
        if (ok) {
          text = number;
        }
      }
    }
    state.setText(id, text);
  } else if (value.isDouble()) {
    state.setText(id, cam::shortNumber(kind == ValueKind::Length ? value.toDouble() / context.unitMillimetres()
                                                                 : value.toDouble()));
  }
}

// A corner as its cell shows it: "R2" a radius, "C1" a chamfer.
QString cornerText(const QJsonObject& row, const CommandContext& context) {
  const QJsonValue size = row.value(QStringLiteral("corner"));
  QString text;
  if (size.isString()) {
    text = size.toString().trimmed();
    const QString unit = QLatin1Char(' ') + context.lengthUnit();
    bool ok = false;
    if (text.endsWith(unit) && (text.chopped(unit.size()).toDouble(&ok), ok)) {
      text.chop(unit.size());
    }
  } else if (size.isDouble()) {
    text = cam::shortNumber(size.toDouble() / context.unitMillimetres());
  } else {
    return QString();
  }
  return (row.value(QStringLiteral("chamfer")).toBool() ? QStringLiteral("C") : QStringLiteral("R")) + text;
}

// The points of the panel's rows as far as they can be worked out (X a
// radius, Z; mm): a row's X and Z, or one of them and the angle of the
// line from the row before (from +Z, counterclockwise with X up),
// as the model works them out; none where a row cannot be (yet).
std::vector<std::optional<std::array<double, 2>>> panelPoints(const CommandState& whole) {
  const QString list = QString::fromLatin1(kPoints);
  std::vector<std::optional<std::array<double, 2>>> out;
  for (int i = 0; i < whole.rows(list); ++i) {
    const CommandState row = whole.row(list, i);
    const auto given = [&row](const char* id) -> std::optional<double> {
      const QString key = QString::fromLatin1(id);
      if (row.text(key).trimmed().isEmpty() || !std::isfinite(row.value(key))) {
        return std::nullopt;
      }
      return row.value(key);
    };
    const std::optional<double> x = given("x");
    const std::optional<double> z = given("z");
    const std::optional<double> angle = given("angle");
    const std::optional<std::array<double, 2>> before = out.empty() ? std::nullopt : out.back();
    std::optional<std::array<double, 2>> at;
    if (x && z) {
      at = std::array<double, 2>{*x / 2.0, *z};
    } else if ((x || z) && angle && before) {
      const double a = *angle; // radians, as the panel evaluates it
      const double dx = std::sin(a);
      const double dz = std::cos(a);
      const double t = x ? (std::abs(dx) > 1e-9 ? (*x / 2.0 - (*before)[0]) / dx : -1.0)
                         : (std::abs(dz) > 1e-9 ? (*z - (*before)[1]) / dz : -1.0);
      if (t > 1e-9) {
        at = std::array<double, 2>{(*before)[0] + t * dx, (*before)[1] + t * dz};
      }
    }
    out.push_back(at);
  }
  return out;
}

// What an empty cell of a row works out to (its placeholder): X or Z
// from the angle, the angle of the line from the row before.
QString workedOut(const CommandState& row, const CommandContext& context, const char* id) {
  const int i = row.rowIndex();
  const auto points = panelPoints(row.whole());
  if (i < 0 || i >= static_cast<int>(points.size()) || !points[static_cast<std::size_t>(i)]) {
    return QString();
  }
  const std::array<double, 2> at = *points[static_cast<std::size_t>(i)];
  const QString which = QString::fromLatin1(id);
  if (which == QStringLiteral("x")) {
    return cam::shortNumber(std::round(2.0 * at[0] / context.unitMillimetres() * 1000.0) / 1000.0);
  }
  if (which == QStringLiteral("z")) {
    return cam::shortNumber(std::round(at[1] / context.unitMillimetres() * 1000.0) / 1000.0);
  }
  if (i == 0 || !points[static_cast<std::size_t>(i - 1)]) {
    return QString();
  }
  const std::array<double, 2> from = *points[static_cast<std::size_t>(i - 1)];
  double degrees = std::atan2(at[0] - from[0], at[1] - from[1]) * 180.0 / 3.14159265358979323846;
  if (degrees < 0.0) {
    degrees += 360.0;
  }
  return cam::shortNumber(std::round(degrees * 100.0) / 100.0) + QStringLiteral("°");
}

// The panel's rows as a points profile's `points` (X a diameter, the
// values as typed); empty rows left out. What is wrong in `problem`.
QJsonArray panelRows(const CommandState& state, QString* problem) {
  QJsonArray rows;
  for (int i = 0; i < state.rows(QString::fromLatin1(kPoints)); ++i) {
    const CommandState row = state.row(QString::fromLatin1(kPoints), i);
    QJsonObject point;
    for (const auto& [key, kind, label] :
         {std::tuple{"x", ValueKind::Length, MainWindow::tr("Point %1 X").arg(i + 1)},
          std::tuple{"z", ValueKind::Length, MainWindow::tr("Point %1 Z").arg(i + 1)},
          std::tuple{"angle", ValueKind::Angle, MainWindow::tr("Point %1 Angle").arg(i + 1)}}) {
      QString why;
      const QJsonValue v = turningValue(row, QString::fromLatin1(key), kind, label, &why);
      if (!why.isEmpty()) {
        *problem = why;
        return {};
      }
      if (!v.isNull()) {
        point.insert(QLatin1String(key), v);
      }
    }
    // The corner: "R2" or "2" a radius, "C1" a chamfer; the size as
    // typed (an expression the model evaluates).
    QString corner = row.text(QStringLiteral("corner")).trimmed();
    if (!corner.isEmpty()) {
      const bool chamfer = corner.startsWith(QLatin1Char('C'), Qt::CaseInsensitive);
      if (chamfer || corner.startsWith(QLatin1Char('R'), Qt::CaseInsensitive)) {
        corner = corner.mid(1).trimmed();
      }
      if (corner.isEmpty()) {
        *problem = MainWindow::tr("Point %1 Corner: give its size after R or C, such as R2 or C1.").arg(i + 1);
        return {};
      }
      point.insert(QStringLiteral("corner"), corner);
      if (chamfer) {
        point.insert(QStringLiteral("chamfer"), true);
      }
    }
    if (!point.isEmpty()) {
      rows.append(point);
    }
  }
  return rows;
}

// The chosen profile's rows into the panel (a new one: two empty rows).
void loadProfile(CommandState& state, const CommandContext& context) {
  const QString chosen = state.choice(QStringLiteral("profile"));
  QJsonObject profile;
  for (const QJsonValue& value : profilesOf(camData(state), state.choice(QStringLiteral("setup")).toInt())) {
    if (QString::number(idOf(value.toObject())) == chosen) {
      profile = value.toObject();
    }
  }
  const QJsonArray rows = profile.value(QStringLiteral("points")).toArray();
  state.setText(QStringLiteral("name"), str(profile, "name"));
  state.setChecked(QStringLiteral("remove"), false);
  state.setChecked(QStringLiteral("copy"), false);
  state.setRows(QString::fromLatin1(kPoints), std::max<int>(2, static_cast<int>(rows.size())));
  for (int i = 0; i < std::max<int>(2, static_cast<int>(rows.size())); ++i) {
    const QJsonObject row = i < rows.size() ? rows.at(i).toObject() : QJsonObject();
    for (const auto& [id, kind] : {std::pair{"x", ValueKind::Length}, std::pair{"z", ValueKind::Length},
                                   std::pair{"angle", ValueKind::Angle}}) {
      state.setText(pointKey(i, id), QString());
      loadPointValue(state, pointKey(i, id), row.value(QLatin1String(id)), kind, context);
    }
    state.setText(pointKey(i, "corner"), cornerText(row, context));
  }
}

} // namespace

CommandDef MainWindow::camPointsProfileCommand() {
  CommandDef def;
  def.id = QStringLiteral("make.cam_points_profile");
  def.name = tr("Points Profile");
  def.icon = QStringLiteral("cnc-turn-finish");
  def.tooltip = tr("Points that Turn Roughing and Turn Finishing follow in place of the model");
  def.keywords = {QStringLiteral("cam"), QStringLiteral("turning"), QStringLiteral("points"),
                  QStringLiteral("coordinate"), QStringLiteral("profile"), QStringLiteral("lathe")};
  const auto reload = [](CommandState& state, const CommandContext& context) { loadProfile(state, context); };
  const auto worked = [](const char* id) {
    return [id](const CommandState& row, const CommandContext& context) { return workedOut(row, context, id); };
  };
  def.inputs = {
      choiceInput(QStringLiteral("setup"), tr("Setup"), {}, QString()).withoutMakeDefault()
          .withChoices([](const CommandState& state) { return latheSetups(camData(state)); })
          .withOnChange(reload)
          .withTooltip(tr("The lathe setup that keeps the profile")),
      // One of the setup's: no Make Default (mitcad#6332).
      choiceInput(QStringLiteral("profile"), tr("Profile"), {}, QStringLiteral("new")).withoutMakeDefault()
          .withChoices([](const CommandState& state) {
            return profileChoices(camData(state), state.choice(QStringLiteral("setup")).toInt());
          })
          .withOnChange(reload)
          .withTooltip(tr("A new profile, or one of the setup's to change")),
      textInput(QStringLiteral("name"), tr("Name")).withTooltip(tr("Empty: Profile and a number")),
      // A table of points (mitcad#2766): a row per point, its X and
      // Z, or one of them and the angle of the line to it, and a radius or
      // chamfer at its corner; an empty cell shows what it works out to.
      listInput(QString::fromLatin1(kPoints), tr("Points"),
                {valueInput(QStringLiteral("x"), tr("X ⌀"), ValueKind::Length, QString())
                     .withAuto(worked("x"))
                     .withTooltip(tr("The diameter; empty: from Z and the angle")),
                 valueInput(QStringLiteral("z"), tr("Z"), ValueKind::Length, QString())
                     .withAuto(worked("z"))
                     .withTooltip(tr("From the work zero, minus towards the chuck; empty: from X and the angle")),
                 valueInput(QStringLiteral("angle"), tr("Angle"), ValueKind::Angle, QString())
                     .withAuto(worked("angle"))
                     .withTooltip(tr("The line's angle from the point before, for an empty X or Z: 180° to "
                                     "the chuck, 90° out, 270° in")),
                 textInput(QStringLiteral("corner"), tr("Corner"))
                     .withTooltip(tr("This point's corner: a radius, like R2 or 2, or a chamfer, like C1; empty: a "
                                     "sharp corner"))},
                tr("Add Point"), tr("Point %1"), 2)
          .asGrid(),
      // A copy (mitcad#2767): the rows as they are now become a new
      // profile, the chosen one stays as it was. It and Remove hide each
      // other.
      checkInput(QStringLiteral("copy"), tr("Save as a New Profile"))
          .withTooltip(tr("Keeps the chosen profile as it was and saves these points as a new profile"))
          .withVisible([](const CommandState& state) {
            return state.choice(QStringLiteral("profile")) != QStringLiteral("new") &&
                   !state.checked(QStringLiteral("remove"));
          }),
      checkInput(QStringLiteral("remove"), tr("Remove This Profile"))
          .withTooltip(tr("Takes the profile out of the setup"))
          .withVisible([](const CommandState& state) {
            return state.choice(QStringLiteral("profile")) != QStringLiteral("new") &&
                   !state.checked(QStringLiteral("copy"));
          }),
  };
  def.init = [this](CommandState& state, const CommandContext& context) {
    state.setObject(QStringLiteral("cam"), camPanelData());
    const int setup = latheSetup(camData(state), camDefaultSetup());
    state.setChoice(QStringLiteral("setup"), setup > 0 ? QString::number(setup) : QString());
    state.setChoice(QStringLiteral("profile"), QStringLiteral("new"));
    loadProfile(state, context);
    qInfo().noquote() << QStringLiteral("CAM points profile panel: setup %1").arg(setup);
  };
  def.modelChanged = [this](CommandState& state, const CommandContext&) {
    state.setObject(QStringLiteral("cam"), camPanelData());
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    if (state.choice(QStringLiteral("setup")).toInt() <= 0) {
      return Built::failure(MainWindow::tr("Add a setup on a lathe first: New Setup with a lathe as its machine."),
                            QStringLiteral("setup"));
    }
    QJsonObject def{{QStringLiteral("profile"), state.choice(QStringLiteral("profile"))}};
    // The rows, for the contour drawn while the panel is open; none when
    // the profile is removed.
    QString why;
    const QJsonArray rows = panelRows(state, &why);
    if (!why.isEmpty()) {
      return Built::failure(why, QString());
    }
    if (!state.checked(QStringLiteral("remove")) || state.checked(QStringLiteral("copy"))) {
      def.insert(QStringLiteral("setup"), state.choice(QStringLiteral("setup")).toInt());
      def.insert(QStringLiteral("points"), rows);
    }
    return Built::of(def);
  };
  def.acceptPreview = [this](const QJsonObject& def) { return previewCamPointsProfile(def); };
  def.accept = [this](const CommandState& state, const CommandContext&) { return acceptCamPointsProfile(state); };
  return def;
}

QString MainWindow::previewCamPointsProfile(const QJsonObject& def) {
  m_camPointsPreview = cam::PathLines();
  QString refused;
  const QJsonArray rows = def.value(QStringLiteral("points")).toArray();
  if (!rows.isEmpty()) {
    try {
      const QJsonObject answer = query({{QStringLiteral("query"), QStringLiteral("cam_points_path")},
                                        {QStringLiteral("setup"), def.value(QStringLiteral("setup"))},
                                        {QStringLiteral("points"), rows}})
                                     .toObject();
      refused = answer.value(QStringLiteral("error")).toString();
      const cam::WorkFrame frame = cam::WorkFrame::of(answer.value(QStringLiteral("work")).toObject());
      if (refused.isEmpty() && frame.valid) {
        std::optional<cam::Point3> at;
        m_camPointsPreview = cam::pathLines(
            answer.value(QStringLiteral("toolpath")).toObject().value(QStringLiteral("moves")).toArray(), frame, at);
      }
    } catch (const std::exception& e) {
      refused = QString::fromUtf8(e.what());
    }
  }
  qInfo().noquote() << QStringLiteral("CAM points profile drawn: %1 line(s)%2")
                           .arg((m_camPointsPreview.feeds.size() + m_camPointsPreview.entries.size()) / 6)
                           .arg(refused.isEmpty() ? QString() : QStringLiteral(", ") + logname::text(refused));
  drawCamScene();
  return refused;
}

bool MainWindow::acceptCamPointsProfile(const CommandState& state) {
  const int setupId = state.choice(QStringLiteral("setup")).toInt();
  const QJsonObject setup = setupOf(camData(state), setupId);
  if (setup.isEmpty()) {
    showHint(tr("Add a setup on a lathe first: New Setup with a lathe as its machine."));
    return false;
  }
  QJsonObject lathe = setup.value(QStringLiteral("lathe")).toObject();
  QJsonArray profiles = lathe.value(QStringLiteral("profiles")).toArray();
  const QString chosen = state.choice(QStringLiteral("profile"));
  int id = 0;
  int at = -1;
  for (int i = 0; i < profiles.size(); ++i) {
    const int existing = idOf(profiles.at(i).toObject());
    id = std::max(id, existing);
    if (QString::number(existing) == chosen) {
      at = i;
    }
  }
  // Saved as a new profile (mitcad#2767): the chosen one stays as it was;
  // the copy gets a new id, and the name typed, or the chosen one's with
  // "copy" when it was left as it was, apart from the setup's other names.
  QString copyOf;
  if (at >= 0 && state.checked(QStringLiteral("copy"))) {
    copyOf = str(profiles.at(at).toObject(), "name");
    at = -1;
  }
  if (at >= 0 && state.checked(QStringLiteral("remove"))) {
    profiles.removeAt(at);
  } else {
    QString why;
    const QJsonArray rows = panelRows(state, &why);
    if (!why.isEmpty()) {
      showHint(why);
      return false;
    }
    if (rows.size() < 2) {
      showHint(tr("A points profile needs two points at least."));
      return false;
    }
    const int profileId = at >= 0 ? idOf(profiles.at(at).toObject()) : id + 1;
    QString name = state.text(QStringLiteral("name")).trimmed();
    if (!copyOf.isEmpty() && (name.isEmpty() || name == copyOf)) {
      QStringList taken;
      for (const QJsonValue& value : std::as_const(profiles)) {
        taken << str(value.toObject(), "name");
      }
      name = tr("%1 copy").arg(copyOf);
      for (int n = 2; taken.contains(name); ++n) {
        name = tr("%1 copy %2").arg(copyOf).arg(n);
      }
    }
    if (name.isEmpty()) {
      name = at >= 0 ? str(profiles.at(at).toObject(), "name") : tr("Profile %1").arg(profileId);
    }
    // An edited profile keeps what the panel does not show (its eye).
    QJsonObject profile = at >= 0 ? profiles.at(at).toObject() : QJsonObject();
    profile.insert(QStringLiteral("id"), profileId);
    profile.insert(QStringLiteral("name"), name);
    profile.insert(QStringLiteral("points"), rows);
    if (at >= 0) {
      profiles.replace(at, profile);
    } else {
      profiles.append(profile);
    }
  }
  lathe.insert(QStringLiteral("profiles"), profiles);
  if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("cam_setup_edit")},
                        {QStringLiteral("setup"), setupId},
                        {QStringLiteral("changes"), QJsonObject{{QStringLiteral("lathe"), lathe}}}})) {
    qInfo().noquote() << QStringLiteral("CAM points profile refused: %1").arg(logname::text(m_lastError));
    return false;
  }
  qInfo().noquote() << QStringLiteral("CAM points profile: %1 in %2 (%3 profiles)")
                           .arg(copyOf.isEmpty() ? chosen : QStringLiteral("copy of ") + copyOf, str(setup, "name"))
                           .arg(profiles.size());
  return true;
}

CommandDef MainWindow::camTurningCommand(const QString& type) {
  CommandDef def;
  def.id = QStringLiteral("make.cam_") + type;
  def.name = turningName(type);
  // Turning's button (mitcad#4842): whole in English, the operation's word
  // alone where the name is longer than the room under an icon.
  if (type == QStringLiteral("turn_rough")) {
    def.shortLabel = QCoreApplication::translate("RibbonLabel", "Turn Roughing");
  }
  for (const TurningKind& kind : kTurningKinds) {
    if (type == QLatin1String(kind.type)) {
      def.icon = QString::fromLatin1(kind.icon);
    }
  }
  def.tooltip = turningTooltip(type);
  def.keywords = {QStringLiteral("cam"),   QStringLiteral("cnc"),       QStringLiteral("lathe"),
                  QStringLiteral("turn"),  QStringLiteral("turning"),   QStringLiteral("toolpath"),
                  QStringLiteral("fanuc"), QStringLiteral("operation"), type};
  if (type == QStringLiteral("turn_thread")) {
    def.keywords << QStringLiteral("thread") << QStringLiteral("g76");
  } else if (type == QStringLiteral("turn_groove")) {
    def.keywords << QStringLiteral("groove") << QStringLiteral("relief");
  } else if (type == QStringLiteral("turn_part_off")) {
    def.keywords << QStringLiteral("part") << QStringLiteral("cut off");
  } else if (type == QStringLiteral("turn_drill")) {
    def.keywords << QStringLiteral("drill") << QStringLiteral("hole") << QStringLiteral("center")
                 << QStringLiteral("peck") << QStringLiteral("ream") << QStringLiteral("tap")
                 << QStringLiteral("tapping") << QStringLiteral("rigid") << QStringLiteral("g33.1");
  } else if (type == QStringLiteral("turn_rough")) {
    def.keywords << QStringLiteral("rough") << QStringLiteral("bore") << QStringLiteral("g71");
  } else if (type == QStringLiteral("turn_finish")) {
    def.keywords << QStringLiteral("finish") << QStringLiteral("bore") << QStringLiteral("g70");
  } else {
    def.keywords << QStringLiteral("face");
  }
  def.editedKind = QStringLiteral("CAM operation");
  def.enabled = [this] { return !m_snapshot.camSetups.isEmpty(); };
  // A Threading's thread against the model's (mitcad#7221).
  const auto differs = std::make_shared<ThreadDiffers>();
  const auto setupChanged = [type](CommandState& state, const CommandContext&) {
    const int setup = state.choice(QStringLiteral("setup")).toInt();
    const Choices tools = latheTools(camData(state), setup);
    const QString tool = state.choice(QStringLiteral("tool"));
    bool kept = false;
    for (const auto& choice : tools) {
      kept = kept || choice.first == tool;
    }
    if (!kept) {
      state.setChoice(QStringLiteral("tool"),
                      defaultLatheTool(camData(state), setup, type, state.choice(QStringLiteral("side"))));
    }
    // A points profile's number is its own setup's: the chosen setup's
    // profile of the same number is another contour (mitcad#6641).
    const QString geometry = state.choice(QStringLiteral("geometry"));
    if (!geometry.isEmpty() && geometry != QStringLiteral("model")) {
      state.setChoice(QStringLiteral("geometry"), QStringLiteral("model"));
    }
  };
  const auto sideChanged = [type](CommandState& state, const CommandContext& context) {
    const int setup = state.choice(QStringLiteral("setup")).toInt();
    state.setChoice(QStringLiteral("tool"),
                    defaultLatheTool(camData(state), setup, type, state.choice(QStringLiteral("side"))));
    // A thread's size becomes the same one of the other side (mitcad#6312),
    // and its X1 is measured or looked up again for it (mitcad#2782): from
    // the face picked, else from the size chosen.
    if (type == QStringLiteral("turn_thread")) {
      state.setChoice(QStringLiteral("thread_size"),
                      designationOnSide(state.object(QStringLiteral("threads")),
                                        state.choice(QStringLiteral("thread_standard")),
                                        state.choice(QStringLiteral("thread_size")), threadInside(state)));
      setTypedThread(state, "side", true);
      setTypedThread(state, "diameter", false);
      if (!state.items(QStringLiteral("face")).isEmpty()) {
        fillThreadFromFace(state, context, false);
      } else {
        fillStandardThread(state, context);
      }
    }
  };
  // Empty: the placeholder stays "Auto" (Threading's placeholders follow
  // its inputs, mitcad#2782, and would read "Auto (Auto)").
  const auto fromDefaults = [](const CommandState&, const CommandContext&) { return QString(); };
  const auto constant = [](const CommandState& state) { return state.checked(QStringLiteral("constant_rpm")); };
  def.inputs = {
      choiceInput(QStringLiteral("setup"), tr("Setup"), {}, QString()).withoutMakeDefault()
          .withChoices([](const CommandState& state) { return latheSetups(camData(state)); })
          .withOnChange(setupChanged)
          .withTooltip(tr("A setup on a lathe the operation belongs to")),
      textInput(QStringLiteral("name"), tr("Name")).withTooltip(tr("Empty: the kind and a number")),
  };
  if (hasSide(type)) {
    def.inputs.append(choiceInput(QStringLiteral("side"), tr("Side"),
                                  {{QStringLiteral("outside"), QStringLiteral("Outside")}, {QStringLiteral("inside"), QStringLiteral("Bore")}},
                                  QStringLiteral("outside"))
                          .withOnChange(sideChanged)
                          .withTooltip(tr("The outside diameters or the bore")));
  }
  if (type == QStringLiteral("turn_finish") || type == QStringLiteral("turn_rough")) {
    // The contour from the model, or from a points profile of the setup
    // (Points Profile adds them). A profile's number is one setup's own: no
    // Make Default (mitcad#6328).
    def.inputs.append(choiceInput(QStringLiteral("geometry"), tr("Geometry"), {}, QStringLiteral("model"))
                          .withoutMakeDefault()
                          .withChoices([](const CommandState& state) {
                            return geometryChoices(camData(state), state.choice(QStringLiteral("setup")).toInt());
                          })
                          .withTooltip(tr("The contour it follows: the model's section, or a points profile of "
                                          "the setup"))
                          // The chosen profile in Points Profile (mitcad#2767):
                          // the operation is confirmed as OK does, and opens
                          // again when Points Profile closes.
                          .withButton(tr("Edit…"),
                                      tr("Confirms the operation, opens its points profile, then this operation "
                                         "again"),
                                      [this](const CommandState& state, const CommandContext&) {
                                        editPointsProfileOf(state.choice(QStringLiteral("setup")).toInt(),
                                                            state.choice(QStringLiteral("geometry")).toInt());
                                      })
                          .withButtonEnabled([](const CommandState& state) {
                            const QString geometry = state.choice(QStringLiteral("geometry"));
                            return !geometry.isEmpty() && geometry != QStringLiteral("model");
                          }));
  }
  if (type == QStringLiteral("turn_finish") || type == QStringLiteral("turn_rough")) {
    // Into undercuts (mitcad#2503, roughing mitcad#2549): Tool geometry
    // down walls as steep as the tool's back angle less 2 degrees (its
    // insert and holder), Free down every wall. A finish never deeper
    // than the insert's depth of cut, unless a roughing before it leaves
    // less; a roughing pocket by pocket, written as moves.
    const bool rough = type == QStringLiteral("turn_rough");
    def.inputs.append(choiceInput(QStringLiteral("plunge"), tr("Plunge"),
                                  {{QStringLiteral("none"), QStringLiteral("Don't plunge")},
                                   {QStringLiteral("tool"), QStringLiteral("Tool geometry")},
                                   {QStringLiteral("free"), QStringLiteral("Free")}},
                                  QStringLiteral("none"))
                          .withTooltip(rough ? tr("How the passes go into undercuts: walls falling towards the chuck")
                                             : tr("How the finish goes into undercuts: walls falling towards the chuck")));
  }
  if (picksFace(type)) {
    def.inputs.append(selectionInput(QStringLiteral("face"), tr("Face"), SelectKind::Face, 0, 1)
                          .withAccepts([](const SelectionItem& item) { return item.geometry == QStringLiteral("cylinder"); })
                          // A thread's face fills its Z Start, Z End and X1
                          // (mitcad#2782), and the thread the model has on
                          // it (mitcad#7221).
                          .withOnChange([type](CommandState& state, const CommandContext& context) {
                            if (type == QStringLiteral("turn_thread")) {
                              fillThreadFromFace(state, context, true);
                            }
                          })
                          .withTooltip(type == QStringLiteral("turn_groove")
                                           ? tr("The groove's bottom face; or give its Z from and to")
                                           : tr("The threaded face: it fills Z Start, Z End and X1, and the thread the design has on "
                                                "it")));
  }
  const bool drill = type == QStringLiteral("turn_drill");
  // What a Turn Drill does not ask while it taps: the tap's pitch and hand
  // set them, or it has no such thing.
  const auto notTapping = [drill](const CommandState& state) { return !(drill && tapsOnCenter(state)); };
  if (drill) {
    def.inputs.append(choiceInput(QStringLiteral("center_cycle"), tr("Cycle"),
                                  {{QStringLiteral("drilling"), QStringLiteral("Drilling")},
                                   {QStringLiteral("tapping"), QStringLiteral("Tapping")}},
                                  QStringLiteral("drilling"))
                          .withoutMakeDefault()
                          // Its tool with it: a tap taps, the others drill.
                          .withOnChange([type](CommandState& state, const CommandContext&) {
                            const bool taps = tapsOnCenter(state);
                            if (taps != (str(threadToolShape(state), "kind") == QStringLiteral("tap"))) {
                              state.setChoice(QStringLiteral("tool"),
                                              defaultLatheTool(camData(state), state.choice(QStringLiteral("setup")).toInt(),
                                                               type, QStringLiteral("outside"), taps));
                            }
                          })
                          .withTooltip(tr("Drilling: a hole. Tapping: a thread in the drilled hole, with a tap")));
  }
  def.inputs.append(choiceInput(QStringLiteral("tool"), tr("Tool"), {}, QString()).withoutMakeDefault()
                        .withOnChange([drill](CommandState& state, const CommandContext&) {
                          if (drill) {
                            state.setChoice(QStringLiteral("center_cycle"),
                                            str(threadToolShape(state), "kind") == QStringLiteral("tap")
                                                ? QStringLiteral("tapping")
                                                : QStringLiteral("drilling"));
                            state.setChoice(QStringLiteral("depth_to"), spotsWithTip(state) ? QStringLiteral("tip")
                                                                                            : QStringLiteral("full"));
                          }
                        })
                        .withChoices([](const CommandState& state) {
                          return latheTools(camData(state), state.choice(QStringLiteral("setup")).toInt());
                        })
                        .withTooltip(tr("A tool on the lathe's turret")));
  if (drill) {
    def.inputs.append(noteInput(
                          QStringLiteral("tap"),
                          [this](const CommandState& state) {
                            InputNote note;
                            note.text = tapWords(state, *this);
                            return note;
                          },
                          nullptr)
                          .withVisible([this](const CommandState& state) {
                            return tapsOnCenter(state) && !tapWords(state, *this).isEmpty();
                          }));
  }
  if (type == QStringLiteral("turn_finish") || type == QStringLiteral("turn_rough")) {
    // A stretch of the profile along Z (mitcad#2629): the stock beyond
    // the limits is left; at the limit towards the face the tool goes down
    // into the stock as steeply as its Plunge choice or insert allows.
    // Named by their side of the work's Z, whichever way the cut runs and
    // with Reverse Z too (mitcad#2945, GitHub mitcad/Mitcad#948): Limit Z+
    // towards the face, Limit Z- towards the chuck; the stored limit_from
    // and limit_to stay.
    def.inputs.append(valueInput(QStringLiteral("limit_from"), tr("Limit Z+"), ValueKind::Length, QString())
                          .withHeading(tr("Limits"))
                          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("The face"); })
                          .withTooltip(tr("The end of the cut on the Z+ side, towards the face, in the work's Z")));
    def.inputs.append(valueInput(QStringLiteral("limit_to"), tr("Limit Z-"), ValueKind::Length, QString())
                          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("The part's end"); })
                          .withTooltip(tr("The end of the cut on the Z- side, towards the chuck, in the work's Z")));
  }
  // A diameter not cut past into the part (GitHub mitcad/Mitcad#834):
  // roughing and finishing run along it where the part goes past it,
  // facing stops at it, short of the center.
  const bool contour = type == QStringLiteral("turn_finish") || type == QStringLiteral("turn_rough");
  if (contour || type == QStringLiteral("turn_face")) {
    InputDef xLimit = valueInput(QStringLiteral("limit_x"), tr("Limit X"), ValueKind::Length, QString())
                          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("No limit"); })
                          .withTooltip(contour ? tr("The diameter not cut past: the tool runs along it where the part "
                                                    "goes past it")
                                               : tr("The diameter facing stops at, short of the center"));
    if (!contour) {
      xLimit.withHeading(tr("Limits"));
    }
    def.inputs.append(xLimit);
  }
  if (type == QStringLiteral("turn_groove")) {
    def.inputs.append(valueInput(QStringLiteral("z_from"), tr("Z From"), ValueKind::Length, QString())
                          .withHeading(tr("Groove"))
                          .withAuto(fromDefaults)
                          .withTooltip(tr("The groove's wall towards the face, in the work's Z; empty: from the face")));
    def.inputs.append(valueInput(QStringLiteral("z_to"), tr("Z To"), ValueKind::Length, QString())
                          .withAuto(fromDefaults)
                          .withTooltip(tr("The groove's wall towards the chuck; empty: from the face")));
  } else if (type == QStringLiteral("turn_part_off")) {
    def.inputs.append(valueInput(QStringLiteral("z"), tr("Parting Z"), ValueKind::Length, QString())
                          .withHeading(tr("Parting"))
                          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("The part's back"); })
                          .withTooltip(tr("Where the part is cut off, in the work's Z")));
  } else if (drill) {
    def.inputs.append(valueInput(QStringLiteral("depth"), tr("Depth"), ValueKind::Length, QString())
                          .withHeading(tr("Hole"))
                          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("The part's bore"); })
                          .withTooltip(tr("From the part's face; empty: through the part's bore, or the tip at a blind bore's bottom")));
    def.inputs.append(choiceInput(QStringLiteral("depth_to"), tr("Depth to"),
                                  {{QStringLiteral("full"), QStringLiteral("Full Diameter")},
                                   {QStringLiteral("tip"), QStringLiteral("Tip")}},
                                  QStringLiteral("full"))
                          .withVisible(notTapping)
                          .withTooltip(tr("What gets to the depth: the full diameter, its point deeper, or the tip")));
    def.inputs.append(noteInput(
                          QStringLiteral("drill_point"),
                          [this](const CommandState& state) {
                            InputNote note;
                            note.text = otherDepth(state, *this);
                            return note;
                          },
                          nullptr)
                          .withVisible([this](const CommandState& state) {
                            return !tapsOnCenter(state) && !otherDepth(state, *this).isEmpty();
                          }));
    def.inputs.append(choiceInput(QStringLiteral("peck_cycle"), tr("Pecking"),
                                  {{QStringLiteral("auto"), QStringLiteral("Auto")},
                                   {QStringLiteral("none"), QStringLiteral("None")},
                                   {QStringLiteral("chip_break"), QStringLiteral("Chip Breaking - Partial Retract")},
                                   {QStringLiteral("full_retract"), QStringLiteral("Deep Drilling - Full Retract")}},
                                  QStringLiteral("auto"))
                          .withVisible(notTapping)
                          .withTooltip(tr("Auto: a twist drill deeper than 3 diameters retracts after each peck")));
    def.inputs.append(valueInput(QStringLiteral("peck"), tr("Peck Depth"), ValueKind::Length, QString())
                          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("The drill's diameter"); })
                          .withTooltip(tr("How deep each peck goes"))
                          .withVisible([](const CommandState& state) {
                            return !tapsOnCenter(state) &&
                                   state.choice(QStringLiteral("peck_cycle")) != QStringLiteral("none");
                          }));
  } else if (type == QStringLiteral("turn_thread")) {
    // The thread (mitcad#2782): a standard and a size fill Pitch and X1,
    // the face picked fills the Z and X1, each still to change; or every
    // value typed. X2 and the depth left empty are worked out.
    def.inputs.append(choiceInput(QStringLiteral("thread_standard"), tr("Standard"), {}, QStringLiteral("none"))
                          .withHeading(tr("Thread"))
                          .withChoices([](const CommandState& state) {
                            return threadStandards(state.object(QStringLiteral("threads")), threadInside(state),
                                                   state.choice(QStringLiteral("thread_standard")));
                          })
                          .withOnChange([](CommandState& state, const CommandContext& context) {
                            setTypedThread(state, "thread_standard", true);
                            // The side's first (mitcad#6312).
                            const Choices sizes = threadDesignations(state.object(QStringLiteral("threads")),
                                                                     state.choice(QStringLiteral("thread_standard")),
                                                                     threadInside(state));
                            state.setChoice(QStringLiteral("thread_size"), sizes.isEmpty() ? QString() : sizes.first().first);
                            fillStandardThread(state, context);
                          })
                          .withTooltip(tr("A standard thread from the thread table fills Pitch and X1")));
    def.inputs.append(choiceInput(QStringLiteral("thread_size"), tr("Size"), {}, QString())
                          .withChoices([](const CommandState& state) {
                            const QJsonObject saved = state.object(QStringLiteral("edited"))
                                                          .value(QStringLiteral("kind"))
                                                          .toObject()
                                                          .value(QStringLiteral("thread"))
                                                          .toObject();
                            return threadDesignations(state.object(QStringLiteral("threads")),
                                                      state.choice(QStringLiteral("thread_standard")),
                                                      threadInside(state), str(saved, "designation"));
                          })
                          .withOnChange([](CommandState& state, const CommandContext& context) {
                            setTypedThread(state, "thread_size", true);
                            fillStandardThread(state, context);
                          })
                          .withVisible([](const CommandState& state) {
                            return state.choice(QStringLiteral("thread_standard")) != QStringLiteral("none");
                          })
                          .withTooltip(tr("The thread's size: it fills Pitch and X1 and keeps the Z")));
    // Another thread than the model's (mitcad#7221): the user's stays until
    // the button is clicked. Asked while the model is idle; until then what
    // was said last stays.
    const auto notice = [this, differs](const CommandState& state) {
      QString why;
      QString input;
      const QJsonObject fields = turningFields(state, QStringLiteral("turn_thread"), lengthUnit(), &why, &input);
      if (!why.isEmpty() || state.items(QStringLiteral("face")).isEmpty()) {
        return QJsonObject();
      }
      QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_operation_auto")},
                        {QStringLiteral("setup"), state.choice(QStringLiteral("setup")).toInt()},
                        {QStringLiteral("changes"), fields}};
      if (const QJsonObject edited = state.object(QStringLiteral("edited")); !edited.isEmpty()) {
        asked.insert(QStringLiteral("operation"), idOf(edited));
      }
      const QByteArray key = compactJson(asked);
      if (key != differs->asked && !modelBusy()) {
        differs->asked = key;
        differs->notice = {};
        try {
          differs->notice = queryObject(asked)
                                .value(QStringLiteral("values"))
                                .toObject()
                                .value(QStringLiteral("thread_notice"))
                                .toObject();
        } catch (const std::exception& e) {
          qInfo().noquote() << QStringLiteral("CAM thread not compared with the model's: %1")
                                   .arg(logname::text(QString::fromUtf8(e.what())));
        }
      }
      return differs->notice;
    };
    InputDef other =
        noteInput(
            QStringLiteral("thread_differs"),
            [this, notice](const CommandState& state) { return cam::threadDiffersNote(notice(state), lengthUnit()); },
            nullptr)
            .withNoteEdit([notice](int, CommandState& state, const CommandContext& context) {
              takeModelThread(state, notice(state).value(QStringLiteral("changes")).toObject(), context);
            });
    other.autoFromModel = true; // drawn again with what the model says
    def.inputs.append(other);
    def.inputs.append(valueInput(QStringLiteral("z_start"), tr("Z Start"), ValueKind::Length, QString())
                          .withAuto(fromDefaults)
                          .withOnCommit([](CommandState& state, const CommandContext&) { threadFieldLeft(state, "z_start"); })
                          .withTooltip(tr("Where the thread starts, towards the face; empty: from the face")));
    def.inputs.append(valueInput(QStringLiteral("z_end"), tr("Z End"), ValueKind::Length, QString())
                          .withAuto(fromDefaults)
                          .withOnCommit([](CommandState& state, const CommandContext&) { threadFieldLeft(state, "z_end"); })
                          .withTooltip(tr("Where the thread ends, towards the chuck; empty: from the face")));
    def.inputs.append(valueInput(QStringLiteral("diameter"), tr("X1 Start Diameter"), ValueKind::Length, QString())
                          .withAuto(fromDefaults)
                          .withOnCommit([](CommandState& state, const CommandContext&) { threadFieldLeft(state, "diameter"); })
                          .withTooltip(tr("The crest at Z Start: the major diameter, or the bore; empty: from the face")));
    def.inputs.append(valueInput(QStringLiteral("diameter_end"), tr("X2 End Diameter"), ValueKind::Length, QString())
                          .withAuto(autoEndDiameter)
                          .withTooltip(tr("The crest at Z End; empty: a taper pipe thread's 1:16 from X1, else X1")));
    def.inputs.append(valueInput(QStringLiteral("pitch"), tr("Pitch"), ValueKind::Length, QStringLiteral("1.5 mm"))
                          .withOnCommit([](CommandState& state, const CommandContext&) { threadFieldLeft(state, "pitch"); })
                          .withTooltip(tr("The thread's lead per turn")));
    // The insert's tip radius for this operation (mitcad#3641, GitHub
    // mitcad/Mitcad#1253), just above the depth it sets.
    def.inputs.append(valueInput(QStringLiteral("tip_radius"), tr("Insert Tip Radius"), ValueKind::Length, QString())
                          .withAuto(autoTipRadius)
                          .withTooltip(tr("The insert's tip radius for this operation; a partial-profile tip cuts "
                                          "deeper; empty: the tool's")));
    def.inputs.append(valueInput(QStringLiteral("depth"), tr("Thread Depth"), ValueKind::Length, QString())
                          .withAuto(autoThreadDepth)
                          .withTooltip(tr("How deep the thread is cut on its radius; empty: from its standard or "
                                          "pitch and the tip radius")));
  }
  // In ft/min in a design in inches (mitcad#6478), m/min in the operation, in
  // a made default and in what Repeat takes to another design.
  def.inputs.append(valueInput(QStringLiteral("surface_speed"), cam::surfaceSpeedLabel(QStringLiteral("mm")),
                               ValueKind::Unitless, QString())
                        .withHeading(tr("Feeds and speeds"))
                        .withAuto(fromDefaults)
                        .withVisible(notTapping)
                        .withLabel([this](const CommandState&) { return cam::surfaceSpeedLabel(lengthUnit()); })
                        .withTooltip(cam::surfaceSpeedTooltip(QStringLiteral("mm"), drill))
                        .withTooltipFor(
                            [this, drill](const CommandState&) { return cam::surfaceSpeedTooltip(lengthUnit(), drill); })
                        .withKept([this](const QString& text) { return cam::surfaceSpeedToKeep(text, lengthUnit()); },
                                  [this](const QString& kept) { return cam::surfaceSpeedKept(kept, lengthUnit()); }));
  def.inputs.append(valueInput(QStringLiteral("max_rpm"), tr("Spindle Limit (rpm)"), ValueKind::Unitless, QString())
                        .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("The machine's"); })
                        .withVisible(notTapping)
                        .withTooltip(tr("The fastest the spindle turns near the center")));
  // Drilling on center turns at a constant speed always.
  if (type != QStringLiteral("turn_thread") && !drill) {
    def.inputs.append(checkInput(QStringLiteral("constant_rpm"), tr("Constant Spindle Speed"))
                          .withTooltip(tr("Turns at a set speed instead of a constant surface speed")));
  }
  // The part's back on the sub-spindle, after the setup's hand-over
  // (mitcad#2319).
  def.inputs.append(checkInput(QStringLiteral("sub_spindle"), tr("On the Sub-Spindle"))
                        .withTooltip(tr("Turns the part's back after the sub-spindle has taken it over"))
                        .withVisible([](const CommandState& state) { return handsOver(state); }));
  // On the main spindle after the sub-spindle's operations (mitcad#2392):
  // Generate refuses it there; the panel says so as a warning.
  def.inputs.append(noteInput(
      QStringLiteral("spindle_order"),
      [](const CommandState& state) {
        InputNote note;
        const QJsonObject setup = setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt());
        const bool sub = handsOver(state) && state.checked(QStringLiteral("sub_spindle"));
        const QJsonObject edited = state.object(QStringLiteral("edited"));
        const int editedId = edited.value(QStringLiteral("setup_id")).toInt() == idOf(setup) ? idOf(edited) : 0;
        if (cam::mainAfterSub(setup, editedId, sub)) {
          note.notice = MainWindow::tr("On the main spindle after the sub-spindle's operations: Generate refuses it.");
          note.noticeLevel = NoticeLevel::Warning;
        }
        return note;
      },
      [](int, const CommandState&, const CommandContext&) {}));
  def.inputs.append(valueInput(QStringLiteral("spindle_rpm"), tr("Spindle Speed (rpm)"), ValueKind::Unitless, QString())
                        .withAuto(fromDefaults)
                        .withTooltip(tr("Revolutions per minute; empty: from the surface speed"))
                        .withVisible([type, constant](const CommandState& state) {
                          return type == QStringLiteral("turn_thread") || type == QStringLiteral("turn_drill") ||
                                 constant(state);
                        }));
  if (type != QStringLiteral("turn_thread")) {
    def.inputs.append(valueInput(QStringLiteral("feed_per_rev"), tr("Feed per Revolution"), ValueKind::Length, QString())
                          .withAuto(fromDefaults)
                          .withVisible(notTapping)
                          .withTooltip(tr("How far the tool moves per turn of the spindle")));
  }
  if (type == QStringLiteral("turn_face") || type == QStringLiteral("turn_rough") || type == QStringLiteral("turn_thread")) {
    def.inputs.append(valueInput(QStringLiteral("depth_of_cut"), tr("Depth of Cut"), ValueKind::Length, QString())
                          .withAuto(fromDefaults)
                          .withTooltip(type == QStringLiteral("turn_thread") ? tr("The first pass's depth")
                                                                             : tr("The deepest pass")));
  }
  if (type == QStringLiteral("turn_groove") || type == QStringLiteral("turn_part_off")) {
    def.inputs.append(valueInput(QStringLiteral("peck"), tr("Peck"), ValueKind::Length, QString())
                          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("In one go"); })
                          .withTooltip(tr("How deep each plunge goes before the tool backs out")));
  }
  if (type == QStringLiteral("turn_rough")) {
    def.inputs.append(valueInput(QStringLiteral("stock_to_leave"), tr("Stock to Leave"), ValueKind::Length, QString())
                          .withAuto(fromDefaults)
                          .withTooltip(tr("Material left on the diameters for finishing")));
    def.inputs.append(valueInput(QStringLiteral("stock_to_leave_z"), tr("Stock to Leave along Z"), ValueKind::Length,
                                 QString())
                          .withAuto(fromDefaults)
                          .withTooltip(tr("Material left on the shoulders for finishing")));
  }
  def.inputs.append(valueInput(QStringLiteral("clearance"), tr("Clearance"), ValueKind::Length, QString())
                        .withHeading(tr("Approach"))
                        .withAuto(fromDefaults)
                        .withTooltip(tr("How far from the stock the tool starts and comes back")));
  if (type == QStringLiteral("turn_rough")) {
    def.inputs.append(valueInput(QStringLiteral("retract"), tr("Retract"), ValueKind::Length, QString())
                          .withAuto(fromDefaults)
                          .withTooltip(tr("How far the tool backs off after each pass")));
  }
  def.inputs.append(choiceInput(QStringLiteral("spindle"), tr("Spindle"),
                                {{QStringLiteral("cw"), QStringLiteral("Clockwise")}, {QStringLiteral("ccw"), QStringLiteral("Counterclockwise")}},
                                QStringLiteral("cw"))
                        .withVisible(notTapping)
                        // (A thread's hand, which a pick no longer sets.)
                        .withOnChange([](CommandState& state, const CommandContext&) {
                          setTypedThread(state, "spindle", true);
                        })
                        .withTooltip(tr("Which way the spindle turns while the operation cuts")));
  def.inputs.append(choiceInput(QStringLiteral("coolant"), tr("Coolant"),
                                {{QStringLiteral("off"), QStringLiteral("Off")}, {QStringLiteral("flood"), QStringLiteral("Flood")}},
                                QStringLiteral("off"))
                        .withTooltip(tr("Flood: coolant on the cut while it cuts. Off: none")));

  def.init = [this, type, id = def.id, name = def.name](CommandState& state, const CommandContext& context) {
    state.setObject(QStringLiteral("cam"), camPanelData());
    if (type == QStringLiteral("turn_thread")) {
      state.setObject(QStringLiteral("threads"), threadSizes(context));
    }
    const int setup = latheSetup(camData(state), camDefaultSetup());
    state.setChoice(QStringLiteral("setup"), setup > 0 ? QString::number(setup) : QString());
    // The tool of the panel's Side: the session has set a made default one
    // (Make Default) before this (mitcad#6329).
    state.setChoice(QStringLiteral("tool"),
                    defaultLatheTool(camData(state), setup, type, state.choice(QStringLiteral("side"))));
    if (type == QStringLiteral("turn_drill") && spotsWithTip(state)) {
      state.setChoice(QStringLiteral("depth_to"), QStringLiteral("tip"));
    }
    // A lathe whose first tool on the axis is a tap.
    if (type == QStringLiteral("turn_drill") && str(threadToolShape(state), "kind") == QStringLiteral("tap")) {
      state.setChoice(QStringLiteral("center_cycle"), QStringLiteral("tapping"));
    }
    qInfo().noquote() << QStringLiteral("CAM turning panel %1: setup %2, tool %3")
                             .arg(type, setup > 0 ? str(setupOf(camData(state), setup), "name") : QStringLiteral("none"),
                                  state.choice(QStringLiteral("tool")));
    if (type == QStringLiteral("turn_thread")) {
      startMadeThread(state, context, id, name);
      state.setObject(kThreadTyped, {});
      rememberByPanel(state);
      // The face selected before the panel opened.
      if (state.startsNewFeature()) {
        fillThreadFromFace(state, context, true);
      }
    }
  };
  def.modelChanged = [this, differs](CommandState& state, const CommandContext&) {
    *differs = ThreadDiffers();
    state.setObject(QStringLiteral("cam"), camPanelData());
  };
  def.load = [this, differs](const QJsonObject& op, CommandState& state, const CommandContext& context) {
    *differs = ThreadDiffers();
    state.setObject(QStringLiteral("edited"), op);
    state.setObject(QStringLiteral("cam"), camPanelData());
    state.setObject(QStringLiteral("threads"), threadSizes(context));
    state.setChoice(QStringLiteral("setup"), QString::number(op.value(QStringLiteral("setup_id")).toInt()));
    state.setText(QStringLiteral("name"), str(op, "name"));
    const QJsonObject kind = op.value(QStringLiteral("kind")).toObject();
    if (kind.contains(QStringLiteral("side"))) {
      state.setChoice(QStringLiteral("side"), str(kind, "side"));
    }
    state.setChoice(QStringLiteral("plunge"),
                    kind.contains(QStringLiteral("plunge")) ? str(kind, "plunge") : QStringLiteral("none"));
    if (const QJsonObject thread = kind.value(QStringLiteral("thread")).toObject(); !thread.isEmpty()) {
      state.setChoice(QStringLiteral("thread_standard"), str(thread, "standard"));
      state.setChoice(QStringLiteral("thread_size"), str(thread, "designation"));
    }
    for (const char* key : {"z_from", "z_to", "z", "pitch", "diameter", "diameter_end", "z_start", "z_end", "depth",
                            "tip_radius"}) {
      loadTurningValue(state, QString::fromLatin1(key), kind.value(QLatin1String(key)), ValueKind::Length, context);
    }
    Selection faces;
    for (const QJsonValue& input : op.value(QStringLiteral("inputs")).toArray()) {
      const QJsonObject picked = input.toObject();
      if (str(picked, "kind") == QStringLiteral("face")) {
        faces.append(SelectionItem{SelectKind::Face, str(picked, "body"), str(picked, "face"), QStringLiteral("cylinder"),
                                   str(picked, "occurrence")});
      }
    }
    state.setItems(QStringLiteral("face"), faces);
    state.setChoice(QStringLiteral("tool"), QString::number(op.value(QStringLiteral("tool")).toInt()));
    if (str(kind, "type") == QStringLiteral("turn_drill")) {
      // An operation from the API may leave its cycle out: by its tool.
      state.setChoice(QStringLiteral("center_cycle"),
                      str(kind, "cycle") == QStringLiteral("tapping") ||
                              str(threadToolShape(state), "kind") == QStringLiteral("tap")
                          ? QStringLiteral("tapping")
                          : QStringLiteral("drilling"));
    }
    state.setChoice(QStringLiteral("depth_to"),
                    kind.value(QStringLiteral("tip")).toBool() ? QStringLiteral("tip") : QStringLiteral("full"));
    state.setChoice(QStringLiteral("peck_cycle"),
                    kind.contains(QStringLiteral("peck")) ? str(kind, "peck") : QStringLiteral("auto"));
    const QJsonObject heights = op.value(QStringLiteral("heights")).toObject();
    loadTurningValue(state, QStringLiteral("clearance"), heights.value(QStringLiteral("clearance")), ValueKind::Length,
                     context);
    loadTurningValue(state, QStringLiteral("retract"), heights.value(QStringLiteral("retract")), ValueKind::Length,
                     context);
    loadTurningValue(state, QStringLiteral("spindle_rpm"),
                     op.value(QStringLiteral("cutting")).toObject().value(QStringLiteral("spindle_rpm")),
                     ValueKind::Unitless, context);
    const QJsonObject turning = op.value(QStringLiteral("turning")).toObject();
    const QJsonValue speed = turning.value(QStringLiteral("surface_speed"));
    if (speed.isDouble()) {
      state.setText(QStringLiteral("surface_speed"),
                    cam::surfaceSpeedFieldText(speed.toDouble(), context.lengthUnit()));
    } else if (speed.isString()) {
      state.setText(QStringLiteral("surface_speed"), cam::surfaceSpeedKept(speed.toString(), context.lengthUnit()));
    }
    loadTurningValue(state, QStringLiteral("max_rpm"), turning.value(QStringLiteral("max_rpm")), ValueKind::Unitless,
                     context);
    for (const char* key :
         {"feed_per_rev", "depth_of_cut", "peck", "stock_to_leave_z", "limit_from", "limit_to", "limit_x"}) {
      loadTurningValue(state, QString::fromLatin1(key), turning.value(QLatin1String(key)), ValueKind::Length, context);
    }
    state.setChecked(QStringLiteral("constant_rpm"), turning.value(QStringLiteral("constant_rpm")).toBool());
    state.setChoice(QStringLiteral("geometry"), turning.contains(QStringLiteral("profile"))
                                                    ? QString::number(turning.value(QStringLiteral("profile")).toInt())
                                                    : QStringLiteral("model"));
    state.setChecked(QStringLiteral("sub_spindle"), op.value(QStringLiteral("sub_spindle")).toBool());
    loadTurningValue(state, QStringLiteral("stock_to_leave"), op.value(QStringLiteral("stock_to_leave")),
                     ValueKind::Length, context);
    for (const char* key : {"spindle", "coolant"}) {
      const QString chosen = str(op, key);
      if (!chosen.isEmpty()) {
        state.setChoice(QString::fromLatin1(key), chosen);
      }
    }
    // The saved thread is the user's: another face gives its Z and X1 only.
    state.setObject(kThreadTyped, {});
    for (const char* id : {"side", "thread_standard", "thread_size", "pitch", "spindle"}) {
      setTypedThread(state, id, true);
    }
    rememberByPanel(state);
  };
  def.build = [type](const CommandState& state, const CommandContext& context) -> Built {
    if (setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt()).isEmpty()) {
      return Built::failure(MainWindow::tr("Add a setup on a lathe first: New Setup with a lathe as its machine."),
                            QStringLiteral("setup"));
    }
    QString why;
    QString input;
    const QJsonObject fields = turningFields(state, type, context.lengthUnit(), &why, &input);
    if (!why.isEmpty()) {
      return Built::failure(why, input);
    }
    return Built::of(fields);
  };
  def.accept = [this, type](const CommandState& state, const CommandContext&) {
    const bool done = acceptCamTurning(state, type);
    if (!done) {
      // Geometry's Edit… waits for an OK that did not happen: the panel
      // stays open and says why, nothing opens after it.
      m_camProfileAfterSetup = 0;
      m_camProfileAfter = 0;
    }
    return done;
  };
  // X2 and the depth left empty show what the model will take (mitcad#2782);
  // their functions read the thread table and the panel's own values only.
  def.autoTextsFollowInputs = type == QStringLiteral("turn_thread");
  def.ended = [this](bool committed) {
    m_camEditedOperation = 0;
    drawCamScene();
    // Confirmed through Geometry's Edit… (mitcad#2767): Points Profile on
    // the profile, then this operation again.
    const int setup = m_camProfileAfterSetup;
    const int profile = m_camProfileAfter;
    m_camProfileAfterSetup = 0;
    m_camProfileAfter = 0;
    if (committed && profile > 0) {
      const int operation = m_camLastTurning;
      QTimer::singleShot(0, this, [this, setup, profile, operation] { openPointsProfile(setup, profile, operation); });
    }
  };
  return def;
}

bool MainWindow::acceptCamTurning(const CommandState& state, const QString& type) {
  QString why;
  QString input;
  const QJsonObject fields = turningFields(state, type, lengthUnit(), &why, &input);
  if (!why.isEmpty()) {
    showHint(why);
    return false;
  }
  const int setup = state.choice(QStringLiteral("setup")).toInt();
  if (setup <= 0) {
    showHint(tr("Add a setup on a lathe first: New Setup with a lathe as its machine."));
    return false;
  }
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  if (!edited.isEmpty()) {
    const int id = idOf(edited);
    QJsonObject edit{{QStringLiteral("cmd"), QStringLiteral("cam_operation_edit")},
                     {QStringLiteral("operation"), id},
                     {QStringLiteral("changes"), fields}};
    // Into another setup (last there) when one was chosen, in the same
    // command: the tool and the points profile of the panel are that
    // setup's (mitcad#6641).
    if (setup != edited.value(QStringLiteral("setup_id")).toInt()) {
      edit.insert(QStringLiteral("setup"), setup);
    }
    if (!runModelCommand(edit)) {
      qInfo().noquote() << QStringLiteral("CAM operation refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    m_camCurrentSetup = setup;
    m_camLastTurning = id;
    qInfo().noquote() << QStringLiteral("CAM operation edited: %1 in %2")
                             .arg(str(m_snapshot.camOperation(id), "name"), str(m_snapshot.camSetup(setup), "name"));
    return true;
  }
  QJsonObject result;
  if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("cam_operation_add")},
                        {QStringLiteral("setup"), setup},
                        {QStringLiteral("operation"), fields}},
                       &result)) {
    qInfo().noquote() << QStringLiteral("CAM operation refused: %1").arg(logname::text(m_lastError));
    return false;
  }
  m_camCurrentSetup = setup;
  const int id = result.value(QStringLiteral("operation")).toInt();
  m_camLastTurning = id;
  qInfo().noquote() << QStringLiteral("CAM operation added: %1 to %2")
                           .arg(str(m_snapshot.camOperation(id), "name"), str(m_snapshot.camSetup(setup), "name"));
  return true;
}

// Geometry's Edit… in Turn Roughing and Turn Finishing (mitcad#2767): the
// panel is confirmed as OK confirms it, nothing typed in it lost; when it
// cannot be, it stays open and says why. Once it has closed, its ended()
// opens Points Profile on the profile (openPointsProfile).
void MainWindow::editPointsProfileOf(int setup, int profile) {
  if (setup <= 0 || profile <= 0) {
    return;
  }
  // After the button's click has returned: the panel goes with the commit.
  QTimer::singleShot(0, this, [this, setup, profile] {
    if (m_session == nullptr) {
      return;
    }
    m_camLastTurning = 0;
    m_camProfileAfterSetup = setup;
    m_camProfileAfter = profile;
    if (!m_session->commit()) {
      m_camProfileAfterSetup = 0;
      m_camProfileAfter = 0;
    }
  });
}

// A points profile's Browser row (Edit, double-click): Points Profile on it.
void MainWindow::editCamPointsProfile(int setup, int profile) {
  openPointsProfile(setup, profile, 0);
}

// Points Profile on a setup's profile; when it closes (OK or Cancel), the
// operation `reopen` opens again for editing (none: 0).
void MainWindow::openPointsProfile(int setup, int profile, int reopen) {
  if (m_mode != Mode::Idle || setup <= 0 || profile <= 0) {
    return;
  }
  const QString id = QStringLiteral("make.cam_points_profile");
  // Set once the panel is open: a command that does not start calls back
  // at once, and then nothing opens again.
  const auto started = std::make_shared<bool>(false);
  startCommand(id, Selection(), [this, reopen, started](bool) {
    if (*started && reopen > 0) {
      QTimer::singleShot(0, this, [this, reopen] { editCamOperation(reopen); });
    }
  });
  *started = m_mode == Mode::Command && m_session != nullptr && m_session->def().id == id;
  if (!*started) {
    return;
  }
  chooseInCommand(id, QStringLiteral("setup"), QString::number(setup));
  chooseInCommand(id, QStringLiteral("profile"), QString::number(profile));
  if (reopen > 0) {
    qInfo().noquote() << QStringLiteral("CAM points profile opened from operation %1: profile %2").arg(reopen).arg(profile);
  } else {
    qInfo().noquote() << QStringLiteral("CAM points profile opened from the Browser: profile %1").arg(profile);
  }
}

} // namespace mitcad
