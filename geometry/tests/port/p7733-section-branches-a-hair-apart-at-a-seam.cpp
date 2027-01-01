// SPDX-License-Identifier: MIT
// Port patch 7733 (mitcad#7733): where two surfaces miss touching by 2e-7 to
// 2e-6 mm next to the seam of one of them, each line of their section ends
// where its own branch meets the seam.
//
// Two bent tubes of radius 1 (tori bent to 38 mm), one across the other and
// bent the other way, the second one a hair higher, at two angles, each as a
// torus and as a B-spline, with exact tolerances and with 4e-6 mm. The two
// branches of the section pass the seam 1.4e-3 to 0.011 mm apart there, and
// the walk ended on the wrong one: one piece was there twice and another not
// at all, and Common was empty.
//
// Smaller gaps are in the test of the patch 7654, those from 2e-6 mm on in
// those of 7350 and 7448.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <vector>

#include <BOPAlgo_PaveFiller.hxx>
#include <BOPDS_Curve.hxx>
#include <BOPDS_DS.hxx>
#include <BOPDS_FaceInfo.hxx>
#include <BOPDS_Interf.hxx>
#include <BOPDS_PaveBlock.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Tool.hxx>
#include <NCollection_DynamicArray.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// How many edges do not have two faces.
int badly_used_edges(const TopoDS_Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  std::vector<int> uses(static_cast<std::size_t>(edges.Extent()) + 1, 0);
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    for (TopExp_Explorer edge(face.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
      ++uses[static_cast<std::size_t>(edges.FindIndex(edge.Current()))];
    }
  }
  return static_cast<int>(std::count_if(uses.begin() + 1, uses.end(), [](int n) { return n != 2; }));
}

// A tube of radius 1 bent to 38 mm round the axis `round` through (0, 0,
// middle), cut out by a box of 2x by 2y about the origin; its seam is on the
// outer side.
TopoDS_Shape bent_tube(double middle, const gp_Dir& round, const gp_Dir& along, double x, double y) {
  const TopoDS_Shape whole =
      BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0.0, 0.0, middle), round, along), 38.0, 1.0).Shape();
  const TopoDS_Shape window = BRepPrimAPI_MakeBox(gp_Pnt(-x, -y, -3.0), 2.0 * x, 2.0 * y, 6.0).Shape();
  return BRepAlgoAPI_Common(whole, window).Shape();
}

TopoDS_Shape as_wanted(const TopoDS_Shape& tube, bool as_spline, double tolerance) {
  const TopoDS_Shape shape = as_spline ? BRepBuilderAPI_NurbsConvert(tube, true).Shape()
                                       : BRepBuilderAPI_Transform(tube, gp_Trsf(), true).Shape();
  if (tolerance > 0.0) {
    ShapeFix_ShapeTolerance().SetTolerance(shape, tolerance);
  }
  return shape;
}

// Along x and bent downwards.
TopoDS_Shape first_tube() { return bent_tube(-38.0, gp::DY(), gp::DX(), 5.0, 2.0); }

// Along y and bent upwards, turned about the vertical and `higher` mm up.
TopoDS_Shape second_tube(double degrees, double higher) {
  gp_Trsf turn, up;
  turn.SetRotation(gp_Ax1(gp::Origin(), gp::DZ()), degrees * std::acos(-1.0) / 180.0);
  up.SetTranslation(gp_Vec(0.0, 0.0, higher));
  return BRepBuilderAPI_Transform(bent_tube(38.0, gp::DX(), gp::DZ(), 2.0, 4.0), up * turn, true).Shape();
}

