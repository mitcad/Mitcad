// SPDX-License-Identifier: MIT
#include "PrintAnalysis.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <initializer_list>

#include <QObject>
#include <QSettings>
#include <QStringList>

#include "../framework/LengthUnits.hpp"
#include "../framework/UserText.hpp"

namespace mitcad {
namespace {

const QString kGroup = QStringLiteral("print_analysis");

// The ranges a setting is taken in; outside them the default stays.
constexpr double kMaxAngle = 90.0;      // degrees
constexpr double kMaxLength = 100.0;    // mm: minimum wall, line width, layer height, filament
constexpr int kMaxCount = 1000;         // walls, top and bottom layers

bool inRange(double value, double low, double high) { return std::isfinite(value) && value >= low && value <= high; }

// A number with `decimals` decimals, always with a point.
QString fixed(double value, int decimals) {
  QString text = QString::number(value, 'f', decimals);
  if (text.startsWith(QLatin1Char('-')) && text.toDouble() == 0.0) {
    text.remove(0, 1); // "-0.0"
  }
  return text;
}

// A number without trailing zeros ("45", "0.8").
QString plain(double value) {
  QString text = QString::number(value, 'f', 6);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text == QStringLiteral("-0") ? QStringLiteral("0") : text;
}

QJsonObject part(const QJsonObject& def, const char* key) { return def.value(QLatin1String(key)).toObject(); }

double number(const QJsonObject& object, const char* key, double fallback, double low, double high) {
  const QJsonValue value = object.value(QLatin1String(key));
  return value.isDouble() && inRange(value.toDouble(), low, high) ? value.toDouble() : fallback;
}

int count(const QJsonObject& object, const char* key, int fallback) {
  const QJsonValue value = object.value(QLatin1String(key));
  const double n = value.toDouble(-1.0);
  return value.isDouble() && inRange(n, 0.0, kMaxCount) && std::floor(n) == n ? static_cast<int>(n) : fallback;
}

bool flag(const QJsonObject& object, const char* key, bool fallback) {
  const QJsonValue value = object.value(QLatin1String(key));
  return value.isBool() ? value.toBool() : fallback;
}

// A body's entry of an answer's `bodies`, or an empty object.
QJsonObject bodyEntry(const QJsonObject& answer, const QString& uid) {
  for (const QJsonValue& value : answer.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject body = value.toObject();
    if (body.value(QStringLiteral("body")).toString() == uid) {
      return body;
    }
  }
  return QJsonObject();
}

// The bodies the answers speak of, in their order: the overhangs', then
// those only the thickness has.
QStringList answeredBodies(const PrintAnswers& answers) {
  QStringList uids;
  for (const QJsonObject* answer : {&answers.overhangs, &answers.thickness}) {
    for (const QJsonValue& value : answer->value(QStringLiteral("bodies")).toArray()) {
      const QString uid = value.toObject().value(QStringLiteral("body")).toString();
      if (!uid.isEmpty() && !uids.contains(uid)) {
        uids << uid;
      }
    }
  }
  return uids;
}

// A body's name: the one its answers give, else `name`'s.
QString bodyName(const PrintAnswers& answers, const QString& uid, const BodyNames& name) {
  for (const QJsonObject* answer : {&answers.overhangs, &answers.thickness}) {
    const QString given = bodyEntry(*answer, uid).value(QStringLiteral("name")).toString();
    if (!given.isEmpty()) {
      return given;
    }
  }
  return name(uid);
}

// A share of an area, in per cent, from an entry's `share` or its areas.
double sharePercent(const QJsonObject& entry) {
  if (entry.value(QStringLiteral("share")).isDouble()) {
    return 100.0 * entry.value(QStringLiteral("share")).toDouble();
  }
  const double area = entry.value(QStringLiteral("area")).toDouble();
  return area > 0.0 ? 100.0 * entry.value(QStringLiteral("overhang_area")).toDouble() / area : 0.0;
}

// The thinnest wall of an entry as a link that shows where it is, in the
// design's length unit (mitcad#3449).
QString thinnestText(const QJsonObject& entry, const QString& unit) {
  const QJsonValue thinnest = entry.value(QStringLiteral("thinnest"));
  if (!thinnest.isDouble()) {
    return QObject::tr("none measured");
  }
  const QString value =
      readoutLength(thinnest.toDouble(), unit, QStringLiteral("%1 mm").arg(fixed(thinnest.toDouble(), 2)));
  const QJsonArray at = entry.value(QStringLiteral("at")).toArray();
  if (at.size() != 3) {
    return value;
  }
  return QStringLiteral("<a href='point:%1,%2,%3'>%4</a>")
      .arg(QString::number(at.at(0).toDouble(), 'g', 12), QString::number(at.at(1).toDouble(), 'g', 12),
           QString::number(at.at(2).toDouble(), 'g', 12), value);
}

// The overhang and thickness words of one body, or of the totals.
void describe(const QJsonObject& overhang, const QJsonObject& thickness, bool overhangs, bool walls,
              const QString& unit, QStringList& lines) {
  if (overhangs) {
    const double area = overhang.value(QStringLiteral("overhang_area")).toDouble();
    lines << QObject::tr("Overhang: %1 (%2 %)")
                 .arg(readoutArea(area, unit, QStringLiteral("%1 mm²").arg(fixed(area, 1))),
                      fixed(sharePercent(overhang), 1));
  }
  if (walls) {
    QString line = QObject::tr("Thinnest wall: %1").arg(thinnestText(thickness, unit));
    if (thickness.contains(QStringLiteral("regions"))) {
      line += QObject::tr(", %n thin region(s)", nullptr, thickness.value(QStringLiteral("regions")).toInt());
    }
    lines << line;
  }
}

// A pair's closest points, 6 numbers, or none.
std::optional<std::array<double, 6>> gapPoints(const QJsonObject& pair) {
  const QJsonArray a = pair.value(QStringLiteral("on_a")).toArray();
  const QJsonArray b = pair.value(QStringLiteral("on_b")).toArray();
  if (a.size() != 3 || b.size() != 3) {
    return std::nullopt;
  }
  return std::array<double, 6>{a.at(0).toDouble(), a.at(1).toDouble(), a.at(2).toDouble(),
                               b.at(0).toDouble(), b.at(1).toDouble(), b.at(2).toDouble()};
}

// The two bodies of a narrow gap by their names: "Body1 and Body2" or
// "Body1-Body2" (the log's).
QString gapBodies(const QJsonObject& pair, const BodyNames& name, const QString& between) {
  const QJsonArray names = pair.value(QStringLiteral("names")).toArray();
  const auto nameOf = [&pair, &names, &name](int i, const char* key) {
    const QString given = names.at(i).toString();
    return given.isEmpty() ? name(pair.value(QLatin1String(key)).toString()) : given;
  };
  return nameOf(0, "a") + between + nameOf(1, "b");
}

// The narrow gaps in the panel's words: each pair's distance as a link to
// the middle of its closest points.
void describeGaps(const QJsonObject& answer, const BodyNames& name, const QString& unit, QStringList& lines) {
  const double gapSize = answer.value(QStringLiteral("gap")).toDouble();
  const QString gap = readoutLength(gapSize, unit, QStringLiteral("%1 mm").arg(plain(gapSize)));
  const QJsonArray pairs = answer.value(QStringLiteral("pairs")).toArray();
  // Pairs of bodies that touch whose faces could not be measured beside the
  // contact (mitcad#1672): the panel must not say they have no gap.
  const int unmeasured = answer.value(QStringLiteral("unmeasured")).toInt();
  const auto notChecked = [unmeasured, &lines] {
    if (unmeasured == 1) {
      lines << QObject::tr("One pair of touching bodies could not be checked.");
    } else if (unmeasured > 1) {
      lines << QObject::tr("%1 pairs of touching bodies could not be checked.").arg(unmeasured);
    }
  };
  lines << QObject::tr("<b>Narrow gaps</b> (under %1)").arg(gap);
  if (pairs.isEmpty()) {
    lines << (unmeasured > 0 ? QObject::tr("None found.")
                             : QObject::tr("None: no bodies are closer than the gap where they do not touch."));
    notChecked();
    return;
  }
  for (const QJsonValue& value : pairs) {
    const QJsonObject pair = value.toObject();
    const double apart = pair.value(QStringLiteral("distance")).toDouble();
    QString distance = readoutLength(apart, unit, QStringLiteral("%1 mm").arg(fixed(apart, 2)));
    if (const auto points = gapPoints(pair)) {
      const std::array<double, 6>& p = *points;
      distance = QStringLiteral("<a href='point:%1,%2,%3'>%4</a>")
                     .arg(QString::number((p[0] + p[3]) / 2.0, 'g', 12), QString::number((p[1] + p[4]) / 2.0, 'g', 12),
                          QString::number((p[2] + p[5]) / 2.0, 'g', 12), distance);
    }
    lines << QObject::tr("%1: %2").arg(gapBodies(pair, name, QObject::tr(" and ")).toHtmlEscaped(), distance);
  }
  notChecked();
}

} // namespace

PrintAnalysisSettings PrintAnalysisSettings::load(QSettings& settings) {
  PrintAnalysisSettings s;
  settings.beginGroup(kGroup);
  const auto real = [&settings](const char* key, double& value, double low, double high) {
    bool ok = false;
    const double read = settings.value(QLatin1String(key), value).toDouble(&ok);
    if (ok && inRange(read, low, high)) {
      value = read;
    }
  };
  const auto whole = [&settings](const char* key, int& value) {
    bool ok = false;
    const int read = settings.value(QLatin1String(key), value).toInt(&ok);
    if (ok && read >= 0 && read <= kMaxCount) {
      value = read;
    }
  };
  s.overhang = settings.value(QStringLiteral("overhang"), s.overhang).toBool();
  real("angle", s.angle, 0.0, kMaxAngle);
  s.thinWall = settings.value(QStringLiteral("thin_wall"), s.thinWall).toBool();
  real("minimum", s.minimum, 1e-3, kMaxLength);
  s.estimate = settings.value(QStringLiteral("estimate"), s.estimate).toBool();
  s.material = settings.value(QStringLiteral("material"), s.material).toString().trimmed();
  real("line_width", s.lineWidth, 1e-3, kMaxLength);
  whole("walls", s.walls);
  real("layer_height", s.layerHeight, 1e-3, kMaxLength);
  whole("top_bottom_layers", s.topBottomLayers);
  real("infill", s.infill, 0.0, 1.0);
  real("filament_diameter", s.filamentDiameter, 1e-3, kMaxLength);
  bool ok = false;
  const double price = settings.value(QStringLiteral("price_per_kg")).toString().toDouble(&ok);
  if (ok && std::isfinite(price) && price >= 0.0) {
    s.pricePerKg = price;
  }
  s.minGap = settings.value(QStringLiteral("min_gap"), s.minGap).toBool();
  bool gapOk = false;
  const double gap = settings.value(QStringLiteral("gap")).toString().toDouble(&gapOk);
  if (gapOk && inRange(gap, 1e-3, kMaxLength)) {
    s.gap = gap;
  }
  settings.endGroup();
  return s;
}

void PrintAnalysisSettings::save(QSettings& settings) const {
  settings.beginGroup(kGroup);
  settings.setValue(QStringLiteral("overhang"), overhang);
  settings.setValue(QStringLiteral("angle"), angle);
  settings.setValue(QStringLiteral("thin_wall"), thinWall);
  settings.setValue(QStringLiteral("minimum"), minimum);
  settings.setValue(QStringLiteral("estimate"), estimate);
  settings.setValue(QStringLiteral("material"), material);
  settings.setValue(QStringLiteral("line_width"), lineWidth);
  settings.setValue(QStringLiteral("walls"), walls);
  settings.setValue(QStringLiteral("layer_height"), layerHeight);
  settings.setValue(QStringLiteral("top_bottom_layers"), topBottomLayers);
  settings.setValue(QStringLiteral("infill"), infill);
  settings.setValue(QStringLiteral("filament_diameter"), filamentDiameter);
  settings.setValue(QStringLiteral("price_per_kg"), pricePerKg ? QString::number(*pricePerKg, 'g', 12) : QString());
  settings.setValue(QStringLiteral("min_gap"), minGap);
  settings.setValue(QStringLiteral("gap"), gap ? QString::number(*gap, 'g', 12) : QString());
  settings.endGroup();
}

PrintAnalysisSettings PrintAnalysisSettings::fromDef(const QJsonObject& def) {
  PrintAnalysisSettings s;
  const QJsonObject overhang = part(def, "overhang");
  s.overhang = flag(overhang, "enabled", s.overhang);
  s.angle = number(overhang, "angle", s.angle, 0.0, kMaxAngle);
  const QJsonObject thin = part(def, "thin_wall");
  s.thinWall = flag(thin, "enabled", s.thinWall);
  s.minimum = number(thin, "minimum", s.minimum, 1e-3, kMaxLength);
  const QJsonObject estimate = part(def, "estimate");
  s.estimate = flag(estimate, "enabled", s.estimate);
  s.material = estimate.value(QStringLiteral("material")).toString();
  s.lineWidth = number(estimate, "line_width", s.lineWidth, 1e-3, kMaxLength);
  s.walls = count(estimate, "walls", s.walls);
  s.layerHeight = number(estimate, "layer_height", s.layerHeight, 1e-3, kMaxLength);
  s.topBottomLayers = count(estimate, "top_bottom_layers", s.topBottomLayers);
  s.infill = number(estimate, "infill", s.infill, 0.0, 1.0);
  s.filamentDiameter = number(estimate, "filament_diameter", s.filamentDiameter, 1e-3, kMaxLength);
  const QJsonValue price = estimate.value(QStringLiteral("price_per_kg"));
  if (price.isDouble() && std::isfinite(price.toDouble()) && price.toDouble() >= 0.0) {
    s.pricePerKg = price.toDouble();
  }
  const QJsonObject gaps = part(def, "min_gap");
  s.minGap = flag(gaps, "enabled", s.minGap);
  const QJsonValue gap = gaps.value(QStringLiteral("gap"));
  if (gap.isDouble() && inRange(gap.toDouble(), 1e-3, kMaxLength)) {
    s.gap = gap.toDouble();
  }
  return s;
}

QJsonObject PrintAnalysisSettings::def(const QJsonArray& bodies, const QJsonValue& bedFace) const {
  const QJsonValue none(QJsonValue::Null);
  return {{QStringLiteral("type"), QStringLiteral("print")},
          {QStringLiteral("bodies"), bodies},
          {QStringLiteral("bed_face"), bedFace.isObject() || bedFace.isString() ? bedFace : none},
          {QStringLiteral("overhang"), QJsonObject{{QStringLiteral("enabled"), overhang},
                                                   {QStringLiteral("angle"), angle}}},
          {QStringLiteral("thin_wall"), QJsonObject{{QStringLiteral("enabled"), thinWall},
                                                    {QStringLiteral("minimum"), minimum}}},
          {QStringLiteral("estimate"),
           QJsonObject{{QStringLiteral("enabled"), estimate},
                       {QStringLiteral("material"), material.isEmpty() ? none : QJsonValue(material)},
                       {QStringLiteral("line_width"), lineWidth},
                       {QStringLiteral("walls"), walls},
                       {QStringLiteral("layer_height"), layerHeight},
                       {QStringLiteral("top_bottom_layers"), topBottomLayers},
                       {QStringLiteral("infill"), infill},
                       {QStringLiteral("filament_diameter"), filamentDiameter},
                       {QStringLiteral("price_per_kg"), pricePerKg ? QJsonValue(*pricePerKg) : none}}},
          {QStringLiteral("min_gap"), QJsonObject{{QStringLiteral("enabled"), minGap},
                                                  {QStringLiteral("gap"), gap ? QJsonValue(*gap) : none}}}};
}

QJsonObject printOverhangsQuery(const QJsonObject& def) {
  const PrintAnalysisSettings s = PrintAnalysisSettings::fromDef(def);
  if (!s.overhang) {
    return QJsonObject();
  }
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("print_overhangs")},
                      {QStringLiteral("bodies"), def.value(QStringLiteral("bodies")).toArray()},
                      {QStringLiteral("angle"), s.angle}};
  // Without a bed face neither it nor a direction: the model prints along
  // the one body's print orientation when that is a direction, else along
  // the design's -Z (mitcad#2910).
  const QJsonValue bed = def.value(QStringLiteral("bed_face"));
  if (bed.isObject() || bed.isString()) {
    request.insert(QStringLiteral("bed_face"), bed);
  }
  return request;
}

