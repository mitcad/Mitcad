// SPDX-License-Identifier: MIT
#include "SymmetryCheck.hpp"

#include <cmath>
#include <cstddef>

#include <QJsonValue>
#include <QObject>

#include "../framework/LengthUnits.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "ThicknessAnalysis.hpp"

namespace mitcad {

const char* const kSymmetryByReference = "reference";
const char* const kSymmetryByFaces = "faces";
const char* const kSymmetryByPoints = "points";

namespace {

// The classes in the answer's words, in the order of the colours.
const char* const kClasses[3] = {"symmetric", "asymmetric", "unique"};

// A number with `decimals` decimals, always with a point, never "-0.0".
QString fixed(double value, int decimals) {
  QString text = QString::number(value, 'f', decimals);
  if (text.startsWith(QLatin1Char('-')) && text.toDouble() == 0.0) {
    text.remove(0, 1);
  }
  return text;
}

// A number without trailing zeros ("1", "0.01").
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

// How many of a body's faces are of class `c`.
int facesOf(const QJsonObject& body, int c) {
  int count = 0;
  for (const QJsonValue& face : body.value(QStringLiteral("faces")).toArray()) {
    if (face.toObject().value(QStringLiteral("class")).toString() == QLatin1String(kClasses[c])) {
      ++count;
    }
  }
  return count;
}

// A vector of the answer's plane ("origin" or "normal"), rounded so that a
// value on an axis reads as one: "(0, 0, 1)"; each coordinate through
// `shown` (the origin's in the design's unit).
template <typename Shown> QString vectorText(const QJsonObject& plane, const char* key, double step, Shown shown) {
  const QJsonArray v = plane.value(QLatin1String(key)).toArray();
  if (v.size() != 3) {
    return QStringLiteral("(?)");
  }
  const auto coordinate = [&](int i) { return shown(std::round(v.at(i).toDouble() / step) * step); };
  return QStringLiteral("(%1, %2, %3)").arg(coordinate(0), coordinate(1), coordinate(2));
}

QString originLog(const QJsonObject& answer) {
  return vectorText(answer.value(QStringLiteral("plane")).toObject(), "origin", 1e-6,
                    [](double value) { return plain(value); });
}

QString normalText(const QJsonObject& answer) {
  return vectorText(answer.value(QStringLiteral("plane")).toObject(), "normal", 1e-4,
                    [](double value) { return plain(value); });
}

double toleranceOfAnswer(const QJsonObject& answer) {
  const double tolerance = answer.value(QStringLiteral("tolerance")).toDouble(kDefaultSymmetryTolerance);
  return tolerance > 0.0 && std::isfinite(tolerance) ? tolerance : kDefaultSymmetryTolerance;
}

// The status line's words: "Symmetric within 0.01 mm" or "Not symmetric
// within 0.01 mm".
QString statusText(bool symmetric, const QString& tolerance) {
  return symmetric ? QObject::tr("Symmetric within %1").arg(tolerance)
                   : QObject::tr("Not symmetric within %1").arg(tolerance);
}

// The classes' lines of one body or of the total, and its status line.
void describe(const QJsonObject& entry, const int faces[3], const std::array<QColor, 3>& colors, const QString& unit,
              const QString& tolerance, QStringList& lines) {
  const std::array<QString, 3> words = symmetryClassWords();
  for (int c = 0; c < 3; ++c) {
    const std::size_t k = static_cast<std::size_t>(c);
    // The area in the design's length unit (mitcad#3449).
    const double area = areaOf(entry, c);
    lines << QStringLiteral("<span style='color:%1'>&#9632;</span> %2: %3 (%4 %), %5")
                 .arg(colors[k].name(), words[k],
                      readoutArea(area, unit, QStringLiteral("%1 mm²").arg(fixed(area, 1))),
                      fixed(percentOf(entry, c), 1), QObject::tr("%n face(s)", nullptr, faces[c]));
  }
  const bool symmetric = entry.value(QStringLiteral("symmetric")).toBool();
  lines << (symmetric ? QStringLiteral("<b>%1</b>") : QStringLiteral("%1")).arg(statusText(symmetric, tolerance));
}

// The classes of one body or of the total in the log's words.
QString logged(const QJsonObject& entry, const int faces[3], double tolerance) {
  QStringList parts;
  for (int c = 0; c < 3; ++c) {
    parts << QStringLiteral("%1 %2 face(s) %3 mm^2 (%4 %)")
                 .arg(QLatin1String(kClasses[c]))
                 .arg(faces[c])
                 .arg(fixed(areaOf(entry, c), 1), fixed(percentOf(entry, c), 1));
  }
  parts << QStringLiteral("%1 within %2 mm")
               .arg(entry.value(QStringLiteral("symmetric")).toBool() ? QStringLiteral("symmetric")
                                                                      : QStringLiteral("not symmetric"),
                    plain(tolerance));
  return parts.join(QStringLiteral(", "));
}

// A body's name: the answer's, else `name`'s.
QString nameOf(const QJsonObject& body, const BodyNames& name) {
  const QString given = body.value(QStringLiteral("name")).toString();
  return given.isEmpty() ? name(body.value(QStringLiteral("body")).toString()) : given;
}

} // namespace

QJsonObject symmetryCheckDef(const QJsonArray& bodies, const QString& mode, const QJsonArray& references,
                             const QStringList& occurrences, double tolerance) {
  QJsonObject def{{QStringLiteral("type"), QStringLiteral("symmetry")},
                  {QStringLiteral("bodies"), bodies},
                  {QStringLiteral("mode"), mode},
                  {QStringLiteral("references"), references},
                  {QStringLiteral("tolerance"), tolerance}};
  // One occurrence per reference, kept only when one of them has one (a
  // reference in a component's occurrence, as Draft Analysis keeps its
  // pull's).
  bool any = false;
  QJsonArray kept;
  for (qsizetype i = 0; i < references.size(); ++i) {
    const QString occurrence = i < occurrences.size() ? occurrences.at(i) : QString();
    any = any || !occurrence.isEmpty();
    kept.append(occurrence.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(occurrence));
  }
  if (any) {
    def.insert(QStringLiteral("occurrences"), kept);
  }
  return def;
}

QString symmetryModeOf(const QJsonObject& def) {
  const QString mode = def.value(QStringLiteral("mode")).toString();
  return mode == QLatin1String(kSymmetryByFaces) || mode == QLatin1String(kSymmetryByPoints)
             ? mode
             : QString::fromLatin1(kSymmetryByReference);
}

int symmetryReferenceCount(const QString& mode) { return mode == QLatin1String(kSymmetryByReference) ? 1 : 2; }

double symmetryToleranceOf(const QJsonObject& def) {
  const QJsonValue tolerance = def.value(QStringLiteral("tolerance"));
  const double value = tolerance.toDouble(-1.0);
  return tolerance.isDouble() && std::isfinite(value) && value > 0.0 ? value : kDefaultSymmetryTolerance;
}

QJsonObject symmetryCheckQuery(const QJsonObject& def, bool triangles) {
  // The definition's fields only: an analysis as the model lists it has
  // its name, visibility, plane or error too.
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("symmetry_check")},
                      {QStringLiteral("bodies"), def.value(QStringLiteral("bodies")).toArray()},
                      {QStringLiteral("mode"), symmetryModeOf(def)},
                      {QStringLiteral("references"), def.value(QStringLiteral("references")).toArray()},
                      {QStringLiteral("tolerance"), symmetryToleranceOf(def)},
                      {QStringLiteral("triangles"), triangles}};
  const QJsonValue occurrences = def.value(QStringLiteral("occurrences"));
  if (occurrences.isArray()) {
    request.insert(QStringLiteral("occurrences"), occurrences);
  }
  return request;
}

