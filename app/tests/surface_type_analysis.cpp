// SPDX-License-Identifier: MIT
// The types of faces' surfaces (mitcad#5960, commands/SurfaceTypeAnalysis):
// Measure's titles of every face and edge type on OCCT's own shapes (a
// box's, a cylinder's, a cone's, a sphere's and a torus' faces as before; a
// half cylinder converted to B-splines "cylindrical face (spline)" with its
// flat faces still "planar face"; a free-form patch "spline face"; a
// revolution, an extrusion and an offset; lines, circles, ellipses, a
// curved and a straight spline, a parabola, a hyperbola and an offset
// curve, as edges and as sketch curves), and Surface Type Analysis: its
// definition, the query it asks, the answer in the log's line and the
// result area's words with the swatches (a spline face on a cylinder
// counted as cylindrical and said so, several bodies with a total), the
// classes the view draws with their legend and log, and the colors.
#include "UnitTests.hpp"
#include "commands/PrintAnalysis.hpp"
#include "commands/SurfaceTypeAnalysis.hpp"
#include "framework/Theme.hpp"

#include <array>
#include <cstddef>
#include <cstdio>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_OffsetCurve.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Hypr.hxx>
#include <gp_Lin.hxx>
#include <gp_Parab.hxx>
#include <gp_Pnt.hxx>

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "surface_type_analysis.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;

QString name(const QString& uid) {
  return uid == QStringLiteral("F2.b0") ? QStringLiteral("Body1")
         : uid == QStringLiteral("F4.b0") ? QStringLiteral("Body2")
                                          : uid;
}

// The title of the first face of `shape` whose surface OCCT reads as
// `type`; "?" when there is none.
QString titleOf(const TopoDS_Shape& shape, GeomAbs_SurfaceType type) {
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face& face = TopoDS::Face(faces.Current());
    if (BRepAdaptor_Surface(face, false).GetType() == type) {
      return mitcad::faceTypeTitle(face);
    }
  }
  return QStringLiteral("?");
}

// Every face title of `shape`.
QStringList titlesOf(const TopoDS_Shape& shape) {
  QStringList titles;
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    titles << mitcad::faceTypeTitle(TopoDS::Face(faces.Current()));
  }
  return titles;
}

// A 4 x 4 pole B-spline patch with its middle raised unevenly: a bump on
// no analytic surface.
occ::handle<Geom_BSplineSurface> bump() {
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 4);
  for (int i = 1; i <= 4; ++i) {
    for (int j = 1; j <= 4; ++j) {
      const bool middle = (i == 2 || i == 3) && (j == 2 || j == 3);
      poles.SetValue(i, j, gp_Pnt(10.0 * (i - 1), 10.0 * (j - 1), middle ? 6.0 + i - j : 0.0));
    }
  }
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, 1.0);
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities.SetValue(1, 4);
  multiplicities.SetValue(2, 4);
  return new Geom_BSplineSurface(poles, knots, knots, multiplicities, multiplicities, 3, 3);
}

// A cubic Bezier curve through four poles.
occ::handle<Geom_BezierCurve> bezier(const gp_Pnt& a, const gp_Pnt& b, const gp_Pnt& c, const gp_Pnt& d) {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles.SetValue(1, a);
  poles.SetValue(2, b);
  poles.SetValue(3, c);
  poles.SetValue(4, d);
  return new Geom_BezierCurve(poles);
}

// A curved profile in the XZ plane, away from the Z axis.
occ::handle<Geom_BezierCurve> profile() {
  return bezier(gp_Pnt(10, 0, 0), gp_Pnt(14, 0, 4), gp_Pnt(9, 0, 8), gp_Pnt(12, 0, 12));
}

