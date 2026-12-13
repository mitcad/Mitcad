// SPDX-License-Identifier: MIT
// Port patch 4473 (mitcad#4473, follow-up of mitcad#4372): the notched
// round-top cylinder of patch 4372's test with the arc join (Rounded), and
// outside, where the arc join cannot build the wall: the offset fails,
// named, instead of a thick solid done and invalid (or valid without the
// notch).
//
// A cylinder of radius 20, 25 tall, its top edge rounded 4 (the flat top a
// disc of radius 16), a notch 4.8 wide and 12.5 deep across the rounded
// edge at y 20 with its back wall at y = back, its top removed, walls 2.
// The notch reaches only 1.5 mm (back 18.5) to 3 mm (back 17.0) into the
// cylinder's side. Inside, Rounded, the offsets of the notch's sides
// (x +-4.4) lie past the cylinder's offset (radius 18 meets x 4.4 at
// y 17.45) at back 17.6 and 18.5, and its bottom's (z 10.5) too at 18.5: they
// vanish beside the tubes the arc join puts along the notch's inner corner
// edges, which the arc join does not drop (a face with a tube along an edge
// always stays). Before: done, invalid (8151.65 mm3 at 18.5, 9211.36 at
// 17.6, the cylinder's offset left without its top edge). At back 17.0
// nothing vanishes, but the back wall's offset (y 15) crosses the round top,
// which patch 4166 keeps as the wall's end with the intersection join only:
// done, invalid (9286.59 mm3, the strip along the top's edge open). Outside
// at back 18.5 the notch's bottom (its offset at z 14.5 past the tube along
// its edge to the cylinder's side, by 0.5) and sides vanish: done, invalid
// (10489.9 mm3). Patch 4473 failed each of those with
// BRepOffset_VanishingBesideTube. At back 17.0 patch 4483 builds the wall
// (mitcad#4483), and since patch 4482 (mitcad#4482) the arc join drops the
// vanishing faces and cuts the tubes along their edges, and the spheres at
// their corners, with the offsets of the faces across them: inside at every
// back, one valid solid of the body's volume less the cavity's (the plain
// body's cavity, the cylinder of radius 18 from z 2 with its top edge
// rounded 2 and the disc of radius 16 above it to the top, less the notch
// grown by 2 with round edges and corners). The intersection join (Sharp)
// outside, and Rounded outside at every back (at 18.5 its closed offset is
// built now too), give one valid solid of the closed offset's volume less
// the body's less the slab over the top (the top's offset, a disc of radius
// 16 and 2 high).
//
// The same notch as a pocket in a plain cylinder (z 12.5 to 20), inside,
// Rounded: at back 18.5 and 17.6 the closed offset was done and valid with
// the volume of the plain cylinder's offset (a cylinder of radius 18,
// 21 high: the pocket left out), then failed, named (4473). Now, as at back
// 17.0, the closed offset is the cylinder of radius 18 from z 2 to 23 less
// the pocket grown by 2 with round edges and corners, and the open one (the
// top removed) the body less the cylinder of radius 18 from z 2 to 25 less
// the same. Outside, Rounded, the open offset is the closed one less the
// body less what the closed one holds above the top (at 18.5 refused by 4473,
// since 4482 built with the pocket's dent). And 4166's notched block (60 x 40 x 25, its top edges rounded
// 4) at back 18.5, inside, Rounded (failed, named, by 4473): the body less
// its cavity (the box 2 in, its top edges rounded 2, the top's prism down
// to z 23) less the notch grown by 2.

#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepOffset_Error.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <Bnd_Box.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The first solid of a shape (the shape itself when it has none).
TopoDS_Shape first_solid(const TopoDS_Shape& shape) {
  const TopExp_Explorer solid(shape, TopAbs_SOLID);
  return solid.More() ? solid.Current() : shape;
}

// A body's planar face at z = h (null where none).
TopoDS_Shape face_at(const TopoDS_Shape& body, double h) {
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    Bnd_Box box;
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    BRepBndLib::Add(it.Current(), box);
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0 - h) < 1e-5 && std::abs(z1 - h) < 1e-5) {
      return it.Current();
    }
  }
  return TopoDS_Shape();
}

