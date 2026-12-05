// SPDX-License-Identifier: MIT
#include "ThicknessAnalysis.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>

#include <QJsonValue>
#include <QObject>
#include <QStringList>

#include "../framework/LengthUnits.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"

namespace mitcad {
namespace {

// A number with `decimals` decimals, always with a point, never "-0.0".
QString fixed(double value, int decimals) {
  QString text = QString::number(value, 'f', decimals);
  if (text.startsWith(QLatin1Char('-')) && text.toDouble() == 0.0) {
    text.remove(0, 1);
  }
  return text;
}

// A number without trailing zeros ("4", "2.5").
QString plain(double value) {
  QString text = QString::number(value, 'f', 6);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text == QStringLiteral("-0") ? QStringLiteral("0") : text;
}

// A limit of a definition: more than 0, else 0.
double limitOf(const QJsonObject& def, const char* key) {
  const double value = def.value(QLatin1String(key)).toDouble(0.0);
  return std::isfinite(value) && value > 0.0 ? value : 0.0;
}

// A body's name: the answer's, else `name`'s.
QString nameOf(const QJsonObject& entry, const QString& nameKey, const QString& bodyKey, const BodyNames& name) {
  const QString given = entry.value(nameKey).toString();
  return given.isEmpty() ? name(entry.value(bodyKey).toString()) : given;
}

// The point of an [x, y, z] array, if it is one.
std::optional<std::array<double, 3>> pointOf(const QJsonValue& value) {
  const QJsonArray at = value.toArray();
  if (at.size() != 3) {
    return std::nullopt;
  }
  return std::array<double, 3>{at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble()};
}

// A wall of an entry (the answer or a body) as a link that shows where it
// is: `prefix` is "thinnest" or "thickest"; in the design's length unit
// (mitcad#3449).
QString wallLink(const QJsonObject& entry, const QString& prefix, const QString& unit) {
  const double wall = entry.value(prefix).toDouble();
  const QString value = readoutLength(wall, unit, QStringLiteral("%1 mm").arg(fixed(wall, 2)));
  const std::optional<std::array<double, 3>> at = pointOf(entry.value(prefix + QStringLiteral("_at")));
  if (!at) {
    return value;
  }
  return QStringLiteral("<a href='point:%1,%2,%3'>%4</a>")
      .arg(QString::number((*at)[0], 'g', 12), QString::number((*at)[1], 'g', 12),
           QString::number((*at)[2], 'g', 12), value);
}

// Where a limit comes from, in words: "", " (Plastic Rules)", " (default)".
QString sourceText(const QJsonValue& from) {
  const QString source = from.toString();
  if (source == QStringLiteral("rules")) {
    return QStringLiteral(" ") + QObject::tr("(from the Plastic Rules)");
  }
  if (source == QStringLiteral("default")) {
    return QStringLiteral(" ") + QObject::tr("(the default)");
  }
  return QString();
}

// An area and its regions: "2382.0 mm² in 1 region" (in the design's unit,
// mitcad#3449).
QString areaText(double area, int regions, const QString& unit) {
  return QObject::tr("%1 in %n region(s)", nullptr, regions)
      .arg(readoutArea(area, unit, QStringLiteral("%1 mm²").arg(fixed(area, 1))));
}

// A length in the design's unit, in a mm design "<number> mm".
QString lengthText(double millimetres, const QString& unit, const QString& digits) {
  return readoutLength(millimetres, unit, QStringLiteral("%1 mm").arg(digits));
}

QString swatch(const QColor& color) {
  return QStringLiteral("<span style='color:%1'>&#9632;</span>").arg(color.name());
}

// The 9 numbers of each triangle of an array of triangles, appended.
void appendTriangles(const QJsonValue& value, std::vector<float>& out) {
  for (const QJsonValue& triangle : value.toArray()) {
    const QJsonArray numbers = triangle.toArray();
    if (numbers.size() != 9) {
      continue;
    }
    for (const QJsonValue& number : numbers) {
      out.push_back(static_cast<float>(number.toDouble()));
    }
  }
}

} // namespace

QJsonObject thicknessAnalysisDef(const QJsonArray& bodies, bool rules, double minimum, double maximum,
                                 bool scaleLimits) {
  QJsonObject def{{QStringLiteral("type"), QStringLiteral("thickness")}, {QStringLiteral("bodies"), bodies}};
  if (!rules) {
    def.insert(QStringLiteral("rules"), false);
    if (std::isfinite(minimum) && minimum > 0.0) {
      def.insert(QStringLiteral("minimum"), minimum);
    }
    if (std::isfinite(maximum) && maximum > 0.0) {
      def.insert(QStringLiteral("maximum"), maximum);
    }
  }
  if (scaleLimits) {
    def.insert(QStringLiteral("scale"), QStringLiteral("limits"));
  }
  return def;
}

bool thicknessRulesOf(const QJsonObject& def) { return def.value(QStringLiteral("rules")).toBool(true); }

double thicknessMinimumOf(const QJsonObject& def) { return limitOf(def, "minimum"); }

double thicknessMaximumOf(const QJsonObject& def) { return limitOf(def, "maximum"); }

bool thicknessScaleLimitsOf(const QJsonObject& def) {
  return def.value(QStringLiteral("scale")).toString() == QStringLiteral("limits");
}

QJsonObject thicknessAnalysisQuery(const QJsonObject& def) {
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("thickness_analysis")},
                      {QStringLiteral("bodies"), def.value(QStringLiteral("bodies")).toArray()},
                      {QStringLiteral("rules"), thicknessRulesOf(def)},
                      {QStringLiteral("scale"), thicknessScaleLimitsOf(def) ? QStringLiteral("limits")
                                                                            : QStringLiteral("found")}};
  if (thicknessMinimumOf(def) > 0.0) {
    request.insert(QStringLiteral("minimum"), thicknessMinimumOf(def));
  }
  if (thicknessMaximumOf(def) > 0.0) {
    request.insert(QStringLiteral("maximum"), thicknessMaximumOf(def));
  }
  return request;
}

