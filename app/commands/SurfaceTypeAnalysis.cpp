// SPDX-License-Identifier: MIT
#include "SurfaceTypeAnalysis.hpp"

#include <cstddef>

#include <QObject>
#include <QStringList>

#include <BRepAdaptor_Curve.hxx>
#include <GeomAbs_CurveType.hxx>
#include <Standard_Failure.hxx>

#include "../framework/LengthUnits.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "mitcad/geometry/datum.hpp"
#include "mitcad/geometry/surface_type.hpp"

namespace mitcad {

const char* const kSurfaceTypeClassNames[kSurfaceTypeClasses] = {"planar",   "cylindrical", "conical", "spherical",
                                                                  "toroidal", "spline",      "other"};

namespace {

// A number with `decimals` decimals, always with a point, never "-0.0".
QString fixed(double value, int decimals) {
  QString text = QString::number(value, 'f', decimals);
  if (text.startsWith(QLatin1Char('-')) && text.toDouble() == 0.0) {
    text.remove(0, 1);
  }
  return text;
}

// The title of a face on an analytic surface, empty for another type.
QString analyticTitle(geometry::SurfaceType type) {
  switch (type) {
  case geometry::SurfaceType::Plane:
    return QObject::tr("planar face");
  case geometry::SurfaceType::Cylinder:
    return QObject::tr("cylindrical face");
  case geometry::SurfaceType::Cone:
    return QObject::tr("conical face");
  case geometry::SurfaceType::Sphere:
    return QObject::tr("spherical face");
  case geometry::SurfaceType::Torus:
    return QObject::tr("toroidal face");
  default:
    return QString();
  }
}

// The title of a spline face on an analytic surface: "cylindrical face
// (spline)".
QString onSplineTitle(geometry::SurfaceType type) {
  switch (type) {
  case geometry::SurfaceType::Cylinder:
    return QObject::tr("cylindrical face (spline)");
  case geometry::SurfaceType::Cone:
    return QObject::tr("conical face (spline)");
  case geometry::SurfaceType::Sphere:
    return QObject::tr("spherical face (spline)");
  case geometry::SurfaceType::Torus:
    return QObject::tr("toroidal face (spline)");
  default:
    return QString();
  }
}

// An answer's (a body's or the total's) class entry by its name.
QJsonObject classOf(const QJsonObject& entry, const char* name) {
  for (const QJsonValue& value : entry.value(QStringLiteral("classes")).toArray()) {
    const QJsonObject found = value.toObject();
    if (found.value(QStringLiteral("class")).toString() == QLatin1String(name)) {
      return found;
    }
  }
  return {};
}

double percentOf(const QJsonObject& entry, const QJsonObject& found) {
  const QJsonValue share = found.value(QStringLiteral("share"));
  if (share.isDouble()) {
    return 100.0 * share.toDouble();
  }
  const double area = entry.value(QStringLiteral("area")).toDouble();
  return area > 0.0 ? 100.0 * found.value(QStringLiteral("area")).toDouble() / area : 0.0;
}

// The classes' lines of one body or of the total.
void describe(const QJsonObject& entry, const std::array<QColor, kSurfaceTypeClasses>& colors, const QString& unit,
              QStringList& lines) {
  const std::array<QString, kSurfaceTypeClasses> words = surfaceTypeClassWords();
  for (std::size_t c = 0; c < static_cast<std::size_t>(kSurfaceTypeClasses); ++c) {
    const QJsonObject found = classOf(entry, kSurfaceTypeClassNames[c]);
    const int faces = found.value(QStringLiteral("faces")).toInt();
    const int splines = found.value(QStringLiteral("spline_faces")).toInt();
    QString count = QObject::tr("%n face(s)", nullptr, faces);
    if (splines > 0) {
      count = QObject::tr("%1 (%n stored as a spline)", nullptr, splines).arg(count);
    }
    // The area in the design's length unit (mitcad#3449).
    const double area = found.value(QStringLiteral("area")).toDouble();
    lines << QStringLiteral("<span style='color:%1'>&#9632;</span> %2: %3, %4 (%5 %)")
                 .arg(colors[c].name(), words[c], count,
                      readoutArea(area, unit, QStringLiteral("%1 mm²").arg(fixed(area, 1))),
                      fixed(percentOf(entry, found), 1));
  }
}

// The classes with faces of one body or of the total in the log's words.
QString logged(const QJsonObject& entry) {
  QStringList parts;
  for (const char* const name : kSurfaceTypeClassNames) {
    const QJsonObject found = classOf(entry, name);
    const int faces = found.value(QStringLiteral("faces")).toInt();
    if (faces == 0) {
      continue;
    }
    QString part = QStringLiteral("%1 %2 face(s) %3 mm^2 (%4 %)")
                       .arg(QLatin1String(name))
                       .arg(faces)
                       .arg(fixed(found.value(QStringLiteral("area")).toDouble(), 1),
                            fixed(percentOf(entry, found), 1));
    const int splines = found.value(QStringLiteral("spline_faces")).toInt();
    if (splines > 0) {
      part += QStringLiteral(" (%1 spline)").arg(splines);
    }
    parts << part;
  }
  return parts.isEmpty() ? QStringLiteral("no face") : parts.join(QStringLiteral(", "));
}

// A body's name: the answer's, else `name`'s.
QString nameOf(const QJsonObject& body, const BodyNames& name) {
  const QString given = body.value(QStringLiteral("name")).toString();
  return given.isEmpty() ? name(body.value(QStringLiteral("body")).toString()) : given;
}

} // namespace

QString faceTypeTitle(const TopoDS_Face& face) {
  if (face.IsNull()) {
    return QString();
  }
  const geometry::FaceSurfaceType type = geometry::face_surface_type(face);
  switch (type.stored) {
  case geometry::SurfaceType::Plane:
  case geometry::SurfaceType::Cylinder:
  case geometry::SurfaceType::Cone:
  case geometry::SurfaceType::Sphere:
  case geometry::SurfaceType::Torus:
    return analyticTitle(type.stored);
  case geometry::SurfaceType::None:
    return QString(); // a mesh body's triangles
  default:
    break;
  }
  // A spline face on a cylinder, cone, sphere or torus within 1e-7 mm
  // (mitcad#5960).
  if (type.onAnalytic() && type.analytic != geometry::SurfaceType::Plane) {
    return onSplineTitle(type.analytic);
  }
  // A flat spline face (a sheet body's wall) and any other flat face is
  // planar, as its pick says (mitcad#1537, mitcad#1554).
  if (geometry::face_plane(face)) {
    return QObject::tr("planar face");
  }
  // Within 1e-6 mm of one of those surfaces, as its pick and Measure's rows
  // read it (mitcad#6252), a spline or another stored surface.
  if (const char* found = geometry::analytic_kind(face)) {
    const QLatin1String kind(found);
    const geometry::SurfaceType on = kind == QLatin1String("cylinder") ? geometry::SurfaceType::Cylinder
                                     : kind == QLatin1String("cone")   ? geometry::SurfaceType::Cone
                                     : kind == QLatin1String("sphere") ? geometry::SurfaceType::Sphere
                                     : kind == QLatin1String("torus")  ? geometry::SurfaceType::Torus
                                                                       : geometry::SurfaceType::None;
    if (on != geometry::SurfaceType::None) {
      return type.stored == geometry::SurfaceType::Spline ? onSplineTitle(on) : analyticTitle(on);
    }
  }
  switch (type.stored) {
  case geometry::SurfaceType::Spline:
    return QObject::tr("spline face");
  case geometry::SurfaceType::Revolution:
    return QObject::tr("revolved face");
  case geometry::SurfaceType::Extrusion:
    return QObject::tr("extruded face");
  case geometry::SurfaceType::Offset:
    return QObject::tr("offset face");
  default:
    return QString();
  }
}

QString edgeTypeTitle(const TopoDS_Edge& edge, bool sketch) {
  if (edge.IsNull()) {
    return QString();
  }
  GeomAbs_CurveType type = GeomAbs_OtherCurve;
  bool closed = false;
  try {
    const BRepAdaptor_Curve curve(edge);
    type = curve.GetType();
    closed = curve.IsClosed();
  } catch (const Standard_Failure&) {
    return QString();
  }
  switch (type) {
  case GeomAbs_Line:
    return sketch ? QObject::tr("sketch line") : QObject::tr("straight edge");
  case GeomAbs_Circle:
    if (sketch) {
      return closed ? QObject::tr("sketch circle") : QObject::tr("sketch arc");
    }
    return QObject::tr("circular edge");
  case GeomAbs_Ellipse:
    if (sketch) {
      // An elliptical arc apart from a whole ellipse (mitcad#3702).
      return closed ? QObject::tr("sketch ellipse") : QObject::tr("sketch elliptical arc");
    }
    // One with equal radii is a circle, as its rows say (mitcad#6252).
    return geometry::is_circular(edge) ? QObject::tr("circular edge") : QObject::tr("elliptical edge");
  case GeomAbs_BSplineCurve:
  case GeomAbs_BezierCurve:
    // A sketch's spline by its name (mitcad#3702).
    if (sketch) {
      return QObject::tr("sketch spline");
    }
    // A straight spline edge (a sheet body's edge) is straight and one that
    // runs on a circle circular, as their picks say (mitcad#1537,
    // mitcad#6252); another a spline (mitcad#5960).
    if (geometry::is_straight(edge)) {
      return QObject::tr("straight edge");
    }
    return geometry::is_circular(edge) ? QObject::tr("circular edge") : QObject::tr("spline edge");
  case GeomAbs_Parabola:
    return sketch ? QString() : QObject::tr("parabolic edge");
  case GeomAbs_Hyperbola:
    return sketch ? QString() : QObject::tr("hyperbolic edge");
  case GeomAbs_OffsetCurve:
    if (sketch) {
      return QString();
    }
    return geometry::is_circular(edge) ? QObject::tr("circular edge") : QObject::tr("offset edge");
  default:
    if (sketch) {
      return QString();
    }
    if (geometry::is_straight(edge)) {
      return QObject::tr("straight edge");
    }
    return geometry::is_circular(edge) ? QObject::tr("circular edge") : QString();
  }
}

QJsonObject surfaceTypeAnalysisDef(const QJsonArray& bodies, const QJsonArray& faces) {
  QJsonObject def{{QStringLiteral("type"), QStringLiteral("surface_type")}, {QStringLiteral("bodies"), bodies}};
  if (!faces.isEmpty()) {
    def.insert(QStringLiteral("faces"), faces);
  }
  return def;
}

QJsonObject surfaceTypeAnalysisQuery(const QJsonObject& def, bool triangles) {
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("surface_type_analysis")},
                      {QStringLiteral("bodies"), def.value(QStringLiteral("bodies")).toArray()},
                      {QStringLiteral("triangles"), triangles}};
  const QJsonArray faces = def.value(QStringLiteral("faces")).toArray();
  if (!faces.isEmpty()) {
    request.insert(QStringLiteral("faces"), faces);
  }
  return request;
}

