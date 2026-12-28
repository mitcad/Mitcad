// SPDX-License-Identifier: MIT
#include "ManufacturingCheck.hpp"

#include <algorithm>
#include <cmath>
#include <iterator>
#include <utility>

#include <QCoreApplication>
#include <QObject>

#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"

namespace mitcad {
namespace {

const QString kComponents = QStringLiteral("components");
const QString kComponent = QStringLiteral("component");
const QString kStatus = QStringLiteral("status");
const QString kProblems = QStringLiteral("problems");
const QString kWarnings = QStringLiteral("warnings");

constexpr const char* kMethods[] = {
    QT_TRANSLATE_NOOP("Choice", "Automatic"),   QT_TRANSLATE_NOOP("Choice", "Sheet Metal"),
    QT_TRANSLATE_NOOP("Choice", "Milling"),     QT_TRANSLATE_NOOP("Choice", "Turning"),
    QT_TRANSLATE_NOOP("Choice", "3D Printing"), QT_TRANSLATE_NOOP("Choice", "Injection Molding"),
    QT_TRANSLATE_NOOP("Choice", "Cut to Length"), QT_TRANSLATE_NOOP("Choice", "Other")};

QString statusOf(const QJsonObject& component) { return component.value(kStatus).toString(); }

QString numberText(double value) {
  QString text = QString::number(value, 'f', 2);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text;
}

QString limitText(double value, ManufacturingLimit::Unit unit, const QString& lengthUnit) {
  switch (unit) {
  case ManufacturingLimit::Unit::Length:
    return lengthToRead(value, lengthUnit);
  case ManufacturingLimit::Unit::Angle:
    return numberText(value) + QChar(0x00B0);
  case ManufacturingLimit::Unit::Number:
    break;
  }
  return numberText(value);
}

// Where a default comes from, as the row's note says it.
QString sourceText(const QString& source, const QString& from) {
  const auto named = [&from](const QString& with, const QString& without) {
    return from.isEmpty() ? without : with.arg(from);
  };
  if (source == QLatin1String("sheet_rules")) {
    return named(QObject::tr("From the Sheet Rules %1"), QObject::tr("From the Sheet Rules"));
  }
  if (source == QLatin1String("plastic_rule")) {
    return named(QObject::tr("From the Plastic Rule %1"), QObject::tr("From the Plastic Rule"));
  }
  if (source == QLatin1String("printer")) {
    return named(QObject::tr("From the printer %1"), QObject::tr("From the printer"));
  }
  if (source == QLatin1String("machine")) {
    return named(QObject::tr("From the machine %1"), QObject::tr("From the machine"));
  }
  if (source == QLatin1String("material")) {
    return named(QObject::tr("For the material %1"), QObject::tr("For the material"));
  }
  if (source == QLatin1String("tool_libraries")) {
    return QObject::tr("From the tool libraries");
  }
  if (source == QLatin1String("nozzle")) {
    return QObject::tr("From the nozzle's diameter");
  }
  if (source == QLatin1String("parameter")) {
    return QObject::tr("From the design's parameters");
  }
  return QObject::tr("Default");
}

int levelOrder(const QString& level) {
  return level == QLatin1String("problem") ? 0 : level == QLatin1String("warning") ? 1 : 2;
}

// "%1, %2" folded over the parts.
QString joined(const QStringList& parts) {
  QString text;
  for (const QString& part : parts) {
    text = text.isEmpty() ? part : QObject::tr("%1, %2").arg(text, part);
  }
  return text;
}

QString countsText(int problems, int warnings) {
  QStringList parts;
  if (problems > 0) {
    parts << QObject::tr("%n problem(s)", nullptr, problems);
  }
  if (warnings > 0) {
    parts << QObject::tr("%n warning(s)", nullptr, warnings);
  }
  return parts.isEmpty() ? QObject::tr("No problems") : joined(parts);
}

QString countsLog(int problems, int warnings) {
  return QStringLiteral("%1 problems, %2 warnings").arg(problems).arg(warnings);
}

int countOf(const QJsonObject& answer, const QString& status) {
  const QJsonArray components = answer.value(kComponents).toArray();
  return static_cast<int>(std::count_if(components.begin(), components.end(), [&status](const QJsonValue& value) {
    return statusOf(value.toObject()) == status;
  }));
}

QJsonObject withSums(QJsonObject answer) {
  int problems = 0;
  int warnings = 0;
  for (const QJsonValue& value : answer.value(kComponents).toArray()) {
    problems += value.toObject().value(kProblems).toInt();
    warnings += value.toObject().value(kWarnings).toInt();
  }
  answer.insert(kProblems, problems);
  answer.insert(kWarnings, warnings);
  return answer;
}

} // namespace

const QStringList& manufacturingMethods() {
  static const QStringList methods = [] {
    QStringList list;
    for (const char* method : kMethods) {
      list << QString::fromLatin1(method);
    }
    return list;
  }();
  return methods;
}

QString manufacturingMethodLabel(const QString& method) {
  return QCoreApplication::translate("Choice", method.toUtf8().constData());
}

QString manufacturingAutomaticLabel(const QJsonObject& component) {
  const QString method = component.value(QStringLiteral("method")).toString();
  if (component.value(QStringLiteral("method_from")).toString() != QLatin1String("automatic") || method.isEmpty()) {
    return manufacturingMethodLabel(manufacturingMethods().first());
  }
  return QObject::tr("%1 (automatic)").arg(manufacturingMethodLabel(method));
}

QJsonObject manufacturingMethodCommand(const QString& component, const QString& method) {
  return {{QStringLiteral("cmd"), QStringLiteral("set_property")},
          {QStringLiteral("owner"), component},
          {QStringLiteral("set"), QStringLiteral("Bill of Materials")},
          {QStringLiteral("key"), QStringLiteral("Manufacturing Method")},
          {QStringLiteral("value"), method}};
}

const std::vector<ManufacturingLimit>& manufacturingLimits() {
  using Unit = ManufacturingLimit::Unit;
  // Each method's first limit is one that all of its components have: the
  // panel's heading is at it (a board has no bending limits).
  static const std::vector<ManufacturingLimit> limits{
      {"hole_to_edge", "Sheet Metal", QT_TRANSLATE_NOOP("QObject", "Hole to Edge"),
       QT_TRANSLATE_NOOP("QObject", "The least material between a hole and the sheet's edge"), Unit::Length},
      {"hole_to_bend", "Sheet Metal", QT_TRANSLATE_NOOP("QObject", "Hole to Bend"),
       QT_TRANSLATE_NOOP("QObject", "The least distance from a hole to where a bend starts"), Unit::Length},
      {"smallest_hole", "Sheet Metal", QT_TRANSLATE_NOOP("QObject", "Smallest Hole"),
       QT_TRANSLATE_NOOP("QObject", "The smallest hole or slot the machine cuts, across it"), Unit::Length},
      {"smallest_web", "Sheet Metal", QT_TRANSLATE_NOOP("QObject", "Smallest Web"),
       QT_TRANSLATE_NOOP("QObject", "The least material left between two holes"), Unit::Length},
      {"bend_radius", "Sheet Metal", QT_TRANSLATE_NOOP("QObject", "Smallest Bend Radius"),
       QT_TRANSLATE_NOOP("QObject", "The smallest inside radius of a bend"), Unit::Length},
      {"flange_ratio", "Sheet Metal", QT_TRANSLATE_NOOP("QObject", "Shortest Flange"),
       QT_TRANSLATE_NOOP("QObject", "How many thicknesses a flange is high beyond its bend's radius, at least"),
       Unit::Number},
      {"blank_width", "Sheet Metal", QT_TRANSLATE_NOOP("QObject", "Largest Blank Width"),
       QT_TRANSLATE_NOOP("QObject", "The width of the largest sheet the machine takes"), Unit::Length},
      {"blank_length", "Sheet Metal", QT_TRANSLATE_NOOP("QObject", "Largest Blank Length"),
       QT_TRANSLATE_NOOP("QObject", "The length of the largest sheet the machine takes"), Unit::Length},
      {"longest_bend", "Sheet Metal", QT_TRANSLATE_NOOP("QObject", "Longest Bend"),
       QT_TRANSLATE_NOOP("QObject", "The longest bend the press makes"), Unit::Length},
      {"smallest_cutter", "Milling", QT_TRANSLATE_NOOP("QObject", "Smallest Cutter"),
       QT_TRANSLATE_NOOP("QObject", "The diameter of the smallest end mill to work with"), Unit::Length},
      {"depth_to_diameter", "Milling", QT_TRANSLATE_NOOP("QObject", "Depth to Diameter"),
       QT_TRANSLATE_NOOP("QObject", "How many times its diameter an end mill reaches down"), Unit::Number},
      {"hole_depth_ratio", "Milling", QT_TRANSLATE_NOOP("QObject", "Hole Depth to Diameter"),
       QT_TRANSLATE_NOOP("QObject", "How many times its diameter a hole is deep, at most"), Unit::Number},
      {"milled_wall", "Milling", QT_TRANSLATE_NOOP("QObject", "Thinnest Wall"),
       QT_TRANSLATE_NOOP("QObject", "The thinnest wall that stands the milling"), Unit::Length},
      {"setups", "Milling", QT_TRANSLATE_NOOP("QObject", "Most Setups"),
       QT_TRANSLATE_NOOP("QObject", "How many times the part may be clamped again before it is a warning"),
       Unit::Number},
      {"nozzle", "3D Printing", QT_TRANSLATE_NOOP("QObject", "Nozzle Diameter"),
       QT_TRANSLATE_NOOP("QObject", "The diameter of the printer's nozzle"), Unit::Length},
      {"overhang_angle", "3D Printing", QT_TRANSLATE_NOOP("QObject", "Overhang Angle"),
       QT_TRANSLATE_NOOP("QObject", "The steepest overhang from vertical that prints without support"), Unit::Angle},
      {"printed_wall", "3D Printing", QT_TRANSLATE_NOOP("QObject", "Thinnest Wall"),
       QT_TRANSLATE_NOOP("QObject", "The thinnest wall that prints"), Unit::Length},
      {"printed_gap", "3D Printing", QT_TRANSLATE_NOOP("QObject", "Narrowest Gap"),
       QT_TRANSLATE_NOOP("QObject", "The narrowest gap between two bodies that prints open"), Unit::Length},
      {"printed_hole", "3D Printing", QT_TRANSLATE_NOOP("QObject", "Smallest Hole or Slot"),
       QT_TRANSLATE_NOOP("QObject", "The smallest hole or slot that prints open, across it"), Unit::Length},
      {"bed_height_ratio", "3D Printing", QT_TRANSLATE_NOOP("QObject", "Height to Bed Contact"),
       QT_TRANSLATE_NOOP("QObject", "How many times the width of its contact with the bed a body is high, at most"),
       Unit::Number},
      {"smallest_draft", "Injection Molding", QT_TRANSLATE_NOOP("QObject", "Smallest Draft"),
       QT_TRANSLATE_NOOP("QObject", "The least angle of a face from the pull direction"), Unit::Angle},
      {"smallest_wall", "Injection Molding", QT_TRANSLATE_NOOP("QObject", "Smallest Wall"),
       QT_TRANSLATE_NOOP("QObject", "The thinnest wall the plastic fills"), Unit::Length},
      {"largest_wall", "Injection Molding", QT_TRANSLATE_NOOP("QObject", "Largest Wall"),
       QT_TRANSLATE_NOOP("QObject", "The thickest wall that cools in good time"), Unit::Length},
      {"nominal_wall", "Injection Molding", QT_TRANSLATE_NOOP("QObject", "Wall Thickness"),
       QT_TRANSLATE_NOOP("QObject", "The part's usual wall, which thick places are compared with"), Unit::Length},
      {"sink_ratio", "Injection Molding", QT_TRANSLATE_NOOP("QObject", "Thick Place to Wall"),
       QT_TRANSLATE_NOOP("QObject", "How many times the walls round it a place is thick before it sinks"),
       Unit::Number}};
  return limits;
}

ManufacturingDefault manufacturingDefault(const QJsonObject& answer, const ManufacturingLimit& limit,
                                          const QString& unit) {
  ManufacturingDefault out;
  bool first = true;
  bool sameValue = true;
  bool sameSource = true;
  QJsonValue value;
  QString source;
  for (const QJsonValue& entry : answer.value(kComponents).toArray()) {
    for (const QJsonValue& of : entry.toObject().value(QStringLiteral("limits")).toArray()) {
      const QJsonObject one = of.toObject();
      if (one.value(QStringLiteral("key")).toString() != QLatin1String(limit.key)) {
        continue;
      }
      const QJsonValue own = one.value(QStringLiteral("default"));
      const QString text = sourceText(one.value(QStringLiteral("default_source")).toString(),
                                      one.value(QStringLiteral("from")).toString());
      if (first) {
        value = own;
        source = text;
        first = false;
      } else {
        sameValue = sameValue && own.isDouble() == value.isDouble() &&
                    std::abs(own.toDouble() - value.toDouble()) <= 1e-9;
        sameSource = sameSource && text == source;
      }
    }
  }
  if (first) {
    return out;
  }
  out.shown = true;
  if (!sameValue) {
    out.value = QObject::tr("by component");
  } else if (value.isDouble()) {
    out.value = limitText(value.toDouble(), limit.unit, unit);
  } else if (QLatin1String(limit.key) == QLatin1String("depth_to_diameter")) {
    out.value = QObject::tr("by tool"); // each tool's own reach
  } else if (QLatin1String(limit.key) == QLatin1String("nominal_wall")) {
    out.value = QObject::tr("measured");
  } else {
    out.value = QObject::tr("not checked");
  }
  out.source = sameSource ? source : QObject::tr("Each component's own");
  return out;
}

std::vector<ManufacturingKind> manufacturingKinds(const QJsonObject& component) {
  std::vector<ManufacturingKind> kinds;
  for (const QJsonValue& value : component.value(QStringLiteral("findings")).toArray()) {
    const QJsonObject finding = value.toObject();
    const QString kind = finding.value(QStringLiteral("kind")).toString();
    const QString level = finding.value(QStringLiteral("level")).toString();
    auto of = std::find_if(kinds.begin(), kinds.end(), [&](const ManufacturingKind& known) {
      return known.kind == kind && known.level == level;
    });
    if (of == kinds.end()) {
      ManufacturingKind fresh;
      fresh.kind = kind;
      fresh.level = level;
      // One word is no message template of the model.
      fresh.title = kind == QLatin1String("overhang")   ? QObject::tr("Overhangs")
                    : kind == QLatin1String("undercut") ? QObject::tr("Undercuts")
                                                        : modelMessage(finding.value(QStringLiteral("title")).toString());
      kinds.push_back(std::move(fresh));
      of = std::prev(kinds.end());
    }
    of->findings.push_back(finding);
  }
  std::stable_sort(kinds.begin(), kinds.end(), [](const ManufacturingKind& a, const ManufacturingKind& b) {
    return levelOrder(a.level) < levelOrder(b.level);
  });
  return kinds;
}

QString manufacturingMessage(const QJsonObject& finding) {
  const QString message = modelMessage(finding.value(QStringLiteral("message")).toString());
  const QString advice = finding.value(QStringLiteral("advice")).toString();
  return advice.isEmpty() ? message : QObject::tr("%1 %2").arg(message, modelMessage(advice));
}

QJsonArray manufacturingPlaces(const QJsonObject& finding) { return finding.value(QStringLiteral("places")).toArray(); }

QString manufacturingResult(const QJsonObject& component) {
  const QString status = statusOf(component);
  if (status == QLatin1String("choose_method")) {
    return QObject::tr("Choose a method");
  }
  if (status == QLatin1String("not_checked")) {
    return QObject::tr("Not checked: MitCad has no check for this method yet");
  }
  if (status == QLatin1String("waiting")) {
    return QObject::tr("Waiting…");
  }
  if (status == QLatin1String("checking")) {
    return QObject::tr("Checking…");
  }
  if (status == QLatin1String("canceled")) {
    return QObject::tr("Not checked: the check was canceled");
  }
  if (status == QLatin1String("failed")) {
    return QObject::tr("Could not check: %1").arg(modelMessage(component.value(QStringLiteral("error")).toString()));
  }
  return countsText(component.value(kProblems).toInt(), component.value(kWarnings).toInt());
}

QString manufacturingResultLog(const QJsonObject& component) {
  const QString status = statusOf(component);
  if (status == QLatin1String("no_problems") || status == QLatin1String("findings")) {
    return countsLog(component.value(kProblems).toInt(), component.value(kWarnings).toInt());
  }
  return status;
}

QJsonObject withManufacturingResult(const QJsonObject& answer, const QJsonObject& component) {
  QJsonObject out = answer;
  QJsonArray components = out.value(kComponents).toArray();
  for (qsizetype i = 0; i < components.size(); ++i) {
    if (components.at(i).toObject().value(kComponent) == component.value(kComponent)) {
      components.replace(i, component);
    }
  }
  out.insert(kComponents, components);
  return withSums(out);
}

QJsonObject sortedManufacturingAnswer(const QJsonObject& answer) {
  const QJsonArray given = answer.value(kComponents).toArray();
  std::vector<QJsonObject> components;
  components.reserve(static_cast<std::size_t>(given.size()));
  for (const QJsonValue& value : given) {
    components.push_back(value.toObject());
  }
  std::stable_sort(components.begin(), components.end(), [](const QJsonObject& a, const QJsonObject& b) {
    const int problems = a.value(kProblems).toInt() - b.value(kProblems).toInt();
    return problems != 0 ? problems > 0 : a.value(kWarnings).toInt() > b.value(kWarnings).toInt();
  });
  QJsonArray sorted;
  for (const QJsonObject& component : components) {
    sorted.append(component);
  }
  QJsonObject out = answer;
  out.insert(kComponents, sorted);
  return withSums(out);
}

QJsonObject withManufacturingWaiting(const QJsonObject& answer, const QString& status) {
  QJsonObject out = answer;
  QJsonArray components = out.value(kComponents).toArray();
  for (qsizetype i = 0; i < components.size(); ++i) {
    QJsonObject component = components.at(i).toObject();
    const QString now = statusOf(component);
    if (now == QLatin1String("waiting") || now == QLatin1String("checking")) {
      component.insert(kStatus, status);
      components.replace(i, component);
    }
  }
  out.insert(kComponents, components);
  return out;
}

QString manufacturingSummary(const QJsonObject& answer) {
  const int components = static_cast<int>(answer.value(kComponents).toArray().size());
  const QJsonArray leftOut = answer.value(QStringLiteral("left_out")).toArray();
  int purchased = 0;
  int notSolid = 0;
  for (const QJsonValue& value : leftOut) {
    (value.toObject().value(QStringLiteral("why")).toString() == QLatin1String("purchased") ? purchased : notSolid) += 1;
  }
  QStringList lines;
  if (components == 0) {
    lines << QObject::tr("There is nothing to check.");
  } else {
    const int problems = answer.value(kProblems).toInt();
    const int warnings = answer.value(kWarnings).toInt();
    const int unknown = countOf(answer, QStringLiteral("choose_method"));
    const int checked = countOf(answer, QStringLiteral("no_problems")) + countOf(answer, QStringLiteral("findings"));
    if (checked > 0) {
      lines << QObject::tr("%n component(s) checked: %1", nullptr, checked).arg(countsText(problems, warnings));
    }
    if (unknown > 0) {
      lines << QObject::tr("%n component(s) need a method", nullptr, unknown);
    }
  }
  if (purchased > 0) {
    lines << QObject::tr("%n purchased or reference component(s) left out", nullptr, purchased);
  }
  if (notSolid > 0) {
    lines << QObject::tr("%n body(ies) left out: only solid bodies are checked", nullptr, notSolid);
  }
  return lines.join(QStringLiteral("<br>"));
}

QString manufacturingLog(const QJsonObject& answer) {
  return QStringLiteral("%1 components, %2, %3 without a method, %4 left out")
      .arg(answer.value(kComponents).toArray().size())
      .arg(countsLog(answer.value(kProblems).toInt(), answer.value(kWarnings).toInt()))
      .arg(countOf(answer, QStringLiteral("choose_method")))
      .arg(answer.value(QStringLiteral("left_out")).toArray().size());
}

} // namespace mitcad