QString runThicknessAnalysis(const QJsonObject& def, const PrintQuery& query, QJsonObject& answer) {
  answer = query(thicknessAnalysisQuery(def), true);
  // In plain words (mitcad#1612).
  const QJsonValue error = answer.value(QStringLiteral("error"));
  return error.isString() ? userText(error.toString()) : QString();
}

ThicknessColors thicknessColors(bool dark) {
  // The scale and the walls over the maximum are the same on either
  // background (Theme.cpp); the thin walls are Print Analysis' color.
  ThicknessColors colors;
  colors.scale = {viewColor(ColorRole::ThicknessLow, false), viewColor(ColorRole::ThicknessMiddle, false),
                  viewColor(ColorRole::ThicknessHigh, false)};
  colors.over = viewColor(ColorRole::ThicknessOver, false);
  colors.thin = viewColor(ColorRole::PrintThin, dark);
  return colors;
}

QColor thicknessColor(double wall, double low, double high, const std::array<QColor, 3>& scale) {
  double share = high > low && std::isfinite(wall) ? (wall - low) / (high - low) : 0.0;
  share = std::clamp(share, 0.0, 1.0);
  const QColor& from = share <= 0.5 ? scale[0] : scale[1];
  const QColor& to = share <= 0.5 ? scale[1] : scale[2];
  const double t = share <= 0.5 ? share * 2.0 : share * 2.0 - 1.0;
  const auto mix = [t](int a, int b) { return static_cast<int>(std::lround(a + (b - a) * t)); };
  return QColor(mix(from.red(), to.red()), mix(from.green(), to.green()), mix(from.blue(), to.blue()));
}