QString runSurfaceTypeAnalysis(const QJsonObject& def, const PrintQuery& query, QJsonObject& answer) {
  answer = query(surfaceTypeAnalysisQuery(def), true);
  // In plain words (mitcad#1612).
  const QJsonValue error = answer.value(QStringLiteral("error"));
  return error.isString() ? userText(error.toString()) : QString();
}

std::array<QString, kSurfaceTypeClasses> surfaceTypeClassWords() {
  return {QObject::tr("Planar"),   QObject::tr("Cylindrical"), QObject::tr("Conical"), QObject::tr("Spherical"),
          QObject::tr("Toroidal"), QObject::tr("Spline"),      QObject::tr("Other")};
}

std::array<QColor, kSurfaceTypeClasses> surfaceTypeColors() {
  // The same on either background (Theme.cpp).
  return {viewColor(ColorRole::SurfaceTypePlanar, false),    viewColor(ColorRole::SurfaceTypeCylindrical, false),
          viewColor(ColorRole::SurfaceTypeConical, false),   viewColor(ColorRole::SurfaceTypeSpherical, false),
          viewColor(ColorRole::SurfaceTypeToroidal, false),  viewColor(ColorRole::SurfaceTypeSpline, false),
          viewColor(ColorRole::SurfaceTypeOther, false)};
}

