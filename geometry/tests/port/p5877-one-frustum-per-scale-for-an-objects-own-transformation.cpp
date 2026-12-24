// SPDX-License-Identifier: MIT
// Port patch 5877 (mitcad#5877): a pick in an object placed by a
// transformation makes the selecting frustum of each scale once per
// traversal of the object, not once per sensitive entity.
//
// The view's pick place search spent 6 to 10 ms on each pick over a tube
// of 138 faces in a reported assembly, against 0.45 ms in a single part:
// every component of an assembly is an object with a transformation, and
// with a view cube's sensitivity of 8 in the selector every face, edge and
// vertex is tested with a scaled frustum. Only an object without a
// transformation kept its scaled frustum for its next entity; with one,
// each entity got a frustum made anew (its corners projected on the near
// and far planes again). The test rebuilds that with OCCT's selector
// alone, without a view: an object moved 30 along x whose 16 points (12 of
// the bodies' sensitivity 2, 4 of sensitivity 3) lie on the pick's line,
// and a point of sensitivity 8 away from it, the pick tolerance 4 as
// MitCad's. Expected: the moved object's entities are tested with one
// frustum per scale (2), not one each (16); and the pick finds the same
// owners at the same points as the same points placed without the
// transformation.
//
// The patch's second part (the reported tube's ends lie in bearings and
// collars of some hundred faces, 10 to 15 pixels wide in the fitted view:
// thousands of faces, edges and vertices under one pick): a polyline of 256
// segments along the pick's line is tested at its near end only, from
// either side; what overlaps the pick's tolerance and what does not, at its
// border, is what the geometry says; and owners at nearly one depth are
// ordered as by the angle between their normals.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <utility>
#include <vector>

#include <Bnd_Box.hxx>
#include <Graphic3d_Camera.hxx>
#include <Graphic3d_SequenceOfHClipPlane.hxx>
#include <NCollection_Array1.hxx>
#include <Poly_Triangle.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Select3D_SensitiveEntity.hxx>
#include <Select3D_SensitivePoint.hxx>
#include <Select3D_SensitivePoly.hxx>
#include <Select3D_SensitiveSegment.hxx>
#include <Select3D_SensitiveTriangulation.hxx>
#include <SelectBasics_PickResult.hxx>
#include <SelectBasics_SelectingVolumeManager.hxx>
#include <SelectMgr_BaseIntersector.hxx>
#include <SelectMgr_EntityOwner.hxx>
#include <SelectMgr_SelectableObject.hxx>
#include <SelectMgr_SelectingVolumeManager.hxx>
#include <SelectMgr_Selection.hxx>
#include <SelectMgr_SelectionManager.hxx>
#include <SelectMgr_SortCriterion.hxx>
#include <SelectMgr_ViewerSelector.hxx>
#include <TopLoc_Location.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr int kWindow = 200;   // the window's width and height in pixels
constexpr int kTolerance = 4;  // MitCad's pick tolerance (app/PickContext.hpp)
constexpr double kShift = 30.0; // the moved object's translation along x
constexpr int kPoints = 16;     // the points on the pick's line
constexpr int kWiderPoints = 4; // of them, those of sensitivity 3

using Volumes = std::vector<occ::handle<SelectMgr_BaseIntersector>>;

// A point that keeps the selecting volume each test of it is given (kept,
// so that no volume made for one point is freed and made again at the same
// address for the next).
class NotingPoint : public Select3D_SensitivePoint {
public:
  NotingPoint(const occ::handle<SelectMgr_EntityOwner>& owner, const gp_Pnt& point, Volumes& volumes)
      : Select3D_SensitivePoint(owner, point), m_volumes(&volumes) {}

  bool Matches(SelectBasics_SelectingVolumeManager& manager, SelectBasics_PickResult& result) override {
    if (const auto* volumes = dynamic_cast<const SelectMgr_SelectingVolumeManager*>(&manager)) {
      m_volumes->push_back(volumes->ActiveVolume());
    }
    return Select3D_SensitivePoint::Matches(manager, result);
  }

private:
  Volumes* m_volumes;
};