void faceTitleTests() {
  // The analytic faces keep their titles.
  CHECK(titleOf(BRepPrimAPI_MakeBox(10, 20, 30).Shape(), GeomAbs_Plane) == QStringLiteral("planar face"));
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(5, 10).Shape();
  CHECK(titleOf(cylinder, GeomAbs_Cylinder) == QStringLiteral("cylindrical face"));
  CHECK(titleOf(cylinder, GeomAbs_Plane) == QStringLiteral("planar face"));
  CHECK(titleOf(BRepPrimAPI_MakeCone(5, 2, 10).Shape(), GeomAbs_Cone) == QStringLiteral("conical face"));
  CHECK(titleOf(BRepPrimAPI_MakeSphere(8).Shape(), GeomAbs_Sphere) == QStringLiteral("spherical face"));
  CHECK(titleOf(BRepPrimAPI_MakeTorus(10, 2).Shape(), GeomAbs_Torus) == QStringLiteral("toroidal face"));

  // A half cylinder converted to B-splines: its side on the cylinder, its
  // flat faces still planar (mitcad#1537). Five faces: the side, the two
  // ends and the two flat faces where it is cut open (two faces, though in
  // one plane).
  const TopoDS_Shape half = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 5, 12, kPi).Shape();
  const QStringList spline = titlesOf(BRepBuilderAPI_NurbsConvert(half).Shape());
  std::printf("Half cylinder as B-splines: %s\n", spline.join(QStringLiteral(", ")).toUtf8().constData());
  CHECK(spline.size() == 5);
  CHECK(spline.count(QStringLiteral("cylindrical face (spline)")) == 1);
  CHECK(spline.count(QStringLiteral("planar face")) == spline.size() - 1);

  // The other surfaces by their names.
  CHECK(mitcad::faceTypeTitle(BRepBuilderAPI_MakeFace(bump(), 1e-7).Face()) == QStringLiteral("spline face"));
  const occ::handle<Geom_SurfaceOfRevolution> revolution =
      new Geom_SurfaceOfRevolution(profile(), gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  CHECK(mitcad::faceTypeTitle(BRepBuilderAPI_MakeFace(revolution, 0.0, kPi, 0.0, 1.0, 1e-7).Face()) ==
        QStringLiteral("revolved face"));
  const occ::handle<Geom_SurfaceOfLinearExtrusion> extrusion =
      new Geom_SurfaceOfLinearExtrusion(profile(), gp_Dir(0, 1, 0));
  CHECK(mitcad::faceTypeTitle(BRepBuilderAPI_MakeFace(extrusion, 0.0, 1.0, 0.0, 10.0, 1e-7).Face()) ==
        QStringLiteral("extruded face"));
  const occ::handle<Geom_OffsetSurface> offset = new Geom_OffsetSurface(bump(), 1.0);
  CHECK(mitcad::faceTypeTitle(BRepBuilderAPI_MakeFace(offset, 1e-7).Face()) == QStringLiteral("offset face"));
  // No face: no title (the pick's kind).
  CHECK(mitcad::faceTypeTitle(TopoDS_Face()).isEmpty());
}

