// SPDX-License-Identifier: MIT
// Print Strength studies in the Simulate workspace (mitcad#5986,
// app/COMMANDS.md "The Simulate workspace: Print Strength"): Print Settings,
// the study's print values with where each comes from (an empty field shows
// the body's print settings' value, a typed one is the study's own), and Use
// in Print Settings, which writes the study's own values into the first
// body's print settings in one undo step (an optimized infill's zones too,
// mitcad#6068, MainWindowSimulateInfill.cpp).

#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../print/PatternIcons.hpp"
#include "../mcp/LogNames.hpp"

#include <cmath>
#include <exception>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

// The choices' labels, given in English to the panels, which translate
// them in the "Choice" context.
[[maybe_unused]] const char* const kPrintChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "From Print Settings"), QT_TRANSLATE_NOOP("Choice", "From Print Orientation"),
    QT_TRANSLATE_NOOP("Choice", "Gyroid"),              QT_TRANSLATE_NOOP("Choice", "Cubic"),
    QT_TRANSLATE_NOOP("Choice", "Grid"),                QT_TRANSLATE_NOOP("Choice", "Rectilinear"),
    QT_TRANSLATE_NOOP("Choice", "Line"),                QT_TRANSLATE_NOOP("Choice", "Triangles"),
    QT_TRANSLATE_NOOP("Choice", "Stars"),               QT_TRANSLATE_NOOP("Choice", "Concentric"),
    QT_TRANSLATE_NOOP("Choice", "Custom")};

// "From the print settings" in a choice: no value of the study's own.
const QString kFromBody = QStringLiteral("");
// A study's own value the choices do not list, kept as it is.
const QString kCustom = QStringLiteral("custom");

// The value fields: the study's key, whether it is a length (mm) or a
// whole number, and the print settings key Use in Print Settings writes.
struct PrintField {
  const char* id;
  bool length;
  bool count;
  const char* printKey;
};
const PrintField kPrintFields[] = {
    {"layer_height", true, false, "layer_height"},     {"line_width", true, false, "extrusion_width"},
    {"wall_loops", false, true, "perimeters"},         {"top_layers", false, true, "top_solid_layers"},
    {"bottom_layers", false, true, "bottom_solid_layers"}, {"infill_density", false, false, "fill_density"}};

const QStringList kPatterns = {QStringLiteral("gyroid"),      QStringLiteral("cubic"), QStringLiteral("grid"),
                               QStringLiteral("rectilinear"), QStringLiteral("line"),  QStringLiteral("triangles"),
                               QStringLiteral("stars"),       QStringLiteral("concentric")};

QString printNumber(double value) { return QString::number(value, 'g', 12); }

bool isPrintStrength(const QJsonObject& study) { return str(study, "kind") == QStringLiteral("print_strength"); }

// A value input's text typed and a finite number.
bool typedNumber(const CommandState& state, const QString& id) {
  return !state.text(id).trimmed().isEmpty() && std::isfinite(state.value(id));
}

// An axis's name of a direction along an axis ("z", "-x"), else empty.
QString axisOf(const QJsonArray& direction) {
  if (direction.size() != 3) {
    return QString();
  }
  const char* const names[] = {"x", "y", "z"};
  for (int k = 0; k < 3; ++k) {
    const double along = direction.at(k).toDouble();
    const double others = std::abs(direction.at((k + 1) % 3).toDouble()) + std::abs(direction.at((k + 2) % 3).toDouble());
    if (others < 1e-9 && along != 0.0) {
      return (along < 0.0 ? QStringLiteral("-") : QString()) + QString::fromLatin1(names[k]);
    }
  }
  return QString();
}

QJsonArray directionOfAxis(const QString& axis) {
  const double sign = axis.startsWith(QLatin1Char('-')) ? -1.0 : 1.0;
  const QChar name = axis.isEmpty() ? QLatin1Char('z') : axis.back();
  return {name == QLatin1Char('x') ? sign : 0.0, name == QLatin1Char('y') ? sign : 0.0,
          name == QLatin1Char('z') ? sign : 0.0};
}