QString surfaceTypeAnalysisText(const QJsonObject& answer, const BodyNames& name,
                                const std::array<QColor, kSurfaceTypeClasses>& colors, const QString& unit) {
  QStringList parts;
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
  if (bodies.isEmpty()) {
    parts << QObject::tr("No body to analyze.");
  }
  parts << QObject::tr("<i>A face stored as a spline that lies on a plane, cylinder, cone, sphere or torus counts as "
                       "that surface.</i>");
  return parts.join(QStringLiteral("<br><br>"));
}

QString surfaceTypeAnalysisLog(const QJsonObject& answer, const BodyNames& name) {
  QStringList bodies;
  const QJsonArray all = answer.value(QStringLiteral("bodies")).toArray();
  for (const QJsonValue& value : all) {
    const QJsonObject body = value.toObject();
    bodies << QStringLiteral("%1 %2").arg(nameOf(body, name), logged(body));
  }
  if (all.size() > 1) {
    bodies << QStringLiteral("total %1").arg(logged(answer));
  }
  return bodies.isEmpty() ? QStringLiteral("no body") : bodies.join(QStringLiteral("; "));
}

QJsonObject surfaceTypeOverlayJson(const QJsonObject& answer, const QString& title) {
  QJsonObject classes;
  for (const char* const name : kSurfaceTypeClassNames) {
    // Each body's triangles of the class, one array per body.
    QJsonArray parts;
    for (const QJsonValue& value : answer.value(QStringLiteral("bodies")).toArray()) {
      parts.append(value.toObject().value(QStringLiteral("triangles")).toObject().value(QLatin1String(name)).toArray());
    }
    classes.insert(QLatin1String(name), parts);
  }
  return {{QStringLiteral("surface_type"), classes}, {QStringLiteral("title"), title}};
}