QJsonObject printThicknessQuery(const QJsonObject& def) {
  const PrintAnalysisSettings s = PrintAnalysisSettings::fromDef(def);
  if (!s.thinWall) {
    return QJsonObject();
  }
  return {{QStringLiteral("query"), QStringLiteral("print_thickness")},
          {QStringLiteral("bodies"), def.value(QStringLiteral("bodies")).toArray()},
          {QStringLiteral("minimum"), s.minimum}};
}

QJsonObject printEstimateQuery(const QJsonObject& def) {
  const PrintAnalysisSettings s = PrintAnalysisSettings::fromDef(def);
  if (!s.estimate) {
    return QJsonObject();
  }
  QJsonObject request = s.def(QJsonArray(), QJsonValue()).value(QStringLiteral("estimate")).toObject();
  request.remove(QStringLiteral("enabled"));
  request.insert(QStringLiteral("query"), QStringLiteral("print_estimate"));
  request.insert(QStringLiteral("bodies"), def.value(QStringLiteral("bodies")).toArray());
  return request;
}

QJsonObject printMinGapQuery(const QJsonObject& def) {
  const PrintAnalysisSettings s = PrintAnalysisSettings::fromDef(def);
  const QJsonArray bodies = def.value(QStringLiteral("bodies")).toArray();
  if (!s.minGap || bodies.size() < 2) {
    return QJsonObject();
  }
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("print_min_gap")}, {QStringLiteral("bodies"), bodies}};
  if (s.gap) {
    request.insert(QStringLiteral("gap"), *s.gap);
  }
  return request;
}

