// SPDX-License-Identifier: MIT
// Port patch 7122 (mitcad#7122), its memory part: the intersection of many
// located copies of a face holds one moved copy of each face's surface, and
// nothing of a pair of faces but its result once the pair is done.
//
// BRep_Tool::Surface() gives a face with a location a moved copy of its
// surface, a new one at every call. The face/face step of a boolean asked for
// both surfaces of every pair, and kept them, with all else a pair is
// intersected with, until every pair was done. A ring of 76 pattern copies of
// a woven tube segment has 13224 faces, their B-spline surfaces of up to some
// thousand poles, in 54000 pairs: their union passed 24 GB.
//
// Here two stacks of located copies of one arched face, one across the other,
// so that each face of one crosses each of the other: twice as many faces are
// in four times as many pairs. The memory in use is looked at while the pairs
// are intersected. Not parallel, so that every machine does the same.
//
// Then a case on each side of the patch's three limits (mitcad#8146, derived in
// its header): the tools of 100 faces for a thread, 1000 faces for what the
// threads share, and polyhedra kept for a solid of fewer than 64 faces.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstring>
#include <vector>

#include <BOPAlgo_PaveFiller.hxx>
#include <BOPDS_Curve.hxx>
#include <BOPDS_DS.hxx>
#include <BOPDS_Interf.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Surface.hxx>
#include <IntTools_Context.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_DynamicArray.hxx>
#include <NCollection_List.hxx>
#include <OSD_MemInfo.hxx>
#include <Precision.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRightAngle = 1.57079632679489661923;
constexpr int    kFew        = 5;    // faces in a stack, and
constexpr int    kMany       = 10;
constexpr double kHeight     = 0.2;  // mm, z = 0.2 x^2 for x and y from -1 to 1
constexpr double kLift       = 0.01; // mm, from one face of a stack to the next
constexpr int    kKnots      = 4;    // put into the surface each way; they do not change it
constexpr int    kDegree     = 5;
constexpr double kMostOfPair = 120.0e3; // bytes more in use for each pair
constexpr double kAbove      = 0.05; // mm, a point over the middle of an arched face
constexpr double kCorner     = 10.0; // mm, a fluted body's corners from its axis, and
constexpr double kApex       = 10.3; // the middles of its arches
constexpr double kBeside     = 0.05; // mm, from a middle to the points told in and out

occ::handle<Geom_BSplineSurface> arch() {
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 2);
  for (int j = 1; j <= 2; ++j) {
    const double y = 2.0 * j - 3.0;
    poles.SetValue(1, j, gp_Pnt(-1.0, y, kHeight));
    poles.SetValue(2, j, gp_Pnt(0.0, y, -kHeight));
    poles.SetValue(3, j, gp_Pnt(1.0, y, kHeight));
  }
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, 1.0);
  NCollection_Array1<int> u_mults(1, 2), v_mults(1, 2);
  u_mults.Init(3);
  v_mults.Init(2);
  const occ::handle<Geom_BSplineSurface> surface =
      new Geom_BSplineSurface(poles, knots, knots, u_mults, v_mults, 2, 1);
  surface->IncreaseDegree(kDegree, kDegree);
  for (int i = 1; i <= kKnots; ++i) {
    const double at = i / (kKnots + 1.0);
    surface->InsertUKnot(at, 1, Precision::PConfusion());
    surface->InsertVKnot(at, 1, Precision::PConfusion());
  }
  return surface;
}

std::size_t heap() {
  OSD_MemInfo memory(false);
  memory.SetActive(false);
  memory.SetActive(OSD_MemInfo::MemHeapUsage, true);
  memory.Update();
  return memory.Value(OSD_MemInfo::MemHeapUsage);
}

// Looks at the memory in use while the pairs of faces are intersected, and
// ends the operation after that step if it is told to.
class MostHeap : public Message_ProgressIndicator {
 public:
  explicit MostHeap(const bool to_end) : m_to_end(to_end) {}
  bool UserBreak() override { return !m_to_end && m_most > 0 && !m_in_step; }
  std::size_t most() const { return m_most; }

 protected:
  void Show(const Message_ProgressScope& scope, const bool) override {
    m_in_step = false;
    for (const Message_ProgressScope* at = &scope; at != nullptr && !m_in_step; at = at->Parent()) {
      m_in_step = at->Name() != nullptr && std::strcmp(at->Name(), "Performing Face-Face intersection") == 0;
    }
    if (m_in_step) {
      m_most = std::max(m_most, heap());
    }
  }

