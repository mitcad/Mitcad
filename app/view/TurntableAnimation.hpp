// SPDX-License-Identifier: MIT
#pragma once

// Export Turntable's content animation (mitcad#3840, GitHub mitcad/Mitcad#1265;
// app/COMMANDS.md "Export Turntable: an exploded view or a motion study"):
// beside the camera's turn, or instead of it, the frames play an exploded
// view (its seconds) or a motion study (its steps). This file is what the
// export works out without the view: the kinds, a frame's time in the
// played span, the frame counts a span suggests, and the framing that
// follows the parts (below). The window gives the views and
// studies and poses the bodies through TurntableContentHost. The unit tests
// are in tests/turntable_animation.cpp.
//
// Follow the parts (mitcad#4581, GitHub mitcad/Mitcad#1591) fits the posed
// bodies at several places of the frames (turntableFitPlaces: the span's
// ends and an exploded view's step ends inside it, or every
// kTurntableFitEvery frames of a study), goes linearly from each fit to the
// next (turntableFramingAt), and widens a frame whose posed bodies that
// framing does not hold (turntableHeightNeeded), smoothly over the frames
// around it (turntableWidened).

#include <functional>
#include <optional>
#include <vector>

#include <QString>

#include <Bnd_Box.hxx>
#include <Graphic3d_Camera.hxx>
#include <gp_Pnt.hxx>

namespace mitcad {

// What the frames animate: the camera's turn alone (as before), an
// exploded view or a motion study (each with the turn on or off).
enum class TurntableAnimate { Camera, Explode, Study };

// The kind's key in the settings and the log (camera, explode, study), and
// back (nullopt for an unknown key).
QString turntableAnimateKey(TurntableAnimate animate);
std::optional<TurntableAnimate> turntableAnimateOf(const QString& key);

// The time of frame `index` (from 0) of `frames` in the played span: the
// frames evenly from `from` to `to`, both ends included (the first frame
// at `from`, the last at `to`); `from` for a single frame. Seconds of an
// exploded view, steps of a motion study.
double turntableContentTime(double from, double to, int index, int frames);

// The frames an exploded view's span of `seconds` takes at `fps`: its
// duration times the rate, rounded, at least 2 (the assembled and the
// exploded design) and at most kTurntableMaxFrames.
int turntableSpanFrames(double seconds, double fps);

// The frames a motion study's span from step `from` to step `to` takes by
// default: one a step, both ends included (as the animated USDZ export
// samples a study), at least 2 and at most kTurntableMaxFrames.
int turntableStudyFrames(double from, double to);

// Where a frame looks and how much it shows: the camera's target and the
// model height the frame shows there, in mm.
struct TurntableFraming {
  gp_Pnt target;
  double height = 0.0;
};

// The share of a fit's height left free around the parts, on each side.
constexpr double kTurntableFitMargin = 0.05;

// The framing that fits `box` seen along `camera`'s direction with its up
// in a frame of `aspect` (width over height): the target the box's middle,
// the height that holds the box's outline seen so, with the margin.
// `anyDirection`: a height that holds the box seen from any side (its
// diagonal), for frames that also turn the camera. Nullopt for a void box.
std::optional<TurntableFraming> turntableFit(const occ::handle<Graphic3d_Camera>& camera, const Bnd_Box& box,
                                             double aspect, bool anyDirection);

// A study is fitted every this many frames (its first and last frame too).
constexpr int kTurntableFitEvery = 10;

// A place Follow the parts fits the posed bodies at: `position` the frame
// index (from 0; between two frames at an exploded view's step end),
// `time` the played time there (seconds or a step).
struct TurntableFitPlace {
  double position = 0.0;
  double time = 0.0;
};

// Where Follow the parts fits the bodies in `frames` frames played from
// `from` to `to` (either way): the first and the last frame, and between
// them an exploded view's `marks` inside the span (the times its steps end,
// where its motion changes) or a study's every kTurntableFitEvery-th frame.
// In the frames' order, no two at one place; one place for a single frame.
std::vector<TurntableFitPlace> turntableFitPlaces(TurntableAnimate animate, double from, double to, int frames,
                                                  const std::vector<double>& marks);

// A fit made at a place of the frames.
struct TurntableFitSample {
  double position = 0.0;
  TurntableFraming fit;
};

// The framing at `position` (a frame index) from `fits` in the frames'
// order: between two neighbouring fits their target and height linearly
// by the place, the first fit's before it and the last's after it (never
// each frame's own fit, so that the camera does not jump). An empty
// framing (height 0) without fits.
TurntableFraming turntableFramingAt(const std::vector<TurntableFitSample>& fits, double position);

// The least height a frame of `camera` (its direction, up and projection),
// centred on `target` in `aspect`, must show at the target so that every
// corner of `box` is inside it with turntableFit's margin. A perspective
// frame takes the corners' depth into account: one nearer the eye than the
// target needs more. 0 for a void box.
double turntableHeightNeeded(const occ::handle<Graphic3d_Camera>& camera, const Bnd_Box& box, const gp_Pnt& target,
                             double aspect);

// A widened frame ramps over this many frames on each side.
constexpr int kTurntableWidenFrames = 12;

// The frames' `heights` widened where a frame `needed` more (each at least
// its need): the shortfall at a frame is spread over kTurntableWidenFrames
// frames on either side, falling linearly, so that the height rises and
// falls smoothly around it; the first and the last frame keep their own
// height when it holds their bodies (a ramp toward them ends there).
std::vector<double> turntableWidened(const std::vector<double>& heights, const std::vector<double>& needed);

// `camera` looking at the framing: its direction, up, projection and eye
// distance kept (a perspective camera's distance set by the height), its
// target the framing's, the frame's `aspect`, the framing's height shown
// at the target.
occ::handle<Graphic3d_Camera> turntableFramed(const occ::handle<Graphic3d_Camera>& camera,
                                              const TurntableFraming& framing, double aspect);

// An exploded view or a motion study the export can play: its name and its
// span (an exploded view's seconds, a study's steps).
struct TurntableContentItem {
  QString name;
  double span = 0.0;
  // Where its motion changes inside the span: an exploded view's step ends
  // (seconds from its start); none for a study (mitcad#4581).
  std::vector<double> marks;
};

// What the window gives the export (MainWindowTurntable.cpp): its exploded
// views and motion studies, a pose of the shown bodies at a time of one,
// and the design shown again as it was.
struct TurntableContentHost {
  std::function<std::vector<TurntableContentItem>()> explodeViews;
  std::function<std::vector<TurntableContentItem>()> studies;
  // The exploded view shown in the 3D view (empty: none).
  std::function<QString()> shownExplode;
  // Poses the shown bodies by the view or study `name` at `time` (seconds
  // or a step), a study along its steps from `previous` as its playback
  // goes; the bodies box the view then shows is the frame's. False with
  // the reason in words.
  std::function<bool(TurntableAnimate animate, const QString& name, double time, double previous, QString* error)>
      pose;
  // The design shown as it was before the first pose (its own placements,
  // the exploded view shown as before), the model's preview cleared.
  std::function<void()> restore;
};

} // namespace mitcad
