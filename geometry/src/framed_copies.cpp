// SPDX-License-Identifier: MIT
#include "framed_copies.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <exception>
#include <initializer_list>
#include <limits>
#include <optional>
#include <stdexcept>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepBuilderAPI_TransitionMode.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Mat.hxx>
#include <gp_Pnt.hxx>
#include <gp_Quaternion.hxx>
#include <gp_Vec.hxx>

#include "bend_reach.hpp"
#include "mitcad/geometry/cancel.hpp"

namespace mitcad::geometry::detail {
namespace {

constexpr double kTwoPi = 6.28318530717958647692;

// Places on a curve of the spine where its bend is looked at.
constexpr int kBendPlaces = 64;

// A profile square to the path that reaches less than this share of the
// radius of the tightest bend found folds nowhere (a bend tighter still can
// lie between the places looked at).
constexpr double kWellInside = 0.5;

// The copies: at least so many per curve of the spine, and one for each so
// many radians the spine turns; between the least and the most.
constexpr int kCopiesPerCurve = 8;
constexpr double kTurnPerCopy = kTwoPi / 36.0;
constexpr int kFewestCopies = 48;
constexpr int kMostCopies = 512;

// Frames that turn by more than this (radians) from one copy to the next jump
// there (a Frenet frame at an inflection of the path): they are not taken to
// turn evenly between the two.
constexpr double kJump = 0.5;

// A profile leans from the angle to the path it started with where its angle
// changes by more than this (radians): a frame that keeps the angle gives it
// back within the kernel's measure of the path's length, one that does not
// within what it is solved to.
constexpr double kKeptAngle = 1.0e-3;
constexpr double kFreeAngle = 1.0e-6;

// A profile that keeps its place in the plane of the path to this (mm) does
// not turn in it: the kernel finds an auxiliary curve's points to 1e-6 mm.
constexpr double kSteady = 1.0e-5;

// The frames' turn between the copies is known only so well along a path in
// no plane, and a frame's own to the tolerance of what it is made from: a
// profile past the center of a bend by less than this share of its reach
// touches it.
constexpr double kFrameTouch = 1.0e-4;

// (mitcad#7065) A loft's copies: so many times those of a profile, as they
// are compared with each other and not looked at between; the points along
// each edge of one; and how far (a share of its width) they may lie off one
// plane.
constexpr int kLoftCopies = 4;
constexpr int kLoftPoints = 32;
constexpr double kLoftFlat = 1.0e-5;

// How the spine bends: its tightest curvature, and how far it turns in all.
struct Bends {
  double tightest = 0.0;
  double turning = 0.0;
};

Bends bends_of(const Spine& spine) {
  Bends out;
  for (int i = 0; i < spine.edge_count(); ++i) {
    if (spine.edge_straight(i)) {
      continue;
    }
    const double length = spine.edge_length(i);
    if (const std::optional<gp_Circ> circle = spine.edge_circle(i)) {
      out.tightest = std::max(out.tightest, 1.0 / circle->Radius());
      out.turning += length / circle->Radius();
      continue;
    }
    double sum = 0.0;
    for (int k = 0; k <= kBendPlaces; ++k) {
      if (const auto bend = spine.edge_bend(i, length * k / kBendPlaces)) {
        out.tightest = std::max(out.tightest, bend->first);
        sum += bend->first;
      }
    }
    out.turning += sum / (kBendPlaces + 1) * length;
  }
  return out;
}

int copies_along(const Spine& spine, const Bends& bends) {
  const double wanted =
      kCopiesPerCurve * static_cast<double>(spine.edge_count()) + std::ceil(bends.turning / kTurnPerCopy);
  return static_cast<int>(std::clamp(wanted, static_cast<double>(kFewestCopies), static_cast<double>(kMostCopies)));
}

// A place on the profile's outline: a share of the parameters of the
// `edge`-th edge of its loops.
struct Mark {
  std::size_t edge = 0;
  double share = 0.0;
};

gp_Pnt at_mark(const std::vector<TopoDS_Edge>& edges, const Mark& mark) {
  const BRepAdaptor_Curve curve(edges[mark.edge]);
  return curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * mark.share);
}

std::vector<TopoDS_Edge> edges_of(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Edge> edges;
  for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
    edges.push_back(TopoDS::Edge(e.Current()));
  }
  return edges;
}