void edgeTitleTests() {
  const gp_Ax2 frame(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  const TopoDS_Edge line = BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0)).Edge();
  const TopoDS_Edge circle = BRepBuilderAPI_MakeEdge(gp_Circ(frame, 5.0)).Edge();
  const TopoDS_Edge arc = BRepBuilderAPI_MakeEdge(gp_Circ(frame, 5.0), 0.0, kPi / 2.0).Edge();
  const TopoDS_Edge ellipse = BRepBuilderAPI_MakeEdge(gp_Elips(frame, 5.0, 3.0)).Edge();
  const occ::handle<Geom_BezierCurve> curved =
      bezier(gp_Pnt(0, 0, 0), gp_Pnt(3, 4, 0), gp_Pnt(6, -2, 0), gp_Pnt(10, 1, 0));
  const TopoDS_Edge spline = BRepBuilderAPI_MakeEdge(curved).Edge();
  const TopoDS_Edge straight =
      BRepBuilderAPI_MakeEdge(bezier(gp_Pnt(0, 0, 0), gp_Pnt(3, 0, 0), gp_Pnt(6, 0, 0), gp_Pnt(10, 0, 0))).Edge();
  const TopoDS_Edge parabola = BRepBuilderAPI_MakeEdge(gp_Parab(frame, 2.0), -3.0, 3.0).Edge();
  const TopoDS_Edge hyperbola = BRepBuilderAPI_MakeEdge(gp_Hypr(frame, 5.0, 3.0), -1.0, 1.0).Edge();
  const occ::handle<Geom_OffsetCurve> offsetCurve = new Geom_OffsetCurve(curved, 2.0, gp_Dir(0, 0, 1));
  const TopoDS_Edge offset = BRepBuilderAPI_MakeEdge(offsetCurve).Edge();

  // Edges as before.
  CHECK(mitcad::edgeTypeTitle(line, false) == QStringLiteral("straight edge"));
  CHECK(mitcad::edgeTypeTitle(circle, false) == QStringLiteral("circular edge"));
  CHECK(mitcad::edgeTypeTitle(arc, false) == QStringLiteral("circular edge"));
  CHECK(mitcad::edgeTypeTitle(ellipse, false) == QStringLiteral("elliptical edge"));
  CHECK(mitcad::edgeTypeTitle(straight, false) == QStringLiteral("straight edge"));
  // Every other type by its name.
  CHECK(mitcad::edgeTypeTitle(spline, false) == QStringLiteral("spline edge"));
  CHECK(mitcad::edgeTypeTitle(parabola, false) == QStringLiteral("parabolic edge"));
  CHECK(mitcad::edgeTypeTitle(hyperbola, false) == QStringLiteral("hyperbolic edge"));
  CHECK(mitcad::edgeTypeTitle(offset, false) == QStringLiteral("offset edge"));
  // Sketch curves keep their sketch names.
  CHECK(mitcad::edgeTypeTitle(line, true) == QStringLiteral("sketch line"));
  CHECK(mitcad::edgeTypeTitle(circle, true) == QStringLiteral("sketch circle"));
  CHECK(mitcad::edgeTypeTitle(arc, true) == QStringLiteral("sketch arc"));
  CHECK(mitcad::edgeTypeTitle(ellipse, true) == QStringLiteral("sketch ellipse"));
  CHECK(mitcad::edgeTypeTitle(spline, true) == QStringLiteral("sketch spline"));
  CHECK(mitcad::edgeTypeTitle(parabola, true).isEmpty());
  CHECK(mitcad::edgeTypeTitle(TopoDS_Edge(), false).isEmpty());
}

void definitionTests() {
  const QJsonArray bodies{QStringLiteral("F2.b0")};
  const QJsonObject def = mitcad::surfaceTypeAnalysisDef(bodies, {});
  CHECK(def.value(QStringLiteral("type")).toString() == QStringLiteral("surface_type"));
  CHECK(def.value(QStringLiteral("bodies")).toArray() == bodies);
  CHECK(!def.contains(QStringLiteral("faces")));
  const QJsonArray faces{QJsonObject{{QStringLiteral("body"), QStringLiteral("F4.b0")},
                                     {QStringLiteral("face"), QStringLiteral("F4:side0")}}};
  const QJsonObject withFaces = mitcad::surfaceTypeAnalysisDef(QJsonArray(), faces);
  CHECK(withFaces.value(QStringLiteral("faces")).toArray() == faces);
  const QJsonObject query = mitcad::surfaceTypeAnalysisQuery(withFaces);
  CHECK(query.value(QStringLiteral("query")).toString() == QStringLiteral("surface_type_analysis"));
  CHECK(query.value(QStringLiteral("faces")).toArray() == faces);
  CHECK(query.value(QStringLiteral("triangles")).toBool());
  CHECK(!mitcad::surfaceTypeAnalysisQuery(def, false).value(QStringLiteral("triangles")).toBool());
  CHECK(!mitcad::surfaceTypeAnalysisQuery(def).contains(QStringLiteral("faces")));
}

// A class entry of an answer.
QJsonObject entry(const char* name, int faces, int splines, double area, double share) {
  return {{QStringLiteral("class"), QLatin1String(name)},
          {QStringLiteral("faces"), faces},
          {QStringLiteral("spline_faces"), splines},
          {QStringLiteral("area"), area},
          {QStringLiteral("share"), share}};
}

// The seven classes with the faces, splines and areas given (the rest 0).
QJsonArray classes(int planar, double planarArea, int cylindrical, int splines, double cylindricalArea) {
  const double area = planarArea + cylindricalArea;
  QJsonArray list;
  list.append(entry("planar", planar, 0, planarArea, area > 0.0 ? planarArea / area : 0.0));
  list.append(entry("cylindrical", cylindrical, splines, cylindricalArea, area > 0.0 ? cylindricalArea / area : 0.0));
  for (const char* const other : {"conical", "spherical", "toroidal", "spline", "other"}) {
    list.append(entry(other, 0, 0, 0.0, 0.0));
  }
  return list;
}

