// SPDX-License-Identifier: MIT
#include "AccessibilityAnalysis.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>

#include <QObject>
#include <QStringList>

#include "../framework/LengthUnits.hpp"
#include "../framework/UserText.hpp"

namespace mitcad {
namespace {

// The classes in the answer's words, in the order of the colors and rows:
// accessible, partly accessible, not accessible.
const char* const kClasses[3] = {"accessible", "partial", "inaccessible"};

// A number with `decimals` decimals, always with a point, never "-0.0".
QString fixed(double value, int decimals) {
  QString text = QString::number(value, 'f', decimals);
  if (text.startsWith(QLatin1Char('-')) && text.toDouble() == 0.0) {
    text.remove(0, 1);
  }
  return text;
}

// A number without trailing zeros ("1", "2.5").
QString plain(double value) {
  QString text = QString::number(value, 'f', 6);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text == QStringLiteral("-0") ? QStringLiteral("0") : text;
}

double areaOf(const QJsonObject& entry, int c) {
  return entry.value(QStringLiteral("%1_area").arg(QLatin1String(kClasses[c]))).toDouble();
}

double percentOf(const QJsonObject& entry, int c) {
  const QJsonValue share = entry.value(QStringLiteral("%1_share").arg(QLatin1String(kClasses[c])));
  if (share.isDouble()) {
    return 100.0 * share.toDouble();
  }
  const double area = entry.value(QStringLiteral("area")).toDouble();
  return area > 0.0 ? 100.0 * areaOf(entry, c) / area : 0.0;
}

// A point or a direction: "(0, 0, 1)", rounded so that one along an axis
// reads as one.
QString vectorText(const QJsonValue& value) {
  const QJsonArray v = value.toArray();
  if (v.size() != 3) {
    return QStringLiteral("(?)");
  }
  const auto coordinate = [&v](int i) { return plain(std::round(v.at(i).toDouble() * 1e4) / 1e4); };
  return QStringLiteral("(%1, %2, %3)").arg(coordinate(0), coordinate(1), coordinate(2));
}

// An area in the design's length unit (mitcad#3449): "400.0 mm²" in a mm
// design as it always was.
QString areaText(double squareMillimetres, const QString& unit) {
  return readoutArea(squareMillimetres, unit, QStringLiteral("%1 mm²").arg(fixed(squareMillimetres, 1)));
}

// A point in the design's length unit (mitcad#3449): vectorText's words
// in a mm design.
QString pointText(const QJsonValue& value, const QString& unit) {
  const QJsonArray v = value.toArray();
  if (millimetreUnit(unit) || v.size() != 3) {
    return vectorText(value);
  }
  const auto coordinate = [&v, &unit](int i) { return coordinateInUnit(v.at(i).toDouble(), unit); };
  return QStringLiteral("(%1, %2, %3)").arg(coordinate(0), coordinate(1), coordinate(2));
}

// Where the tool comes from, in the log's words: "direction (0, 0, 1)" or
// "plane (0, 0, 15) normal (0, 0, 1)".
QString approachLog(const QJsonObject& answer) {
  const QJsonObject plane = answer.value(QStringLiteral("plane")).toObject();
  if (!plane.isEmpty()) {
    return QStringLiteral("plane %1 normal %2")
        .arg(vectorText(plane.value(QStringLiteral("origin"))), vectorText(plane.value(QStringLiteral("normal"))));
  }
  return QStringLiteral("direction %1").arg(vectorText(answer.value(QStringLiteral("direction"))));
}

// The same in the panel's words.
// The plane's point and the tool's radius in the design's length unit
// (mitcad#3449).
QString approachText(const QJsonObject& answer, const QString& unit) {
  const QJsonObject plane = answer.value(QStringLiteral("plane")).toObject();
  const double radius = answer.value(QStringLiteral("tool_radius")).toDouble();
  const QString from =
      plane.isEmpty() ? QObject::tr("Reached from the direction %1").arg(vectorText(answer.value(QStringLiteral("direction"))))
                      : QObject::tr("Reached from the plane through %1, square to it")
                            .arg(pointText(plane.value(QStringLiteral("origin")), unit));
  const QString tool =
      radius > 0.0
          ? QObject::tr("by a tool of radius %1")
                .arg(readoutLength(radius, unit, QStringLiteral("%1 mm").arg(plain(radius))))
          : QObject::tr("by a ray");
  return QStringLiteral("%1, %2.").arg(from, tool);
}

// The classes' words, in the order of kClasses.
QString classWords(int c) {
  return c == 0 ? QObject::tr("Accessible") : c == 1 ? QObject::tr("Partly accessible") : QObject::tr("Not accessible");
}

// A body's name: the answer's, else `name`'s.
QString nameOf(const QJsonObject& body, const BodyNames& name) {
  const QString given = body.value(QStringLiteral("name")).toString();
  return given.isEmpty() ? name(body.value(QStringLiteral("body")).toString()) : given;
}

// The classes' lines of one body or of the total.
void describe(const QJsonObject& entry, const AccessColors& colors, const QString& unit, QStringList& lines) {
  for (int c = 0; c < 3; ++c) {
    lines << QStringLiteral("<span style='color:%1'>&#9632;</span> %2: %3 (%4 %)")
                 .arg(colors[static_cast<std::size_t>(c)].name(), classWords(c), areaText(areaOf(entry, c), unit),
                      fixed(percentOf(entry, c), 1));
  }
}

// The classes of one body or of the total in the log's words.
QString logged(const QJsonObject& entry) {
  const char* const words[3] = {"accessible", "partly", "not"};
  QStringList parts;
  for (int c = 0; c < 3; ++c) {
    parts << QStringLiteral("%1 %2 mm^2 (%3 %)")
                 .arg(QLatin1String(words[c]), fixed(areaOf(entry, c), 1), fixed(percentOf(entry, c), 1));
  }
  return parts.join(QStringLiteral(", "));
}

// A box around faces, a little larger than they are, as a result link
// ("box:x0,y0,z0,x1,y1,z1"); empty without any.
class Box {
public:
  void add(const QJsonObject& face) {
    const QJsonArray min = face.value(QStringLiteral("min")).toArray();
    const QJsonArray max = face.value(QStringLiteral("max")).toArray();
    if (min.size() != 3 || max.size() != 3) {
      return;
    }
    for (int i = 0; i < 3; ++i) {
      const auto k = static_cast<std::size_t>(i);
      m_low[k] = m_any ? std::min(m_low[k], min.at(i).toDouble()) : min.at(i).toDouble();
      m_high[k] = m_any ? std::max(m_high[k], max.at(i).toDouble()) : max.at(i).toDouble();
    }
    m_any = true;
  }
  QString link() const {
    if (!m_any) {
      return QString();
    }
    // A tenth of its size and a millimetre around it, so that a flat face
    // is seen with what is around it.
    double size = 0.0;
    for (std::size_t k = 0; k < 3; ++k) {
      size = std::max(size, m_high[k] - m_low[k]);
    }
    const double margin = size / 10.0 + 1.0;
    QStringList numbers;
    for (std::size_t k = 0; k < 3; ++k) {
      numbers << plain(m_low[k] - margin);
    }
    for (std::size_t k = 0; k < 3; ++k) {
      numbers << plain(m_high[k] + margin);
    }
    return QStringLiteral("box:%1").arg(numbers.join(QLatin1Char(',')));
  }

private:
  bool m_any = false;
  std::array<double, 3> m_low{};
  std::array<double, 3> m_high{};
};

// A face of a body as a place the pointer over a row paints.
QJsonObject facePlace(const QString& body, const QJsonObject& face) {
  return {{QStringLiteral("kind"), QStringLiteral("face")},
          {QStringLiteral("body"), body},
          {QStringLiteral("name"), face.value(QStringLiteral("face")).toString()}};
}

} // namespace

QJsonObject accessibilityAnalysisDef(const QJsonArray& bodies, bool planeMethod, const QJsonValue& reference,
                                     const QString& occurrence, bool flip, double toolRadius,
                                     const std::optional<QJsonArray>& obstacles) {
  QJsonObject def{{QStringLiteral("type"), QStringLiteral("accessibility")}, {QStringLiteral("bodies"), bodies}};
  const bool picked = reference.isObject() || reference.isString();
  if (planeMethod) {
    def.insert(QStringLiteral("method"), QStringLiteral("plane"));
    if (picked) {
      def.insert(QStringLiteral("plane"), reference);
    }
  } else {
    if (picked) {
      def.insert(QStringLiteral("direction"), reference);
    }
    if (flip) {
      def.insert(QStringLiteral("flip"), true);
    }
  }
  if (picked && !occurrence.isEmpty()) {
    def.insert(QStringLiteral("occurrence"), occurrence);
  }
  if (toolRadius > 0.0 && std::isfinite(toolRadius)) {
    def.insert(QStringLiteral("tool_radius"), toolRadius);
  }
  if (obstacles) {
    def.insert(QStringLiteral("obstacles"), *obstacles);
  }
  return def;
}

double accessibilityToolRadiusOf(const QJsonObject& def) {
  const double radius = def.value(QStringLiteral("tool_radius")).toDouble(0.0);
  return std::isfinite(radius) && radius > 0.0 ? radius : 0.0;
}

bool accessibilityPlaneMethod(const QJsonObject& def) {
  return def.value(QStringLiteral("method")).toString() == QStringLiteral("plane");
}

QJsonObject accessibilityAnalysisQuery(const QJsonObject& def) {
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("accessibility_analysis")},
                      {QStringLiteral("bodies"), def.value(QStringLiteral("bodies")).toArray()}};
  for (const char* field : {"method", "direction", "plane", "occurrence", "flip", "obstacles"}) {
    const QJsonValue value = def.value(QLatin1String(field));
    if (!value.isUndefined() && !value.isNull()) {
      request.insert(QLatin1String(field), value);
    }
  }
  const double radius = accessibilityToolRadiusOf(def);
  if (radius > 0.0) {
    request.insert(QStringLiteral("tool_radius"), radius);
  }
  return request;
}