// Three places of the outline far apart and in no line, which tell where a
// copy of it lies; none for an outline that has none.
std::optional<std::vector<Mark>> marks_of(const std::vector<TopoDS_Edge>& edges) {
  std::vector<Mark> all;
  std::vector<gp_Pnt> points;
  for (std::size_t e = 0; e < edges.size(); ++e) {
    for (const double share : {0.0, 0.25, 0.5, 0.75}) {
      all.push_back({e, share});
      points.push_back(at_mark(edges, all.back()));
    }
  }
  if (all.empty()) {
    return std::nullopt;
  }
  std::size_t b = 0;
  for (std::size_t i = 0; i < points.size(); ++i) {
    if (points[i].Distance(points[0]) > points[b].Distance(points[0])) {
      b = i;
    }
  }
  const gp_Vec along(points[0], points[b]);
  std::size_t c = 0;
  double widest = 0.0;
  for (std::size_t i = 0; i < points.size(); ++i) {
    const double wide = along.Crossed(gp_Vec(points[0], points[i])).Magnitude();
    if (wide > widest) {
      widest = wide;
      c = i;
    }
  }
  if (widest <= 1.0e-9 * along.SquareMagnitude() || along.Magnitude() <= 1.0e-9) {
    return std::nullopt;
  }
  return std::vector<Mark>{all[0], all[b], all[c]};
}

// The axes three places of a copy give: the first is their origin, the
// second lies on their X axis, the third in their XY plane.
gp_Ax3 axes_of(const std::vector<TopoDS_Edge>& edges, const std::vector<Mark>& marks) {
  const gp_Pnt a = at_mark(edges, marks[0]);
  const gp_Vec x(a, at_mark(edges, marks[1]));
  const gp_Vec y(a, at_mark(edges, marks[2]));
  return gp_Ax3(a, gp_Dir(x.Crossed(y)), gp_Dir(x));
}

// The profile at an arc length: the motion there from where it lies.
struct Placed {
  double s = 0.0;
  gp_Trsf move;
};

// Where the pipe shell places `count` + 1 copies of the outline, evenly spaced
// along its spine.
std::vector<Placed> placed_by(BRepOffsetAPI_MakePipeShell& pipe, const Spine& spine, const TopoDS_Wire& outline,
                              const std::vector<Mark>& marks, int count) {
  pipe.Add(outline, false, false);
  NCollection_List<TopoDS_Shape> copies;
  pipe.Simulate(count + 1, copies);
  const std::vector<TopoDS_Edge> own = edges_of(outline);
  const gp_Ax3 from = axes_of(own, marks);
  std::vector<Placed> out;
  int k = 0;
  for (const TopoDS_Shape& copy : copies) {
    const std::vector<TopoDS_Edge> edges = copy.IsNull() ? std::vector<TopoDS_Edge>() : edges_of(copy);
    if (edges.size() != own.size()) {
      throw std::runtime_error("a copy of the profile is not the profile");
    }
    Placed placed;
    // (The lengths add up to the spine's within rounding: the last copy can
    // come twice.)
    placed.s = spine.length() * std::min(1.0, static_cast<double>(k) / count);
    placed.move.SetDisplacement(from, axes_of(edges, marks));
    out.push_back(placed);
    ++k;
  }
  return out;
}

// The same for the pipe shell of `mode`, made as pipe_shell() makes it.
std::vector<Placed> placed_by_mode(const Spine& spine, const PipeMode& mode, const TopoDS_Wire& outline,
                                   const std::vector<Mark>& marks, double tolerance, int count) {
  BRepOffsetAPI_MakePipeShell pipe(spine.wire());
  pipe.SetTolerance(tolerance, tolerance, 1.0e-2);
  set_mode(pipe, mode);
  pipe.SetTransitionMode(BRepBuilderAPI_RightCorner, 1.0e-4);
  return placed_by(pipe, spine, outline, marks, count);
}

// The arc lengths inside the spine where it turns a corner.
std::vector<double> corners_of(const Spine& spine) {
  std::vector<double> out;
  for (int i = 1; i < spine.edge_count(); ++i) {
    if (spine.edge_tangent(i - 1, spine.edge_length(i - 1)).Angle(spine.edge_tangent(i, 0.0)) > 1.0e-6) {
      out.push_back(spine.edge_start(i));
    }
  }
  return out;
}