void addSurfaceTypeOverlay(const QJsonObject& json, const std::array<QColor, kSurfaceTypeClasses>& colors,
                           PrintOverlay& overlay) {
  const QJsonValue value = json.value(QStringLiteral("surface_type"));
  if (!value.isObject()) {
    return;
  }
  const QJsonObject classes = value.toObject();
  // The legend keeps its colors on another background: they are the same
  // on both.
  overlay.surface = true;
  overlay.title = json.value(QStringLiteral("title")).toString();
  const std::array<QString, kSurfaceTypeClasses> words = surfaceTypeClassWords();
  for (std::size_t c = 0; c < static_cast<std::size_t>(kSurfaceTypeClasses); ++c) {
    const QRgb rgb = colors[c].rgb();
    std::size_t count = 0;
    for (const QJsonValue& body : classes.value(QLatin1String(kSurfaceTypeClassNames[c])).toArray()) {
      for (const QJsonValue& triangle : body.toArray()) {
        const QJsonArray numbers = triangle.toArray();
        if (numbers.size() != 9) {
          continue;
        }
        for (const QJsonValue& coordinate : numbers) {
          overlay.shaded.push_back(static_cast<float>(coordinate.toDouble()));
        }
        for (int k = 0; k < 3; ++k) {
          overlay.shadedColors.push_back(rgb);
        }
        ++count;
      }
    }
    overlay.legend.emplace_back(colors[c], words[c]);
    overlay.surfaceTypes.push_back({QLatin1String(kSurfaceTypeClassNames[c]), count, colors[c]});
  }
}

} // namespace mitcad