// For a row that is wrong: the arguments' edges that are split, the pieces of the section, and
// the edges that the two faces of each section have on, in and through them.
void tell(BOPDS_DS& data) {
  const auto tell_blocks = [&](const char* what, const NCollection_List<occ::handle<BOPDS_PaveBlock>>& blocks) {
    for (NCollection_List<occ::handle<BOPDS_PaveBlock>>::Iterator it(blocks); it.More(); it.Next()) {
      int ends[2] = {0, 0};
      it.Value()->Indices(ends[0], ends[1]);
      const occ::handle<BOPDS_PaveBlock> real = data.RealPaveBlock(it.Value());
      std::printf("  %s %d as edge %d%s:", what, it.Value()->OriginalEdge(), real->HasEdge() ? real->Edge() : -1,
                  data.IsCommonBlock(it.Value()) ? ", common" : "");
      for (int end : ends) {
        data.HasShapeSD(end, end);
        const TopoDS_Vertex& vertex = TopoDS::Vertex(data.Shape(end));
        const gp_Pnt         p      = BRep_Tool::Pnt(vertex);
        std::printf(" v%d (%.7f %.7f %.7f) %.1e", end, p.X(), p.Y(), p.Z(), BRep_Tool::Tolerance(vertex));
      }
      std::printf("\n");
    }
  };
  for (int i = 0; i < data.NbSourceShapes(); ++i) {
    if (data.ShapeInfo(i).ShapeType() == TopAbs_EDGE && data.HasPaveBlocks(i) && data.PaveBlocks(i).Extent() > 1) {
      tell_blocks("piece of", data.PaveBlocks(i));
    }
  }
  for (int i = 0; i < data.InterfFF().Length(); ++i) {
    const NCollection_DynamicArray<BOPDS_Curve>& curves   = data.InterfFF()(i).Curves();
    int                                          faces[2] = {0, 0};
    data.InterfFF()(i).Indices(faces[0], faces[1]);
    for (int k = 0; k < curves.Length(); ++k) {
      std::printf("  faces %d and %d, line %d, tolerance %.1e\n", faces[0], faces[1], k, curves(k).Tolerance());
      tell_blocks("section", curves(k).PaveBlocks());
    }
    for (const int face : faces) {
      if (curves.Length() == 0 || !data.HasFaceInfo(face)) {
        continue;
      }
      const BOPDS_FaceInfo&                                       info   = data.FaceInfo(face);
      const NCollection_IndexedMap<occ::handle<BOPDS_PaveBlock>>* all[3] = {&info.PaveBlocksOn(), &info.PaveBlocksIn(),
                                                                            &info.PaveBlocksSc()};
      const char*                                                 names[3] = {"on", "in", "through"};
      std::printf("  face %d", face);
      for (int k = 0; k < 3; ++k) {
        std::printf(" %s:", names[k]);
        for (int n = 1; n <= all[k]->Extent(); ++n) {
          std::printf(" %d", (*all[k])(n)->HasEdge() ? (*all[k])(n)->Edge() : -1);
        }
      }
      std::printf("\n");
    }
  }
}

// Common, Fuse and Cut in both orders, of one intersection each: valid, every
// edge of two faces, and volumes that agree with each other and with the
// `in_common` mm3.
void check_pair(const char* what, const TopoDS_Shape& one, const TopoDS_Shape& other, double in_common) {
  const double volumes[2] = {port::volume_of(one), port::volume_of(other)};
  for (const bool reversed : {false, true}) {
    const TopoDS_Shape&            first  = reversed ? other : one;
    const TopoDS_Shape&            second = reversed ? one : other;
    NCollection_List<TopoDS_Shape> both;
    both.Append(first);
    both.Append(second);
    BOPAlgo_PaveFiller filler;
    filler.SetArguments(both);
    filler.SetNonDestructive(true);
    filler.SetRunParallel(true);
    filler.Perform();
    const TopoDS_Shape shapes[3] = {BRepAlgoAPI_Common(first, second, filler).Shape(),
                                    BRepAlgoAPI_Fuse(first, second, filler).Shape(),
                                    BRepAlgoAPI_Cut(first, second, filler).Shape()};
    double             held[3]   = {0.0, 0.0, 0.0};
    bool               is_sound  = true;
    for (int i = 0; i < 3; ++i) {
      is_sound = is_sound && port::valid(shapes[i]) && badly_used_edges(shapes[i]) == 0;
      held[i]  = shapes[i].IsNull() ? 0.0 : port::volume_of(shapes[i]);
    }
    std::printf("%s%s: common %.4f of %.4f, fuse %.4f, cut %.4f, %s\n", what, reversed ? ", reversed" : "", held[0],
                in_common, held[1], held[2], is_sound ? "valid" : "NOT VALID");
    const bool is_right = is_sound && std::abs(held[0] - in_common) <= 1.0e-3 &&
                          std::abs(held[1] + held[0] - volumes[0] - volumes[1]) <= 2.0e-3 &&
                          std::abs(held[2] + held[0] - volumes[reversed ? 1 : 0]) <= 2.0e-3;
    if (!is_right && filler.PDS() != nullptr) {
      tell(*filler.PDS());
    }
    CHECK(is_sound);
    CHECK(std::abs(held[0] - in_common) <= 1.0e-3);
    CHECK(std::abs(held[1] + held[0] - volumes[0] - volumes[1]) <= 2.0e-3);
    CHECK(std::abs(held[2] + held[0] - volumes[reversed ? 1 : 0]) <= 2.0e-3);
  }
}

