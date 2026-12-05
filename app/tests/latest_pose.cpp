// SPDX-License-Identifier: MIT
// Live MCP's camera stream coalescing (mitcad#3224, view/LatestPose.hpp),
// deterministic, with no clock: poses fed faster than frames are drawn
// (a thousand between two frames, then bursts of uneven sizes) are applied
// at most one per frame, the last one submitted before the frame wins, a
// frame with nothing waiting applies nothing, and the counts say which pose
// was applied and how many were replaced.
#include "UnitTests.hpp"

#include <cstdint>
#include <cstdio>
#include <optional>

#include "view/LatestPose.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "latest_pose.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::LatestPose;

// A pose as a test sees it: which submission it was.
struct Pose {
  int index = 0;
};

void burstTests() {
  LatestPose<Pose> poses;
  CHECK(!poses.take()); // a frame before any pose applies nothing
  CHECK(poses.applied() == 0 && poses.appliedCount() == 0);
  // A thousand poses before the next frame: one is applied, the last.
  for (int i = 1; i <= 1000; ++i) {
    CHECK(poses.submit(Pose{i}) == static_cast<std::uint64_t>(i));
  }
  CHECK(poses.waiting() && poses.waiting()->index == 1000);
  const std::optional<Pose> first = poses.take();
  CHECK(first && first->index == 1000);
  CHECK(poses.applied() == 1000 && poses.appliedCount() == 1 && poses.coalesced() == 999);
  // The next frames have nothing waiting: the camera stays.
  CHECK(!poses.take());
  CHECK(!poses.take());
  CHECK(poses.appliedCount() == 1);
}

void framesTests() {
  // Poses arrive in bursts of 1, 7, 3, 0, 12 between frames: each frame
  // applies at most one, always the burst's last.
  LatestPose<Pose> poses;
  const int bursts[] = {1, 7, 3, 0, 12};
  int sent = 0;
  int frames = 0;
  std::uint64_t applied = 0;
  for (const int burst : bursts) {
    for (int i = 0; i < burst; ++i) {
      poses.submit(Pose{++sent});
    }
    ++frames;
    const std::optional<Pose> pose = poses.take();
    CHECK(pose.has_value() == (burst > 0));
    if (pose) {
      ++applied;
      CHECK(pose->index == sent); // the last one wins
      CHECK(poses.applied() == static_cast<std::uint64_t>(sent));
    }
    CHECK(poses.appliedCount() <= static_cast<std::uint64_t>(frames)); // at most one per frame
  }
  CHECK(poses.submitted() == 23 && poses.appliedCount() == applied && applied == 4);
  CHECK(poses.coalesced() == 23 - 4);
  // A new stream counts from the start again.
  poses.reset();
  CHECK(!poses.waiting() && poses.submitted() == 0 && poses.applied() == 0 && poses.coalesced() == 0);
  CHECK(poses.submit(Pose{1}) == 1);
}

} // namespace

int latestPoseTests() {
  failures = 0;
  burstTests();
  framesTests();
  return failures;
}
MITCAD_UNIT_TEST(latestPoseTests);