TopoDS_Shape cut(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Cut op(a, b);
  CHECK(op.IsDone());
  return op.Shape();
}

TopoDS_Shape fuse(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse op(a, b);
  CHECK(op.IsDone());
  return op.Shape();
}

// The cylinder of radius 20, 25 tall, its top edge rounded 4 (rounded) or
// not, less the notch from z 12.5 to top, its back wall at y = back.
TopoDS_Shape notched(double back, bool rounded, double top) {
  TopoDS_Shape body = BRepPrimAPI_MakeCylinder(20.0, 25.0).Shape();
  if (rounded) {
    body = port::rounded(body, port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z() - 25.0) < 1e-6; }),
                         4.0);
  }
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-2.4, back, 12.5), 4.8, 22.4 - back, top - 12.5).Shape();
  return cut(body, notch);
}

// The offset of a copy of body by d with its face at z 25 removed (open) or
// none (a closed offset), join j: the maker's result and error.
struct Offset {
  bool done = false;
  BRepOffset_Error error = BRepOffset_NoError;
  TopoDS_Shape shape;
};

Offset offset_of(const TopoDS_Shape& input, double d, GeomAbs_JoinType join, bool open, const char* what) {
  // (an offset may change its input's tolerances: each on a copy)
  const TopoDS_Shape body = BRepBuilderAPI_Copy(input).Shape();
  Offset result;
  BRepOffset_MakeOffset maker;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(body, d, 1e-6, BRepOffset_Skin, false, false, join, false, false);
    if (open) {
      const TopoDS_Shape top = face_at(body, 25.0);
      CHECK(!top.IsNull());
      maker.AddFace(TopoDS::Face(top));
      maker.MakeThickSolid();
    } else {
      maker.MakeOffsetShape();
    }
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the offset raised '%s'\n", what, failure.what());
    CHECK(false);
    return result;
  }
  result.done = maker.IsDone();
  result.error = maker.Error();
  if (result.done) {
    result.shape = maker.Shape();
  }
  return result;
}

// One valid solid of the expected volume (1e-6 relative).
void check_solid(const char* what, const Offset& made, double expected) {
  CHECK(made.done);
  if (!made.done) {
    std::fprintf(stderr, "%s: not done, error %d\n", what, static_cast<int>(made.error));
    return;
  }
  CHECK(port::valid(made.shape));
  CHECK(port::count_of(made.shape, TopAbs_SOLID) == 1);
  const double volume = std::abs(port::volume_of(made.shape));
  if (std::abs(volume - expected) > 1e-6 * expected) {
    std::fprintf(stderr, "%s: volume %.6f, expected %.6f\n", what, volume, expected);
  }
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
}

// The volume a closed offset outside encloses: the solid of its shell.
double enclosed(const Offset& made) {
  return std::abs(port::volume_of(made.shape));
}

TopoDS_Shape round_box(double x0, double y0, double z0, double lx, double ly, double lz, double r);

// The cavity of the round-top cylinder with its notch at back, shelled 2
// inside with the arc join and its top open: the cylinder of radius 18 from
// z 2 to 23, its top edge rounded 2, with the disc of radius 16 above it to
// z 25, less the notch grown by 2 with round edges and corners.
double round_top_cavity(double back) {
  TopoDS_Shape inner = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 2.0), gp::DZ()), 18.0, 21.0).Shape();
  inner = port::rounded(inner, port::edges_where(inner, [](const gp_Pnt& p) { return std::abs(p.Z() - 23.0) < 1e-6; }),
                        2.0);
  inner = fuse(inner, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 23.0), gp::DZ()), 16.0, 2.0).Shape());
  const TopoDS_Shape cavity = cut(inner, round_box(-2.4, back, 12.5, 4.8, 22.4 - back, 12.5, 2.0));
  return port::volume_of(first_solid(cavity));
}

