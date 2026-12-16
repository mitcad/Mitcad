// SPDX-License-Identifier: MIT
#include "SectionPreview.hpp"

#include <algorithm>
#include <cmath>
#include <iterator>

#include <QJsonArray>
#include <QChar>
#include <QDebug>
#include <QStringList>
#include <QtGlobal>

#include <BOPTools_AlgoTools3D.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Surface.hxx>
#include <IntTools_Context.hxx>
#include <Poly_Triangulation.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "view/SectionHatch.hpp"

namespace mitcad {
namespace {

// A JSON array of three numbers as a point; none for another value.
bool xyzOf(const QJsonValue& value, gp_XYZ& xyz) {
  const QJsonArray array = value.toArray();
  if (array.size() != 3) {
    return false;
  }
  xyz.SetCoord(array.at(0).toDouble(), array.at(1).toDouble(), array.at(2).toDouble());
  return true;
}

// The faces of `shape` (in its coordinates) that lie in the plane through
// `origin` with the normal (design coordinates), the shape placed by
// `placement`.
std::vector<TopoDS_Face> facesInPlane(const TopoDS_Shape& shape, const TopLoc_Location& placement,
                                      const gp_Pnt& origin, const gp_Dir& normal) {
  std::vector<TopoDS_Face> found;
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face& face = TopoDS::Face(faces.Current());
    TopLoc_Location location;
    if (BRep_Tool::Surface(face, location).IsNull()) {
      continue; // a mesh body's triangles; a clipped one's caps are planar faces
    }
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln pln = surface.Plane();
    const gp_Pnt at = pln.Location().Transformed(placement.Transformation());
    gp_Dir axis = pln.Axis().Direction();
    axis.Transform(placement.Transformation());
    if (std::abs(axis.Dot(normal)) > 1.0 - 1e-9 && std::abs(gp_Vec(origin, at).Dot(gp_Vec(normal))) < 1e-6) {
      found.push_back(face);
    }
  }
  return found;
}

} // namespace

QString previewBodyKey(const std::string& uid, const std::string& occurrence) {
  return QString::fromStdString(uid) + QLatin1Char('@') + QString::fromStdString(occurrence);
}

QJsonObject previewClipTarget(const QString& uid, bool preview, const TopLoc_Location& placement) {
  const gp_Trsf trsf = placement.Transformation();
  QJsonArray linear;
  QJsonArray translation;
  for (int row = 1; row <= 3; ++row) {
    QJsonArray values;
    for (int column = 1; column <= 3; ++column) {
      values.append(trsf.Value(row, column));
    }
    linear.append(values);
    translation.append(trsf.Value(row, 4));
  }
  QJsonObject target{{QStringLiteral("body"), uid},
                     {QStringLiteral("transform"),
                      QJsonObject{{QStringLiteral("linear"), linear}, {QStringLiteral("translation"), translation}}}};
  if (preview) {
    target.insert(QStringLiteral("preview"), true);
  }
  return target;
}

SectionedShape sectionedShape(const std::shared_ptr<geometry::Shape>& drawn,
                              const std::shared_ptr<geometry::Shape>& uncut,
                              const std::shared_ptr<geometry::Shape>& left) {
  SectionedShape shown;
  shown.shape = drawn;
  if (!left || (uncut && left->occt().IsSame(uncut->occt()))) {
    return shown; // failed, or whole
  }
  shown.shape = left;
  shown.uncut = uncut;
  shown.sectioned = true;
  return shown;
}

bool cutPlaneOf(const QJsonValue& plane, gp_Pnt& origin, gp_Dir& normal) {
  if (!plane.isObject()) {
    return false;
  }
  gp_XYZ at;
  gp_XYZ towards;
  if (!xyzOf(plane.toObject().value(QStringLiteral("origin")), at) ||
      !xyzOf(plane.toObject().value(QStringLiteral("normal")), towards) || towards.Modulus() < 1e-12) {
    return false;
  }
  origin = gp_Pnt(at);
  normal = gp_Dir(towards);
  return true;
}

std::vector<TopoDS_Face> sectionCapFaces(const TopoDS_Shape& cut, const TopoDS_Shape& uncut,
                                         const TopLoc_Location& placement, const gp_Pnt& origin,
                                         const gp_Dir& normal) {
  std::vector<TopoDS_Face> caps;
  if (cut.IsNull()) {
    return caps;
  }
  const std::vector<TopoDS_Face> own =
      uncut.IsNull() ? std::vector<TopoDS_Face>() : facesInPlane(uncut, placement, origin, normal);
  const occ::handle<IntTools_Context> context = new IntTools_Context();
  for (const TopoDS_Face& face : facesInPlane(cut, placement, origin, normal)) {
    gp_Pnt inside;
    gp_Pnt2d uv;
    const bool original = !own.empty() && BOPTools_AlgoTools3D::PointInFace(face, inside, uv, context) == 0 &&
                          std::any_of(own.begin(), own.end(), [&](const TopoDS_Face& mine) {
                            return context->IsValidPointForFace(inside, mine, 1e-6);
                          });
    if (!original) {
      caps.push_back(face);
    }
  }
  return caps;
}

