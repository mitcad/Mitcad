// SPDX-License-Identifier: MIT
// Router Edge milling in the application (mitcad#2604, step 7; docs/cam.md
// "Router Edge milling", app/COMMANDS.md "Router Edge Milling"): the CNC
// group's panel that adds (or, from a Browser row, edits) a milling
// operation running one of the design's Router Edges with the same router
// bit. It picks nothing in the view: the edges or the path, the depth and
// the bit are the Router Edge's, so nothing is chosen twice. Tool left at
// the Router Edge's bit lets the model take the router bit of the setup's
// machine that cuts as the Router Edge's does. OK runs cam_operation_add
// (or cam_operation_edit), one undo step.
//
// Messages a person sees say what is wrong in words; the log lines carry
// the names and numbers UI tests read.
#include "../MainWindow.hpp"
#include "../framework/Json.hpp"

#include <algorithm>
#include <cmath>
#include <initializer_list>
#include <utility>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QtLogging>

#include "../commands/CommandSupport.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../mcp/LogNames.hpp"
#include "CamPanelTabs.hpp"
#include "CamToolpaths.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kMainWindowCamRouterChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "The Router Edge's bit"),
    QT_TRANSLATE_NOOP("Choice", "Clockwise"),
    QT_TRANSLATE_NOOP("Choice", "Counterclockwise"),
    QT_TRANSLATE_NOOP("Choice", "Flood"),
    QT_TRANSLATE_NOOP("Choice", "Off"),
};

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

const QString kRouterEdgeType = QStringLiteral("router_edge");

// The Tool choice that leaves the bit to the model: the router bit of the
// setup's machine like the Router Edge's.
const QString kItsBit = QStringLiteral("auto");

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

// The setups on a mill (a router): the ones Router Edge milling goes into.
Choices millSetups(const QJsonObject& data) {
  Choices choices;
  for (const QJsonValue& value : data.value(QStringLiteral("setups")).toArray()) {
    const int id = idOf(value.toObject());
    if (!isLathe(data, id)) {
      choices.append(qMakePair(QString::number(id), str(value.toObject(), "name")));
    }
  }
  return choices;
}

// The router bits of the setup's machine, after the choice that lets the
// model take the one like the Router Edge's.
Choices routerTools(const QJsonObject& data, int setup) {
  // In the interface language: the panel shows this list as it is
  // (mitcad#3938); the machine's bits under their names.
  Choices choices{qMakePair(kItsBit, QCoreApplication::translate("Choice", "The Router Edge's bit"))};
  const QJsonArray tools = machineOf(data, str(setupOf(data, setup), "machine"))
                               .value(QStringLiteral("tools"))
                               .toObject()
                               .value(QStringLiteral("tools"))
                               .toArray();
  for (const QJsonValue& value : tools) {
    const QJsonObject tool = value.toObject();
    if (str(tool.value(QStringLiteral("shape")).toObject(), "kind") != QStringLiteral("router")) {
      continue;
    }
    const int number = tool.value(QStringLiteral("number")).toInt();
    choices.append(qMakePair(QString::number(number), QStringLiteral("%1: %2").arg(number).arg(str(tool, "name"))));
  }
  return choices;
}