QString thicknessAnalysisText(const QJsonObject& answer, const BodyNames& name, const ThicknessColors& colors,
                              const QString& unit) {
  QStringList parts;
  if (!answer.value(QStringLiteral("thinnest")).isDouble()) {
    parts << QObject::tr("No wall found: no ray from the faces met their other side (an open mesh).");
  } else {
    parts << QObject::tr("Thinnest wall: <b>%1</b> on %2")
                     .arg(wallLink(answer, QStringLiteral("thinnest"), unit),
                          nameOf(answer, QStringLiteral("thinnest_body_name"), QStringLiteral("thinnest_body"), name)
                              .toHtmlEscaped()) +
                 QStringLiteral("<br>") +
                 QObject::tr("Thickest wall: <b>%1</b> on %2")
                     .arg(wallLink(answer, QStringLiteral("thickest"), unit),
                          nameOf(answer, QStringLiteral("thickest_body_name"), QStringLiteral("thickest_body"), name)
                              .toHtmlEscaped());
  }
  const double minimum = answer.value(QStringLiteral("minimum")).toDouble();
  QStringList limits;
  limits << QStringLiteral("%1 %2").arg(
      swatch(colors.thin),
      QObject::tr("Under %1%2: %3")
          .arg(lengthText(minimum, unit, plain(minimum)), sourceText(answer.value(QStringLiteral("minimum_from"))),
               areaText(answer.value(QStringLiteral("thin_area")).toDouble(),
                        answer.value(QStringLiteral("thin_regions")).toInt(), unit)));
  const QJsonValue maximum = answer.value(QStringLiteral("maximum"));
  if (maximum.isDouble()) {
    limits << QStringLiteral("%1 %2").arg(
        swatch(colors.over),
        QObject::tr("Over %1%2: %3")
            .arg(lengthText(maximum.toDouble(), unit, plain(maximum.toDouble())),
                 sourceText(answer.value(QStringLiteral("maximum_from"))),
                 areaText(answer.value(QStringLiteral("thick_area")).toDouble(),
                          answer.value(QStringLiteral("thick_regions")).toInt(), unit)));
  } else {
    limits << QObject::tr("No maximum: set one, or give the Plastic Rules a largest thickness.");
  }
  parts << limits.join(QStringLiteral("<br>"));
  const QJsonValue low = answer.value(QStringLiteral("low"));
  const QJsonValue high = answer.value(QStringLiteral("high"));
  if (low.isDouble() && high.isDouble()) {
    parts << QStringLiteral("%1%2%3 %4")
                 .arg(swatch(colors.scale[0]), swatch(colors.scale[1]), swatch(colors.scale[2]),
                      QObject::tr("The colors run from %1 to %2.")
                          .arg(lengthText(low.toDouble(), unit, fixed(low.toDouble(), 2)),
                               lengthText(high.toDouble(), unit, fixed(high.toDouble(), 2))));
  }
  const QJsonArray bodies = answer.value(QStringLiteral("bodies")).toArray();
  if (bodies.size() > 1) {
    QStringList lines;
    for (const QJsonValue& value : bodies) {
      const QJsonObject body = value.toObject();
      QString line =
          QStringLiteral("<b>%1</b>: ")
              .arg(nameOf(body, QStringLiteral("name"), QStringLiteral("body"), name).toHtmlEscaped());
      line += body.value(QStringLiteral("thinnest")).isDouble()
                  ? QObject::tr("from %1 to %2")
                        .arg(wallLink(body, QStringLiteral("thinnest"), unit),
                             wallLink(body, QStringLiteral("thickest"), unit))
                  : QObject::tr("no wall found");
      lines << line;
    }
    parts << lines.join(QStringLiteral("<br>"));
  }
  parts << QObject::tr("<i>The wall behind each face: a ray along the face's inward normal to where it leaves the "
                       "material. On flat and gently curved walls that is the wall's thickness; at sharp corners "
                       "and across a narrow face such as a rim it reads longer than the largest ball that fits.</i>");
  return parts.join(QStringLiteral("<br><br>"));
}