// Points as one selectable object: each its own owner, of the given
// sensitivities.
class Points : public SelectMgr_SelectableObject {
public:
  Points(std::vector<gp_Pnt> points, std::vector<int> sensitivities, Volumes* volumes)
      : m_points(std::move(points)), m_sensitivities(std::move(sensitivities)), m_volumes(volumes) {}

  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>&,
               const int) override {}

  void ComputeSelection(const occ::handle<SelectMgr_Selection>& selection, const int mode) override {
    if (mode != 0) {
      return;
    }
    for (std::size_t i = 0; i < m_points.size(); ++i) {
      const occ::handle<SelectMgr_EntityOwner> owner = new SelectMgr_EntityOwner(this);
      occ::handle<Select3D_SensitivePoint> point;
      if (m_volumes != nullptr) {
        point = new NotingPoint(owner, m_points[i], *m_volumes);
      } else {
        point = new Select3D_SensitivePoint(owner, m_points[i]);
      }
      point->SetSensitivityFactor(m_sensitivities[i]);
      selection->Add(point);
    }
  }

  // The selector's tree of objects takes each object's box from its
  // presentations (in world coordinates); these objects are never
  // displayed, so they give the box of their points, placed by their
  // transformation, padded by 1. Without it the box is void and the
  // selector tests none of the points.
  void BoundingBox(Bnd_Box& box) override {
    box.SetVoid();
    for (const gp_Pnt& point : m_points) {
      box.Add(point.Transformed(Transformation()));
    }
    box.Enlarge(1.0);
  }

private:
  std::vector<gp_Pnt> m_points;
  std::vector<int> m_sensitivities;
  Volumes* m_volumes;
};

// The selector's pick at a window pixel as Pick(x, y, view) makes it,
// with the camera and window size given instead of a view's.
class Selector : public SelectMgr_ViewerSelector {
public:
  void pickAt(double x, double y, const occ::handle<Graphic3d_Camera>& camera) {
    SelectMgr_SelectingVolumeManager& volumes = GetManager();
    volumes.InitPointSelectingVolume(gp_Pnt2d(x, y));
    volumes.SetPixelTolerance(PixelTolerance());
    volumes.SetCamera(camera);
    volumes.SetWindowSize(kWindow, kWindow);
    volumes.BuildSelectingVolume();
    volumes.SetViewClipping(occ::handle<Graphic3d_SequenceOfHClipPlane>(),
                            occ::handle<Graphic3d_SequenceOfHClipPlane>(), nullptr);
    TraverseSensitives(-1);
  }
};

// Looking down -z at the origin, 100 units across the window; from below,
// up along z.
occ::handle<Graphic3d_Camera> camera(bool from_below = false) {
  occ::handle<Graphic3d_Camera> camera = new Graphic3d_Camera();
  camera->SetProjectionType(Graphic3d_Camera::Projection_Orthographic);
  camera->SetEye(gp_Pnt(0.0, 0.0, from_below ? -100.0 : 100.0));
  camera->SetCenter(gp_Pnt(0.0, 0.0, 0.0));
  camera->SetUp(gp_Dir(0.0, 1.0, 0.0));
  camera->SetScale(100.0);
  camera->SetAspect(1.0);
  return camera;
}

struct Pick {
  Volumes volumes;               // the moved object's tests' volumes
  std::vector<gp_Pnt> points;    // the picked points, in the pick's order
  int picked = 0;
};

// A pick at the window's middle (on the z axis) of 16 points along z on
// its line, as one object moved by `shift` along x (the points given in
// its own coordinates), beside a point of sensitivity 8 away from it.
Pick pick_points(double shift) {
  Pick pick;
  occ::handle<Selector> selector = new Selector();
  selector->SetPixelTolerance(kTolerance);
  const occ::handle<SelectMgr_SelectionManager> manager = new SelectMgr_SelectionManager(selector);

  std::vector<gp_Pnt> points;
  std::vector<int> sensitivities;
  for (int i = 0; i < kPoints; ++i) {
    points.emplace_back(-shift, 0.0, -20.0 + 40.0 * i / (kPoints - 1));
    sensitivities.push_back(i < kPoints - kWiderPoints ? 2 : 3);
  }
  const occ::handle<Points> moved = new Points(points, sensitivities, &pick.volumes);
  if (shift != 0.0) {
    gp_Trsf placement;
    placement.SetTranslation(gp_Vec(shift, 0.0, 0.0));
    moved->SetLocalTransformation(placement);
  }
  // A view cube's corner: the selector's largest sensitivity.
  const occ::handle<Points> corner = new Points({gp_Pnt(40.0, 40.0, 0.0)}, {8}, nullptr);
  for (const occ::handle<Points>& object : {moved, corner}) {
    manager->Load(object, 0);
    manager->Activate(object, 0);
  }
  // The pixel whose middle lies on the z axis (the window's rows run
  // downward from its top row 0).
  selector->pickAt(kWindow / 2.0, kWindow / 2.0 - 1.0, camera());
  pick.picked = selector->NbPicked();
  for (int rank = 1; rank <= pick.picked; ++rank) {
    pick.points.push_back(selector->PickedPoint(rank));
  }
  return pick;
}