void test_round_top_notch_arc_join() {
  const double backs[] = {18.5, 17.6, 17.0};
  for (const double back : backs) {
    const TopoDS_Shape body = notched(back, true, 25.0);
    CHECK(port::valid(body));
    const double body_volume = port::volume_of(body);
    char what[96];
    // Inside, Rounded: the notch's sides vanish beside their tubes (back
    // 18.5 and 17.6, and its bottom at 18.5: patch 4482); at 17.6 and 17.0
    // the back wall's offset crosses the top, which stays the wall's end
    // (patch 4483).
    std::snprintf(what, sizeof what, "the cylinder at %.1f, inside, Rounded", back);
    check_solid(what, offset_of(body, -2.0, GeomAbs_Arc, true, what), body_volume - round_top_cavity(back));
    // Outside: the closed offset less the body less the slab over the top
    // (at 18.5 Rounded the notch's bottom and sides vanish beside their
    // tubes, in both offsets).
    const double slab = kPi * 16.0 * 16.0 * 2.0;
    for (const GeomAbs_JoinType join : {GeomAbs_Intersection, GeomAbs_Arc}) {
      const bool arc = join == GeomAbs_Arc;
      std::snprintf(what, sizeof what, "the cylinder at %.1f, outside, %s", back, arc ? "Rounded" : "Sharp");
      const Offset made = offset_of(body, 2.0, join, true, what);
      const Offset closed = offset_of(body, 2.0, join, false, what);
      CHECK(closed.done);
      if (!closed.done) {
        continue;
      }
      CHECK(port::valid(closed.shape));
      check_solid(what, made, enclosed(closed) - body_volume - slab);
    }
  }
}

// The box x0 y0 z0 lx ly lz grown by r, its edges and corners round.
TopoDS_Shape round_box(double x0, double y0, double z0, double lx, double ly, double lz, double r) {
  TopoDS_Shape shape = BRepPrimAPI_MakeBox(gp_Pnt(x0 - r, y0, z0), lx + 2 * r, ly, lz).Shape();
  shape = fuse(shape, BRepPrimAPI_MakeBox(gp_Pnt(x0, y0 - r, z0), lx, ly + 2 * r, lz).Shape());
  shape = fuse(shape, BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0 - r), lx, ly, lz + 2 * r).Shape());
  const double xs[] = {x0, x0 + lx};
  const double ys[] = {y0, y0 + ly};
  const double zs[] = {z0, z0 + lz};
  for (const double x : xs) {
    for (const double y : ys) {
      shape = fuse(shape, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, z0), gp::DZ()), r, lz).Shape());
      for (const double z : zs) {
        shape = fuse(shape, BRepPrimAPI_MakeSphere(gp_Pnt(x, y, z), r).Shape());
      }
    }
    for (const double z : zs) {
      shape = fuse(shape, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y0, z), gp::DY()), r, ly).Shape());
    }
  }
  for (const double y : ys) {
    for (const double z : zs) {
      shape = fuse(shape, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x0, y, z), gp::DX()), r, lx).Shape());
    }
  }
  return shape;
}