// A copy's place in the frame carried along the spine without twisting: how
// far it is turned about the path, and turned out of that frame besides.
struct Pose {
  double s = 0.0;
  double angle = 0.0;
  gp_Quaternion tilt;
};

// The pose of what a motion makes of the axes `own` (the frame where the
// profile lies) in the frame at the same place.
Pose pose_in(const gp_Ax3& frame, const gp_Ax3& own, const Placed& placed) {
  const gp_Vec x(frame.XDirection());
  const gp_Vec y(frame.YDirection());
  const gp_Vec z(frame.Direction());
  const gp_Ax3 moved = own.Transformed(placed.move);
  const gp_Vec to(moved.XDirection());
  Pose pose;
  pose.s = placed.s;
  pose.angle = std::atan2(to.Dot(y), to.Dot(x));
  const gp_Vec turned[3] = {x * std::cos(pose.angle) + y * std::sin(pose.angle),
                            y * std::cos(pose.angle) - x * std::sin(pose.angle), z};
  const gp_Vec axes[3] = {to, gp_Vec(moved.YDirection()), gp_Vec(moved.Direction())};
  gp_Mat turn;
  for (int row = 0; row < 3; ++row) {
    for (int column = 0; column < 3; ++column) {
      turn.SetValue(row + 1, column + 1, turned[row].Dot(axes[column]));
    }
  }
  pose.tilt = gp_Quaternion(turn);
  return pose;
}

// How far (radians) a pose leans from the angle to the path it started with.
double leaning(const Pose& pose) {
  const gp_Vec along = pose.tilt.Multiply(gp_Vec(0.0, 0.0, 1.0));
  return std::atan2(std::hypot(along.X(), along.Y()), along.Z());
}

// Whether two poses next to each other are too far apart to be steps of one
// even turn.
bool jumps(const Pose& a, const Pose& b) {
  gp_Vec axis;
  double tilting = 0.0;
  (b.tilt * a.tilt.Inverted()).GetVectorAndAngle(axis, tilting);
  return std::abs(b.angle - a.angle) + std::abs(tilting) > kJump;
}