QString runPrintAnalysis(const QJsonObject& def, const PrintQuery& query, PrintAnswers& answers) {
  answers = PrintAnswers();
  const auto ask = [&query](const QJsonObject& request, bool slow, QJsonObject& answer) {
    if (request.isEmpty()) {
      return QString();
    }
    answer = query(request, slow);
    // In plain words (mitcad#1612).
    const QJsonValue error = answer.value(QStringLiteral("error"));
    return error.isString() ? userText(error.toString()) : QString();
  };
  QString error = ask(printOverhangsQuery(def), true, answers.overhangs);
  if (error.isEmpty()) {
    error = ask(printThicknessQuery(def), true, answers.thickness);
  }
  if (error.isEmpty()) {
    error = ask(printEstimateQuery(def), false, answers.estimate);
  }
  if (error.isEmpty()) {
    error = ask(printMinGapQuery(def), true, answers.minGap);
  }
  return error;
}

QString printEstimateLine(const QJsonObject& estimate) {
  QString line = QStringLiteral("%1 g · %2 m")
                     .arg(fixed(estimate.value(QStringLiteral("mass")).toDouble(), 1),
                          fixed(estimate.value(QStringLiteral("length")).toDouble(), 1));
  if (estimate.value(QStringLiteral("cost")).isDouble()) {
    line += QStringLiteral(" · %1 €").arg(fixed(estimate.value(QStringLiteral("cost")).toDouble(), 2));
  }
  return line;
}

QString printAnalysisText(const PrintAnswers& answers, const BodyNames& name, const QString& unit) {
  const bool overhangs = !answers.overhangs.isEmpty();
  const bool walls = !answers.thickness.isEmpty();
  QStringList parts;
  const QStringList uids = answeredBodies(answers);
  for (const QString& uid : uids) {
    QStringList lines{QStringLiteral("<b>%1</b>").arg(bodyName(answers, uid, name).toHtmlEscaped())};
    describe(bodyEntry(answers.overhangs, uid), bodyEntry(answers.thickness, uid), overhangs, walls, unit, lines);
    parts << lines.join(QStringLiteral("<br>"));
  }
  if (uids.size() > 1) {
    QStringList lines{QStringLiteral("<b>%1</b>").arg(QObject::tr("Total"))};
    describe(answers.overhangs, answers.thickness, overhangs, walls, unit, lines);
    parts << lines.join(QStringLiteral("<br>"));
  }
  if (!answers.minGap.isEmpty()) {
    QStringList lines;
    describeGaps(answers.minGap, name, unit, lines);
    parts << lines.join(QStringLiteral("<br>"));
  }
  if (!answers.estimate.isEmpty()) {
    const QJsonObject& e = answers.estimate;
    QStringList lines{QObject::tr("<b>Estimate:</b> %1").arg(printEstimateLine(e))};
    lines << QObject::tr("%1, %2 g/cm³; filament %3 cm³ of %4 cm³ (walls %5 cm³, infill %6 cm³)")
                 .arg(e.value(QStringLiteral("material")).toString().toHtmlEscaped(),
                      plain(e.value(QStringLiteral("density")).toDouble()),
                      fixed(e.value(QStringLiteral("filament_volume")).toDouble() / 1000.0, 2),
                      fixed(e.value(QStringLiteral("volume")).toDouble() / 1000.0, 2),
                      fixed(e.value(QStringLiteral("shell_volume")).toDouble() / 1000.0, 2),
                      fixed(e.value(QStringLiteral("infill_volume")).toDouble() / 1000.0, 2));
    lines << QObject::tr("<i>An estimate: the slicer's settings decide.</i>");
    parts << lines.join(QStringLiteral("<br>"));
  }
  if (parts.isEmpty()) {
    return QObject::tr("Nothing to check: turn on Overhangs, Thin Walls, Narrow Gaps or Estimate.");
  }
  return parts.join(QStringLiteral("<br><br>"));
}