QString runSymmetryCheck(const QJsonObject& def, const PrintQuery& query, QJsonObject& answer) {
  answer = query(symmetryCheckQuery(def), true);
  // In plain words (mitcad#1612).
  const QJsonValue error = answer.value(QStringLiteral("error"));
  return error.isString() ? userText(error.toString()) : QString();
}

std::array<QString, 3> symmetryClassWords() {
  return {QObject::tr("Symmetric"), QObject::tr("Asymmetric"), QObject::tr("Unique")};
}

std::array<QColor, 3> symmetryColors(bool dark) {
  return {viewColor(ColorRole::SymmetrySymmetric, dark), viewColor(ColorRole::SymmetryAsymmetric, dark),
          viewColor(ColorRole::SymmetryUnique, dark)};
}

QString symmetryToleranceText(double millimetres, const QString& unit) {
  if (millimetreUnit(unit)) {
    return QStringLiteral("%1 mm").arg(plain(millimetres));
  }
  // Six decimals keep 0.01 mm told from its neighbours in inches.
  return QStringLiteral("%1 %2").arg(plainDecimal(millimetres / lengthUnitSize(unit), 6), unit);
}

QString symmetryCheckText(const QJsonObject& answer, const BodyNames& name, const std::array<QColor, 3>& colors,
                          const QString& unit) {
  const QString tolerance = symmetryToleranceText(toleranceOfAnswer(answer), unit);
  const QString origin = vectorText(answer.value(QStringLiteral("plane")).toObject(), "origin", 1e-6,
                                    [&unit](double value) { return readoutCoordinate(value, unit, plain(value)); });
  QStringList parts{QObject::tr("Mirrored in the plane through %1 with the normal %2; a point matches within %3.")
                        .arg(origin, normalText(answer), tolerance)};
  const QJsonArray bodies = answer.value(QStringLiteral("bodies")).toArray();
  int total[3] = {0, 0, 0};
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    const int faces[3] = {facesOf(body, 0), facesOf(body, 1), facesOf(body, 2)};
    for (int c = 0; c < 3; ++c) {
      total[c] += faces[c];
    }
    QStringList lines{QStringLiteral("<b>%1</b>").arg(nameOf(body, name).toHtmlEscaped())};
    describe(body, faces, colors, unit, tolerance, lines);
    parts << lines.join(QStringLiteral("<br>"));
  }
  if (bodies.size() > 1) {
    QStringList lines{QStringLiteral("<b>%1</b>").arg(QObject::tr("Total"))};
    describe(answer, total, colors, unit, tolerance, lines);
    parts << lines.join(QStringLiteral("<br>"));
  }
  parts << QObject::tr("<i>Each face is compared with the mirror image of the same body only; an asymmetric face "
                       "counts with its whole area.</i>");
  return parts.join(QStringLiteral("<br><br>"));
}