QString runAccessibilityAnalysis(const QJsonObject& def, const PrintQuery& query, QJsonObject& answer) {
  answer = query(accessibilityAnalysisQuery(def), true);
  // In plain words (mitcad#1612).
  const QJsonValue error = answer.value(QStringLiteral("error"));
  return error.isString() ? userText(error.toString()) : QString();
}

QString accessibilityAnalysisText(const QJsonObject& answer, const BodyNames& name, const AccessColors& colors,
                                  const QString& unit) {
  QStringList parts{approachText(answer, unit)};
  const QJsonArray bodies = answer.value(QStringLiteral("bodies")).toArray();
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    QStringList lines{QStringLiteral("<b>%1</b>").arg(nameOf(body, name).toHtmlEscaped())};
    describe(body, colors, unit, lines);
    parts << lines.join(QStringLiteral("<br>"));
  }
  if (bodies.size() > 1) {
    QStringList lines{QStringLiteral("<b>%1</b>").arg(QObject::tr("Total"))};
    describe(answer, colors, unit, lines);
    parts << lines.join(QStringLiteral("<br>"));
  }
  return parts.join(QStringLiteral("<br><br>"));
}

void accessibilityRows(const QJsonObject& answer, const BodyNames& name, const AccessColors& colors,
                       Inspection& result, const QString& unit) {
  const QJsonArray bodies = answer.value(QStringLiteral("bodies")).toArray();
  // The three classes in total, each with its faces.
  for (int c = 0; c < 3; ++c) {
    Inspection::Value row;
    row.name = classWords(c);
    row.value = QStringLiteral("%1 (%2 %)").arg(areaText(areaOf(answer, c), unit), fixed(percentOf(answer, c), 1));
    row.swatch = colors[static_cast<std::size_t>(c)];
    row.main = c == 0;
    Box box;
    for (const QJsonValue& value : bodies) {
      const QJsonObject body = value.toObject();
      const QString uid = body.value(QStringLiteral("body")).toString();
      for (const QJsonValue& entry : body.value(QStringLiteral("faces")).toArray()) {
        const QJsonObject face = entry.toObject();
        if (face.value(QStringLiteral("class")).toString() != QLatin1String(kClasses[c])) {
          continue;
        }
        box.add(face);
        if (face.value(QStringLiteral("face")).isString()) {
          row.places.append(facePlace(uid, face));
        }
      }
    }
    row.link = box.link();
    if (!row.link.isEmpty()) {
      row.tip = QObject::tr("Click to show these faces");
    }
    result.values.push_back(row);
  }
  // Per body, its faces not reached all over.
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    const QString uid = body.value(QStringLiteral("body")).toString();
    Inspection::Group group;
    group.title = QObject::tr("%1: faces not reached").arg(nameOf(body, name));
    int more = 0;
    for (const QJsonValue& entry : body.value(QStringLiteral("faces")).toArray()) {
      const QJsonObject face = entry.toObject();
      const QString kind = face.value(QStringLiteral("class")).toString();
      if (kind == QLatin1String(kClasses[0])) {
        continue;
      }
      if (static_cast<int>(group.values.size()) >= kAccessibilityFaceRows) {
        ++more;
        continue;
      }
      Inspection::Value row;
      row.name = QObject::tr("Face %1").arg(face.value(QStringLiteral("index")).toInt() + 1);
      row.value = kind == QLatin1String(kClasses[1])
                      ? QObject::tr("partly, %1 % reached")
                            .arg(fixed(100.0 * face.value(QStringLiteral("reached_share")).toDouble(), 0))
                      : QObject::tr("not accessible");
      row.swatch = kind == QLatin1String(kClasses[1]) ? colors[1] : colors[2];
      if (face.value(QStringLiteral("face")).isString()) {
        row.places.append(facePlace(uid, face));
      }
      Box box;
      box.add(face);
      row.link = box.link();
      row.tip = QObject::tr("%1; click to show the face")
                    .arg(areaText(face.value(QStringLiteral("area")).toDouble(), unit));
      group.values.push_back(row);
    }
    if (more > 0) {
      Inspection::Value row;
      row.name = QObject::tr("More faces");
      row.value = QString::number(more);
      group.values.push_back(row);
    }
    if (!group.values.empty()) {
      result.groups.push_back(group);
    }
  }
}