QString printAnalysisLog(const PrintAnswers& answers, const BodyNames& name) {
  const bool overhangs = !answers.overhangs.isEmpty();
  const bool walls = !answers.thickness.isEmpty();
  QStringList bodies;
  const QStringList uids = answeredBodies(answers);
  for (const QString& uid : uids) {
    QStringList words;
    if (overhangs) {
      const QJsonObject entry = bodyEntry(answers.overhangs, uid);
      words << QStringLiteral("overhang %1 mm^2 (%2 %)")
                   .arg(fixed(entry.value(QStringLiteral("overhang_area")).toDouble(), 1),
                        fixed(sharePercent(entry), 1));
    }
    if (walls) {
      const QJsonObject entry = bodyEntry(answers.thickness, uid);
      const QJsonValue thinnest = entry.value(QStringLiteral("thinnest"));
      words << (thinnest.isDouble() ? QStringLiteral("thinnest %1 mm").arg(fixed(thinnest.toDouble(), 2))
                                    : QStringLiteral("thinnest none"));
      words << QStringLiteral("%1 thin region(s)").arg(entry.value(QStringLiteral("regions")).toInt());
    }
    bodies << QStringLiteral("%1 %2").arg(bodyName(answers, uid, name), words.join(QStringLiteral(", ")));
  }
  QString line = bodies.join(QStringLiteral("; "));
  if (!answers.estimate.isEmpty()) {
    const QJsonObject& e = answers.estimate;
    QString estimate = QStringLiteral("estimate %1 g %2 m")
                           .arg(fixed(e.value(QStringLiteral("mass")).toDouble(), 1),
                                fixed(e.value(QStringLiteral("length")).toDouble(), 1));
    if (e.value(QStringLiteral("cost")).isDouble()) {
      estimate += QStringLiteral(", cost %1").arg(fixed(e.value(QStringLiteral("cost")).toDouble(), 2));
    }
    line = line.isEmpty() ? estimate
                          : line + (uids.size() > 1 ? QStringLiteral("; ") : QStringLiteral(", ")) + estimate;
  }
  if (!answers.minGap.isEmpty()) {
    QStringList pairs;
    for (const QJsonValue& value : answers.minGap.value(QStringLiteral("pairs")).toArray()) {
      const QJsonObject pair = value.toObject();
      pairs << QStringLiteral("%1 %2 mm")
                   .arg(gapBodies(pair, name, QStringLiteral("-")),
                        fixed(pair.value(QStringLiteral("distance")).toDouble(), 2));
    }
    QString gaps = QStringLiteral("narrow gaps under %1 mm: %2")
                       .arg(plain(answers.minGap.value(QStringLiteral("gap")).toDouble()),
                            pairs.isEmpty() ? QStringLiteral("none") : pairs.join(QStringLiteral(", ")));
    // Touching pairs whose faces were not measured (mitcad#1672).
    if (const int unmeasured = answers.minGap.value(QStringLiteral("unmeasured")).toInt(); unmeasured > 0) {
      gaps += QStringLiteral(" (%1 touching not checked)").arg(unmeasured);
    }
    line = line.isEmpty() ? gaps : line + QStringLiteral("; ") + gaps;
  }
  return line.isEmpty() ? QStringLiteral("nothing checked") : line;
}

QJsonObject printOverlayJson(const QJsonObject& def, const PrintAnswers& answers, const QString& title) {
  const PrintAnalysisSettings s = PrintAnalysisSettings::fromDef(def);
  // Each body's triangles as the answer has them, one array per body.
  const auto partsOf = [](const QJsonObject& answer) {
    QJsonArray parts;
    for (const QJsonValue& value : answer.value(QStringLiteral("bodies")).toArray()) {
      parts.append(value.toObject().value(QStringLiteral("triangles")).toArray());
    }
    return parts;
  };
  QJsonObject json;
  if (s.overhang && !answers.overhangs.isEmpty()) {
    json.insert(QStringLiteral("overhang"),
                QJsonObject{{QStringLiteral("angle"), s.angle}, {QStringLiteral("parts"), partsOf(answers.overhangs)}});
  }
  if (s.thinWall && !answers.thickness.isEmpty()) {
    json.insert(QStringLiteral("thin_wall"),
                QJsonObject{{QStringLiteral("minimum"), s.minimum},
                            {QStringLiteral("parts"), partsOf(answers.thickness)},
                            {QStringLiteral("thinnest"), answers.thickness.value(QStringLiteral("thinnest"))},
                            {QStringLiteral("at"), answers.thickness.value(QStringLiteral("at"))}});
  }
  if (s.minGap && !answers.minGap.isEmpty()) {
    QJsonArray pairs;
    for (const QJsonValue& value : answers.minGap.value(QStringLiteral("pairs")).toArray()) {
      if (const auto points = gapPoints(value.toObject())) {
        QJsonArray flat;
        for (const double coordinate : *points) {
          flat.append(coordinate);
        }
        pairs.append(flat);
      }
    }
    json.insert(QStringLiteral("min_gap"),
                QJsonObject{{QStringLiteral("gap"), answers.minGap.value(QStringLiteral("gap"))},
                            {QStringLiteral("pairs"), pairs},
                            {QStringLiteral("closest"), answers.minGap.value(QStringLiteral("closest"))}});
  }
  if (!json.isEmpty()) {
    json.insert(QStringLiteral("title"), title);
  }
  return json;
}

QColor deviationColor(double distance, double tolerance, double limit, const std::array<QColor, 3>& colors) {
  const double away = std::abs(distance);
  if (!std::isfinite(distance) || away <= tolerance) {
    return colors[1];
  }
  // From the neutral colour at the tolerance to the full one at the limit.
  const double span = limit - tolerance;
  const double t = span > 0.0 ? std::clamp((away - tolerance) / span, 0.0, 1.0) : 1.0;
  const QColor& end = distance < 0.0 ? colors[0] : colors[2];
  const QColor& start = colors[1];
  const auto mix = [t](int a, int b) { return static_cast<int>(std::lround(a + (b - a) * t)); };
  return QColor(mix(start.red(), end.red()), mix(start.green(), end.green()), mix(start.blue(), end.blue()));
}

namespace {

// One corner of a draft triangle, sorted beside the others of its face at
// its place (shadeDraft).
struct DraftCorner {
  int body = 0;
  int face = 0;
  // The place in thousandths of a millimetre: the two ends of a seam, a
  // rounding apart, are one.
  std::array<long long, 3> at{};
  std::size_t draftClass = 0;
  std::size_t corner = 0; // of the class' corners
  bool mesh = false;

  bool sharesPlace(const DraftCorner& other) const {
    return body == other.body && face == other.face && at == other.at;
  }
  bool operator<(const DraftCorner& other) const {
    if (body != other.body) {
      return body < other.body;
    }
    if (face != other.face) {
      return face < other.face;
    }
    return at < other.at;
  }
};

using Vector3 = std::array<double, 3>;

Vector3 minus(const Vector3& a, const Vector3& b) { return {a[0] - b[0], a[1] - b[1], a[2] - b[2]}; }
double dotOf(const Vector3& a, const Vector3& b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }
double lengthOf(const Vector3& a) { return std::sqrt(dotOf(a, a)); }
Vector3 unitOf(const Vector3& a) {
  const double length = lengthOf(a);
  return length > 1e-12 ? Vector3{a[0] / length, a[1] / length, a[2] / length} : Vector3{0.0, 0.0, 0.0};
}
Vector3 threeOf(const std::vector<float>& numbers, std::size_t corner) {
  return {numbers[corner * 3], numbers[corner * 3 + 1], numbers[corner * 3 + 2]};
}

} // namespace

