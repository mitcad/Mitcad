// SPDX-License-Identifier: MIT
// Perspective with Orthographic Faces during a 3D mouse motion
// (mitcad#4106, view/FaceProjection.hpp spaceMouseMotionTurns): a motion
// that does not turn the camera (a pan and a push with Lock Rotation, whose
// turn the controller holds at zero) keeps a face view orthographic in
// every frame, in each Navigation mode and with Lock horizon; a turn goes
// perspective at its first turning frame, keeping the height at the
// target, also when the motion began as a pan, and stays perspective until
// the motion rests; Fly then turns about the eye as in Perspective. A 2D
// sketch edit stays orthographic. OCCT's camera is moved by the motion's
// rates (view/SpaceMouseCamera.hpp) as OcctViewer::stepSpaceMouse moves it.
#include "UnitTests.hpp"
#include <algorithm>
#include <cmath>
#include <cstdio>

#include <Graphic3d_Camera.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "view/FaceProjection.hpp"
#include "view/SpaceMouseCamera.hpp"

namespace {
int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "face_projection_space_mouse.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

constexpr double kFrame = 1.0 / 60.0;

bool nearly(double a, double b, double relative = 1e-9) {
  return std::abs(a - b) <= relative * std::max(std::abs(a), std::abs(b));
}

// The Front view as the 3D view has it under the hybrid mode: looking
// along +Y at a target off the origin, Z up, orthographic.
occ::handle<Graphic3d_Camera> frontCamera(double aspect) {
  occ::handle<Graphic3d_Camera> camera = new Graphic3d_Camera();
  camera->SetProjectionType(Graphic3d_Camera::Projection_Perspective);
  camera->SetAspect(aspect);
  const gp_Pnt target(12.0, -7.0, 30.0);
  camera->SetEyeAndCenter(target.Translated(gp_Vec(0.0, -400.0, 0.0)), target);
  camera->SetUp(gp_Dir(0.0, 0.0, 1.0));
  camera->OrthogonalizeUp();
  camera->SetScale(150.0);
  mitcad::followFaceProjection(*camera);
  return camera;
}

// One 3D mouse motion as OcctViewer runs it (view/SpaceMouseView.cpp):
// before each step the rule with the step's turn (followSpaceMouseTurn),
// the step, the rule after it, and the drawn frame's own followFaces.
struct Motion {
  bool turns = false;

  // OcctViewer::followSpaceMouseTurn; true when it switched.
  bool follow(Graphic3d_Camera& camera, bool turning) {
    if (turns) {
      return false;
    }
    turns = mitcad::spaceMouseMotionTurns(false, turning, camera.Direction());
    return turns && mitcad::followFaceProjection(camera, false, true);
  }

  void step(Graphic3d_Camera& camera, const mitcad::SpaceMouseRates& rates, const mitcad::SpaceMouseStyle& style) {
    mitcad::moveSpaceMouseCamera(camera, camera.Center(), rates, kFrame, style);
    follow(camera, false);
    mitcad::followFaceProjection(camera, false, turns); // the frame's
  }

  void frame(Graphic3d_Camera& camera, const mitcad::SpaceMouseRates& rates, const mitcad::SpaceMouseStyle& style) {
    follow(camera, rates.turning());
    step(camera, rates, style);
  }