// Integrated as the model's areas are (mitcad#1200).
double facesArea(const std::vector<TopoDS_Face>& faces) { return geometry::faces_area(faces); }

namespace {

// The caps' hatch both ways at their spacing, in design coordinates, as
// the view draws them.
void hatchCaps(SectionCaps& caps, const gp_Ax3& axes) {
  TopoDS_Compound placed;
  BRep_Builder builder;
  builder.MakeCompound(placed);
  for (const TopoDS_Face& face : caps.faces) {
    builder.Add(placed, face.Moved(caps.placement));
  }
  caps.hatch = sectionHatch(placed, axes, false, caps.spacing);
  caps.mirroredHatch = sectionHatch(placed, axes, true, caps.spacing);
}

} // namespace

std::shared_ptr<const SectionCaps> sectionCapsOf(const TopoDS_Shape& cut, const TopoDS_Shape& uncut,
                                                 const TopLoc_Location& placement, const gp_Ax3& axes,
                                                 double spacing) {
  auto caps = std::make_shared<SectionCaps>();
  caps->placement = placement;
  caps->spacing = spacing;
  caps->faces =sectionCapFaces(cut, uncut, placement, axes.Location(), axes.Direction());
  if (caps->faces.empty()) {
    return caps;
  }
  caps->area = facesArea(caps->faces);
  hatchCaps(*caps, axes);
  return caps;
}

std::shared_ptr<const SectionCaps> rehatchedCaps(const SectionCaps& caps, const gp_Ax3& axes, double spacing) {
  auto again = std::make_shared<SectionCaps>(caps);
  again->spacing = spacing;
  again->hatch = TopoDS_Shape();
  again->mirroredHatch = TopoDS_Shape();
  if (!again->faces.empty()) {
    hatchCaps(*again, axes);
  }
  return again;
}

bool sameHatchSpacing(double a, double b) { return std::abs(a - b) <= 1e-9 * std::max({1.0, a, b}); }

double SectionHatchBoxes::spacing(
    const std::vector<std::pair<std::shared_ptr<geometry::Shape>, TopLoc_Location>>& bodies) {
  Bnd_Box shown;
  for (const auto& [shape, placement] : bodies) {
    if (!shape) {
      continue;
    }
    auto kept = m_boxes.find(shape.get());
    if (kept == m_boxes.end() || kept->second.shape.lock() != shape) {
      Bnd_Box box;
      BRepBndLib::Add(shape->occt(), box, true);
      kept = m_boxes.insert_or_assign(shape.get(), Kept{shape, box}).first;
    }
    if (kept->second.box.IsVoid()) {
      continue;
    }
    shown.Add(placement.IsIdentity() ? kept->second.box : kept->second.box.Transformed(placement.Transformation()));
  }
  // The boxes of shapes gone (an edit's old bodies) go now and then.
  if (m_boxes.size() > 2 * bodies.size() + 64) {
    for (auto it = m_boxes.begin(); it != m_boxes.end();) {
      it = it->second.shape.expired() ? m_boxes.erase(it) : std::next(it);
    }
  }
  return sectionHatchSpacing(shown);
}

QString testClipFailure(const QString& uid, const std::shared_ptr<geometry::Shape>& clipped,
                        const std::shared_ptr<geometry::Shape>& source) {
  static const QStringList failing =
      qEnvironmentVariable("MITCAD_TEST_SECTION_CLIP_FAIL").split(QLatin1Char(','), Qt::SkipEmptyParts);
  if (failing.isEmpty() || !failing.contains(uid) || !clipped) {
    return QString();
  }
  // Kept whole (the body itself) or removed whole (nothing left): no cut.
  const bool cut = (!source || !clipped->occt().IsSame(source->occt())) &&
                   TopExp_Explorer(clipped->occt(), TopAbs_FACE).More();
  return cut ? QStringLiteral("the clip failed for the test (MITCAD_TEST_SECTION_CLIP_FAIL)") : QString();
}

void markMeshedForView(const std::vector<std::shared_ptr<geometry::Shape>>& shapes, bool complete) {
  // Every face with a triangulation (io::has_triangulation, without the
  // view's mesh library here).
  const auto everyFaceMeshed = [](const TopoDS_Shape& shape) {
    for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
      TopLoc_Location location;
      if (BRep_Tool::Triangulation(TopoDS::Face(faces.Current()), location).IsNull()) {
        return false;
      }
    }
    return true;
  };
  for (const std::shared_ptr<geometry::Shape>& shape : shapes) {
    if (shape && (complete || everyFaceMeshed(shape->occt()))) {
      shape->set_display_meshed();
    }
  }
}

void logClipAttempts(const QString& uid, const std::shared_ptr<geometry::Shape>& clipped) {
  if (!clipped) {
    return;
  }
  for (const std::string& info : clipped->infos()) {
    qInfo().noquote() << QStringLiteral("Section: %1 %2").arg(uid, QString::fromStdString(info));
  }
}

} // namespace mitcad