void shadeDraft(PrintOverlay& overlay, const std::array<std::vector<DraftFace>, 3>& faces) {
  for (std::size_t c = 0; c < 3; ++c) {
    overlay.draftNormals[c].clear();
    overlay.draftLifts[c].clear();
  }
  for (std::size_t c = 0; c < 3; ++c) {
    if (faces[c].size() != overlay.draft[c].size() / 9) {
      return;
    }
  }
  // Each corner with its triangle's normal and its angle there.
  std::vector<DraftCorner> corners;
  std::array<std::vector<Vector3>, 3> flat;  // per triangle
  std::array<std::vector<double>, 3> angles; // per corner
  for (std::size_t c = 0; c < 3; ++c) {
    const std::vector<float>& xyz = overlay.draft[c];
    for (std::size_t t = 0; t < faces[c].size(); ++t) {
      const Vector3 p[3] = {threeOf(xyz, t * 3), threeOf(xyz, t * 3 + 1), threeOf(xyz, t * 3 + 2)};
      const Vector3 u = minus(p[1], p[0]);
      const Vector3 v = minus(p[2], p[0]);
      flat[c].push_back(
          unitOf({u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]}));
      for (std::size_t k = 0; k < 3; ++k) {
        const Vector3 a = unitOf(minus(p[(k + 1) % 3], p[k]));
        const Vector3 b = unitOf(minus(p[(k + 2) % 3], p[k]));
        angles[c].push_back(std::acos(std::clamp(dotOf(a, b), -1.0, 1.0)));
        DraftCorner corner;
        corner.body = faces[c][t].body;
        corner.face = faces[c][t].face;
        corner.mesh = faces[c][t].mesh;
        corner.at = {std::llround(p[k][0] * 1e3), std::llround(p[k][1] * 1e3), std::llround(p[k][2] * 1e3)};
        corner.draftClass = c;
        corner.corner = t * 3 + k;
        corners.push_back(corner);
      }
    }
    overlay.draftNormals[c].assign(overlay.draft[c].size(), 0.0f);
    overlay.draftLifts[c].assign(faces[c].size() * 3, 0.0f);
  }
  std::sort(corners.begin(), corners.end());
  // A mesh's corner with more triangles than this keeps their own normals.
  constexpr std::size_t kMostCompared = 256;
  const double crease = std::cos(40.0 * std::acos(-1.0) / 180.0);
  const auto flatOf = [&flat](const DraftCorner& corner) -> const Vector3& {
    return flat[corner.draftClass][corner.corner / 3];
  };
  const auto keep = [&overlay](const DraftCorner& corner, const Vector3& normal) {
    float* const out = overlay.draftNormals[corner.draftClass].data() + corner.corner * 3;
    for (std::size_t i = 0; i < 3; ++i) {
      out[i] = static_cast<float>(normal[i]);
    }
  };
  for (std::size_t first = 0; first < corners.size();) {
    std::size_t end = first + 1;
    while (end < corners.size() && corners[end].sharesPlace(corners[first])) {
      ++end;
    }
    const auto mean = [&](const Vector3* own) {
      Vector3 sum{0.0, 0.0, 0.0};
      for (std::size_t i = first; i < end; ++i) {
        const Vector3& normal = flatOf(corners[i]);
        if (own != nullptr && dotOf(*own, normal) < crease) {
          continue;
        }
        const double angle = angles[corners[i].draftClass][corners[i].corner];
        for (std::size_t k = 0; k < 3; ++k) {
          sum[k] += angle * normal[k];
        }
      }
      return unitOf(sum);
    };
    const bool mesh = corners[first].mesh;
    const Vector3 smooth = mesh ? Vector3{0.0, 0.0, 0.0} : mean(nullptr);
    for (std::size_t i = first; i < end; ++i) {
      const Vector3& own = flatOf(corners[i]);
      Vector3 normal = smooth;
      if (mesh) {
        normal = end - first > kMostCompared ? own : mean(&own);
      }
      keep(corners[i], lengthOf(normal) > 0.5 ? normal : own);
    }
    first = end;
  }
  // Between two corners the chord d apart, whose normals differ by e, a
  // round surface rises d.e / 8 over it; more than twice that, as a corner
  // at the face's border has the triangles of one side only.
  std::array<std::vector<double>, 3> rises; // per triangle
  for (std::size_t c = 0; c < 3; ++c) {
    for (std::size_t t = 0; t < faces[c].size(); ++t) {
      double rise = 0.0;
      for (std::size_t k = 0; k < 3; ++k) {
        const std::size_t a = t * 3 + k;
        const std::size_t b = t * 3 + (k + 1) % 3;
        const Vector3 chord = minus(threeOf(overlay.draft[c], b), threeOf(overlay.draft[c], a));
        const Vector3 turn = minus(threeOf(overlay.draftNormals[c], b), threeOf(overlay.draftNormals[c], a));
        rise = std::max(rise, std::abs(dotOf(chord, turn)) / 3.0);
      }
      rises[c].push_back(rise);
    }
  }
  // The triangles of a face that meet at a corner move it by one length, the
  // most any of them needs: moved apart, they would leave a gap along each
  // edge between them, with the body showing in it as a line. Along the
  // corner's normal, which leans from a triangle's own, that is longer; no
  // more than twice, for a sliver whose own normal says little.
  constexpr double kLeastLean = 0.5;
  for (std::size_t first = 0; first < corners.size();) {
    std::size_t end = first;
    double lift = 0.0;
    for (; end < corners.size() && corners[end].sharesPlace(corners[first]); ++end) {
      const DraftCorner& corner = corners[end];
      const double lean = dotOf(flatOf(corner), threeOf(overlay.draftNormals[corner.draftClass], corner.corner));
      lift = std::max(lift, rises[corner.draftClass][corner.corner / 3] / std::max(lean, kLeastLean));
    }
    // A mesh body's triangles are its faces: nothing rises over them.
    if (!corners[first].mesh) {
      for (std::size_t i = first; i < end; ++i) {
        overlay.draftLifts[corners[i].draftClass][corners[i].corner] = static_cast<float>(lift);
      }
    }
    first = end;
  }
}