QString thicknessAnalysisLog(const QJsonObject& answer, const BodyNames& name) {
  if (!answer.value(QStringLiteral("thinnest")).isDouble()) {
    return QStringLiteral("no wall found");
  }
  QString line =
      QStringLiteral("thinnest %1 mm on %2, thickest %3 mm on %4")
          .arg(fixed(answer.value(QStringLiteral("thinnest")).toDouble(), 3),
               nameOf(answer, QStringLiteral("thinnest_body_name"), QStringLiteral("thinnest_body"), name),
               fixed(answer.value(QStringLiteral("thickest")).toDouble(), 3),
               nameOf(answer, QStringLiteral("thickest_body_name"), QStringLiteral("thickest_body"), name));
  line += QStringLiteral(", under %1 mm: %2 region(s) %3 mm^2")
              .arg(plain(answer.value(QStringLiteral("minimum")).toDouble()))
              .arg(answer.value(QStringLiteral("thin_regions")).toInt())
              .arg(fixed(answer.value(QStringLiteral("thin_area")).toDouble(), 1));
  const QJsonValue maximum = answer.value(QStringLiteral("maximum"));
  if (maximum.isDouble()) {
    line += QStringLiteral(", over %1 mm: %2 region(s) %3 mm^2")
                .arg(plain(maximum.toDouble()))
                .arg(answer.value(QStringLiteral("thick_regions")).toInt())
                .arg(fixed(answer.value(QStringLiteral("thick_area")).toDouble(), 1));
  } else {
    line += QStringLiteral(", no maximum");
  }
  return line;
}

QJsonObject thicknessOverlayJson(const QJsonObject& answer, const QString& title) {
  // Each body's pieces with their walls and its thin pieces.
  QJsonArray meshes;
  QJsonArray thin;
  for (const QJsonValue& value : answer.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject body = value.toObject();
    meshes.append(body.value(QStringLiteral("mesh")).toObject());
    thin.append(body.value(QStringLiteral("thin")).toArray());
  }
  QJsonObject thickness{{QStringLiteral("meshes"), meshes}, {QStringLiteral("thin"), thin}};
  for (const char* key : {"low", "high", "minimum", "maximum", "thinnest", "thinnest_at", "thickest",
                          "thickest_at"}) {
    thickness.insert(QLatin1String(key), answer.value(QLatin1String(key)));
  }
  return {{QStringLiteral("thickness"), thickness}, {QStringLiteral("title"), title}};
}

void addThicknessOverlay(const QJsonObject& json, const ThicknessColors& colors, PrintOverlay& overlay) {
  const QJsonObject thickness = json.value(QStringLiteral("thickness")).toObject();
  if (thickness.isEmpty()) {
    return;
  }
  // The legend keeps its colors on another background: the scale's are
  // the same on both.
  overlay.surface = true;
  overlay.title = json.value(QStringLiteral("title")).toString();
  overlay.thinColor = colors.thin;
  // The labels, the legend and the hover in the design's length unit
  // (mitcad#3449, withDesignUnit); none: mm.
  const QString unit = json.value(QStringLiteral("unit")).toString();
  overlay.unit = unit;
  const double low = thickness.value(QStringLiteral("low")).toDouble();
  const double high = thickness.value(QStringLiteral("high")).toDouble();
  const QJsonValue maximum = thickness.value(QStringLiteral("maximum"));
  const double over = maximum.isDouble() ? maximum.toDouble() : std::numeric_limits<double>::infinity();
  for (const QJsonValue& value : thickness.value(QStringLiteral("meshes")).toArray()) {
    const QJsonObject mesh = value.toObject();
    const QJsonArray positions = mesh.value(QStringLiteral("positions")).toArray();
    const QJsonArray walls = mesh.value(QStringLiteral("values")).toArray();
    const qsizetype count = std::min(positions.size() / 9, walls.size());
    for (qsizetype p = 0; p < count; ++p) {
      // A piece whose ray met no other side is not colored.
      if (!walls.at(p).isDouble()) {
        continue;
      }
      const double wall = walls.at(p).toDouble();
      const QColor color = wall > over + 1e-6 ? colors.over : thicknessColor(wall, low, high, colors.scale);
      for (qsizetype c = 0; c < 9; ++c) {
        overlay.shaded.push_back(static_cast<float>(positions.at(p * 9 + c).toDouble()));
      }
      for (int k = 0; k < 3; ++k) {
        overlay.shadedColors.push_back(color.rgb());
      }
      overlay.thicknessValues.push_back(static_cast<float>(wall));
    }
  }
  for (const QJsonValue& body : thickness.value(QStringLiteral("thin")).toArray()) {
    appendTriangles(body, overlay.thin);
  }
  const std::optional<std::array<double, 3>> thinnest = pointOf(thickness.value(QStringLiteral("thinnest_at")));
  if (thickness.value(QStringLiteral("thinnest")).isDouble() && thinnest) {
    overlay.thinnest = thinnest;
    const double thinnestWall = thickness.value(QStringLiteral("thinnest")).toDouble();
    overlay.thinnestLabel = QObject::tr("Thinnest %1").arg(lengthText(thinnestWall, unit, fixed(thinnestWall, 2)));
  }
  const std::optional<std::array<double, 3>> thickest = pointOf(thickness.value(QStringLiteral("thickest_at")));
  if (thickness.value(QStringLiteral("thickest")).isDouble() && thickest) {
    overlay.thickest = thickest;
    const double thickestWall = thickness.value(QStringLiteral("thickest")).toDouble();
    overlay.thickestLabel = QObject::tr("Thickest %1").arg(lengthText(thickestWall, unit, fixed(thickestWall, 2)));
    overlay.thickColor = colors.scale[2];
  }
  const double minimum = thickness.value(QStringLiteral("minimum")).toDouble();
  overlay.legend.emplace_back(colors.thin, QObject::tr("Under %1").arg(lengthText(minimum, unit, plain(minimum))));
  if (thickness.value(QStringLiteral("low")).isDouble() && thickness.value(QStringLiteral("high")).isDouble()) {
    const double middle = (low + high) / 2.0;
    overlay.legend.emplace_back(colors.scale[0], lengthText(low, unit, fixed(low, 2)));
    overlay.legend.emplace_back(colors.scale[1], lengthText(middle, unit, fixed(middle, 2)));
    overlay.legend.emplace_back(colors.scale[2], lengthText(high, unit, fixed(high, 2)));
  }
  if (maximum.isDouble()) {
    const double most = maximum.toDouble();
    overlay.legend.emplace_back(colors.over, QObject::tr("Over %1").arg(lengthText(most, unit, plain(most))));
  }
}

