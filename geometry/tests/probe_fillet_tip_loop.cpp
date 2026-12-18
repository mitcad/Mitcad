// SPDX-License-Identifier: MIT
// A probe of a rounding's tangent loop round a narrow tip (mitcad#4255), for
// the diagnosis: no ctest, run by hand on the import's dressup dump of the
// item (MITCAD_IMPORT_DRESSUPS with MITCAD_IMPORT_DRESSUPS_ITEMS naming it:
// T<item>-<n>-before.shape, T<item>-<n>.shape, …-before and …-after of the
// file; core/import-replay/src/dressups.rs). Prints, never fails.
//
// test_probe_fillet_tip_loop <replay-before.shape> <replay-after.shape>
//     <file-before.shape> <file-after.shape> [radius]
//
// Prints the faces each result has that its input has not (the surface's
// kind and parameters, area, box) and how far each new face of the file's
// lies from the replay's result and back. For the faces at the tip (a box
// under 3 wide): their edges, the angle between the normals of the faces
// on both sides of each edge, along an edge on a torus the torus's
// parameters and the edge's geodesic curvature, a B-spline's knots and
// poles, its sections across (from the ball's contact on the floor up to
// the tip's wall) against the conic through their ends and tangents, and a
// grid of points. Then the edges of the loop on the replay's input (their
// names hold "F10:start(", the floor of the reported design) with their
// faces, and OCCT's own fillet of them but the outer rim's ("|F2:side(c5)")
// with the same comparison.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <ElSLib.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>

#include "mitcad/geometry/persist.hpp"