PrintOverlay printOverlayOf(const QJsonObject& json, const QColor& overhangColor, const QColor& thinColor,
                            const QColor& gapColor, const std::array<QColor, 3>& draftColors,
                            const std::array<QColor, 3>& deviationColors, const QColor& unmeasuredColor,
                            const std::array<QColor, 2>& distanceColors) {
  PrintOverlay overlay;
  overlay.overhangColor = overhangColor;
  overlay.thinColor = thinColor;
  overlay.gapColor = gapColor;
  overlay.draftColors = draftColors;
  overlay.deviationColors = deviationColors;
  overlay.unmeasuredColor = unmeasuredColor;
  overlay.title = json.value(QStringLiteral("title")).toString();
  // The design's length unit the labels and the legend are in
  // (mitcad#3449, withDesignUnit); none: mm, the words as they were.
  const QString unit = json.value(QStringLiteral("unit")).toString();
  overlay.unit = unit;
  const auto length = [&unit](double millimetres, const QString& millimetreText) {
    return readoutLength(millimetres, unit, millimetreText);
  };
  const auto mm = [](const QString& digits) { return QStringLiteral("%1 mm").arg(digits); };
  const auto flatten = [](const QJsonValue& parts, std::vector<float>& out) {
    for (const QJsonValue& body : parts.toArray()) {
      for (const QJsonValue& value : body.toArray()) {
        const QJsonArray triangle = value.toArray();
        if (triangle.size() != 9) {
          continue;
        }
        for (const QJsonValue& coordinate : triangle) {
          out.push_back(static_cast<float>(coordinate.toDouble()));
        }
      }
    }
  };
  const QJsonObject overhang = json.value(QStringLiteral("overhang")).toObject();
  if (!overhang.isEmpty()) {
    flatten(overhang.value(QStringLiteral("parts")), overlay.overhangs);
    overlay.legend.emplace_back(overhangColor, QObject::tr("Overhang, angle %1°")
                                                   .arg(plain(overhang.value(QStringLiteral("angle")).toDouble())));
  }
  const QJsonObject thin = json.value(QStringLiteral("thin_wall")).toObject();
  if (!thin.isEmpty()) {
    flatten(thin.value(QStringLiteral("parts")), overlay.thin);
    const double minimum = thin.value(QStringLiteral("minimum")).toDouble();
    overlay.legend.emplace_back(thinColor, QObject::tr("Thin wall, under %1").arg(length(minimum, mm(plain(minimum)))));
    const QJsonArray at = thin.value(QStringLiteral("at")).toArray();
    if (thin.value(QStringLiteral("thinnest")).isDouble() && at.size() == 3) {
      overlay.thinnest = std::array<double, 3>{at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble()};
      const double thinnest = thin.value(QStringLiteral("thinnest")).toDouble();
      overlay.thinnestLabel = QObject::tr("Thinnest %1").arg(length(thinnest, mm(fixed(thinnest, 2))));
    }
  }
  const QJsonObject gaps = json.value(QStringLiteral("min_gap")).toObject();
  if (!gaps.isEmpty()) {
    for (const QJsonValue& value : gaps.value(QStringLiteral("pairs")).toArray()) {
      const QJsonArray pair = value.toArray();
      if (pair.size() != 6) {
        continue;
      }
      for (const QJsonValue& coordinate : pair) {
        overlay.gaps.push_back(static_cast<float>(coordinate.toDouble()));
      }
    }
    const double gap = gaps.value(QStringLiteral("gap")).toDouble();
    overlay.legend.emplace_back(gapColor, QObject::tr("Narrow gap, under %1").arg(length(gap, mm(plain(gap)))));
    // The answer's pairs come the closest first.
    const QJsonArray all = gaps.value(QStringLiteral("pairs")).toArray();
    const QJsonArray first = all.isEmpty() ? QJsonArray() : all.at(0).toArray();
    if (gaps.value(QStringLiteral("closest")).isDouble() && first.size() == 6) {
      overlay.narrowest = std::array<double, 3>{(first.at(0).toDouble() + first.at(3).toDouble()) / 2.0,
                                                (first.at(1).toDouble() + first.at(4).toDouble()) / 2.0,
                                                (first.at(2).toDouble() + first.at(5).toDouble()) / 2.0};
      const double closest = gaps.value(QStringLiteral("closest")).toDouble();
      overlay.narrowestLabel = QObject::tr("Gap %1").arg(length(closest, mm(fixed(closest, 2))));
    }
  }
  // Draft Analysis (mitcad#2166): its three classes with their legend.
  const QJsonObject draft = json.value(QStringLiteral("draft")).toObject();
  if (!draft.isEmpty()) {
    const QString angle = plain(draft.value(QStringLiteral("angle")).toDouble());
    const char* const classes[3] = {"positive", "under", "negative"};
    const QString words[3] = {QObject::tr("Draft %1° or more along the pull").arg(angle),
                              QObject::tr("Needs more draft, under %1°").arg(angle),
                              QObject::tr("Draft %1° or more against the pull").arg(angle)};
    std::array<std::vector<DraftFace>, 3> faces;
    const QJsonArray meshes = draft.value(QStringLiteral("meshes")).toArray();
    for (std::size_t c = 0; c < 3; ++c) {
      flatten(draft.value(QLatin1String(classes[c])), overlay.draft[c]);
      overlay.legend.emplace_back(draftColors[c], words[c]);
      // The triangles' faces, for their shading (mitcad#6673).
      const QJsonArray parts = draft.value(QStringLiteral("%1_faces").arg(QLatin1String(classes[c]))).toArray();
      for (int body = 0; body < parts.size(); ++body) {
        for (const QJsonValue& face : parts.at(body).toArray()) {
          faces[c].push_back({body, face.toInt(), meshes.at(body).toBool()});
        }
      }
    }
    for (const QJsonValue& body : draft.value(QStringLiteral("bodies")).toArray()) {
      overlay.draftBodies << body.toString();
    }
    shadeDraft(overlay, faces);
  }
  // Accessibility Analysis (mitcad#2638): its faces by class in the draft
  // classes' places and colors (accessible, not accessible, partly), the
  // legend in the order the panel lists them.
  const QJsonObject access = json.value(QStringLiteral("accessibility")).toObject();
  if (!access.isEmpty()) {
    overlay.accessibility = true;
    flatten(access.value(QStringLiteral("accessible")), overlay.draft[0]);
    flatten(access.value(QStringLiteral("inaccessible")), overlay.draft[1]);
    flatten(access.value(QStringLiteral("partial")), overlay.draft[2]);
    overlay.legend.emplace_back(draftColors[0], QObject::tr("Accessible"));
    overlay.legend.emplace_back(draftColors[2], QObject::tr("Partly accessible"));
    overlay.legend.emplace_back(draftColors[1], QObject::tr("Not accessible"));
  }
  // Point Cloud Deviation (mitcad#2240): the measured points, each in its
  // colour on the diverging scale, the farthest marked, and the legend.
  const QJsonObject deviation = json.value(QStringLiteral("deviation")).toObject();
  if (!deviation.isEmpty()) {
    const double tolerance = deviation.value(QStringLiteral("tolerance")).toDouble();
    const double limit = deviation.value(QStringLiteral("limit")).toDouble();
    const bool isSigned = deviation.value(QStringLiteral("signed")).toBool();
    const QJsonArray points = deviation.value(QStringLiteral("points")).toArray();
    const QJsonArray distances = deviation.value(QStringLiteral("distances")).toArray();
    const qsizetype count = std::min(points.size() / 3, distances.size());
    overlay.cloudPoints.reserve(static_cast<std::size_t>(count) * 3);
    overlay.cloudColors.reserve(static_cast<std::size_t>(count));
    overlay.cloudDistances.reserve(static_cast<std::size_t>(count));
    for (qsizetype i = 0; i < count; ++i) {
      // A point whose distance failed (null) is not drawn.
      if (!distances.at(i).isDouble()) {
        continue;
      }
      const double d = distances.at(i).toDouble();
      for (qsizetype k = 0; k < 3; ++k) {
        overlay.cloudPoints.push_back(static_cast<float>(points.at(3 * i + k).toDouble()));
      }
      overlay.cloudDistances.push_back(static_cast<float>(d));
      overlay.cloudColors.push_back(deviationColor(d, tolerance, limit, deviationColors).rgb());
    }
    const QString within = length(tolerance, mm(fixed(tolerance, 3)));
    const QString reach = length(limit, mm(fixed(limit, 3)));
    if (isSigned) {
      overlay.legend.emplace_back(deviationColors[0], QObject::tr("Inside the material, to −%1").arg(reach));
    }
    overlay.legend.emplace_back(deviationColors[1], QObject::tr("Within ±%1").arg(within));
    overlay.legend.emplace_back(deviationColors[2], isSigned ? QObject::tr("Outside the material, to +%1").arg(reach)
                                                             : QObject::tr("Away from the faces, to %1").arg(reach));
    // How many of the cloud's points were measured, when not all were
    // (mitcad#2265): the window draws the others dimmed.
    const int total = deviation.value(QStringLiteral("count")).toInt();
    const int measured = deviation.value(QStringLiteral("measured")).toInt();
    if (total > 0 && measured < total) {
      overlay.legend.emplace_back(unmeasuredColor,
                                  QObject::tr("Measured %1 of %2 points; the others dimmed").arg(measured).arg(total));
    }
    // (Not `far`: a macro of the Windows headers.)
    const QJsonArray farthest = deviation.value(QStringLiteral("farthest")).toArray();
    if (farthest.size() == 3) {
      overlay.thinnest =
          std::array<double, 3>{farthest.at(0).toDouble(), farthest.at(1).toDouble(), farthest.at(2).toDouble()};
      const double farthestDistance = deviation.value(QStringLiteral("farthest_distance")).toDouble();
      overlay.thinnestLabel =
          QObject::tr("Farthest %1").arg(length(farthestDistance, mm(fixed(farthestDistance, 3))));
    }
  }
  // Minimum Radius (mitcad#2518, MinRadiusAnalysis.hpp): the smallest
  // radius marked as the thinnest wall is, the faces under the limit drawn
  // as thin walls are, in the same colour, and the legend.
  const QJsonObject radius = json.value(QStringLiteral("min_radius")).toObject();
  if (!radius.isEmpty()) {
    const QJsonArray at = radius.value(QStringLiteral("at")).toArray();
    if (radius.value(QStringLiteral("smallest")).isDouble() && at.size() == 3) {
      overlay.thinnest = std::array<double, 3>{at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble()};
      const double smallest = radius.value(QStringLiteral("smallest")).toDouble();
      overlay.thinnestLabel = QObject::tr("Smallest radius %1").arg(length(smallest, mm(fixed(smallest, 2))));
      overlay.legend.emplace_back(thinColor, overlay.thinnestLabel);
    } else {
      overlay.legend.emplace_back(thinColor, QObject::tr("No face bends"));
    }
    const double limit = radius.value(QStringLiteral("limit")).toDouble();
    if (limit > 0.0) {
      flatten(radius.value(QStringLiteral("parts")), overlay.thin);
      overlay.legend.emplace_back(thinColor, QObject::tr("Radius under %1").arg(length(limit, mm(plain(limit)))));
    }
  }
  // Minimum Distance (mitcad#2519): the line between the closest points,
  // its distance at its middle, in the clearance's color when closer.
  const QJsonObject distance = json.value(QStringLiteral("minimum_distance")).toObject();
  const QJsonArray line = distance.value(QStringLiteral("points")).toArray();
  if (!distance.isEmpty() && line.size() == 6) {
    const bool within = distance.value(QStringLiteral("within")).toBool();
    overlay.distanceLine = true;
    overlay.closerThanClearance = within;
    overlay.gapColor = distanceColors[within ? 1 : 0];
    for (const QJsonValue& coordinate : line) {
      overlay.gaps.push_back(static_cast<float>(coordinate.toDouble()));
    }
    overlay.narrowest = std::array<double, 3>{(line.at(0).toDouble() + line.at(3).toDouble()) / 2.0,
                                              (line.at(1).toDouble() + line.at(4).toDouble()) / 2.0,
                                              (line.at(2).toDouble() + line.at(5).toDouble()) / 2.0};
    // In the design's length unit when it is not mm (mitcad#3391,
    // minimumDistanceOverlayJson's "unit", else the overlay's): "0.1969
    // in"; a mm design's words as they were ("5.00 mm").
    const QString lineUnit =
        distance.value(QStringLiteral("unit")).isString() ? distance.value(QStringLiteral("unit")).toString() : unit;
    const bool millimetres = millimetreUnit(lineUnit);
    const double gap = distance.value(QStringLiteral("distance")).toDouble();
    overlay.narrowestLabel = millimetres ? QObject::tr("%1 mm").arg(fixed(gap, 2)) : lengthInUnit(gap, lineUnit);
    const QJsonValue clearance = distance.value(QStringLiteral("clearance"));
    const QString clearanceText = millimetres ? QObject::tr("%1 mm").arg(plain(clearance.toDouble()))
                                              : lengthInUnit(clearance.toDouble(), lineUnit);
    const QString words = !clearance.isDouble() ? QObject::tr("Minimum distance")
                          : within ? QObject::tr("Closer than the clearance, %1").arg(clearanceText)
                                   : QObject::tr("Minimum distance, clear of %1").arg(clearanceText);
    overlay.legend.emplace_back(overlay.gapColor, words);
  }
  return overlay;
}