// A triangle at height z.
QJsonArray triangle(double z) { return QJsonArray{0.0, 0.0, z, 1.0, 0.0, z, 0.0, 1.0, z}; }

// `count` such triangles. Appended, not braced: MSVC reads a braced list
// whose one element is a QJsonArray as a copy of that array.
QJsonArray triangles(int count, double z) {
  QJsonArray list;
  for (int i = 0; i < count; ++i) {
    list.append(triangle(z));
  }
  return list;
}

// Two bodies: a block of planes (Body1), and a block with one side a
// spline on a cylinder (Body2).
QJsonObject twoBodies() {
  QJsonObject first{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                    {QStringLiteral("faces"), 6},
                    {QStringLiteral("area"), 2400.0},
                    {QStringLiteral("classes"), classes(6, 2400.0, 0, 0, 0.0)},
                    {QStringLiteral("triangles"), QJsonObject{{QStringLiteral("planar"), triangles(12, 0.0)}}}};
  QJsonObject second{{QStringLiteral("body"), QStringLiteral("F4.b0")},
                     {QStringLiteral("faces"), 6},
                     {QStringLiteral("area"), 2000.0},
                     {QStringLiteral("classes"), classes(5, 1600.0, 1, 1, 400.0)},
                     {QStringLiteral("triangles"), QJsonObject{{QStringLiteral("planar"), triangles(10, 1.0)},
                                                               {QStringLiteral("cylindrical"), triangles(4, 2.0)}}}};
  QJsonArray bodies;
  bodies.append(first);
  bodies.append(second);
  return {{QStringLiteral("bodies"), bodies},
          {QStringLiteral("faces"), 12},
          {QStringLiteral("area"), 4400.0},
          {QStringLiteral("classes"), classes(11, 4000.0, 1, 1, 400.0)}};
}

void answerTests() {
  const QJsonObject answer = twoBodies();
  const QString log = mitcad::surfaceTypeAnalysisLog(answer, name);
  CHECK(log == QStringLiteral("Body1 planar 6 face(s) 2400.0 mm^2 (100.0 %); "
                              "Body2 planar 5 face(s) 1600.0 mm^2 (80.0 %), "
                              "cylindrical 1 face(s) 400.0 mm^2 (20.0 %) (1 spline); "
                              "total planar 11 face(s) 4000.0 mm^2 (90.9 %), "
                              "cylindrical 1 face(s) 400.0 mm^2 (9.1 %) (1 spline)"));
  CHECK(mitcad::surfaceTypeAnalysisLog(QJsonObject(), name) == QStringLiteral("no body"));

  const std::array<QColor, mitcad::kSurfaceTypeClasses> colors = mitcad::surfaceTypeColors();
  const QString text = mitcad::surfaceTypeAnalysisText(answer, name, colors);
  CHECK(text.contains(QStringLiteral("<b>Body1</b>")));
  CHECK(text.contains(QStringLiteral("<b>Body2</b>")));
  CHECK(text.contains(QStringLiteral("<b>Total</b>")));
  CHECK(text.contains(QStringLiteral("Planar: 6 face(s), 2400.0 mm² (100.0 %)")));
  CHECK(text.contains(QStringLiteral("Cylindrical: 1 face(s) (1 stored as a spline), 400.0 mm² (20.0 %)")));
  CHECK(text.contains(QStringLiteral("Toroidal: 0 face(s), 0.0 mm² (0.0 %)")));
  for (const QColor& color : colors) {
    CHECK(text.contains(color.name()));
  }
  // One body: no total.
  QJsonObject one = answer;
  QJsonArray first;
  first.append(answer.value(QStringLiteral("bodies")).toArray().at(0));
  one.insert(QStringLiteral("bodies"), first);
  CHECK(!mitcad::surfaceTypeAnalysisText(one, name, colors).contains(QStringLiteral("<b>Total</b>")));
  // In inches (mitcad#3449).
  CHECK(mitcad::surfaceTypeAnalysisText(one, name, colors, QStringLiteral("in")).contains(QStringLiteral("in²")));
}