// A value input as the model takes it (see MainWindowCam.cpp's camValue).
QJsonValue routerValue(const CommandState& state, const QString& id, ValueKind kind, const QString& label, QString* why) {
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

void loadRouterValue(CommandState& state, const QString& id, const QJsonValue& value, ValueKind kind,
                     const CommandContext& context) {
  if (value.isString()) {
    state.setText(id, value.toString());
  } else if (value.isDouble()) {
    state.setText(id, kind == ValueKind::Length ? cmd::lengthText(value.toDouble(), context)
                                                : cam::shortNumber(value.toDouble()));
  }
}

// The fields of cam_operation_add's `operation` (and cam_operation_edit's
// changes) from the panel; empty with `why` when not complete.
QJsonObject routerFields(const CommandState& state, QString* why, QString* input) {
  const bool edit = !state.object(QStringLiteral("edited")).isEmpty();
  if (setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt()).isEmpty()) {
    *why = MainWindow::tr("Add a setup on a router first: New Setup with a milling machine.");
    *input = QStringLiteral("setup");
    return {};
  }
  const QString feature = state.choice(QStringLiteral("router_edge"));
  if (feature.isEmpty()) {
    *why = MainWindow::tr("Make a Router Edge first (Solid tab, Modify group): this operation mills its cut.");
    *input = QStringLiteral("router_edge");
    return {};
  }
  QJsonObject op;
  const QString name = state.text(QStringLiteral("name")).trimmed();
  if (!name.isEmpty()) {
    op.insert(QStringLiteral("name"), name);
  }
  op.insert(QStringLiteral("kind"),
            QJsonObject{{QStringLiteral("type"), kRouterEdgeType}, {QStringLiteral("feature"), feature}});
  // Left at the Router Edge's bit, the tool of a new operation and of one
  // edited into another setup is the model's choice; an edit in its own
  // setup keeps the tool it has.
  const QString tool = state.choice(QStringLiteral("tool"));
  if (!tool.isEmpty() && tool != kItsBit) {
    op.insert(QStringLiteral("tool"), tool.toInt());
  }
  const auto value = [&](const char* id, ValueKind kind, const QString& label) {
    QString problem;
    const QJsonValue v = routerValue(state, QString::fromLatin1(id), kind, label, &problem);
    if (!problem.isEmpty() && why->isEmpty()) {
      *why = problem;
      *input = QString::fromLatin1(id);
    }
    return v;
  };
  // An object of the values given; an edit sends it whole (its empty
  // values back to their defaults).
  const auto group = [&](const char* key,
                         std::initializer_list<std::pair<const char*, std::pair<ValueKind, QString>>> fields) {
    QJsonObject out;
    for (const auto& [id, about] : fields) {
      const QJsonValue v = value(id, about.first, about.second);
      if (!v.isNull()) {
        out.insert(QLatin1String(id), v);
      }
    }
    if (!out.isEmpty() || edit) {
      op.insert(QLatin1String(key), out);
    }
  };
  group("depths", {{"step_down", {ValueKind::Length, MainWindow::tr("Step Down")}}});
  group("heights", {{"clearance", {ValueKind::Length, MainWindow::tr("Clearance Height")}},
                    {"retract", {ValueKind::Length, MainWindow::tr("Retract Height")}}});
  group("cutting", {{"spindle_rpm", {ValueKind::Unitless, MainWindow::tr("Spindle Speed (rpm)")}},
                    {"feed", {ValueKind::Length, MainWindow::tr("Feed per Minute")}},
                    {"plunge_feed", {ValueKind::Length, MainWindow::tr("Plunge Feed per Minute")}}});
  op.insert(QStringLiteral("spindle"), state.choice(QStringLiteral("spindle")));
  op.insert(QStringLiteral("coolant"), state.choice(QStringLiteral("coolant")));
  if (!why->isEmpty()) {
    return {};
  }
  return op;
}

} // namespace

// The design's Router Edges, in timeline order.
QVector<QPair<QString, QString>> MainWindow::camRouterEdges() const {
  QVector<QPair<QString, QString>> out;
  for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
    if (feature.type == kRouterEdgeType) {
      out.append(qMakePair(feature.uid, feature.name));
    }
  }
  return out;
}