namespace {

using mitcad::geometry::ShapePtr;
using Ancestors =
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;
constexpr double kPi = 3.14159265358979323846;

ShapePtr load(const char* path) {
  std::ifstream in(path, std::ios::binary);
  std::stringstream s;
  s << in.rdbuf();
  return mitcad::geometry::deserialize_shape(s.str());
}

double area(const TopoDS_Shape& f) {
  GProp_GProps p;
  BRepGProp::SurfaceProperties(f, p);
  return p.Mass();
}

double volume(const TopoDS_Shape& s) {
  GProp_GProps p;
  BRepGProp::VolumeProperties(s, p);
  return p.Mass();
}

std::string box(const TopoDS_Shape& s) {
  Bnd_Box b;
  BRepBndLib::AddOptimal(s, b, false);
  double x0, y0, z0, x1, y1, z1;
  b.Get(x0, y0, z0, x1, y1, z1);
  char t[200];
  std::snprintf(t, sizeof t, "[%.4f %.4f %.4f .. %.4f %.4f %.4f]", x0, y0, z0, x1, y1, z1);
  return t;
}

std::string pnt(const gp_Pnt& p) {
  char t[100];
  std::snprintf(t, sizeof t, "(%.4f %.4f %.4f)", p.X(), p.Y(), p.Z());
  return t;
}

std::string dir(const gp_Dir& d) {
  char t[100];
  std::snprintf(t, sizeof t, "<%.4f %.4f %.4f>", d.X(), d.Y(), d.Z());
  return t;
}

std::string surface(const TopoDS_Face& f) {
  BRepAdaptor_Surface s(f);
  char t[400];
  switch (s.GetType()) {
    case GeomAbs_Plane:
      std::snprintf(t, sizeof t, "plane at %s normal %s", pnt(s.Plane().Location()).c_str(),
                    dir(s.Plane().Axis().Direction()).c_str());
      break;
    case GeomAbs_Cylinder:
      std::snprintf(t, sizeof t, "cylinder r %.4f axis %s %s", s.Cylinder().Radius(),
                    pnt(s.Cylinder().Location()).c_str(),
                    dir(s.Cylinder().Axis().Direction()).c_str());
      break;
    case GeomAbs_Sphere:
      std::snprintf(t, sizeof t, "sphere r %.4f centre %s", s.Sphere().Radius(),
                    pnt(s.Sphere().Location()).c_str());
      break;
    case GeomAbs_Torus:
      std::snprintf(t, sizeof t, "torus R %.4f r %.4f centre %s axis %s",
                    s.Torus().MajorRadius(), s.Torus().MinorRadius(),
                    pnt(s.Torus().Location()).c_str(), dir(s.Torus().Axis().Direction()).c_str());
      break;
    case GeomAbs_BSplineSurface:
      std::snprintf(t, sizeof t, "bspline deg %d x %d poles %d x %d%s", s.UDegree(), s.VDegree(),
                    s.NbUPoles(), s.NbVPoles(), s.IsURational() || s.IsVRational() ? " rational" : "");
      break;
    default:
      std::snprintf(t, sizeof t, "surface kind %d", static_cast<int>(s.GetType()));
  }
  return t;
}

// Faces of `after` that `before` has not at the same place (kind, box and
// area within 1e-4).
std::vector<TopoDS_Face> new_faces(const TopoDS_Shape& before, const TopoDS_Shape& after) {
  struct Key {
    int kind;
    double a;
    Bnd_Box b;
  };
  std::vector<Key> old;
  for (TopExp_Explorer e(before, TopAbs_FACE); e.More(); e.Next()) {
    Bnd_Box b;
    BRepBndLib::AddOptimal(e.Current(), b, false);
    old.push_back({static_cast<int>(BRepAdaptor_Surface(TopoDS::Face(e.Current())).GetType()),
                   area(e.Current()), b});
  }
  std::vector<TopoDS_Face> out;
  for (TopExp_Explorer e(after, TopAbs_FACE); e.More(); e.Next()) {
    const TopoDS_Face f = TopoDS::Face(e.Current());
    Bnd_Box b;
    BRepBndLib::AddOptimal(f, b, false);
    const int kind = static_cast<int>(BRepAdaptor_Surface(f).GetType());
    const double a = area(f);
    bool found = false;
    for (const Key& k : old) {
      if (k.kind != kind || std::abs(k.a - a) > 1e-4) continue;
      double p[6], q[6];
      k.b.Get(p[0], p[1], p[2], p[3], p[4], p[5]);
      b.Get(q[0], q[1], q[2], q[3], q[4], q[5]);
      bool same = true;
      for (int i = 0; i < 6; ++i) same = same && std::abs(p[i] - q[i]) < 1e-3;
      if (same) {
        found = true;
        break;
      }
    }
    if (!found) out.push_back(f);
  }
  return out;
}

// Points inside face f on an n x n grid of its parameters.
std::vector<gp_Pnt> samples(const TopoDS_Face& f, int n) {
  BRepAdaptor_Surface s(f);
  double u0, u1, v0, v1;
  u0 = s.FirstUParameter();
  u1 = s.LastUParameter();
  v0 = s.FirstVParameter();
  v1 = s.LastVParameter();
  std::vector<gp_Pnt> out;
  BRepClass_FaceClassifier c;
  for (int i = 0; i <= n; ++i) {
    for (int j = 0; j <= n; ++j) {
      const double u = u0 + (u1 - u0) * i / n;
      const double v = v0 + (v1 - v0) * j / n;
      c.Perform(f, gp_Pnt2d(u, v), 1e-7);
      if (c.State() == TopAbs_IN || c.State() == TopAbs_ON) out.push_back(s.Value(u, v));
    }
  }
  return out;
}

// The greatest distance of face f's samples from shape s, and where.
double furthest(const TopoDS_Face& f, const TopoDS_Shape& s, gp_Pnt& at) {
  double worst = 0;
  for (const gp_Pnt& p : samples(f, 12)) {
    BRepExtrema_DistShapeShape d(BRepBuilderAPI_MakeVertex(p).Vertex(), s);
    if (d.IsDone() && d.Value() > worst) {
      worst = d.Value();
      at = p;
    }
  }
  return worst;
}

// The angle (degrees) between the normals of f and g at p (the points of
// both nearest to it) and the gap between those points.
void normals_at(const TopoDS_Face& f, const TopoDS_Face& g, const gp_Pnt& p) {
  double angle = -1, gap = -1, nf[3] = {0, 0, 0};
  gp_Vec n[2];
  gp_Pnt q[2];
  int k = 0;
  for (const TopoDS_Face* face : {&f, &g}) {
    Handle(Geom_Surface) s = BRep_Tool::Surface(*face);
    GeomAPI_ProjectPointOnSurf pr(p, s);
    if (pr.NbPoints() == 0) return;
    double u, v;
    pr.LowerDistanceParameters(u, v);
    gp_Pnt x;
    gp_Vec du, dv;
    s->D1(u, v, x, du, dv);
    n[k] = du.Crossed(dv);
    if (face->Orientation() == TopAbs_REVERSED) n[k].Reverse();
    q[k] = x;
    ++k;
  }
  angle = n[0].Angle(n[1]) * 180 / kPi;
  gap = q[0].Distance(q[1]);
  nf[0] = n[0].Normalized().X();
  nf[1] = n[0].Normalized().Y();
  nf[2] = n[0].Normalized().Z();
  std::printf("        at %s: normals %.3f deg apart (gap %.5f), n %s\n", pnt(p).c_str(), angle,
              gap, dir(gp_Dir(nf[0], nf[1], nf[2])).c_str());
}

void faces_of(const char* label, const std::vector<TopoDS_Face>& faces, const TopoDS_Shape& other,
              const char* other_label, const TopoDS_Shape& whole) {
  Ancestors map;
  TopExp::MapShapesAndAncestors(whole, TopAbs_EDGE, TopAbs_FACE, map);
  std::printf("%s: %zu new faces\n", label, faces.size());
  for (std::size_t i = 0; i < faces.size(); ++i) {
    gp_Pnt at;
    const double d = furthest(faces[i], other, at);
    std::printf("  %zu: %s area %.6f box %s; up to %.4f from %s at %s\n", i,
                surface(faces[i]).c_str(), area(faces[i]), box(faces[i]).c_str(), d, other_label,
                pnt(at).c_str());
    Bnd_Box b;
    BRepBndLib::AddOptimal(faces[i], b, false);
    double x0, y0, z0, x1, y1, z1;
    b.Get(x0, y0, z0, x1, y1, z1);
    if (x1 - x0 > 3 || y0 < 10) continue;
    // A face at the tip: its edges and a grid of its points.
    for (TopExp_Explorer e(faces[i], TopAbs_EDGE); e.More(); e.Next()) {
      BRepAdaptor_Curve c(TopoDS::Edge(e.Current()));
      const double m = 0.5 * (c.FirstParameter() + c.LastParameter());
      std::printf("      edge kind %d length %.4f %s .. %s .. %s\n", static_cast<int>(c.GetType()),
                  GCPnts_AbscissaPoint::Length(c), pnt(c.Value(c.FirstParameter())).c_str(),
                  pnt(c.Value(m)).c_str(), pnt(c.Value(c.LastParameter())).c_str());
      if (!map.Contains(e.Current()) || GCPnts_AbscissaPoint::Length(c) < 1e-6) continue;
      for (const TopoDS_Shape& g : map.FindFromKey(e.Current())) {
        if (g.IsSame(faces[i])) continue;
        std::printf("      with %s:\n", surface(TopoDS::Face(g)).c_str());
        for (int t = 1; t < 8; ++t) {
          normals_at(faces[i], TopoDS::Face(g),
                     c.Value(c.FirstParameter() + (c.LastParameter() - c.FirstParameter()) * t / 8));
        }
        BRepAdaptor_Surface gs(TopoDS::Face(g));
        if (gs.GetType() != GeomAbs_Torus) continue;
        // Along the edge: the torus's parameters (degrees) and the edge's
        // geodesic curvature on it.
        const gp_Torus torus = gs.Torus();
        for (int t = 0; t <= 16; ++t) {
          const double w = c.FirstParameter() + (c.LastParameter() - c.FirstParameter()) * t / 16;
          gp_Pnt p;
          gp_Vec d1, d2;
          c.D2(w, p, d1, d2);
          double tu, tv;
          ElSLib::Parameters(torus, p, tu, tv);
          gp_Pnt x;
          gp_Vec su, sv;
          ElSLib::D1(tu, tv, torus, x, su, sv);
          const gp_Vec n = su.Crossed(sv).Normalized();
          const double kg = d1.Crossed(d2).Dot(n) / std::pow(d1.Magnitude(), 3);
          std::printf("        t %2d: torus u %.3f v %.3f deg, geodesic curvature %.4f\n", t,
                      tu * 180 / kPi, tv * 180 / kPi, kg);
        }
      }
    }
    BRepAdaptor_Surface s(faces[i]);
    if (s.GetType() == GeomAbs_BSplineSurface) {
      const Handle(Geom_BSplineSurface) bs = s.BSpline();
      std::printf("      u knots:");
      for (int k = 1; k <= bs->NbUKnots(); ++k)
        std::printf(" %.4f(%d)", bs->UKnot(k), bs->UMultiplicity(k));
      std::printf("\n      v knots:");
      for (int k = 1; k <= bs->NbVKnots(); ++k)
        std::printf(" %.4f(%d)", bs->VKnot(k), bs->VMultiplicity(k));
      std::printf("\n");
      for (int pu = 1; pu <= bs->NbUPoles(); ++pu) {
        std::printf("      pole row %d:", pu);
        for (int pv = 1; pv <= bs->NbVPoles(); ++pv)
          std::printf(" %s", pnt(bs->Pole(pu, pv)).c_str());
        std::printf("\n");
      }
      // The section at the middle across the tip (the plane x = 0): its
      // tangent lines' corner and its conic's shoulder.
      for (const double uf : {0.5, 0.25, 0.0}) {
        const double um = s.FirstUParameter() + (s.LastUParameter() - s.FirstUParameter()) * uf;
        const double va = s.FirstVParameter(), vb = s.LastVParameter();
        gp_Pnt p0, p2;
        gp_Vec du, d0, d2;
        s.D1(um, va + 1e-9, p0, du, d0);
        s.D1(um, vb, p2, du, d2);
        // The corner: the point of the line p0 + ta d0 nearest the line p2 + tb d2.
        const gp_Vec w = p0.XYZ() - p2.XYZ();
        const double A = d0.Dot(d0), B = d0.Dot(d2), C = d2.Dot(d2), D = d0.Dot(w), E = d2.Dot(w);
        const double den = A * C - B * B;
        const double ta = (B * E - C * D) / den, tb = (A * E - B * D) / den;
        const gp_Pnt c1 = p0.Translated(d0 * ta), c2 = p2.Translated(d2 * tb);
        const gp_Pnt p1((c1.XYZ() + c2.XYZ()) / 2);
        const gp_Pnt m((p0.XYZ() + p2.XYZ()) / 2);
        // The curve's point nearest the line m -> p1.
        const gp_Vec ml(m, p1);
        double best = 1e9, rho = 0;
        gp_Pnt shoulder;
        for (int k = 0; k <= 4000; ++k) {
          const gp_Pnt q = s.Value(um, va + (vb - va) * k / 4000);
          const gp_Vec mq(m, q);
          const double along = mq.Dot(ml) / ml.SquareMagnitude();
          const double off = (mq - ml * along).Magnitude();
          if (off < best) {
            best = off;
            rho = along;
            shoulder = q;
          }
        }
        std::printf("      section at u %.2f: from %s to %s, corner %s (lines %.5f apart), "
                    "shoulder %s rho %.4f\n",
                    uf, pnt(p0).c_str(), pnt(p2).c_str(), pnt(p1).c_str(), c1.Distance(c2),
                    pnt(shoulder).c_str(), rho);
        // The conic through p0, p2 with the corner p1 and that rho: how far
        // the section lies from it.
        const double wt = rho / (1 - rho);
        double worst = 0;
        for (int k = 0; k <= 400; ++k) {
          const gp_Pnt q = s.Value(um, va + (vb - va) * k / 400);
          double nearest = 1e9;
          for (int j = 0; j <= 2000; ++j) {
            const double t = j / 2000.0;
            const double b0 = (1 - t) * (1 - t), b1 = 2 * t * (1 - t) * wt, b2 = t * t;
            const gp_XYZ cq = (p0.XYZ() * b0 + p1.XYZ() * b1 + p2.XYZ() * b2) / (b0 + b1 + b2);
            nearest = std::min(nearest, gp_Pnt(cq).Distance(q));
          }
          worst = std::max(worst, nearest);
        }
        std::printf("        the conic of that rho: the section up to %.5f from it\n", worst);
      }
    }
    for (int u = 0; u <= 4; ++u) {
      std::printf("      u %d:", u);
      for (int v = 0; v <= 4; ++v) {
        const gp_Pnt p =
            s.Value(s.FirstUParameter() + (s.LastUParameter() - s.FirstUParameter()) * u / 4,
                    s.FirstVParameter() + (s.LastVParameter() - s.FirstVParameter()) * v / 4);
        std::printf(" %s", pnt(p).c_str());
      }
      std::printf("\n");
    }
  }
}

}  // namespace

