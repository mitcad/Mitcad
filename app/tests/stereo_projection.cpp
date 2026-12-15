// SPDX-License-Identifier: MIT
// Anaglyph 3D's switch with the height kept (mitcad#4773,
// view/StereoProjection.hpp): an orthographic camera zoomed in or out (its
// scale apart from its eye) becomes a stereo one showing the same height at
// the target, also after Anaglyph 3D's field of view; a stereo camera
// zoomed meanwhile (its eye moved) becomes an orthographic or perspective
// one showing what it showed. A bare projection switch, as before, showed
// the height of the old eye distance on and the old scale off. In views
// wider and taller than wide.
#include "UnitTests.hpp"
#include <algorithm>
#include <cmath>
#include <cstdio>

#include <Graphic3d_Camera.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "view/CameraHeight.hpp"
#include "view/StereoProjection.hpp"

namespace {
int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "stereo_projection.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

// OCCT's field of view tangent uses a rounded degree; a height kept through
// a switch agrees to far better than this.
bool nearly(double a, double b) { return std::abs(a - b) <= 1e-7 * std::max(std::abs(a), std::abs(b)); }

// A camera as the 3D view has one: `aspect` wide for its height, looking
// along +Y at the origin with +Z up, the eye 400 mm away.
occ::handle<Graphic3d_Camera> viewCamera(double aspect, Graphic3d_Camera::Projection projection) {
  occ::handle<Graphic3d_Camera> camera = new Graphic3d_Camera();
  camera->SetProjectionType(projection);
  camera->SetAspect(aspect);
  camera->SetEyeAndCenter(gp_Pnt(0.0, -400.0, 0.0), gp_Pnt(0.0, 0.0, 0.0));
  camera->SetUp(gp_Dir(0.0, 0.0, 1.0));
  camera->OrthogonalizeUp();
  return camera;
}

bool sameAim(const Graphic3d_Camera& a, const Graphic3d_Camera& b) {
  return a.Direction().IsEqual(b.Direction(), 1e-12) && a.Center().Distance(b.Center()) <= 1e-9 * b.Distance();
}

// On: an orthographic camera zoomed (its scale only) becomes a stereo one
// with the same height, before and after Anaglyph 3D's field of view.
void onTests() {
  for (const double aspect : {1.6, 0.6}) {
    for (const double scale : {30.0, 900.0}) {
      occ::handle<Graphic3d_Camera> camera = viewCamera(aspect, Graphic3d_Camera::Projection_Orthographic);
      camera->SetScale(scale); // the eye stays 400 mm away
      const double height = camera->ViewDimensions().Y();
      occ::handle<Graphic3d_Camera> before = new Graphic3d_Camera();
      before->Copy(camera);
      mitcad::setStereoKeepingHeight(*camera);
      CHECK(camera->IsStereo());
      CHECK(nearly(camera->ViewDimensions().Y(), height));
      CHECK(sameAim(*camera, *before));
      mitcad::setFieldOfViewKeepingHeight(*camera, mitcad::fieldOfViewForFocalLength(50.0));
      CHECK(camera->IsStereo());
      CHECK(nearly(camera->ViewDimensions().Y(), height));
      CHECK(sameAim(*camera, *before));
      // A bare switch, as before: the height the eye's 400 mm give.
      occ::handle<Graphic3d_Camera> bare = new Graphic3d_Camera();
      bare->Copy(before);
      bare->SetProjectionType(Graphic3d_Camera::Projection_Stereo);
      CHECK(!nearly(bare->ViewDimensions().Y(), height));
    }
  }
  // A perspective camera: the height as before (its eye already shows it).
  occ::handle<Graphic3d_Camera> perspective = viewCamera(1.6, Graphic3d_Camera::Projection_Perspective);
  perspective->SetScale(120.0);
  const double distance = perspective->Distance();
  const double height = perspective->ViewDimensions().Y();
  mitcad::setStereoKeepingHeight(*perspective);
  CHECK(perspective->IsStereo());
  CHECK(perspective->Distance() == distance);
  CHECK(nearly(perspective->ViewDimensions().Y(), height));
  // Already a stereo one: left as it is.
  mitcad::setStereoKeepingHeight(*perspective);
  CHECK(perspective->IsStereo() && perspective->Distance() == distance);
}

// Off: a stereo camera zoomed meanwhile (its eye moved, OCCT's orthographic
// scale left behind) becomes a mono one showing what it showed, with the
// perspective field of view.
//
// The view's stereo camera from an orthographic one, then zoomed in the
// stereo view (its eye moved): OCCT's orthographic scale stays the one
// before the stereo zoom. Made step by step, never copied: Graphic3d_Camera::Copy sets
// the copy's scale from the camera's (CopyMappingData), which for a stereo
// camera is its height now, and so hides the scale left behind.
occ::handle<Graphic3d_Camera> zoomedStereo(double aspect) {
  occ::handle<Graphic3d_Camera> camera = viewCamera(aspect, Graphic3d_Camera::Projection_Orthographic);
  camera->SetScale(200.0);
  mitcad::setStereoKeepingHeight(*camera);
  mitcad::setFieldOfViewKeepingHeight(*camera, mitcad::fieldOfViewForFocalLength(50.0));
  camera->SetDistance(0.25 * camera->Distance()); // a zoom in the stereo view
  return camera;
}

void offTests() {
  const double perspectiveFieldOfView = mitcad::fieldOfViewForFocalLength(35.0);
  for (const bool orthographic : {true, false}) {
    for (const double aspect : {1.6, 0.6}) {
      occ::handle<Graphic3d_Camera> camera = zoomedStereo(aspect);
      const double height = camera->ViewDimensions().Y();
      occ::handle<Graphic3d_Camera> before = new Graphic3d_Camera();
      before->Copy(camera);
      mitcad::setMonoKeepingHeight(*camera, orthographic, perspectiveFieldOfView);
      CHECK(!camera->IsStereo());
      CHECK(camera->IsOrthographic() == orthographic);
      CHECK(camera->FOVy() == perspectiveFieldOfView);
      CHECK(nearly(camera->ViewDimensions().Y(), height));
      CHECK(sameAim(*camera, *before));
      if (orthographic) {
        // The perspective that comes back shows the height too.
        mitcad::setProjectionKeepingHeight(*camera, false);
        CHECK(nearly(camera->ViewDimensions().Y(), height));
        // A bare switch, as before: the scale the orthographic camera had.
        occ::handle<Graphic3d_Camera> bare = zoomedStereo(aspect);
        CHECK(nearly(bare->ViewDimensions().Y(), height));
        bare->SetProjectionType(Graphic3d_Camera::Projection_Orthographic);
        CHECK(!nearly(bare->ViewDimensions().Y(), height));
      }
    }
  }
  // A mono camera: left as it is.
  occ::handle<Graphic3d_Camera> mono = viewCamera(1.6, Graphic3d_Camera::Projection_Orthographic);
  mono->SetScale(50.0);
  const double fieldOfView = mono->FOVy();
  mitcad::setMonoKeepingHeight(*mono, false, perspectiveFieldOfView);
  CHECK(mono->IsOrthographic() && mono->Scale() == 50.0 && mono->FOVy() == fieldOfView);
}

// On and off again from an orthographic camera: the same height throughout.
void roundTripTests() {
  for (const double aspect : {1.6, 0.6}) {
    occ::handle<Graphic3d_Camera> camera = viewCamera(aspect, Graphic3d_Camera::Projection_Orthographic);
    camera->SetScale(45.0);
    const double height = camera->ViewDimensions().Y();
    mitcad::setStereoKeepingHeight(*camera);
    mitcad::setFieldOfViewKeepingHeight(*camera, mitcad::fieldOfViewForFocalLength(50.0));
    mitcad::setMonoKeepingHeight(*camera, true, mitcad::fieldOfViewForFocalLength(35.0));
    CHECK(camera->IsOrthographic());
    CHECK(nearly(camera->ViewDimensions().Y(), height));
  }
}

} // namespace

int stereoProjectionTests() {
  onTests();
  offTests();
  roundTripTests();
  return failures;
}
MITCAD_UNIT_TEST(stereoProjectionTests);