QString printOverlayLog(const PrintOverlay& overlay) {
  if (overlay.isEmpty()) {
    return QStringLiteral("Print overlay: none");
  }
  QString marker = QStringLiteral("no marker");
  if (overlay.thinnest) {
    const std::array<double, 3>& p = *overlay.thinnest;
    marker = QStringLiteral("marker %1 at (%2, %3, %4)")
                 .arg(overlay.thinnestLabel, plain(p[0]), plain(p[1]), plain(p[2]));
  }
  if (overlay.distanceLine) {
    // A Minimum Distance's line (mitcad#2519).
    marker += QStringLiteral(", minimum distance %1%2")
                  .arg(overlay.gapColor.name(),
                       overlay.closerThanClearance ? QStringLiteral(" closer than the clearance") : QString());
    if (overlay.narrowest) {
      const std::array<double, 3>& g = *overlay.narrowest;
      marker += QStringLiteral(", marker %1 at (%2, %3, %4)")
                    .arg(overlay.narrowestLabel, plain(g[0]), plain(g[1]), plain(g[2]));
    }
  } else if (!overlay.gaps.empty()) {
    marker += QStringLiteral(", %1 narrow gap(s) %2")
                  .arg(static_cast<qulonglong>(overlay.gaps.size() / 6))
                  .arg(overlay.gapColor.name());
    if (overlay.narrowest) {
      const std::array<double, 3>& g = *overlay.narrowest;
      marker += QStringLiteral(", marker %1 at (%2, %3, %4)")
                    .arg(overlay.narrowestLabel, plain(g[0]), plain(g[1]), plain(g[2]));
    }
  }
  // Accessibility Analysis' faces (mitcad#2638), in the draft classes'
  // places.
  if (overlay.symmetry) {
    // Symmetry Check's classes (mitcad#3867), in the draft classes' places.
    marker += QStringLiteral(", symmetry %1 symmetric %2, %3 asymmetric %4, %5 unique %6")
                  .arg(static_cast<qulonglong>(overlay.draft[0].size() / 9))
                  .arg(overlay.draftColors[0].name())
                  .arg(static_cast<qulonglong>(overlay.draft[1].size() / 9))
                  .arg(overlay.draftColors[1].name())
                  .arg(static_cast<qulonglong>(overlay.draft[2].size() / 9))
                  .arg(overlay.draftColors[2].name());
  } else if (overlay.accessibility) {
    marker += QStringLiteral(", accessibility %1 accessible %2, %3 partly %4, %5 not %6")
                  .arg(static_cast<qulonglong>(overlay.draft[0].size() / 9))
                  .arg(overlay.draftColors[0].name())
                  .arg(static_cast<qulonglong>(overlay.draft[2].size() / 9))
                  .arg(overlay.draftColors[2].name())
                  .arg(static_cast<qulonglong>(overlay.draft[1].size() / 9))
                  .arg(overlay.draftColors[1].name());
  } else if (!overlay.draft[0].empty() || !overlay.draft[1].empty() || !overlay.draft[2].empty()) {
    // Draft Analysis' classes (mitcad#2166), when it has any.
    marker += QStringLiteral(", draft %1 along %2, %3 under %4, %5 against %6")
                  .arg(static_cast<qulonglong>(overlay.draft[0].size() / 9))
                  .arg(overlay.draftColors[0].name())
                  .arg(static_cast<qulonglong>(overlay.draft[1].size() / 9))
                  .arg(overlay.draftColors[1].name())
                  .arg(static_cast<qulonglong>(overlay.draft[2].size() / 9))
                  .arg(overlay.draftColors[2].name());
  }
  // Point Cloud Deviation's points (mitcad#2240), when it has any.
  if (!overlay.cloudPoints.empty()) {
    marker += QStringLiteral(", deviation %1 point(s) %2 %3 %4")
                  .arg(static_cast<qulonglong>(overlay.cloudPoints.size() / 3))
                  .arg(overlay.deviationColors[0].name(), overlay.deviationColors[1].name(),
                       overlay.deviationColors[2].name());
  }
  // Surface quality analyses (mitcad#2517), each when it has anything.
  if (!overlay.zebra[0].empty() || !overlay.zebra[1].empty()) {
    marker += QStringLiteral(", zebra %1 dark %2, %3 light %4")
                  .arg(static_cast<qulonglong>(overlay.zebra[0].size() / 9))
                  .arg(overlay.zebraColors[0].name())
                  .arg(static_cast<qulonglong>(overlay.zebra[1].size() / 9))
                  .arg(overlay.zebraColors[1].name());
  }
  // Thickness Analysis' thickest wall and colored pieces (mitcad#2639).
  if (overlay.thickest) {
    const std::array<double, 3>& t = *overlay.thickest;
    marker += QStringLiteral(", marker %1 at (%2, %3, %4)")
                  .arg(overlay.thickestLabel, plain(t[0]), plain(t[1]), plain(t[2]));
  }
  if (!overlay.surfaceTypes.empty()) {
    // Surface Type Analysis' classes (mitcad#5960), each with its
    // triangles and color.
    QStringList classes;
    for (const PrintOverlay::ClassCount& found : overlay.surfaceTypes) {
      classes << QStringLiteral("%1 %2 %3")
                     .arg(static_cast<qulonglong>(found.triangles))
                     .arg(found.word, found.color.name());
    }
    marker += QStringLiteral(", surface types %1").arg(classes.join(QStringLiteral(", ")));
  } else if (!overlay.shaded.empty() && !overlay.thicknessValues.empty()) {
    marker += QStringLiteral(", thickness %1 piece(s)").arg(static_cast<qulonglong>(overlay.shaded.size() / 9));
  } else if (!overlay.shaded.empty() && overlay.printAppearance) {
    marker += QStringLiteral(", relief %1 triangle(s)").arg(static_cast<qulonglong>(overlay.shaded.size() / 9));
  } else if (!overlay.shaded.empty()) {
    marker += QStringLiteral(", curvature %1 triangle(s)").arg(static_cast<qulonglong>(overlay.shaded.size() / 9));
  }
  if (!overlay.isoLines.empty()) {
    std::size_t points = 0;
    for (const std::vector<float>& line : overlay.isoLines) {
      points += line.size() / 3;
    }
    marker += QStringLiteral(", isocurves %1 curve(s) %2 point(s)")
                  .arg(static_cast<qulonglong>(overlay.isoLines.size()))
                  .arg(static_cast<qulonglong>(points));
  }
  if (!overlay.mirror.empty()) {
    marker += QStringLiteral(", environment %1 triangle(s) %2x%3 picture")
                  .arg(static_cast<qulonglong>(overlay.mirror.size() / 9))
                  .arg(overlay.environment.width())
                  .arg(overlay.environment.height());
  }
  // A Curvature Comb's markers (mitcad#3636), the labelled ones named.
  if (!overlay.markers.empty()) {
    QStringList labelled;
    for (const PrintOverlay::Marker& m : overlay.markers) {
      if (!m.label.isEmpty()) {
        labelled << QStringLiteral("%1 at (%2, %3, %4)")
                        .arg(m.label, plain(m.point[0]), plain(m.point[1]), plain(m.point[2]));
      }
    }
    marker += QStringLiteral(", %1 marker(s)").arg(static_cast<qulonglong>(overlay.markers.size()));
    if (!labelled.isEmpty()) {
      marker += QStringLiteral(": %1").arg(labelled.join(QStringLiteral(", ")));
    }
  }
  QStringList legend;
  for (const auto& [color, words] : overlay.legend) {
    legend << QStringLiteral("%1 %2").arg(color.name(), words);
  }
  // The area drawn thin (mitcad#767: only where the walls are thin).
  double thinArea = 0.0;
  for (std::size_t t = 0; t + 9 <= overlay.thin.size(); t += 9) {
    const float* p = overlay.thin.data() + t;
    const double u[3] = {double(p[3]) - p[0], double(p[4]) - p[1], double(p[5]) - p[2]};
    const double v[3] = {double(p[6]) - p[0], double(p[7]) - p[1], double(p[8]) - p[2]};
    const double nx = u[1] * v[2] - u[2] * v[1];
    const double ny = u[2] * v[0] - u[0] * v[2];
    const double nz = u[0] * v[1] - u[1] * v[0];
    thinArea += std::sqrt(nx * nx + ny * ny + nz * nz) / 2.0;
  }
  return QStringLiteral(
             "Print overlay: %1 overhang triangle(s) %2, %3 thin triangle(s) %4 (%5 mm^2), %6; legend %7: %8")
      .arg(static_cast<qulonglong>(overlay.overhangs.size() / 9))
      .arg(overlay.overhangColor.name())
      .arg(static_cast<qulonglong>(overlay.thin.size() / 9))
      .arg(overlay.thinColor.name(), fixed(thinArea, 1), marker, overlay.title, legend.join(QStringLiteral(" | ")));
}

QJsonObject withDesignUnit(const QJsonObject& json, const QString& unit) {
  if (json.isEmpty() || millimetreUnit(unit)) {
    return json;
  }
  QJsonObject shown = json;
  shown.insert(QStringLiteral("unit"), unit);
  return shown;
}

std::optional<std::array<double, 3>> printLinkPoint(const QString& link) {
  if (!link.startsWith(QStringLiteral("point:"))) {
    return std::nullopt;
  }
  const QStringList numbers = link.mid(6).split(QLatin1Char(','));
  if (numbers.size() != 3) {
    return std::nullopt;
  }
  std::array<double, 3> point{};
  for (int i = 0; i < 3; ++i) {
    bool ok = false;
    point[static_cast<std::size_t>(i)] = numbers.at(i).toDouble(&ok);
    if (!ok || !std::isfinite(point[static_cast<std::size_t>(i)])) {
      return std::nullopt;
    }
  }
  return point;
}

} // namespace mitcad