 private:
  const bool  m_to_end;
  bool        m_in_step = false;
  std::size_t m_most    = 0;
};

// Intersects two stacks of so many faces each. The most memory in use more
// than before, in bytes.
double most_of_stacks(const TopoDS_Shape& face, const int count, const bool to_end) {
  NCollection_List<TopoDS_Shape> faces;
  for (int i = 0; i < count; ++i) {
    gp_Trsf lift, turn, across;
    lift.SetTranslation(gp_Vec(0.0, 0.0, i * kLift));
    turn.SetRotation(gp::OZ(), kRightAngle);
    // half a step up, so that no two faces touch in the middle
    across.SetTranslation(gp_Vec(0.0, 0.0, (i + 0.5) * kLift));
    faces.Append(face.Moved(TopLoc_Location(lift)));
    faces.Append(face.Moved(TopLoc_Location(across * turn)));
  }
  const std::size_t           before = heap();
  const occ::handle<MostHeap> looked = new MostHeap(to_end);
  BOPAlgo_PaveFiller          filler;
  filler.SetArguments(faces);
  filler.SetNonDestructive(true);
  filler.SetRunParallel(false);
  filler.Perform(looked->Start());
  const double most = looked->most() > before ? static_cast<double>(looked->most() - before) : 0.0;
  std::printf("2 stacks of %d faces: at most %.1f MB more in use\n", count, most * 1.0e-6);
  CHECK(looked->most() > before);
  if (to_end) {
    CHECK(!filler.HasErrors());
    // x^2 - y^2 is not zero where two faces cross: two lines for each pair
    int                                       crossed = 0;
    const NCollection_DynamicArray<BOPDS_InterfFF>& found = filler.PDS()->InterfFF();
    for (int i = 0; i < found.Length(); ++i) {
      crossed += found(i).Curves().Length() == 2 ? 1 : 0;
    }
    std::printf("%d pairs cross in two lines\n", crossed);
    CHECK(crossed == count * count);
  }
  return most;
}

void test_pairs_of_many_copies_hold_a_surface_for_each_face() {
  const TopoDS_Shape face  = BRepBuilderAPI_MakeFace(arch(), 0.0, 1.0, 0.0, 1.0, Precision::Confusion()).Shape();
  const double       few   = most_of_stacks(face, kFew, true);
  const double       many  = most_of_stacks(face, kMany, false);
  const double       pairs = kMany * kMany - kFew * kFew;
  const double       each  = (many - few) / pairs;
  std::printf("%.1f kB more for each pair more; a surface has %.1f kB\n", each * 1.0e-3,
              std::pow(kKnots + kDegree + 1.0, 2) * sizeof(gp_Pnt) * 1.0e-3);
  CHECK(each <= kMostOfPair);
}

// Located copies of the arched face, kLift apart. They are made once: a
// location made again is another one, and its face another face.
std::vector<TopoDS_Face> copies_of(const TopoDS_Shape& face, const int count) {
  std::vector<TopoDS_Face> copies;
  for (int i = 0; i < count; ++i) {
    gp_Trsf lift;
    lift.SetTranslation(gp_Vec(0.0, 0.0, i * kLift));
    copies.push_back(TopoDS::Face(face.Moved(TopLoc_Location(lift))));
  }
  return copies;
}

// Asks the context for the tools of copy `i`: a point over the middle of the
// arch is kAbove from it, and two points are told in and out.
bool tools_are_right(IntTools_Context& context, const std::vector<TopoDS_Face>& copies, const int i) {
  const TopoDS_Face&          at        = copies[static_cast<std::size_t>(i)];
  GeomAPI_ProjectPointOnSurf& projector = context.ProjPS(at);
  projector.Perform(gp_Pnt(0.0, 0.3, i * kLift + kAbove));
  return projector.IsDone() && std::abs(projector.LowerDistance() - kAbove) < 1.0e-9 &&
         context.StatePointFace(at, gp_Pnt2d(0.4, 0.4)) == TopAbs_IN &&
         context.StatePointFace(at, gp_Pnt2d(1.4, 0.4)) == TopAbs_OUT;
}