std::optional<double> thicknessAt(const std::vector<float>& triangles, const std::vector<float>& walls,
                                  const std::array<double, 3>& origin, const std::array<double, 3>& direction) {
  const std::size_t count = std::min(triangles.size() / 9, walls.size());
  double nearest = std::numeric_limits<double>::infinity();
  std::optional<double> found;
  const auto sub = [](const std::array<double, 3>& a, const std::array<double, 3>& b) {
    return std::array<double, 3>{a[0] - b[0], a[1] - b[1], a[2] - b[2]};
  };
  const auto cross = [](const std::array<double, 3>& a, const std::array<double, 3>& b) {
    return std::array<double, 3>{a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]};
  };
  const auto dot = [](const std::array<double, 3>& a, const std::array<double, 3>& b) {
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  };
  for (std::size_t t = 0; t < count; ++t) {
    if (std::isnan(walls[t])) {
      continue;
    }
    const float* v = triangles.data() + t * 9;
    const std::array<double, 3> a{v[0], v[1], v[2]};
    const std::array<double, 3> e1 = sub({v[3], v[4], v[5]}, a);
    const std::array<double, 3> e2 = sub({v[6], v[7], v[8]}, a);
    // The ray against the triangle's plane in barycentric terms, both sides.
    const std::array<double, 3> p = cross(direction, e2);
    const double det = dot(e1, p);
    if (std::abs(det) < 1e-12) {
      continue;
    }
    const std::array<double, 3> s = sub(origin, a);
    const double u = dot(s, p) / det;
    if (u < 0.0 || u > 1.0) {
      continue;
    }
    const std::array<double, 3> q = cross(s, e1);
    const double w = dot(direction, q) / det;
    if (w < 0.0 || u + w > 1.0) {
      continue;
    }
    const double distance = dot(e2, q) / det;
    if (distance > 0.0 && distance < nearest) {
      nearest = distance;
      found = static_cast<double>(walls[t]);
    }
  }
  return found;
}

} // namespace mitcad