// The copies at the places given, made from the profile where it lies.
std::optional<FramedProfile> copies_at(const Spine& spine, double at, std::vector<Placed> places, bool keeps,
                                       const std::vector<TopoDS_Edge>& edges, const gp_Dir& normal, double reach,
                                       double tolerance, const SizeAlong& size) {
  const double length = spine.length();
  const double apart = 1.0e-6 * std::max(1.0, length);
  // (At a joint of the spine the copy's curve is not known, where the profile
  // lies it is the profile, and the last one can come twice.)
  std::sort(places.begin(), places.end(), [](const Placed& a, const Placed& b) { return a.s < b.s; });
  std::vector<Placed> kept;
  for (const Placed& placed : places) {
    bool skip = std::abs(placed.s - at) <= apart || (!kept.empty() && placed.s - kept.back().s <= apart);
    for (int i = 1; i < spine.edge_count(); ++i) {
      skip = skip || std::abs(placed.s - spine.edge_start(i)) <= apart;
    }
    if (!skip) {
      kept.push_back(placed);
    }
  }
  const auto after = std::find_if(kept.begin(), kept.end(), [&](const Placed& p) { return p.s > at; });
  const std::size_t own = static_cast<std::size_t>(after - kept.begin());
  kept.insert(after, Placed{at, gp_Trsf()});
  if (kept.size() < 2) {
    return std::nullopt;
  }

  const gp_Dir tangent = spine.tangent(at);
  const std::optional<gp_Dir> plane = spine.plane_normal();
  const gp_Dir x = plane ? plane->Crossed(tangent) : any_normal(tangent);
  const auto carried = [&](const std::vector<Pose>& poses) {
    std::vector<double> stations;
    for (const Pose& pose : poses) {
      stations.push_back(pose.s);
    }
    return follow_frames(spine, at, x, stations);
  };
  std::vector<Pose> poses;
  for (const Placed& placed : kept) {
    poses.push_back({placed.s, 0.0, gp_Quaternion()});
  }
  const std::vector<gp_Ax3> frames = carried(poses);
  bool tilted = false;
  double widest = 0.0;
  for (std::size_t i = 0; i < kept.size(); ++i) {
    // (A profile the kernel took to lie elsewhere on the path is not where
    // this looks for it.)
    if (spine.point(at).Transformed(kept[i].move).Distance(frames[i].Location()) > 1.0e-3 * length) {
      return std::nullopt;
    }
    poses[i] = pose_in(frames[i], frames[own], kept[i]);
    tilted = tilted || leaning(poses[i]) > (keeps ? kKeptAngle : kFreeAngle);
  }
  // On from the profile both ways, without jumps of a whole turn.
  for (std::size_t i = own + 1; i < poses.size(); ++i) {
    poses[i].angle = poses[i - 1].angle + std::remainder(poses[i].angle - poses[i - 1].angle, kTwoPi);
  }
  for (std::size_t i = own; i-- > 0;) {
    poses[i].angle = poses[i + 1].angle + std::remainder(poses[i].angle - poses[i + 1].angle, kTwoPi);
  }
  for (Pose& pose : poses) {
    if (!tilted) {
      pose.tilt = gp_Quaternion();
    }
    widest = std::max(widest, std::abs(pose.angle));
  }

  FramedProfile out;
  out.steady = plane.has_value() && !tilted && widest * reach <= std::max(tolerance, kSteady);
  ProfileCopies& copies = out.copies;
  copies.spine = &spine;
  copies.normal = normal;
  copies.touch = out.steady ? kAxisTouch : std::max(kAxisTouch, kFrameTouch * reach);
  // Where the frames jump, and at a corner of the spine, the pose of the copy
  // before it up to that place and that of the one after it from there on.
  const std::vector<double> corners = corners_of(spine);
  std::vector<Pose> all;
  for (std::size_t i = 0; i < poses.size(); ++i) {
    if (i == own) {
      copies.own = all.size();
    }
    all.push_back(poses[i]);
    if (out.steady || i + 1 == poses.size()) {
      continue;
    }
    std::vector<double> cuts;
    for (const double corner : corners) {
      if (corner > poses[i].s && corner < poses[i + 1].s) {
        cuts.push_back(corner);
      }
    }
    if (cuts.empty() && jumps(poses[i], poses[i + 1])) {
      cuts.push_back((poses[i].s + poses[i + 1].s) / 2.0);
    }
    for (std::size_t c = 0; c < cuts.size(); ++c) {
      // (Nearer to each other than fold_in_bend() looks between.)
      const double beside = 2.0e-10 * std::max(1.0, length);
      Pose before = c == 0 ? poses[i] : poses[i + 1];
      Pose behind = poses[i + 1];
      before.s = cuts[c] - beside;
      behind.s = cuts[c] + beside;
      all.push_back(before);
      all.push_back(behind);
    }
  }
  copies.frames = carried(all);
  const gp_Ax3 from = copies.frames[copies.own];
  for (std::size_t i = 0; i < all.size(); ++i) {
    const double angle = out.steady ? 0.0 : all[i].angle;
    copies.stations.push_back(all[i].s);
    copies.angles.push_back(angle);
    if (tilted) {
      copies.tilts.push_back(all[i].tilt);
    }
    const double scale = size && i != copies.own ? size(all[i].s) : 1.0;
    if (i == copies.own) {
      copies.edges.push_back(edges);
      continue;
    }
    if (scale <= 0.0) {
      copies.edges.emplace_back();
      continue;
    }
    const gp_Ax3& frame = copies.frames[i];
    const gp_Vec fx(frame.XDirection());
    const gp_Vec fy(frame.YDirection());
    const gp_Vec turned_x = fx * std::cos(angle) + fy * std::sin(angle);
    const gp_Vec turned_y = fy * std::cos(angle) - fx * std::sin(angle);
    const auto in_space = [&](const gp_Vec& local) {
      const gp_Vec v = all[i].tilt.Multiply(local);
      return gp_Dir(turned_x * v.X() + turned_y * v.Y() + gp_Vec(frame.Direction()) * v.Z());
    };
    gp_Trsf move;
    const gp_Dir z = in_space(gp_Vec(0.0, 0.0, 1.0));
    move.SetDisplacement(from, gp_Ax3(frame.Location(), z, in_space(gp_Vec(1.0, 0.0, 0.0))));
    std::vector<TopoDS_Edge> placed;
    for (const TopoDS_Edge& edge : edges) {
      if (std::abs(scale - 1.0) <= 1.0e-12) {
        placed.push_back(TopoDS::Edge(edge.Moved(TopLoc_Location(move))));
        continue;
      }
      gp_Trsf sized;
      sized.SetScale(frame.Location(), scale);
      placed.push_back(TopoDS::Edge(BRepBuilderAPI_Transform(edge, sized.Multiplied(move), true).Shape()));
    }
    copies.edges.push_back(std::move(placed));
  }
  return out;
}