// A thread's context: the tools of 100 faces stay, those of 101 go before the
// next item, and are made again with the same results. The memory of 400
// faces met one after the other is that of 101.
void test_a_thread_keeps_the_tools_of_a_hundred_faces() {
  constexpr int                       kMost = 100;
  constexpr int                       kAll  = 4 * kMost;
  const TopoDS_Shape                  face  = BRepBuilderAPI_MakeFace(arch(), 0.0, 1.0, 0.0, 1.0, Precision::Confusion()).Shape();
  const std::vector<TopoDS_Face>      copies = copies_of(face, kAll);
  const occ::handle<IntTools_Context> main  = new IntTools_Context();
  main->ShareProjectorGrids();
  int wrong = 0;
  for (int i = 0; i < kAll; ++i) { // what the threads share is there before
    wrong += tools_are_right(*main, copies, i) ? 0 : 1;
  }
  double most_kept = 0.0;
  for (const int count : {kMost, kMost + 1}) {
    const occ::handle<IntTools_Context> context = new IntTools_Context();
    context->ShareProjectorGrids(*main);
    const std::size_t before = heap();
    for (int i = 0; i < count; ++i) {
      wrong += tools_are_right(*context, copies, i) ? 0 : 1;
    }
    most_kept = static_cast<double>(heap()) - static_cast<double>(before);
    context->LimitFaceTools();
    // a projector that is made again has projected nothing yet
    const bool kept = context->ProjPS(copies.front()).IsDone();
    std::printf("tools of %d faces: %.2f MB, %s\n", count, most_kept * 1.0e-6, kept ? "kept" : "let go");
    CHECK(kept == (count == kMost));
    wrong += tools_are_right(*context, copies, 0) ? 0 : 1;
  }
  const occ::handle<IntTools_Context> context = new IntTools_Context();
  context->ShareProjectorGrids(*main);
  const std::size_t before = heap();
  double            most   = 0.0;
  for (int i = 0; i < kAll; ++i) {
    context->LimitFaceTools();
    wrong += tools_are_right(*context, copies, i) ? 0 : 1;
    if (i % 10 == 0) {
      most = std::max(most, static_cast<double>(heap()) - static_cast<double>(before));
    }
  }
  std::printf("%d faces one after the other: at most %.2f MB\n", kAll, most * 1.0e-6);
  CHECK(most_kept > 0.0);
  CHECK(most <= 1.2 * most_kept);
  CHECK(wrong == 0);
}

// What the threads share: the moved surfaces of 1000 faces stay between two
// steps, those of 1001 go and are copied again, the same. Ten steps of 600
// other faces each hold no more than two of them.
void test_the_threads_share_the_surfaces_of_a_thousand_faces() {
  constexpr int      kMost = 1000;
  constexpr int      kStep = 600;
  constexpr int      kSteps = 10;
  const TopoDS_Shape face  = BRepBuilderAPI_MakeFace(arch(), 0.0, 1.0, 0.0, 1.0, Precision::Confusion()).Shape();
  const std::vector<TopoDS_Face> copies = copies_of(face, kSteps * kStep);
  for (const int count : {kMost, kMost + 1}) {
    const occ::handle<IntTools_Context> main = new IntTools_Context();
    main->ShareProjectorGrids();
    const occ::handle<Geom_Surface> first = main->Surface(copies.front());
    for (int i = 1; i < count; ++i) {
      main->Surface(copies[static_cast<std::size_t>(i)]);
    }
    CHECK(main->Surface(copies.front()) == first);
    main->LimitSharedTools();
    const occ::handle<Geom_Surface> again = main->Surface(copies.front());
    std::printf("surfaces of %d faces: %s\n", count, again == first ? "kept" : "let go");
    CHECK((again == first) == (count == kMost));
    CHECK(again->Value(0.3, 0.7).Distance(first->Value(0.3, 0.7)) == 0.0);
    CHECK(tools_are_right(*main, copies, 0));
  }
  const occ::handle<IntTools_Context> main = new IntTools_Context();
  main->ShareProjectorGrids();
  const std::size_t before = heap();
  double            one = 0.0, most = 0.0;
  for (int step = 0; step < kSteps; ++step) {
    for (int i = 0; i < kStep; ++i) {
      main->Surface(copies[static_cast<std::size_t>(step * kStep + i)]);
    }
    most = std::max(most, static_cast<double>(heap()) - static_cast<double>(before));
    one  = step == 0 ? most : one;
    main->LimitSharedTools();
  }
  std::printf("a step's surfaces: %.2f MB, at most in ten steps %.2f MB\n", one * 1.0e-6, most * 1.0e-6);
  CHECK(one > 0.0);
  CHECK(most <= 2.2 * one);
}