CommandDef MainWindow::camRouterEdgeCommand() {
  CommandDef def;
  def.id = QStringLiteral("make.cam_router_edge");
  def.name = tr("Router Edge Milling");
  def.icon = QStringLiteral("router_edge");
  def.tooltip = tr("Adds a cut that runs a Router Edge's edges or path with its own router bit");
  def.keywords = {QStringLiteral("cam"),    QStringLiteral("cnc"),     QStringLiteral("toolpath"),
                  QStringLiteral("router"), QStringLiteral("profile"), QStringLiteral("roundover"),
                  QStringLiteral("ogee"),   QStringLiteral("dovetail"), QStringLiteral("molding"),
                  QStringLiteral("operation")};
  def.editedKind = QStringLiteral("CAM operation");
  def.enabled = [this] { return !m_snapshot.camSetups.isEmpty(); };
  // Another setup: a tool its machine does not have goes back to the
  // Router Edge's bit.
  const auto setupChanged = [](CommandState& state, const CommandContext&) {
    const Choices tools = routerTools(camData(state), state.choice(QStringLiteral("setup")).toInt());
    const QString tool = state.choice(QStringLiteral("tool"));
    const bool kept = std::any_of(tools.cbegin(), tools.cend(), [&](const auto& choice) { return choice.first == tool; });
    if (!kept) {
      state.setChoice(QStringLiteral("tool"), kItsBit);
    }
  };
  const auto fromDefaults = [](const CommandState&, const CommandContext&) { return QString(); };
  def.inputs = {
      choiceInput(QStringLiteral("setup"), tr("Setup"), {}, QString()).withoutMakeDefault()
          .withChoices([](const CommandState& state) { return millSetups(camData(state)); })
          .withOnChange(setupChanged)
          .withTooltip(tr("A setup on a router the operation belongs to")),
      textInput(QStringLiteral("name"), tr("Name")).withTooltip(tr("Empty: the kind and a number")),
      // One of this design's: no Make Default (mitcad#6332).
      choiceInput(QStringLiteral("router_edge"), tr("Router Edge"), {}, QString()).withoutMakeDefault()
          .withChoices([this](const CommandState&) { return camRouterEdges(); })
          .withTooltip(tr("The Router Edge whose cut is milled: its edges or path, its depth and its bit")),
      choiceInput(QStringLiteral("tool"), tr("Tool"), {}, kItsBit).withoutMakeDefault()
          .withChoices([](const CommandState& state) {
            return routerTools(camData(state), state.choice(QStringLiteral("setup")).toInt());
          })
          .withTooltip(tr("A router bit of the setup's machine with the Router Edge's profile and sizes")),
      valueInput(QStringLiteral("step_down"), tr("Step Down"), ValueKind::Length, QString())
          .withHeading(tr("Passes"))
          .withAuto(fromDefaults)
          .withTooltip(tr("The deepest pass; empty: the whole depth at once, as a dovetail bit always cuts it")),
      valueInput(QStringLiteral("clearance"), tr("Clearance Height"), ValueKind::Length, QString())
          .withHeading(tr("Heights"))
          .withAuto(fromDefaults)
          .withTooltip(tr("Where the bit travels between cuts")),
      valueInput(QStringLiteral("retract"), tr("Retract Height"), ValueKind::Length, QString())
          .withAuto(fromDefaults)
          .withTooltip(tr("Where the bit comes down to before it plunges")),
      valueInput(QStringLiteral("spindle_rpm"), tr("Spindle Speed (rpm)"), ValueKind::Unitless, QString())
          .withHeading(tr("Speeds and Feeds"))
          .withAuto(fromDefaults)
          .withTooltip(tr("Empty: the tool's")),
      valueInput(QStringLiteral("feed"), tr("Feed per Minute"), ValueKind::Length, QString())
          .withAuto(fromDefaults)
          .withTooltip(tr("Empty: the tool's")),
      valueInput(QStringLiteral("plunge_feed"), tr("Plunge Feed per Minute"), ValueKind::Length, QString())
          .withAuto(fromDefaults)
          .withTooltip(tr("Empty: the tool's")),
      choiceInput(QStringLiteral("spindle"), tr("Spindle"),
                  {{QStringLiteral("cw"), QStringLiteral("Clockwise")},
                   {QStringLiteral("ccw"), QStringLiteral("Counterclockwise")}},
                  QStringLiteral("cw"))
          .withTooltip(tr("Which way the spindle turns while the operation cuts")),
      choiceInput(QStringLiteral("coolant"), tr("Coolant"),
                  {{QStringLiteral("off"), QStringLiteral("Off")}, {QStringLiteral("flood"), QStringLiteral("Flood")}},
                  QStringLiteral("off"))
          .withTooltip(tr("Flood: coolant on the cut while it cuts. Off: none")),
  };
  def.init = [this](CommandState& state, const CommandContext&) {
    state.setObject(QStringLiteral("cam"), camPanelData());
    const Choices setups = millSetups(camData(state));
    QString setup;
    for (const auto& choice : setups) {
      if (choice.first.toInt() == camDefaultSetup()) {
        setup = choice.first;
      }
    }
    if (setup.isEmpty() && !setups.isEmpty()) {
      setup = setups.first().first;
    }
    state.setChoice(QStringLiteral("setup"), setup);
    // The last Router Edge made, the one most likely milled next.
    const QVector<QPair<QString, QString>> edges = camRouterEdges();
    state.setChoice(QStringLiteral("router_edge"), edges.isEmpty() ? QString() : edges.last().first);
    state.setChoice(QStringLiteral("tool"), kItsBit);
    qInfo().noquote() << QStringLiteral("CAM router edge panel: setup %1, Router Edge %2")
                             .arg(setup.isEmpty() ? QStringLiteral("none")
                                                  : str(setupOf(camData(state), setup.toInt()), "name"),
                                  edges.isEmpty() ? QStringLiteral("none") : edges.last().second);
  };
  def.modelChanged = [this](CommandState& state, const CommandContext&) {
    state.setObject(QStringLiteral("cam"), camPanelData());
  };
  def.load = [this](const QJsonObject& op, CommandState& state, const CommandContext& context) {
    state.setObject(QStringLiteral("edited"), op);
    state.setObject(QStringLiteral("cam"), camPanelData());
    state.setChoice(QStringLiteral("setup"), QString::number(op.value(QStringLiteral("setup_id")).toInt()));
    state.setText(QStringLiteral("name"), str(op, "name"));
    state.setChoice(QStringLiteral("router_edge"), str(op.value(QStringLiteral("kind")).toObject(), "feature"));
    state.setChoice(QStringLiteral("tool"), QString::number(op.value(QStringLiteral("tool")).toInt()));
    loadRouterValue(state, QStringLiteral("step_down"),
                    op.value(QStringLiteral("depths")).toObject().value(QStringLiteral("step_down")),
                    ValueKind::Length, context);
    const QJsonObject heights = op.value(QStringLiteral("heights")).toObject();
    for (const char* key : {"clearance", "retract"}) {
      loadRouterValue(state, QString::fromLatin1(key), heights.value(QLatin1String(key)), ValueKind::Length, context);
    }
    const QJsonObject cutting = op.value(QStringLiteral("cutting")).toObject();
    loadRouterValue(state, QStringLiteral("spindle_rpm"), cutting.value(QStringLiteral("spindle_rpm")),
                    ValueKind::Unitless, context);
    for (const char* key : {"feed", "plunge_feed"}) {
      loadRouterValue(state, QString::fromLatin1(key), cutting.value(QLatin1String(key)), ValueKind::Length, context);
    }
    for (const char* key : {"spindle", "coolant"}) {
      const QString chosen = str(op, key);
      if (!chosen.isEmpty()) {
        state.setChoice(QString::fromLatin1(key), chosen);
      }
    }
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    QString why;
    QString input;
    const QJsonObject fields = routerFields(state, &why, &input);
    if (!why.isEmpty()) {
      return Built::failure(why, input);
    }
    return Built::of(fields);
  };
  def.accept = [this](const CommandState& state, const CommandContext&) { return acceptCamRouterEdge(state); };
  def.ended = [this](bool) {
    m_camEditedOperation = 0;
    drawCamScene();
  };
  cam::tabRouterEdgePanel(def);
  return def;
}