void overlayTests() {
  const QJsonObject json = mitcad::surfaceTypeOverlayJson(twoBodies(), QStringLiteral("SurfaceType1"));
  CHECK(json.value(QStringLiteral("title")).toString() == QStringLiteral("SurfaceType1"));
  const QJsonObject classesJson = json.value(QStringLiteral("surface_type")).toObject();
  CHECK(classesJson.value(QStringLiteral("planar")).toArray().size() == 2);
  CHECK(classesJson.value(QStringLiteral("cylindrical")).toArray().at(1).toArray().size() == 4);

  const std::array<QColor, mitcad::kSurfaceTypeClasses> colors = mitcad::surfaceTypeColors();
  mitcad::PrintOverlay overlay;
  mitcad::addSurfaceTypeOverlay(json, colors, overlay);
  CHECK(!overlay.isEmpty());
  CHECK(overlay.surface);
  CHECK(overlay.title == QStringLiteral("SurfaceType1"));
  CHECK(overlay.shaded.size() == 26u * 9u);
  CHECK(overlay.shadedColors.size() == 26u * 3u);
  CHECK(overlay.shadedColors.front() == colors[0].rgb());
  CHECK(overlay.shadedColors.back() == colors[1].rgb());
  const std::array<QString, mitcad::kSurfaceTypeClasses> words = mitcad::surfaceTypeClassWords();
  CHECK(overlay.legend.size() == static_cast<std::size_t>(mitcad::kSurfaceTypeClasses));
  for (std::size_t c = 0; c < overlay.legend.size(); ++c) {
    CHECK(overlay.legend[c].first == colors[c]);
    CHECK(overlay.legend[c].second == words[c]);
  }
  CHECK(overlay.surfaceTypes.size() == static_cast<std::size_t>(mitcad::kSurfaceTypeClasses));
  CHECK(overlay.surfaceTypes[0].triangles == 22u);
  CHECK(overlay.surfaceTypes[1].triangles == 4u);
  CHECK(overlay.surfaceTypes[2].triangles == 0u);
  const QString log = mitcad::printOverlayLog(overlay);
  CHECK(log.contains(QStringLiteral(", surface types 22 planar %1, 4 cylindrical %2, 0 conical %3")
                         .arg(colors[0].name(), colors[1].name(), colors[2].name())));
  CHECK(log.contains(QStringLiteral("legend SurfaceType1: ")));
  // Another kind's overlay object adds nothing.
  mitcad::PrintOverlay other;
  mitcad::addSurfaceTypeOverlay(QJsonObject{{QStringLiteral("title"), QStringLiteral("Draft1")}}, colors, other);
  CHECK(other.isEmpty());
}

void colorTests() {
  const std::array<QColor, mitcad::kSurfaceTypeClasses> colors = mitcad::surfaceTypeColors();
  const mitcad::ColorRole roles[] = {
      mitcad::ColorRole::SurfaceTypePlanar,   mitcad::ColorRole::SurfaceTypeCylindrical,
      mitcad::ColorRole::SurfaceTypeConical,  mitcad::ColorRole::SurfaceTypeSpherical,
      mitcad::ColorRole::SurfaceTypeToroidal, mitcad::ColorRole::SurfaceTypeSpline,
      mitcad::ColorRole::SurfaceTypeOther};
  for (std::size_t c = 0; c < colors.size(); ++c) {
    CHECK(colors[c] == mitcad::viewColor(roles[c], false));
    CHECK(colors[c] == mitcad::viewColor(roles[c], true));
    for (std::size_t d = c + 1; d < colors.size(); ++d) {
      CHECK(colors[c] != colors[d]);
    }
  }
  CHECK(QString::fromLatin1(mitcad::kSurfaceTypeClassNames[0]) == QStringLiteral("planar"));
  CHECK(QString::fromLatin1(mitcad::kSurfaceTypeClassNames[6]) == QStringLiteral("other"));
}

} // namespace

int surfaceTypeAnalysisTests() {
  failures = 0;
  faceTitleTests();
  edgeTitleTests();
  definitionTests();
  answerTests();
  overlayTests();
  colorTests();
  return failures;
}
MITCAD_UNIT_TEST(surfaceTypeAnalysisTests);