// A value of the simulation_print query as the panel shows it.
QString shownValue(const QJsonValue& value, bool length) {
  if (value.isDouble()) {
    return printNumber(value.toDouble()) + (length ? QStringLiteral(" mm") : QString());
  }
  if (value.isString()) {
    return value.toString();
  }
  if (value.isArray()) {
    const QString axis = axisOf(value.toArray());
    if (!axis.isEmpty()) {
      return axis.startsWith(QLatin1Char('-')) ? QStringLiteral("−") + axis.mid(1).toUpper()
                                               : QStringLiteral("+") + axis.toUpper();
    }
    QStringList parts;
    for (const QJsonValue& part : value.toArray()) {
      parts << printNumber(part.toDouble());
    }
    return parts.join(QStringLiteral(", "));
  }
  return QString();
}

} // namespace

CommandDef MainWindow::simulationPrintSettingsCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.print_settings");
  def.name = tr("Print Settings");
  def.icon = QStringLiteral("print-settings");
  def.tooltip = tr("Shows the print values the study solves with and where each comes from");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("print"), QStringLiteral("3d print"),
                  QStringLiteral("layer"),      QStringLiteral("infill"), QStringLiteral("walls"),
                  QStringLiteral("fdm")};
  // An empty field shows the body's print settings' value (its tooltip
  // says where it comes from); a typed value is the study's own.
  const auto bodyValue = [](const QString& id, bool length) {
    return [id, length](const CommandState& state, const CommandContext&) {
      const QJsonObject values = state.object(QStringLiteral("print")).value(QStringLiteral("values")).toObject();
      return shownValue(values.value(id).toObject().value(QStringLiteral("body")), length);
    };
  };
  const auto bodySource = [](const QString& id) {
    return [id](const CommandState& state, const CommandContext&) {
      const QJsonObject values = state.object(QStringLiteral("print")).value(QStringLiteral("values")).toObject();
      // The body's Infill Zones over its density (mitcad#6068).
      const QJsonObject zones = state.object(QStringLiteral("print")).value(QStringLiteral("infill_zones")).toObject();
      if (id == QStringLiteral("infill_density") && !zones.isEmpty()) {
        return tr("From the body's print settings; %1 has its own infill in zones").arg(str(zones, "name"));
      }
      return values.value(id).toObject().value(QStringLiteral("body")).isNull()
                 ? tr("The body's print settings give none: type the study's own")
                 : tr("From the body's print settings");
    };
  };
  const auto ownNote = [](const QString& id) {
    return [id](const CommandState& state, const CommandContext&) {
      return state.text(id).trimmed().isEmpty() ? QString() : tr("The study's own value");
    };
  };
  const auto field = [&](const QString& id, const QString& label, ValueKind kind, const QString& tooltip,
                         bool length) {
    return valueInput(id, label, kind, QString())
        .withAutoFromModel(bodyValue(id, length))
        .withAutoSource(bodySource(id))
        .withRowNote(ownNote(id))
        .withTooltip(tooltip);
  };
  def.inputs = {
      field(QStringLiteral("layer_height"), tr("Layer Height"), ValueKind::Length,
            tr("The layers' height; empty: the body's print settings'"), true)
          .withHeading(tr("Shell")),
      field(QStringLiteral("line_width"), tr("Line Width"), ValueKind::Length,
            tr("The lines' width; empty: the body's print settings'"), true),
      field(QStringLiteral("wall_loops"), tr("Wall Loops"), ValueKind::Unitless,
            tr("The walls' lines along the sides; empty: the body's print settings'"), false),
      field(QStringLiteral("top_layers"), tr("Top Layers"), ValueKind::Unitless,
            tr("The solid layers under the top faces; empty: the body's print settings'"), false),
      field(QStringLiteral("bottom_layers"), tr("Bottom Layers"), ValueKind::Unitless,
            tr("The solid layers over the bottom faces; empty: the body's print settings'"), false),
      field(QStringLiteral("infill_density"), tr("Infill (%)"), ValueKind::Unitless,
            tr("The infill's density; empty: the body's print settings'"), false)
          .withHeading(tr("Infill")),
      choiceInput(QStringLiteral("infill_pattern"), tr("Infill Pattern"),
                  {{kFromBody, QStringLiteral("From Print Settings")},
                   {QStringLiteral("gyroid"), QStringLiteral("Gyroid")},
                   {QStringLiteral("cubic"), QStringLiteral("Cubic")},
                   {QStringLiteral("grid"), QStringLiteral("Grid")},
                   {QStringLiteral("rectilinear"), QStringLiteral("Rectilinear")},
                   {QStringLiteral("line"), QStringLiteral("Line")},
                   {QStringLiteral("triangles"), QStringLiteral("Triangles")},
                   {QStringLiteral("stars"), QStringLiteral("Stars")},
                   {QStringLiteral("concentric"), QStringLiteral("Concentric")},
                   {kCustom, QStringLiteral("Custom")}},
                  kFromBody)
          // The print settings' icons of the same patterns (mitcad#7112).
          .withChoiceIcon([](const QString& pattern) {
            return ChoiceIcon{pattern == kCustom ? QString() : printPatternIcon(pattern), QString()};
          })
          .withTooltip(tr("The infill's pattern: its stiffness and strength are estimates, for its weakest direction")),
      choiceInput(QStringLiteral("build_direction"), tr("Build Direction"),
                  {{kFromBody, QStringLiteral("From Print Orientation")},
                   {QStringLiteral("z"), QStringLiteral("+Z")},
                   {QStringLiteral("-z"), QStringLiteral("−Z")},
                   {QStringLiteral("x"), QStringLiteral("+X")},
                   {QStringLiteral("-x"), QStringLiteral("−X")},
                   {QStringLiteral("y"), QStringLiteral("+Y")},
                   {QStringLiteral("-y"), QStringLiteral("−Y")},
                   {kCustom, QStringLiteral("Custom")}},
                  kFromBody)
          .withHeading(tr("Layers"))
          .withTooltip(tr("The direction the layers stack along: the body's print orientation's, else +Z")),
      valueInput(QStringLiteral("shear_strength_z"), tr("Layer Shear Strength (MPa)"), ValueKind::Unitless, QString())
          .withAutoFromModel([](const CommandState& state, const CommandContext&) {
            return shownValue(
                state.object(QStringLiteral("print")).value(QStringLiteral("shear_strength_z")).toObject().value(
                    QStringLiteral("body")),
                false);
          })
          .withAutoSource([](const CommandState&, const CommandContext&) {
            return tr("an estimate: 0.6 times the material's tensile strength across the layers");
          })
          .withRowNote(ownNote(QStringLiteral("shear_strength_z")))
          .withTooltip(tr("The shear strength along the layers; empty: an estimate, "
                          "0.6 times the tensile strength across them")),
  };
  def.enabled = [this] { return isPrintStrength(m_snapshot.simulationStudy(simulationStudy())); };
  def.init = [this](CommandState& state, const CommandContext&) {
    const QJsonObject study = m_snapshot.simulationStudy(simulationStudy());
    const QString name = str(study, "name");
    state.setObject(QStringLiteral("study"), study);
    QJsonObject print;
    try {
      print = queryObject({{QStringLiteral("query"), QStringLiteral("simulation_print")},
                           {QStringLiteral("study"), name}});
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation print values not read: %1").arg(logname::text(errorText(e)));
    }
    state.setObject(QStringLiteral("print"), print);
    const QJsonObject values = print.value(QStringLiteral("values")).toObject();
    const QJsonObject own = study.value(QStringLiteral("print")).toObject();
    for (const PrintField& f : kPrintFields) {
      const QString id = QString::fromLatin1(f.id);
      if (own.contains(id)) {
        state.setText(id, shownValue(own.value(id), f.length));
      }
    }
    if (own.contains(QStringLiteral("shear_strength_z"))) {
      state.setText(QStringLiteral("shear_strength_z"), shownValue(own.value(QStringLiteral("shear_strength_z")), false));
    }
    if (own.contains(QStringLiteral("infill_pattern"))) {
      const QString pattern = str(own, "infill_pattern").toLower();
      state.setChoice(QStringLiteral("infill_pattern"), kPatterns.contains(pattern) ? pattern : kCustom);
    }
    if (own.contains(QStringLiteral("build_direction"))) {
      const QString axis = axisOf(own.value(QStringLiteral("build_direction")).toArray());
      state.setChoice(QStringLiteral("build_direction"), axis.isEmpty() ? kCustom : axis);
    }
    // "Simulation print settings panel: PrintStrength1: layer_height 0.2
    // body, ..., build_direction +Z orientation".
    QStringList shown;
    for (const char* key : {"layer_height", "line_width", "wall_loops", "top_layers", "bottom_layers", "infill_density",
                            "infill_pattern", "build_direction"}) {
      const QJsonObject value = values.value(QLatin1String(key)).toObject();
      shown << QStringLiteral("%1 %2 %3")
                   .arg(QString::fromLatin1(key), shownValue(value.value(QStringLiteral("value")), false),
                        str(value, "from"));
    }
    qInfo().noquote() << QStringLiteral("Simulation print settings panel: %1: %2").arg(name, shown.join(QStringLiteral(", ")));
  };
  def.build = [](const CommandState&, const CommandContext&) -> Built { return Built::of(QJsonObject()); };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    const QJsonObject study = state.object(QStringLiteral("study"));
    const QString name = str(study, "name");
    const QJsonObject before = study.value(QStringLiteral("print")).toObject();
    QJsonObject print;
    for (const PrintField& f : kPrintFields) {
      const QString id = QString::fromLatin1(f.id);
      if (!typedNumber(state, id)) {
        continue;
      }
      const double value = state.value(id);
      if (f.count) {
        print.insert(id, static_cast<qint64>(std::llround(value)));
      } else {
        print.insert(id, value);
      }
    }
    if (typedNumber(state, QStringLiteral("shear_strength_z"))) {
      print.insert(QStringLiteral("shear_strength_z"), state.value(QStringLiteral("shear_strength_z")));
    }
    const QString pattern = state.choice(QStringLiteral("infill_pattern"));
    if (pattern == kCustom) {
      if (before.contains(QStringLiteral("infill_pattern"))) {
        print.insert(QStringLiteral("infill_pattern"), before.value(QStringLiteral("infill_pattern")));
      }
    } else if (!pattern.isEmpty()) {
      print.insert(QStringLiteral("infill_pattern"), pattern);
    }
    const QString build = state.choice(QStringLiteral("build_direction"));
    if (build == kCustom) {
      if (before.contains(QStringLiteral("build_direction"))) {
        print.insert(QStringLiteral("build_direction"), before.value(QStringLiteral("build_direction")));
      }
    } else if (!build.isEmpty()) {
      print.insert(QStringLiteral("build_direction"), directionOfAxis(build));
    }
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                              {QStringLiteral("name"), name},
                              {QStringLiteral("print"), print}};
    if (!runModelCommand(command)) {
      qInfo().noquote() << QStringLiteral("Simulation print settings refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    qInfo().noquote() << QStringLiteral("Simulation print settings of %1: %2").arg(name, QString::fromUtf8(compactJson(print)));
    return true;
  };
  return def;
}