// (mitcad#7065) A copy of a loft's sections as the kernel blends and places
// them: points round its outline, the same ones on every copy.
struct LoftCopy {
  double s = 0.0;
  std::vector<TopoDS_Edge> edges;
  std::vector<gp_Pnt> points;
  // Twice the area the outline goes round, along the normal of its plane;
  // none of a point section.
  gp_Vec area;
  // The points lie in one plane.
  bool flat = true;
};

LoftCopy loft_copy(const TopoDS_Shape& shape) {
  LoftCopy copy;
  if (shape.IsNull()) {
    throw std::runtime_error("a copy of the loft's sections is missing");
  }
  copy.edges = edges_of(shape);
  for (const TopoDS_Edge& edge : copy.edges) {
    // (The kernel makes the edges of its copies all the same way round.)
    const BRepAdaptor_Curve curve(edge);
    const double first = curve.FirstParameter();
    const double span = curve.LastParameter() - first;
    for (int k = 0; k <= kLoftPoints; ++k) {
      copy.points.push_back(curve.Value(first + span * k / kLoftPoints));
      if (k > 0) {
        const gp_Vec before(copy.points.front(), copy.points[copy.points.size() - 2]);
        copy.area += before.Crossed(gp_Vec(copy.points.front(), copy.points.back()));
      }
    }
  }
  double wide = 0.0;
  for (const gp_Pnt& p : copy.points) {
    wide = std::max(wide, p.Distance(copy.points.front()));
  }
  if (copy.area.Magnitude() > 1.0e-12 * wide * wide && wide > 0.0) {
    const gp_Vec normal = copy.area.Normalized();
    copy.flat = std::all_of(copy.points.begin(), copy.points.end(), [&](const gp_Pnt& p) {
      return std::abs(gp_Vec(copy.points.front(), p).Dot(normal)) <= kLoftFlat * wide;
    });
  }
  return copy;
}

// What both ways to place a profile need of it.
struct Outline {
  std::vector<TopoDS_Edge> edges;
  std::vector<Mark> marks;
  gp_Dir normal;
  // How far its points lie from the path's point, at most.
  double reach = 0.0;
};

std::optional<Outline> outline_of(const Spine& spine, double at, const std::vector<NamedWire>& loops) {
  if (loops.empty()) {
    return std::nullopt;
  }
  // A profile at a corner of the spine: which side's frame it lies in is not
  // known.
  for (const double corner : corners_of(spine)) {
    if (std::abs(corner - at) <= 1.0e-6 * std::max(1.0, spine.length())) {
      return std::nullopt;
    }
  }
  Outline out;
  out.edges = edges_of(loops.front().wire);
  const std::optional<std::vector<Mark>> marks = marks_of(out.edges);
  if (!marks) {
    return std::nullopt;
  }
  out.marks = *marks;
  out.normal = axes_of(out.edges, out.marks).Direction();
  const gp_Pnt origin = spine.point(at);
  for (const TopoDS_Edge& edge : out.edges) {
    for (const gp_Vec& way : {gp_Vec(1, 0, 0), gp_Vec(-1, 0, 0), gp_Vec(0, 1, 0), gp_Vec(0, -1, 0), gp_Vec(0, 0, 1),
                              gp_Vec(0, 0, -1)}) {
      // (The corner of the box that holds it is farther than any point.)
      out.reach = std::max(out.reach, std::sqrt(3.0) * farthest_on(edge, origin, way).height);
    }
  }
  return out;
}

// Whether a profile that keeps its angle to the path can fold in one of the
// bends at all: a leaning one can along a line too, where it is turned.
bool may_fold(const Spine& spine, double at, const Outline& outline, const Bends& bends) {
  const bool square = gp_Vec(outline.normal).Crossed(gp_Vec(spine.tangent(at))).Magnitude() <= 1.0e-9;
  return !square || bends.tightest * outline.reach >= kWellInside;
}