// The distinct volumes among those noted.
int distinct(const Volumes& volumes) {
  std::vector<const SelectMgr_BaseIntersector*> seen;
  for (const occ::handle<SelectMgr_BaseIntersector>& volume : volumes) {
    if (std::find(seen.begin(), seen.end(), volume.get()) == seen.end()) {
      seen.push_back(volume.get());
    }
  }
  return static_cast<int>(seen.size());
}

// Before the patch: 16 volumes, one made for each point.
void test_moved_objects_entities_share_a_frustum_per_scale() {
  const Pick moved = pick_points(kShift);
  std::fprintf(stderr, "moved object: %d points tested with %d volumes, %d picked\n",
               static_cast<int>(moved.volumes.size()), distinct(moved.volumes), moved.picked);
  CHECK(static_cast<int>(moved.volumes.size()) == kPoints);
  CHECK(distinct(moved.volumes) == 2);
  CHECK(moved.picked == kPoints);
}

// The frustums shared are the ones each point had: the moved object's
// points are picked as the same points placed without a transformation.
void test_moved_objects_points_picked_as_in_place() {
  const Pick moved = pick_points(kShift);
  const Pick placed = pick_points(0.0);
  std::fprintf(stderr, "picked: %d of the moved object, %d of the one in place\n", moved.picked, placed.picked);
  CHECK(moved.picked == kPoints);
  CHECK(placed.picked == kPoints);
  CHECK(moved.points.size() == placed.points.size());
  for (std::size_t i = 0; i < std::min(moved.points.size(), placed.points.size()); ++i) {
    CHECK(moved.points[i].Distance(placed.points[i]) < 1e-9);
    CHECK(std::abs(moved.points[i].X()) < 1e-9);
  }
}

// Makes one entity of the given owner.
using Maker = std::function<occ::handle<Select3D_SensitiveEntity>(const occ::handle<SelectMgr_EntityOwner>&)>;

// Entities as one selectable object, each its own owner, of the bodies'
// sensitivity 2; all within 60 of the origin.
class Entities : public SelectMgr_SelectableObject {
public:
  explicit Entities(std::vector<Maker> makers) : m_makers(std::move(makers)) {}

  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>&,
               const int) override {}

  void ComputeSelection(const occ::handle<SelectMgr_Selection>& selection, const int mode) override {
    if (mode != 0) {
      return;
    }
    for (const Maker& make : m_makers) {
      const occ::handle<Select3D_SensitiveEntity> entity = make(new SelectMgr_EntityOwner(this));
      entity->SetSensitivityFactor(2);
      selection->Add(entity);
    }
  }

  void BoundingBox(Bnd_Box& box) override {
    box.SetVoid();
    box.Add(gp_Pnt(-60.0, -60.0, -60.0).Transformed(Transformation()));
    box.Add(gp_Pnt(60.0, 60.0, 60.0).Transformed(Transformation()));
  }

private:
  std::vector<Maker> m_makers;
};

// A pick on the z axis of the entities as one object moved by kShift along
// x (their coordinates are the world's), beside a view cube's corner.
occ::handle<Selector> pick_entities(std::vector<Maker> makers, bool from_below) {
  occ::handle<Selector> selector = new Selector();
  selector->SetPixelTolerance(kTolerance);
  const occ::handle<SelectMgr_SelectionManager> manager = new SelectMgr_SelectionManager(selector);
  const occ::handle<Entities> moved = new Entities(std::move(makers));
  gp_Trsf placement;
  placement.SetTranslation(gp_Vec(kShift, 0.0, 0.0));
  moved->SetLocalTransformation(placement);
  const occ::handle<Points> corner = new Points({gp_Pnt(40.0, 40.0, 0.0)}, {8}, nullptr);
  manager->Load(moved, 0);
  manager->Activate(moved, 0);
  manager->Load(corner, 0);
  manager->Activate(corner, 0);
  selector->pickAt(kWindow / 2.0, kWindow / 2.0 - 1.0, camera(from_below));
  return selector;
}

