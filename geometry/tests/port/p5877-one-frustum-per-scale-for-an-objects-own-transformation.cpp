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

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <Bnd_Box.hxx>
#include <Graphic3d_Camera.hxx>
#include <Graphic3d_SequenceOfHClipPlane.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Select3D_SensitivePoint.hxx>
#include <SelectBasics_PickResult.hxx>
#include <SelectBasics_SelectingVolumeManager.hxx>
#include <SelectMgr_BaseIntersector.hxx>
#include <SelectMgr_EntityOwner.hxx>
#include <SelectMgr_SelectableObject.hxx>
#include <SelectMgr_SelectingVolumeManager.hxx>
#include <SelectMgr_Selection.hxx>
#include <SelectMgr_SelectionManager.hxx>
#include <SelectMgr_ViewerSelector.hxx>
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

// Looking down -z at the origin, 100 units across the window.
occ::handle<Graphic3d_Camera> camera() {
  occ::handle<Graphic3d_Camera> camera = new Graphic3d_Camera();
  camera->SetProjectionType(Graphic3d_Camera::Projection_Orthographic);
  camera->SetEye(gp_Pnt(0.0, 0.0, 100.0));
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

} // namespace

MITCAD_PORT_TEST("5877", test_moved_objects_entities_share_a_frustum_per_scale);
MITCAD_PORT_TEST("5877", test_moved_objects_points_picked_as_in_place);