// A round body of so many faces, all of them B-splines: its side of arches
// from corner to corner, each at the middle kApex from the axis, and two ends.
TopoDS_Shape fluted(const int faces) {
  const int               sides = faces - 2;
  const double            half  = 2.0 * kRightAngle / sides;
  const double            pole  = 2.0 * kApex - kCorner * std::cos(half);
  BRepBuilderAPI_MakeWire wire;
  for (int i = 0; i < sides; ++i) {
    NCollection_Array1<gp_Pnt> poles(1, 3);
    for (int k = 0; k < 3; ++k) {
      const double angle = (2 * i + k - 1) * half;
      const double r     = k == 1 ? pole : kCorner;
      poles.SetValue(k + 1, gp_Pnt(r * std::cos(angle), r * std::sin(angle), 0.0));
    }
    wire.Add(BRepBuilderAPI_MakeEdge(new Geom_BezierCurve(poles)).Edge());
  }
  const TopoDS_Shape prism =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face(), gp_Vec(0.0, 0.0, 2.0)).Shape();
  return BRepBuilderAPI_NurbsConvert(prism, true).Shape();
}

// The classifier of a solid: of 63 faces it keeps the polyhedra, of 64 it does
// not, and tells the same points in and out, 0.05 mm on each side of every
// arch.
void test_a_solid_of_64_faces_keeps_no_polyhedra() {
  double each[2] = {0.0, 0.0};
  for (const int faces : {63, 64}) {
    const TopoDS_Shape body = fluted(faces);
    CHECK(port::valid(body));
    CHECK(port::count_of(body, TopAbs_FACE) == faces);
    const std::size_t           before = heap();
    BRepClass3d_SolidClassifier classifier(body);
    const double                loaded = static_cast<double>(heap()) - static_cast<double>(before);
    int                         wrong  = 0;
    const double                half   = 2.0 * kRightAngle / (faces - 2);
    for (int i = 0; i < faces - 2; ++i) {
      for (const double off : {-kBeside, kBeside}) {
        const double r = kApex + off;
        classifier.Perform(gp_Pnt(r * std::cos(2 * i * half), r * std::sin(2 * i * half), 0.9), Precision::Confusion());
        wrong += classifier.State() == (off < 0.0 ? TopAbs_IN : TopAbs_OUT) ? 0 : 1;
      }
    }
    each[faces - 63] = loaded / faces;
    std::printf("a solid of %d faces: %.1f kB for each, %d of %d points wrong\n", faces, loaded / faces * 1.0e-3, wrong,
                2 * (faces - 2));
    CHECK(wrong == 0);
  }
  CHECK(each[1] < 0.5 * each[0]);
}

// Boxes in a row, each a corner in the next, joined at once by all threads:
// 160 with fewer than 1000 faces and 180 with more, so that the tools go
// between the steps. One valid solid of the exact volume.
void test_rows_of_boxes_on_both_sides_of_the_limit_are_one_solid() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(1.0, 1.0, 1.0).Shape();
  for (const int count : {160, 180}) {
    NCollection_List<TopoDS_Shape> first, others;
    for (int i = 0; i < count; ++i) {
      gp_Trsf along;
      along.SetTranslation(gp_Vec(0.9 * i, 0.1 * i, 0.1 * i));
      (i == 0 ? first : others).Append(box.Moved(TopLoc_Location(along)));
    }
    BRepAlgoAPI_Fuse fuse;
    fuse.SetArguments(first);
    fuse.SetTools(others);
    fuse.SetRunParallel(true);
    fuse.Build();
    CHECK(fuse.IsDone() && !fuse.HasErrors());
    const TopoDS_Shape row    = fuse.Shape();
    const double       volume = port::volume_of(row);
    std::printf("%d boxes: %d solids, %.6f mm3\n", count, port::count_of(row, TopAbs_SOLID), volume);
    CHECK(port::count_of(row, TopAbs_SOLID) == 1);
    CHECK(port::valid(row));
    CHECK(std::abs(volume - (count - 0.081 * (count - 1))) < 1.0e-6);
  }
}

} // namespace

MITCAD_PORT_TEST("7122", test_pairs_of_many_copies_hold_a_surface_for_each_face);
MITCAD_PORT_TEST("7122", test_a_thread_keeps_the_tools_of_a_hundred_faces);
MITCAD_PORT_TEST("7122", test_the_threads_share_the_surfaces_of_a_thousand_faces);
MITCAD_PORT_TEST("7122", test_a_solid_of_64_faces_keeps_no_polyhedra);
MITCAD_PORT_TEST("7122", test_rows_of_boxes_on_both_sides_of_the_limit_are_one_solid);