// Whether the mode keeps the profile's angle to this spine: as keeps_angle(),
// and about the normal of the spine's plane a binormal does too.
bool keeps_angle_along(const Spine& spine, const PipeMode& mode) {
  if (mode.kind != PipeMode::Kind::Binormal) {
    return keeps_angle(mode);
  }
  const std::optional<gp_Dir> plane = spine.plane_normal();
  return plane && gp_Vec(*plane).Crossed(gp_Vec(mode.binormal)).Magnitude() <= 1.0e-9;
}

} // namespace

bool keeps_angle(const PipeMode& mode) {
  switch (mode.kind) {
  case PipeMode::Kind::Binormal:
  case PipeMode::Kind::Fixed:
    return false;
  case PipeMode::Kind::Auxiliary:
    // (By the fraction of the length the frame is square to the way to the
    // curve instead.)
    return !mode.curvilinear;
  case PipeMode::Kind::CorrectedFrenet:
  case PipeMode::Kind::Support:
  case PipeMode::Kind::Frenet:
  case PipeMode::Kind::ClosedCircularFrenet:
  case PipeMode::Kind::Carried:
    break;
  }
  return true;
}

std::optional<FramedProfile> framed_profile(const Spine& spine, double at, const PipeMode& mode,
                                            const std::vector<NamedWire>& loops, double tolerance,
                                            const SizeAlong& size) {
  throw_if_cancelled();
  try {
    OCC_CATCH_SIGNALS
    const std::optional<Outline> outline = outline_of(spine, at, loops);
    if (!outline) {
      return std::nullopt;
    }
    const Bends bends = bends_of(spine);
    const bool keeps = keeps_angle_along(spine, mode);
    if (keeps && !may_fold(spine, at, *outline, bends)) {
      return std::nullopt;
    }
    std::vector<Placed> places = placed_by_mode(spine, mode, loops.front().wire, outline->marks, tolerance,
                                                copies_along(spine, bends));
    return copies_at(spine, at, std::move(places), keeps, outline->edges, outline->normal, outline->reach, tolerance,
                     size);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    // The frames cannot be told: the sweep itself says what is wrong.
    throw_if_cancelled();
  } catch (const std::exception&) {
    throw_if_cancelled();
  }
  return std::nullopt;
}

std::optional<gp_Trsf> carried_to_end(const Spine& spine, const PipeMode& mode, const TopoDS_Wire& section,
                                      double tolerance) {
  throw_if_cancelled();
  try {
    OCC_CATCH_SIGNALS
    const std::optional<std::vector<Mark>> marks = marks_of(edges_of(section));
    if (!marks) {
      return std::nullopt;
    }
    BRepOffsetAPI_MakePipeShell pipe(spine.wire());
    pipe.SetTolerance(tolerance, tolerance, 1.0e-2);
    set_mode(pipe, mode);
    return placed_by(pipe, spine, section, *marks, 1).back().move;
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    // The frames cannot be told: the loft itself says what is wrong.
    throw_if_cancelled();
  } catch (const std::exception&) {
    throw_if_cancelled();
  }
  return std::nullopt;
}

std::optional<FramedProfile> moved_profile(const Spine& spine, double at, const MotionAlong& motion,
                                           const std::vector<NamedWire>& loops, double tolerance) {
  const std::optional<Outline> outline = outline_of(spine, at, loops);
  if (!outline) {
    return std::nullopt;
  }
  const Bends bends = bends_of(spine);
  if (!may_fold(spine, at, *outline, bends)) {
    return std::nullopt;
  }
  const int count = copies_along(spine, bends);
  std::vector<Placed> places;
  for (int k = 0; k <= count; ++k) {
    const double s = spine.length() * k / count;
    places.push_back({s, motion(s)});
  }
  return copies_at(spine, at, std::move(places), true, outline->edges, outline->normal, outline->reach, tolerance, {});
}