bool MainWindow::acceptCamRouterEdge(const CommandState& state) {
  QString why;
  QString input;
  const QJsonObject fields = routerFields(state, &why, &input);
  if (!why.isEmpty()) {
    showHint(why);
    return false;
  }
  const int setup = state.choice(QStringLiteral("setup")).toInt();
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  if (!edited.isEmpty()) {
    const int id = idOf(edited);
    QJsonObject edit{{QStringLiteral("cmd"), QStringLiteral("cam_operation_edit")},
                     {QStringLiteral("operation"), id},
                     {QStringLiteral("changes"), fields}};
    // Into another setup (last there) when one was chosen, in the same
    // command: the tool is that setup's machine's (mitcad#6642).
    if (setup != edited.value(QStringLiteral("setup_id")).toInt()) {
      edit.insert(QStringLiteral("setup"), setup);
    }
    if (!runModelCommand(edit)) {
      qInfo().noquote() << QStringLiteral("CAM operation refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    m_camCurrentSetup = setup;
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
  const QJsonObject added = m_snapshot.camOperation(id);
  qInfo().noquote() << QStringLiteral("CAM operation added: %1 to %2 with tool %3")
                           .arg(str(added, "name"), str(m_snapshot.camSetup(setup), "name"))
                           .arg(added.value(QStringLiteral("tool")).toInt());
  return true;
}

} // namespace mitcad