  // endSpaceMouse: the face rule at rest.
  bool rest(Graphic3d_Camera& camera) {
    turns = false;
    return mitcad::followFaceProjection(camera);
  }
};

mitcad::SpaceMouseStyle styled(mitcad::SpaceMouseMode mode, bool lockHorizon) {
  mitcad::SpaceMouseStyle style;
  style.mode = mode;
  style.lockHorizon = lockHorizon;
  return style;
}

const mitcad::SpaceMouseMode kModes[] = {mitcad::SpaceMouseMode::Object, mitcad::SpaceMouseMode::Camera,
                                         mitcad::SpaceMouseMode::Fly};

// The rule alone.
void ruleTests() {
  const gp_Dir front(0.0, 1.0, 0.0);
  const gp_Dir corner(1.0, 1.0, -1.0);
  // Neither turning nor off a face: the face rule holds.
  CHECK(!mitcad::spaceMouseMotionTurns(false, false, front));
  CHECK(mitcad::spaceMouseMotionTurns(false, true, front));
  CHECK(mitcad::spaceMouseMotionTurns(false, false, corner));
  // Once turned, until the motion rests.
  CHECK(mitcad::spaceMouseMotionTurns(true, false, front));
  // The projection: a 2D sketch edit always orthographic, a turning motion
  // perspective, else the face rule.
  CHECK(mitcad::faceProjectionOrthographic(front, false, false));
  CHECK(!mitcad::faceProjectionOrthographic(corner, false, false));
  CHECK(!mitcad::faceProjectionOrthographic(front, false, true));
  CHECK(!mitcad::faceProjectionOrthographic(corner, false, true));
  CHECK(mitcad::faceProjectionOrthographic(front, true, true));
  CHECK(mitcad::faceProjectionOrthographic(corner, true, false));
}

// The reported case: Front view, Lock Rotation on, panned and pushed in
// every mode, with and without Lock horizon: orthographic in each frame,
// the direction kept, the pan's height kept, and nothing to switch at rest.
void lockedRotationTests() {
  for (const double aspect : {1.6, 0.6}) {
    for (const mitcad::SpaceMouseMode mode : kModes) {
      for (const bool lockHorizon : {false, true}) {
        const mitcad::SpaceMouseStyle style = styled(mode, lockHorizon);
        occ::handle<Graphic3d_Camera> camera = frontCamera(aspect);
        CHECK(camera->IsOrthographic());
        const double height = camera->ViewDimensions().Y();
        Motion motion;
        mitcad::SpaceMouseRates pan; // as the controller gives it with Lock Rotation
        pan.panX = 0.7;
        pan.panY = -0.4;
        CHECK(!pan.turning());
        bool orthographic = true;
        for (int frame = 0; frame < 60; ++frame) {
          motion.frame(*camera, pan, style);
          orthographic = orthographic && camera->IsOrthographic();
        }
        CHECK(orthographic && !motion.turns);
        CHECK(camera->Direction().IsEqual(gp_Dir(0.0, 1.0, 0.0), 1e-9));
        CHECK(nearly(camera->ViewDimensions().Y(), height));
        // Pushed toward the model with a pan: it zooms as in orthographic.
        mitcad::SpaceMouseRates push;
        push.zoom = 0.8;
        push.panY = 0.2;
        for (int frame = 0; frame < 60; ++frame) {
          motion.frame(*camera, push, style);
          orthographic = orthographic && camera->IsOrthographic();
        }
        CHECK(orthographic && !motion.turns);
        CHECK(camera->Direction().IsEqual(gp_Dir(0.0, 1.0, 0.0), 1e-9));
        // Camera and Fly zoom the other way (they move with the cap).
        CHECK(std::abs(camera->ViewDimensions().Y() - height) > 0.1 * height);
        // At rest: already orthographic, nothing switches.
        CHECK(!motion.rest(*camera));
        CHECK(camera->IsOrthographic());
      }
    }
  }
}

// A turn from a face view goes perspective before its first step, keeping
// the height at the target, and stays perspective through the motion, a
// later frame without a turn too; at rest the face rule comes back.
void turnTests() {
  for (const mitcad::SpaceMouseMode mode : kModes) {
    const mitcad::SpaceMouseStyle style = styled(mode, false);
    occ::handle<Graphic3d_Camera> camera = frontCamera(1.6);
    const double height = camera->ViewDimensions().Y();
    const gp_Pnt eye = camera->Eye();
    Motion motion;
    mitcad::SpaceMouseRates turn;
    turn.yaw = 0.8;
    turn.pitch = 0.3;
    CHECK(motion.follow(*camera, turn.turning()));
    CHECK(!camera->IsOrthographic());
    CHECK(nearly(camera->ViewDimensions().Y(), height));
    motion.step(*camera, turn, style);
    CHECK(!camera->IsOrthographic());
    CHECK(!mitcad::looksAlongFace(camera->Direction()));
    if (mode == mitcad::SpaceMouseMode::Fly) {
      // Fly turns about the eye in perspective, as in Perspective.
      CHECK(camera->Eye().Distance(eye) < 1e-6 * camera->Distance());
    }
    for (int frame = 0; frame < 30; ++frame) {
      motion.frame(*camera, turn, style);
    }
    mitcad::SpaceMouseRates pan;
    pan.panX = 0.5;
    motion.frame(*camera, pan, style);
    CHECK(motion.turns && !camera->IsOrthographic());
    // At rest away from the faces: perspective.
    CHECK(!motion.rest(*camera));
    CHECK(!camera->IsOrthographic());
  }
}

// A motion that begins as a pan and then turns: orthographic while it
// pans, perspective from its first turning frame, the height at the target
// kept at the switch.
void panThenTurnTests() {
  for (const double aspect : {1.6, 0.6}) {
    for (const mitcad::SpaceMouseMode mode : kModes) {
      const mitcad::SpaceMouseStyle style = styled(mode, true);
      occ::handle<Graphic3d_Camera> camera = frontCamera(aspect);
      Motion motion;
      mitcad::SpaceMouseRates pan;
      pan.panX = -0.6;
      pan.zoom = 0.3;
      for (int frame = 0; frame < 20; ++frame) {
        motion.frame(*camera, pan, style);
        CHECK(camera->IsOrthographic());
      }
      const double height = camera->ViewDimensions().Y();
      const gp_Pnt target = camera->Center();
      mitcad::SpaceMouseRates turn = pan;
      turn.yaw = -0.5;
      CHECK(motion.follow(*camera, turn.turning()));
      CHECK(!camera->IsOrthographic());
      CHECK(nearly(camera->ViewDimensions().Y(), height));
      CHECK(camera->Center().Distance(target) <= 1e-9 * camera->Distance());
      motion.step(*camera, turn, style);
      CHECK(!camera->IsOrthographic());
      for (int frame = 0; frame < 10; ++frame) {
        motion.frame(*camera, turn, style);
        CHECK(!camera->IsOrthographic());
      }
    }
  }
}

// A 2D sketch edit: orthographic whatever the motion does.
void sketchTests() {
  occ::handle<Graphic3d_Camera> camera = frontCamera(1.6);
  const double height = camera->ViewDimensions().Y();
  CHECK(!mitcad::followFaceProjection(*camera, true, true));
  CHECK(camera->IsOrthographic());
  camera->SetDirectionFromEye(gp_Dir(1.0, 1.0, -1.0));
  CHECK(!mitcad::followFaceProjection(*camera, true, true));
  CHECK(camera->IsOrthographic());
  CHECK(nearly(camera->ViewDimensions().Y(), height));
}

} // namespace

int faceProjectionSpaceMouseTests() {
  ruleTests();
  lockedRotationTests();
  turnTests();
  panThenTurnTests();
  sketchTests();
  return failures;
}
MITCAD_UNIT_TEST(faceProjectionSpaceMouseTests);