// A polyline that counts the tests of its segments.
class CountingPoly : public Select3D_SensitivePoly {
public:
  CountingPoly(const occ::handle<SelectMgr_EntityOwner>& owner, const NCollection_Array1<gp_Pnt>& points, int& tests)
      : Select3D_SensitivePoly(owner, points, true), m_tests(&tests) {}

protected:
  bool overlapsElement(SelectBasics_PickResult& result, SelectBasics_SelectingVolumeManager& manager, int index,
                       bool inside) override {
    ++*m_tests;
    return Select3D_SensitivePoly::overlapsElement(result, manager, index, inside);
  }

private:
  int* m_tests;
};

// A zigzag of 256 segments from z -40 to 40, each crossing the pick's line
// at its middle, all within the pick's tolerance (3 units wide). Before the
// patch every segment was tested; now those of the tree's near end (its
// leaves hold 8), whichever end that is.
void test_segments_behind_the_nearest_are_skipped() {
  constexpr int kSegments = 256;
  constexpr double kStep = 80.0 / kSegments;
  for (const bool from_below : {false, true}) {
    int tests = 0;
    const occ::handle<Selector> selector = pick_entities(
        {[&tests](const occ::handle<SelectMgr_EntityOwner>& owner) -> occ::handle<Select3D_SensitiveEntity> {
          NCollection_Array1<gp_Pnt> points(0, kSegments);
          for (int i = 0; i <= kSegments; ++i) {
            points.SetValue(i, gp_Pnt((i % 2 == 0 ? 0.5 : -0.5) - kShift, 0.0, -40.0 + kStep * i));
          }
          return new CountingPoly(owner, points, tests);
        }},
        from_below);
    std::fprintf(stderr, "zigzag from %s: %d of %d segments tested, %d picked\n", from_below ? "below" : "above",
                 tests, kSegments, selector->NbPicked());
    CHECK(tests > 0);
    CHECK(tests <= 32);
    CHECK(selector->NbPicked() == 1);
    if (selector->NbPicked() == 1) {
      const double z = (from_below ? -1.0 : 1.0) * (40.0 - kStep / 2.0);
      CHECK(selector->PickedPoint(1).Distance(gp_Pnt(0.0, 0.0, z)) < 1e-6);
    }
  }
}

// 300 triangles across the pick's line as one face's mesh: the nearest is
// picked from either side.
void test_nearest_triangle_picked_from_both_sides() {
  constexpr int kTriangles = 300;
  for (const bool from_below : {false, true}) {
    const occ::handle<Selector> selector = pick_entities(
        {[](const occ::handle<SelectMgr_EntityOwner>& owner) -> occ::handle<Select3D_SensitiveEntity> {
          const occ::handle<Poly_Triangulation> mesh = new Poly_Triangulation(3 * kTriangles, kTriangles, false);
          for (int i = 0; i < kTriangles; ++i) {
            const double z = -40.0 + 80.0 * i / (kTriangles - 1);
            mesh->SetNode(3 * i + 1, gp_Pnt(-0.4 - kShift, -0.3, z));
            mesh->SetNode(3 * i + 2, gp_Pnt(0.4 - kShift, -0.3, z));
            mesh->SetNode(3 * i + 3, gp_Pnt(-kShift, 0.5, z));
            mesh->SetTriangle(i + 1, Poly_Triangle(3 * i + 1, 3 * i + 2, 3 * i + 3));
          }
          return new Select3D_SensitiveTriangulation(owner, mesh, TopLoc_Location(), true);
        }},
        from_below);
    CHECK(selector->NbPicked() == 1);
    if (selector->NbPicked() == 1) {
      CHECK(selector->PickedPoint(1).Distance(gp_Pnt(0.0, 0.0, from_below ? -40.0 : 40.0)) < 1e-6);
    }
  }
}