void test_pocket_arc_join() {
  // The pocket's sides vanish beside their tubes at back 18.5 and 17.6, and
  // its bottom and top at 18.5 (patch 4482); at 17.0 nothing vanishes.
  const double backs[] = {18.5, 17.6, 17.0};
  for (const double back : backs) {
    const TopoDS_Shape body = notched(back, false, 20.0);
    CHECK(port::valid(body));
    const TopoDS_Shape grown = round_box(-2.4, back, 12.5, 4.8, 22.4 - back, 7.5, 2.0);
    char what[96];
    // Closed: the cylinder of radius 18 from z 2 to 23 less the pocket grown
    // by 2.
    std::snprintf(what, sizeof what, "the pocket at %.1f, closed, inside, Rounded", back);
    const Offset made = offset_of(body, -2.0, GeomAbs_Arc, false, what);
    CHECK(made.done);
    if (made.done) {
      CHECK(port::valid(made.shape));
      const TopoDS_Shape cavity =
          cut(BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 2.0), gp::DZ()), 18.0, 21.0).Shape(), grown);
      const double expected = port::volume_of(first_solid(cavity));
      const double volume = enclosed(made);
      if (std::abs(volume - expected) > 1e-6 * expected) {
        std::fprintf(stderr, "%s: volume %.6f, expected %.6f\n", what, volume, expected);
      }
      CHECK(std::abs(volume - expected) <= 1e-6 * expected);
    }
    // Open (the top removed): the body less the cylinder of radius 18 from
    // z 2 to 25 less the pocket grown by 2.
    std::snprintf(what, sizeof what, "the pocket at %.1f, open, inside, Rounded", back);
    const TopoDS_Shape open_cavity =
        cut(BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 2.0), gp::DZ()), 18.0, 23.0).Shape(), grown);
    check_solid(what, offset_of(body, -2.0, GeomAbs_Arc, true, what),
                port::volume_of(body) - port::volume_of(first_solid(open_cavity)));
    // Outside, Rounded, open: the closed offset less the body less what the
    // closed offset holds above z 25 (the top's offset, a disc of radius 20
    // and 2 high, and the quarter torus round its edge, radius 20, tube 2):
    // the pocket's dent, 5 below the top at most, is the same in both. At
    // 18.5 the pocket's sides, bottom and top vanish beside their tubes; the
    // cylinder's offset, extended to the removed top, keeps its edges to the
    // tubes (patch 4482: without them no dent, 16.3 mm3 too much). The
    // closed offset's enclosed volume is integrated on its own: 1e-5.
    std::snprintf(what, sizeof what, "the pocket at %.1f, outside, Rounded", back);
    const Offset closed_out = offset_of(body, 2.0, GeomAbs_Arc, false, what);
    CHECK(closed_out.done);
    if (closed_out.done) {
      CHECK(port::valid(closed_out.shape));
      const double above = kPi * 20.0 * 20.0 * 2.0 + 2.0 * kPi * (20.0 + 8.0 / (3.0 * kPi)) * kPi;
      const double expected = enclosed(closed_out) - port::volume_of(body) - above;
      const Offset open_out = offset_of(body, 2.0, GeomAbs_Arc, true, what);
      CHECK(open_out.done);
      if (open_out.done) {
        CHECK(port::valid(open_out.shape));
        CHECK(port::count_of(open_out.shape, TopAbs_SOLID) == 1);
        const double volume = std::abs(port::volume_of(open_out.shape));
        if (std::abs(volume - expected) > 1e-5 * expected) {
          std::fprintf(stderr, "%s: volume %.6f, expected %.6f\n", what, volume, expected);
        }
        CHECK(std::abs(volume - expected) <= 1e-5 * expected);
      }
    }
  }
}

// 4166's notched block (60 x 40 x 25, its top edges rounded 4, the notch
// 4.8 wide and 12.5 deep at y 22.4 with its back wall at y 18.5), its top
// removed, 2 inside, Rounded: the notch's sides and bottom vanish beside
// their tubes (patch 4482). The body less its cavity: the box 2 in from
// z 2 to 23, its top edges rounded 2, with the top's prism (52 x 32) above
// it to z 25, less the notch grown by 2 with round edges and corners.
void test_block_arc_join() {
  const auto at_top = [](double h) { return [h](const gp_Pnt& p) { return std::abs(p.Z() - h) < 1e-6; }; };
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -20.0, 0.0), 60.0, 40.0, 25.0).Shape();
  body = port::rounded(body, port::edges_where(body, at_top(25.0)), 4.0);
  body = cut(body, BRepPrimAPI_MakeBox(gp_Pnt(-2.4, 18.5, 12.5), 4.8, 3.9, 12.5).Shape());
  CHECK(port::valid(body));
  TopoDS_Shape inner = BRepPrimAPI_MakeBox(gp_Pnt(-28.0, -18.0, 2.0), 56.0, 36.0, 21.0).Shape();
  inner = port::rounded(inner, port::edges_where(inner, at_top(23.0)), 2.0);
  inner = fuse(inner, BRepPrimAPI_MakeBox(gp_Pnt(-26.0, -16.0, 23.0), 52.0, 32.0, 2.0).Shape());
  const TopoDS_Shape cavity = cut(inner, round_box(-2.4, 18.5, 12.5, 4.8, 3.9, 12.5, 2.0));
  const char* what = "the block at 18.5, inside, Rounded";
  check_solid(what, offset_of(body, -2.0, GeomAbs_Arc, true, what),
              port::volume_of(body) - port::volume_of(first_solid(cavity)));
}

} // namespace

MITCAD_PORT_TEST("4473", test_round_top_notch_arc_join);
MITCAD_PORT_TEST("4473", test_pocket_arc_join);
MITCAD_PORT_TEST("4473", test_block_arc_join);