void MainWindow::registerSimulatePrintCommands() {
  m_registry->add(simulationPrintSettingsCommand());
  m_registry->add(simulationInfillCommand());
  CommandDef use;
  use.id = QStringLiteral("simulate.use_print_settings");
  use.name = tr("Use in Print Settings");
  use.icon = QStringLiteral("print-process");
  use.tooltip = tr("Writes the study's print values and infill zones into the body's settings");
  use.kind = CommandDef::Kind::Action;
  use.mode = CommandDef::Mode::Model;
  use.keywords = {QStringLiteral("simulation"), QStringLiteral("print"), QStringLiteral("print settings"),
                  QStringLiteral("layer"), QStringLiteral("infill")};
  use.enabled = [this] { return isPrintStrength(m_snapshot.simulationStudy(simulationStudy())); };
  use.run = [this] {
    const QJsonObject study = m_snapshot.simulationStudy(simulationStudy());
    // An optimized infill (mitcad#6068): its zones and wall loops with the
    // study's own values, by the model in one undo step.
    if (useSimulationInfill(study)) {
      return;
    }
    const QString name = str(study, "name");
    const QJsonArray bodies = study.value(QStringLiteral("bodies")).toArray();
    if (bodies.isEmpty()) {
      showHint(tr("%1 has no body whose print settings could take its values.").arg(name));
      return;
    }
    const QString body = str(bodies.first().toObject(), "body");
    const QJsonObject own = study.value(QStringLiteral("print")).toObject();
    // Each of the study's own print values as the body's own print
    // setting, the build direction as its print orientation; the study
    // then takes them from the body again (its shear strength stays its
    // own: no print setting has it). One undo step.
    QJsonArray commands;
    QStringList written;
    for (const PrintField& f : kPrintFields) {
      const QString id = QString::fromLatin1(f.id);
      if (!own.contains(id)) {
        continue;
      }
      commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_property")},
                                  {QStringLiteral("owner"), body},
                                  {QStringLiteral("set"), QStringLiteral("Print Process")},
                                  {QStringLiteral("key"), QString::fromLatin1(f.printKey)},
                                  {QStringLiteral("value"), own.value(id)}});
      written << id;
    }
    if (own.contains(QStringLiteral("infill_pattern"))) {
      commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_property")},
                                  {QStringLiteral("owner"), body},
                                  {QStringLiteral("set"), QStringLiteral("Print Process")},
                                  {QStringLiteral("key"), QStringLiteral("fill_pattern")},
                                  {QStringLiteral("value"), own.value(QStringLiteral("infill_pattern"))}});
      written << QStringLiteral("infill_pattern");
    }
    if (own.contains(QStringLiteral("build_direction"))) {
      QJsonArray down;
      for (const QJsonValue& part : own.value(QStringLiteral("build_direction")).toArray()) {
        down.append(-part.toDouble());
      }
      commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_print_orientation")},
                                  {QStringLiteral("uid"), body},
                                  {QStringLiteral("down"), down}});
      written << QStringLiteral("build_direction");
    }
    if (written.isEmpty()) {
      showHint(tr("%1 has no print values of its own: every one comes from the body's print settings.").arg(name));
      qInfo().noquote() << QStringLiteral("Simulation print settings used: %1: none of its own").arg(name);
      return;
    }
    QJsonObject kept;
    if (own.contains(QStringLiteral("shear_strength_z"))) {
      kept.insert(QStringLiteral("shear_strength_z"), own.value(QStringLiteral("shear_strength_z")));
    }
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                                {QStringLiteral("name"), name},
                                {QStringLiteral("print"), kept}});
    if (!runNamedModelCommands(commands, tr("Use in Print Settings"))) {
      qInfo().noquote() << QStringLiteral("Simulation print settings use refused: %1").arg(logname::text(m_lastError));
      return;
    }
    qInfo().noquote()
        << QStringLiteral("Simulation print settings used: %1: %2 into %3").arg(name, written.join(QStringLiteral(", ")), body);
    showStatus(tr("The body's print settings take %1's print values.").arg(name), NoticeLevel::Success);
  };
  m_registry->add(use);
}

} // namespace mitcad
