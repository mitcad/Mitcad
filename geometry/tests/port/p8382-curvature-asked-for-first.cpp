// SPDX-License-Identifier: MIT
// Port patch 8382 (W-382): what the properties of a surface say when they are
// asked for the first time. MaxCurvature(), MinCurvature(), MeanCurvature() and
// GaussianCurvature() took their value before they computed it: 0 on a new
// object, the point before's after SetParameters. IsUmbilic(), TangentU() and
// TangentV() did the same with what they are made of.
//
// - A cylinder of radius 0.5 and a torus, their normals outwards and inwards,
//   as a surface and as a face: each of the four asked first on a new object,
//   first after SetParameters on one never asked, and first at the next point.
//   Each is asked twice; the second answer was always right.
// - Whether a point is umbilic, and the two tangents, asked first.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepLProp_SLProps.hxx>
#include <GeomLProp_SLProps.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kResolution = 1.0e-9;
constexpr double kExact = 1.0e-9;
constexpr double kSmall = 0.5; // the radius of the cylinder and of the torus's tube
constexpr double kLarge = 2.0; // the torus's radius
constexpr double kU = 0.7;
constexpr double kV = 0.3;
constexpr double kNextV = 2.5; // on the torus's inner side

constexpr int kKinds = 4;
const char* const kNames[kKinds] = {"MinCurvature", "MaxCurvature", "MeanCurvature", "GaussianCurvature"};

struct Curvatures {
  double of[kKinds];
};

Curvatures from_two(double a, double b) { return {{std::min(a, b), std::max(a, b), 0.5 * (a + b), a * b}}; }

// A frame whose surfaces have their normals outwards, or inwards.
gp_Ax3 frame(bool outwards) {
  gp_Ax3 axes(gp_Pnt(1.0, -2.0, 0.5), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0));
  if (!outwards) {
    axes.YReverse();
  }
  return axes;
}

template <typename Props> double asked(Props& props, int kind) {
  switch (kind) {
  case 0:
    return props.MinCurvature();
  case 1:
    return props.MaxCurvature();
  case 2:
    return props.MeanCurvature();
  default:
    return props.GaussianCurvature();
  }
}

template <typename Props>
void check_first(Props& props, int kind, const Curvatures& exact, const char* what, const char* when) {
  const double first = asked(props, kind);
  const double again = asked(props, kind);
  if (!test::near(first, exact.of[kind], kExact)) {
    std::printf("%s, %s: %s says %.9g first, then %.9g; exact %.9g\n", what, when, kNames[kind], first, again,
                exact.of[kind]);
  }
  CHECK_NEAR_TOL(first, exact.of[kind], kExact);
  CHECK_NEAR_TOL(again, exact.of[kind], kExact);
}

template <typename Props, typename Surface, typename Exact>
void check_surface(const Surface& surface, const Exact& exact, const char* what) {
  // With the second derivatives made at once, and only when they are needed.
  for (const int order : {2, 1}) {
    for (int kind = 0; kind < kKinds; ++kind) {
      Props made_there(surface, kU, kV, order, kResolution);
      check_first(made_there, kind, exact(kV), what, "a new object");
      made_there.SetParameters(kU, kNextV);
      check_first(made_there, kind, exact(kNextV), what, "the next point");

      Props made_empty(surface, order, kResolution);
      made_empty.SetParameters(kU, kNextV);
      check_first(made_empty, kind, exact(kNextV), what, "its first point");
    }
  }
}

template <typename Exact>
void check_surface_and_face(const occ::handle<Geom_Surface>& surface, const Exact& exact, const char* what) {
  check_surface<GeomLProp_SLProps>(surface, exact, what);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(surface, 0.0, 3.0, 0.0, 3.0, 1.0e-7).Face();
  check_surface<BRepLProp_SLProps>(BRepAdaptor_Surface(face), exact, what);
}

void test_curvature_of_a_cylinder_asked_first() {
  for (const bool outwards : {true, false}) {
    const occ::handle<Geom_Surface> surface = new Geom_CylindricalSurface(frame(outwards), kSmall);
    const double side = outwards ? -1.0 : 1.0; // positive towards the normal
    check_surface_and_face(
        surface, [side](double) { return from_two(side / kSmall, 0.0); },
        outwards ? "cylinder" : "cylinder, normal inwards");
  }
}

void test_curvature_of_a_torus_asked_first() {
  for (const bool outwards : {true, false}) {
    const occ::handle<Geom_Surface> surface = new Geom_ToroidalSurface(frame(outwards), kLarge, kSmall);
    const double side = outwards ? -1.0 : 1.0;
    check_surface_and_face(
        surface,
        [side](double v) {
          return from_two(side / kSmall, side * std::cos(v) / (kLarge + kSmall * std::cos(v)));
        },
        outwards ? "torus" : "torus, normal inwards");
  }
}

void test_umbilic_asked_first() {
  const occ::handle<Geom_Surface> cylinder = new Geom_CylindricalSurface(frame(true), kSmall);
  GeomLProp_SLProps props(cylinder, kU, kV, 2, kResolution);
  CHECK(!props.IsUmbilic());
  // On to a sphere, umbilic everywhere, with the cylinder's two curvatures left.
  props.SetSurface(new Geom_SphericalSurface(frame(true), kSmall));
  props.SetParameters(0.0, 0.0);
  CHECK(props.IsUmbilic());
}

void test_tangents_asked_first() {
  const gp_Dir round(-std::sin(kU), std::cos(kU), 0.0);
  const occ::handle<Geom_Surface> cylinder = new Geom_CylindricalSurface(frame(true), kSmall);
  gp_Dir tangent;
  GeomLProp_SLProps along_u(cylinder, kU, kV, 2, kResolution);
  along_u.TangentU(tangent);
  CHECK(tangent.Dot(round) > 1.0 - kExact);

  // After a sphere's pole, where there is no tangent along u.
  const occ::handle<Geom_Surface> sphere = new Geom_SphericalSurface(frame(true), kSmall);
  GeomLProp_SLProps from_pole(sphere, kU, 0.5 * test::kPi, 2, kResolution);
  CHECK(!from_pole.IsTangentUDefined());
  from_pole.SetParameters(kU, kV);
  from_pole.TangentU(tangent);
  CHECK(tangent.Dot(round) > 1.0 - kExact);

  // Last: the cylinder's second derivative along v is null, and without the
  // patch no direction could be made of it.
  GeomLProp_SLProps along_v(cylinder, kU, kV, 2, kResolution);
  along_v.TangentV(tangent);
  CHECK(tangent.Dot(gp_Dir(0.0, 0.0, 1.0)) > 1.0 - kExact);
}

} // namespace

MITCAD_PORT_TEST("8382", test_curvature_of_a_cylinder_asked_first);
MITCAD_PORT_TEST("8382", test_curvature_of_a_torus_asked_first);
MITCAD_PORT_TEST("8382", test_umbilic_asked_first);
MITCAD_PORT_TEST("8382", test_tangents_asked_first);