std::optional<BendFold> fold_between_sections(const Spine& spine, const PipeMode& mode,
                                              const std::vector<TopoDS_Shape>& sections, double tolerance) {
  throw_if_cancelled();
  std::vector<SectionInBend> bends;
  // (In a frame that lets the sections lean the copies alone tell.)
  const bool keeps = keeps_angle_along(spine, mode);
  for (const TopoDS_Shape& section : sections) {
    if (!keeps || section.ShapeType() != TopAbs_WIRE) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::LinearProperties(section, props);
    const double s = spine.nearest(props.CentreOfMass());
    const std::vector<TopoDS_Edge> edges = edges_of(section);
    if (square_to(edges, spine.tangent(s))) {
      add_copy(bends, spine, s, edges, std::numeric_limits<double>::infinity());
    }
  }
  const auto past = [&]() -> std::optional<BendReach> {
    const std::optional<BendReach> bend = reached_bend(bends);
    return bend && bend->reach > bend->radius + kAxisTouch ? bend : std::nullopt;
  };
  std::optional<BendFold> found;
  if (const std::optional<BendReach> bend = past()) {
    found = BendFold{bend->at, bend};
  }
  try {
    OCC_CATCH_SIGNALS
    const int count = std::min(kMostCopies, kLoftCopies * copies_along(spine, bends_of(spine)));
    BRepOffsetAPI_MakePipeShell pipe(spine.wire());
    pipe.SetTolerance(tolerance, tolerance, 1.0e-2);
    set_mode(pipe, mode);
    for (const TopoDS_Shape& section : sections) {
      pipe.Add(section, false, false);
    }
    NCollection_List<TopoDS_Shape> placed;
    pipe.Simulate(count + 1, placed);
    std::vector<LoftCopy> copies;
    double largest = 0.0;
    double onwards = 0.0;
    for (const TopoDS_Shape& shape : placed) {
      throw_if_cancelled();
      LoftCopy copy = loft_copy(shape);
      // (The last copy can come twice, as in placed_by_mode().)
      copy.s = spine.length() * std::min(1.0, static_cast<double>(copies.size()) / count);
      largest = std::max(largest, copy.area.Magnitude());
      onwards += copy.area.Dot(gp_Vec(spine.tangent(copy.s)));
      copies.push_back(std::move(copy));
    }
    // The way round the outline, the same for all copies, tells which way
    // their planes look: on along the spine.
    const double way = onwards < 0.0 ? -1.0 : 1.0;
    const std::vector<double> corners = corners_of(spine);
    const double slack = 1.0e-9 * std::max(1.0, spine.length());
    double worst = 0.0;
    for (std::size_t i = 0; i + 1 < copies.size(); ++i) {
      const LoftCopy& a = copies[i];
      const LoftCopy& b = copies[i + 1];
      const double run = b.s - a.s;
      // At a corner the kernel joins the two sides, not the copies.
      const bool cornered = std::any_of(corners.begin(), corners.end(), [&](double corner) {
        return corner >= a.s - slack && corner <= b.s + slack;
      });
      if (run <= slack || cornered || !a.flat || !b.flat || a.points.size() != b.points.size()) {
        continue;
      }
      // Half way between the planes: a point that turns about the line they
      // meet in goes straight through that one. (At a point section there is
      // the other plane only.)
      gp_Vec normal;
      for (const LoftCopy* copy : {&a, &b}) {
        if (copy->area.Magnitude() > 1.0e-9 * largest) {
          normal += copy->area.Normalized() * way;
        }
      }
      if (normal.Magnitude() <= 1.0e-9) {
        continue;
      }
      normal.Normalize();
      double least = run;
      for (std::size_t k = 0; k < a.points.size(); ++k) {
        least = std::min(least, gp_Vec(a.points[k], b.points[k]).Dot(normal));
      }
      if (least >= -kFrameTouch * run) {
        continue;
      }
      add_copy(bends, spine, a.s, a.edges, std::numeric_limits<double>::infinity());
      add_copy(bends, spine, b.s, b.edges, std::numeric_limits<double>::infinity());
      if (!found) {
        found.emplace();
      }
      if (least / run < worst) {
        worst = least / run;
        found->at = spine.point((a.s + b.s) / 2.0);
      }
    }
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    // The copies cannot be told: the loft itself says what is wrong.
    throw_if_cancelled();
  } catch (const std::exception&) {
    throw_if_cancelled();
  }
  if (found) {
    found->bend = past();
  }
  return found;
}

std::optional<BendFold> fold_of(const std::optional<FramedProfile>& framed) {
  return framed ? fold_in_bend(framed->copies) : std::nullopt;
}

} // namespace mitcad::geometry::detail
