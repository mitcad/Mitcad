// SPDX-License-Identifier: MIT
#pragma once

// Live MCP's camera stream (mitcad#3224, GitHub mitcad/Mitcad#934):
// ui_camera's `motion: "move"` poses wait here for the view's next frame.
// A pose submitted while another one waits replaces it (it is coalesced and
// never applied), so that the frame applies the latest one, and only one
// per frame: a client that sends poses faster than the view draws never
// builds a backlog of camera updates. The numbers say what happened to
// each pose: its own (`submit`), the last one a frame applied (`applied`)
// and how many were replaced (`coalesced`). Pure, without Qt or OCCT, so
// that a unit test feeds it poses faster than frames (app/tests/
// latest_pose.cpp); OcctViewer keeps one per view (view/CameraMotionView.cpp).

#include <cstdint>
#include <optional>
#include <utility>

namespace mitcad {

template <typename Pose>
class LatestPose {
public:
  // A pose for the next frame: it replaces one still waiting. Its number,
  // counted from 1 in this stream.
  std::uint64_t submit(Pose pose) {
    if (m_waiting) {
      ++m_coalesced;
    }
    m_waiting = std::move(pose);
    m_waitingNumber = ++m_submitted;
    return m_waitingNumber;
  }

  // The frame's pose: the latest submitted since the last frame, once; none
  // when nothing waits (the frame draws the camera as it is).
  std::optional<Pose> take() {
    if (!m_waiting) {
      return std::nullopt;
    }
    std::optional<Pose> pose = std::move(m_waiting);
    m_waiting.reset();
    m_applied = m_waitingNumber;
    ++m_appliedCount;
    return pose;
  }

  // The pose waiting for a frame, if any (a partial pose builds on it).
  const std::optional<Pose>& waiting() const { return m_waiting; }

  // Poses submitted in this stream, the number of the last one applied (0
  // before the first), how many were applied and how many were replaced
  // before a frame took them.
  std::uint64_t submitted() const { return m_submitted; }
  std::uint64_t applied() const { return m_applied; }
  std::uint64_t appliedCount() const { return m_appliedCount; }
  std::uint64_t coalesced() const { return m_coalesced; }

  // A new stream: nothing waits, every count from 0.
  void reset() { *this = LatestPose(); }

private:
  std::optional<Pose> m_waiting;
  std::uint64_t m_waitingNumber = 0;
  std::uint64_t m_submitted = 0;
  std::uint64_t m_applied = 0;
  std::uint64_t m_appliedCount = 0;
  std::uint64_t m_coalesced = 0;
};

} // namespace mitcad