QString accessibilityAnalysisLog(const QJsonObject& answer, const BodyNames& name) {
  QStringList bodies;
  const QJsonArray all = answer.value(QStringLiteral("bodies")).toArray();
  for (const QJsonValue& value : all) {
    const QJsonObject body = value.toObject();
    bodies << QStringLiteral("%1 %2").arg(nameOf(body, name), logged(body));
  }
  if (all.size() > 1) {
    bodies << QStringLiteral("total %1").arg(logged(answer));
  }
  return QStringLiteral("%1, tool radius %2 mm, %3 obstacle(s): %4")
      .arg(approachLog(answer), plain(answer.value(QStringLiteral("tool_radius")).toDouble()))
      .arg(answer.value(QStringLiteral("obstacles")).toInt())
      .arg(bodies.isEmpty() ? QStringLiteral("no body") : bodies.join(QStringLiteral("; ")));
}

QJsonObject accessibilityOverlayJson(const QJsonObject& answer, const QString& title) {
  QJsonObject classes;
  for (const char* const name : kClasses) {
    // Each body's triangles of the class, one array per body.
    QJsonArray parts;
    for (const QJsonValue& value : answer.value(QStringLiteral("bodies")).toArray()) {
      parts.append(value.toObject().value(QStringLiteral("triangles")).toObject().value(QLatin1String(name)).toArray());
    }
    classes.insert(QLatin1String(name), parts);
  }
  return {{QStringLiteral("accessibility"), classes}, {QStringLiteral("title"), title}};
}

} // namespace mitcad