// Which segments and triangles overlap the tolerance (|x| and |y| up to
// 1.5): each 0.2 wide, in steps of 0.25 across its border, those partly in
// it too; and a triangle around it all, with no corner in it.
void test_overlaps_at_the_tolerances_border() {
  std::vector<Maker> makers;
  int expected = 0;
  for (int i = 0; i <= 24; ++i) {
    const double left = -3.1 + 0.25 * i;
    const double right = left + 0.2;
    const double z = i;
    makers.push_back([=](const occ::handle<SelectMgr_EntityOwner>& owner) -> occ::handle<Select3D_SensitiveEntity> {
      return new Select3D_SensitiveSegment(owner, gp_Pnt(left - kShift, 0.0, z), gp_Pnt(right - kShift, 0.0, z));
    });
    makers.push_back([=](const occ::handle<SelectMgr_EntityOwner>& owner) -> occ::handle<Select3D_SensitiveEntity> {
      const occ::handle<Poly_Triangulation> mesh = new Poly_Triangulation(3, 1, false);
      mesh->SetNode(1, gp_Pnt(left - kShift, -0.1, z + 0.5));
      mesh->SetNode(2, gp_Pnt(right - kShift, -0.1, z + 0.5));
      mesh->SetNode(3, gp_Pnt(left - kShift, 0.1, z + 0.5));
      mesh->SetTriangle(1, Poly_Triangle(1, 2, 3));
      return new Select3D_SensitiveTriangulation(owner, mesh, TopLoc_Location(), true);
    });
    expected += left < 1.5 && right > -1.5 ? 2 : 0;
  }
  makers.push_back([](const occ::handle<SelectMgr_EntityOwner>& owner) -> occ::handle<Select3D_SensitiveEntity> {
    const occ::handle<Poly_Triangulation> mesh = new Poly_Triangulation(3, 1, false);
    mesh->SetNode(1, gp_Pnt(-50.0 - kShift, -40.0, -5.0));
    mesh->SetNode(2, gp_Pnt(50.0 - kShift, -40.0, -5.0));
    mesh->SetNode(3, gp_Pnt(-kShift, 50.0, -5.0));
    mesh->SetTriangle(1, Poly_Triangle(1, 2, 3));
    return new Select3D_SensitiveTriangulation(owner, mesh, TopLoc_Location(), true);
  });
  ++expected;
  const occ::handle<Selector> selector = pick_entities(std::move(makers), false);
  std::fprintf(stderr, "at the tolerance's border: %d picked, %d expected\n", selector->NbPicked(), expected);
  CHECK(expected == 27);
  CHECK(selector->NbPicked() == expected);
}

// OCCT 8.0.1's comparison of two owners within their tolerances, with the
// angle between their normals computed each time.
bool closer_by_the_angle(const SelectMgr_SortCriterion& a, const SelectMgr_SortCriterion& b) {
  const double cosine = std::abs(std::cos(
      gp_Dir(a.Normal.x(), a.Normal.y(), a.Normal.z()).Angle(gp_Dir(b.Normal.x(), b.Normal.y(), b.Normal.z()))));
  const double depth = a.Depth - a.Tolerance;
  const double other = b.Depth - b.Tolerance;
  if (std::abs(depth - other) > Precision::Confusion() &&
      ((cosine > 0.5 && std::abs(a.Tolerance - b.Tolerance) < Precision::Confusion()) ||
       std::abs(cosine - 1.0) < Precision::Confusion())) {
    return depth < other;
  }
  return a.SelectionPriority > b.SelectionPriority ||
         (a.SelectionPriority == b.SelectionPriority && a.MinDist < b.MinDist);
}

void test_owners_at_one_depth_ordered_as_by_the_angle() {
  int differ = 0;
  for (int degrees = 0; degrees <= 180; ++degrees) {
    const double angle = degrees * std::acos(-1.0) / 180.0;
    for (const double tolerance : {0.5, 0.2}) {
      for (const int priority : {4, 5}) {
        SelectMgr_SortCriterion a;
        a.Depth = 1.0;
        a.Tolerance = 0.5;
        a.SelectionPriority = 4;
        a.MinDist = 2.0;
        a.Normal = NCollection_Vec3<float>(0.0f, 0.0f, 1.0f);
        SelectMgr_SortCriterion b;
        b.Depth = 1.1;
        b.Tolerance = tolerance;
        b.SelectionPriority = priority;
        b.MinDist = 1.0;
        b.Normal = NCollection_Vec3<float>(static_cast<float>(std::sin(angle)), 0.0f,
                                           static_cast<float>(std::cos(angle)));
        differ += a.IsCloserDepth(b) != closer_by_the_angle(a, b) ? 1 : 0;
        differ += b.IsCloserDepth(a) != closer_by_the_angle(b, a) ? 1 : 0;
      }
    }
  }
  CHECK(differ == 0);
}

} // namespace

MITCAD_PORT_TEST("5877", test_moved_objects_entities_share_a_frustum_per_scale);
MITCAD_PORT_TEST("5877", test_moved_objects_points_picked_as_in_place);
MITCAD_PORT_TEST("5877", test_segments_behind_the_nearest_are_skipped);
MITCAD_PORT_TEST("5877", test_nearest_triangle_picked_from_both_sides);
MITCAD_PORT_TEST("5877", test_overlaps_at_the_tolerances_border);
MITCAD_PORT_TEST("5877", test_owners_at_one_depth_ordered_as_by_the_angle);