// Both tubes as tori and as B-splines, `higher` mm apart.
void check_gaps(double degrees, double in_common, std::initializer_list<double> tolerances,
                std::initializer_list<double> gaps) {
  const TopoDS_Shape first = first_tube();
  for (const double higher : gaps) {
    const TopoDS_Shape second = second_tube(degrees, higher);
    for (const double tolerance : tolerances) {
      for (const int kinds : {0, 1, 2, 3}) {
        char name[96];
        std::snprintf(name, sizeof name, "%s and %s at %.0f degrees, %.1e mm apart, tolerance %.0e",
                      (kinds & 1) != 0 ? "B-spline" : "torus", (kinds & 2) != 0 ? "B-spline" : "torus", degrees, higher,
                      tolerance);
        check_pair(name, as_wanted(second, (kinds & 1) != 0, tolerance), as_wanted(first, (kinds & 2) != 0, tolerance),
                   in_common);
      }
    }
  }
}

// The gaps of the report, and just below and above 3e-7 mm, up to which the
// tubes are taken as touching.
void test_at_a_right_angle() { check_gaps(0.0, 5.3332, {0.0, 4.0e-6}, {2.5e-7, 2.9e-7, 3.1e-7, 4.0e-7, 1.0e-6}); }

// The seam runs nearly along a line of the section.
void test_at_70_degrees() { check_gaps(70.0, 14.5984, {0.0, 4.0e-6}, {2.5e-7, 4.0e-7, 1.0e-6}); }

// There the section's branches go through the seam farther out than its lines
// were ended in the one point, with exact tolerances.
void test_at_70_degrees_nearer_with_exact_tolerances() { check_gaps(70.0, 14.5984, {0.0}, {1.0e-7, 1.5e-7, 1.9e-7}); }

// The section alone, another caller: four lines, and in each of the four
// places where a branch meets a seam two of them end.
void test_section_has_each_line_once() {
  for (const bool reversed : {false, true}) {
    const TopoDS_Shape  one = first_tube(), other = second_tube(0.0, 4.0e-7);
    BRepAlgoAPI_Section section(reversed ? other : one, reversed ? one : other, false);
    section.Build();
    CHECK(section.IsDone());
    if (!section.IsDone()) {
      return;
    }
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices, edges;
    TopExp::MapShapes(section.Shape(), TopAbs_VERTEX, vertices);
    TopExp::MapShapes(section.Shape(), TopAbs_EDGE, edges);
    std::vector<int> ends(static_cast<std::size_t>(vertices.Extent()) + 1, 0);
    for (int i = 1; i <= edges.Extent(); ++i) {
      for (TopExp_Explorer end(edges(i), TopAbs_VERTEX); end.More(); end.Next()) {
        ++ends[static_cast<std::size_t>(vertices.FindIndex(end.Current()))];
      }
    }
    CHECK(edges.Extent() == 4);
    CHECK(vertices.Extent() == 4);
    CHECK(std::count(ends.begin() + 1, ends.end(), 2) == 4);
  }
}

} // namespace

MITCAD_PORT_TEST("7733", test_at_a_right_angle);
MITCAD_PORT_TEST("7733", test_at_70_degrees);
MITCAD_PORT_TEST("7733", test_at_70_degrees_nearer_with_exact_tolerances);
MITCAD_PORT_TEST("7733", test_section_has_each_line_once);