QString symmetryCheckLog(const QJsonObject& answer, const BodyNames& name) {
  const double tolerance = toleranceOfAnswer(answer);
  QStringList bodies;
  const QJsonArray all = answer.value(QStringLiteral("bodies")).toArray();
  int total[3] = {0, 0, 0};
  for (const QJsonValue& value : all) {
    const QJsonObject body = value.toObject();
    const int faces[3] = {facesOf(body, 0), facesOf(body, 1), facesOf(body, 2)};
    for (int c = 0; c < 3; ++c) {
      total[c] += faces[c];
    }
    bodies << QStringLiteral("%1 %2").arg(nameOf(body, name), logged(body, faces, tolerance));
  }
  if (all.size() > 1) {
    bodies << QStringLiteral("total %1").arg(logged(answer, total, tolerance));
  }
  return QStringLiteral("plane %1 normal %2, tolerance %3 mm: %4")
      .arg(originLog(answer), normalText(answer), plain(tolerance),
           bodies.isEmpty() ? QStringLiteral("no body") : bodies.join(QStringLiteral("; ")));
}

QJsonObject symmetryOverlayJson(const QJsonObject& answer, const QString& title) {
  QJsonObject symmetry;
  for (const char* const name : kClasses) {
    // Each body's triangles of the class, one array per body.
    QJsonArray parts;
    for (const QJsonValue& value : answer.value(QStringLiteral("bodies")).toArray()) {
      parts.append(value.toObject().value(QStringLiteral("triangles")).toObject().value(QLatin1String(name)).toArray());
    }
    symmetry.insert(QLatin1String(name), parts);
  }
  return {{QStringLiteral("symmetry"), symmetry}, {QStringLiteral("title"), title}};
}

void addSymmetryOverlay(const QJsonObject& json, const std::array<QColor, 3>& colors, PrintOverlay& overlay) {
  const QJsonValue value = json.value(QStringLiteral("symmetry"));
  if (!value.isObject()) {
    return;
  }
  const QJsonObject symmetry = value.toObject();
  overlay.symmetry = true;
  overlay.title = json.value(QStringLiteral("title")).toString();
  // In the places of Draft Analysis' classes, in the classes' own colors:
  // the view draws them alike and recolors them for its background.
  overlay.draftColors = colors;
  const std::array<QString, 3> words = symmetryClassWords();
  for (std::size_t c = 0; c < 3; ++c) {
    overlay.draft[c].clear();
    for (const QJsonValue& body : symmetry.value(QLatin1String(kClasses[c])).toArray()) {
      for (const QJsonValue& triangle : body.toArray()) {
        const QJsonArray numbers = triangle.toArray();
        if (numbers.size() != 9) {
          continue;
        }
        for (const QJsonValue& coordinate : numbers) {
          overlay.draft[c].push_back(static_cast<float>(coordinate.toDouble()));
        }
      }
    }
    overlay.legend.emplace_back(colors[c], words[c]);
  }
}

std::optional<int> symmetryClassAt(const std::array<std::vector<float>, 3>& classes,
                                   const std::array<double, 3>& origin, const std::array<double, 3>& direction) {
  // The classes' triangles together, each with its class in place of a
  // wall: the nearest along the ray, as Thickness Analysis' hover finds its
  // piece.
  std::vector<float> triangles;
  std::vector<float> classOf;
  for (std::size_t c = 0; c < classes.size(); ++c) {
    const std::size_t count = classes[c].size() / 9;
    triangles.insert(triangles.end(), classes[c].begin(),
                     classes[c].begin() + static_cast<std::ptrdiff_t>(count * 9));
    classOf.insert(classOf.end(), count, static_cast<float>(c));
  }
  const std::optional<double> found = thicknessAt(triangles, classOf, origin, direction);
  if (!found) {
    return std::nullopt;
  }
  return static_cast<int>(std::lround(*found));
}

QString symmetryHoverText(int symmetryClass) {
  switch (symmetryClass) {
  case 0:
    return QObject::tr("Symmetric face");
  case 1:
    return QObject::tr("Asymmetric face");
  default:
    return QObject::tr("Unique face");
  }
}

} // namespace mitcad