int main(int argc, char** argv) {
  if (argc < 5) {
    std::printf("usage: %s replay-before replay-after file-before file-after [radius]\n", argv[0]);
    return 0;
  }
  try {
    const ShapePtr rb = load(argv[1]);
    const ShapePtr ra = load(argv[2]);
    const ShapePtr fb = load(argv[3]);
    const ShapePtr fa = load(argv[4]);
    const double radius = argc > 5 ? std::atof(argv[5]) : 2.0;
    std::printf("volumes: replay %.6f -> %.6f (%.6f), file %.6f -> %.6f (%.6f)\n",
                volume(rb->occt()), volume(ra->occt()), volume(ra->occt()) - volume(rb->occt()),
                volume(fb->occt()), volume(fa->occt()), volume(fa->occt()) - volume(fb->occt()));
    faces_of("file", new_faces(fb->occt(), fa->occt()), ra->occt(), "the replay's result", fa->occt());
    faces_of("replay", new_faces(rb->occt(), ra->occt()), fa->occt(), "the file's result", ra->occt());

    // The loop: the edges of the replay's input whose names the item gives
    // are found by name; every edge of the input is listed with its name
    // when it borders the bottom face (its name holds "start(").
    Ancestors ef;
    TopExp::MapShapesAndAncestors(rb->occt(), TopAbs_EDGE, TopAbs_FACE, ef);
    BRepFilletAPI_MakeFillet fillet(rb->occt());
    int added = 0;
    for (int i = 1; i <= ef.Extent(); ++i) {
      const TopoDS_Edge e = TopoDS::Edge(ef.FindKey(i));
      const std::string name = rb->name_of_edge(e).value_or("?");
      if (name.find("F10:start(") == std::string::npos) continue;
      BRepAdaptor_Curve c(e);
      const double len = GCPnts_AbscissaPoint::Length(c);
      std::printf("edge %s: curve kind %d length %.4f from %s to %s\n", name.c_str(),
                  static_cast<int>(c.GetType()), len,
                  pnt(BRep_Tool::Pnt(TopExp::FirstVertex(e))).c_str(),
                  pnt(BRep_Tool::Pnt(TopExp::LastVertex(e))).c_str());
      for (const TopoDS_Shape& f : ef.FindFromIndex(i)) {
        std::printf("    face %s: %s area %.4f box %s\n",
                    rb->names_of_face(f).empty() ? "?" : rb->names_of_face(f).front().c_str(),
                    surface(TopoDS::Face(f)).c_str(), area(f), box(f).c_str());
      }
      if (name.find("|F2:side(c5)") != std::string::npos) continue;
      fillet.Add(radius, e);
      ++added;
    }
    fillet.Build();
    if (!fillet.IsDone()) {
      std::printf("OCCT fillet of %d edges: failed\n", added);
      return 0;
    }
    const TopoDS_Shape occ = fillet.Shape();
    std::printf("OCCT fillet of %d edges: valid %d volume %.6f (%.6f)\n", added,
                BRepCheck_Analyzer(occ).IsValid() ? 1 : 0, volume(occ),
                volume(occ) - volume(rb->occt()));
    faces_of("OCCT", new_faces(rb->occt(), occ), fa->occt(), "the file's result", occ);
  } catch (const Standard_Failure& f) {
    std::printf("OCCT exception: %s\n", f.what());
  } catch (const std::exception& e) {
    std::printf("exception: %s\n", e.what());
  }
  return 0;
}
