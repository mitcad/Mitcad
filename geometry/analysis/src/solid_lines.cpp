// SPDX-License-Identifier: MIT
#include "mitcad/analysis/solid_lines.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <memory>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Tool.hxx>
#include <BndLib_AddSurface.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Surface.hxx>
#include <IntCurvesFace_Intersector.hxx>
#include <Precision.hxx>
#include <Standard_Handle.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

namespace mitcad::analysis {

namespace {

// A line that crosses a face this flat (the cosine of its angle with the
// normal) does not tell on which side it goes on.
constexpr double kGrazing = 0.05;

// The directions of the lines through a point, one after another until one
// tells: skew to the axes, along which most faces and edges run, and to each
// other.
constexpr std::array<std::array<double, 3>, 6> kLines{{{0.267, 0.535, 0.802},
                                                       {-0.802, 0.267, 0.535},
                                                       {0.535, -0.802, 0.267},
                                                       {-0.371, -0.557, 0.743},
                                                       {0.743, -0.371, -0.557},
                                                       {-0.557, 0.743, -0.371}}};

// (mitcad#8169) A B-spline face this many times as long as it is wide, whose
// middle line winds more than so many turns, is searched in stretches, so many a
// turn, which overlap by this share of one at each end. The kernel looks for a
// line's crossings from a mesh of some 1600 cells over the whole of a face: on
// the side of a spring, one face over 46.5 turns, that is a few cells a turn, near
// which a line passes at many turns that it does not meet, and which miss some
// that it does. Over a turn or two they are near enough, however thin the face: a
// union of wrapped rings has hundreds of such faces.
constexpr double kLongFace = 20.0;
constexpr double kLeastTurns = 2.0;
constexpr double kStretchesPerTurn = 2.0;
constexpr double kOverlap = 0.02;
constexpr double kMostStretches = 2000.0;

// Crossings of two stretches nearer to each other than this (mm along the line)
// are one, found in both.
constexpr double kSame = 1.0e-6;

// A stretch of a long face: its parameters (u from, u to, v from, v to), its box
// and what finds its crossings with lines, made when a line first comes to it.
struct Stretch {
  std::array<double, 4> range{};
  Bnd_Box box;
  occ::handle<IntCurvesFace_Intersector> crossings;
};

// A line walked in chords: its length, and the turns it winds. Bends one way and
// back again take each other away, so that a zigzag does not wind; the turns are
// the most at any place of the walk, as those of a spring bent to a ring take
// each other away over the whole of it.
struct Walk {
  double length = 0.0;
  double turns = 0.0;
};

// The middle line of the surface between these parameters, along u (`way` 0) or
// v (1).
Walk walked(const BRepAdaptor_Surface& surface, const std::array<double, 2>& first, const std::array<double, 2>& last,
            std::size_t way, int steps) {
  constexpr double kTurn = 6.283185307179586;
  const double across = 0.5 * (first[1 - way] + last[1 - way]);
  const auto point = [&](int k) {
    const double along = first[way] + (last[way] - first[way]) * k / steps;
    return way == 0 ? surface.Value(along, across) : surface.Value(across, along);
  };
  Walk walk;
  gp_Vec bent(0.0, 0.0, 0.0); // the bends so far, each about its axis
  gp_Vec chord(0.0, 0.0, 0.0);
  gp_Pnt before = point(0);
  for (int k = 1; k <= steps; ++k) {
    const gp_Pnt here = point(k);
    const gp_Vec next(before, here);
    const double length = next.Magnitude();
    if (length <= Precision::Confusion()) {
      continue;
    }
    walk.length += length;
    const gp_Vec axis = chord.Crossed(next);
    const double sine = axis.Magnitude();
    if (sine > 1.0e-9 * chord.Magnitude() * length) {
      bent += axis * (std::atan2(sine, chord.Dot(next)) / sine);
      walk.turns = std::max(walk.turns, bent.Magnitude() / kTurn);
    }
    chord = next;
    before = here;
  }
  return walk;
}

// The stretches of a long face that winds; none of any other face.
std::vector<Stretch> stretches_of(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face);
  if (surface.GetType() != GeomAbs_BSplineSurface) {
    return {};
  }
  std::array<double, 2> first{surface.FirstUParameter(), surface.FirstVParameter()};
  std::array<double, 2> last{surface.LastUParameter(), surface.LastVParameter()};
  // A few chords first, too short a way, but it tells most faces that are not long.
  constexpr int kFewSteps = 61;
  const std::array<double, 2> about{walked(surface, first, last, 0, kFewSteps).length,
                                    walked(surface, first, last, 1, kFewSteps).length};
  const std::size_t way = about[1] > about[0] ? 1 : 0;
  const double width = about[1 - way];
  if (!(width > Precision::Confusion()) || !(about[way] > 0.25 * kLongFace * width)) {
    return {};
  }
  const int spans = way == 0 ? surface.NbUKnots() : surface.NbVKnots();
  const int degree = way == 0 ? surface.UDegree() : surface.VDegree();
  const Walk middle = walked(surface, first, last, way, std::clamp(std::max(4, degree) * spans, 64, 512));
  if (!(middle.length > kLongFace * width) || !(middle.turns > kLeastTurns)) {
    return {};
  }
  // (A face over the ends of a periodic surface is searched as a whole.)
  TopLoc_Location location;
  const occ::handle<Geom_Surface> own = BRep_Tool::Surface(face, location);
  std::array<double, 2> from{};
  std::array<double, 2> to{};
  own->Bounds(from[0], to[0], from[1], to[1]);
  for (std::size_t i = 0; i < 2; ++i) {
    const double slack = 1.0e-4 * (to[i] - from[i]);
    if (first[i] < from[i] - slack || last[i] > to[i] + slack) {
      return {};
    }
    first[i] = std::max(first[i], from[i]);
    last[i] = std::min(last[i], to[i]);
  }
  const int count = static_cast<int>(std::min(std::ceil(middle.turns * kStretchesPerTurn), kMostStretches));
  const double step = (last[way] - first[way]) / count;
  std::vector<Stretch> stretches;
  stretches.reserve(static_cast<std::size_t>(count));
  for (int k = 0; k < count; ++k) {
    Stretch stretch;
    stretch.range = {first[0], last[0], first[1], last[1]};
    stretch.range[2 * way] = std::max(first[way], first[way] + (k - kOverlap) * step);
    stretch.range[2 * way + 1] = std::min(last[way], first[way] + (k + 1 + kOverlap) * step);
    BndLib_AddSurface::Add(surface, stretch.range[0], stretch.range[1], stretch.range[2], stretch.range[3],
                           Precision::Confusion(), stretch.box);
    stretches.push_back(std::move(stretch));
  }
  return stretches;
}

// What finds the crossings of lines with the face's surface over the range; null
// where the kernel makes no face of it.
occ::handle<IntCurvesFace_Intersector> crossings_over(const TopoDS_Face& face, const std::array<double, 4>& range) {
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  BRepBuilderAPI_MakeFace part(surface, range[0], range[1], range[2], range[3], Precision::Confusion());
  occ::handle<IntCurvesFace_Intersector> crossings;
  if (part.IsDone()) {
    const TopoDS_Shape placed = part.Face().Moved(location);
    crossings = new IntCurvesFace_Intersector(TopoDS::Face(placed), Precision::Confusion());
  }
  return crossings;
}

// How near to the face's outline (in its parameters) a point counts as on it.
double outline_tolerance(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  const double widest = std::max(BRep_Tool::MaxTolerance(face, TopAbs_EDGE), Precision::Confusion());
  return std::max({surface.UResolution(widest), surface.VResolution(widest), Precision::PConfusion()});
}

} // namespace

class SolidLines::Lines {
public:
  explicit Lines(const TopoDS_Shape& solid) {
    for (TopExp_Explorer faces(solid, TopAbs_FACE); faces.More(); faces.Next()) {
      FaceLines face;
      face.face = TopoDS::Face(faces.Current());
      // (Over its surface, not a mesh of it: a line that misses the box
      // misses the face.)
      BRepBndLib::Add(face.face, face.box, false);
      m_box.Add(face.box);
      m_faces.push_back(std::move(face));
    }
    if (!m_box.IsVoid() && !m_box.IsOpen()) {
      m_through = 2.0 * std::sqrt(m_box.SquareExtent()) + 1.0;
    }
  }

  Told told(const gp_Pnt& point, double depth) {
    if (m_box.IsVoid() || m_box.IsOut(point)) {
      return Told::Outside;
    }
    for (const std::array<double, 3>& d : kLines) {
      const Told by_line = along(gp_Lin(point, gp_Dir(d[0], d[1], d[2])), depth);
      if (by_line != Told::Nothing) {
        return by_line;
      }
    }
    return Told::Nothing;
  }

  std::size_t held_searches() const {
    std::size_t count = m_held.size();
    for (const FaceLines& of : m_faces) {
      count += of.crossings.IsNull() ? 0 : 1;
    }
    return count;
  }

private:
  // A face with what finds its crossings with lines, made when a line first
  // comes to its box and kept: over the whole face, or of a long one that winds
  // over its stretches, those asked last (m_held), and what tells whether a point
  // lies within its outline.
  struct FaceLines {
    TopoDS_Face face;
    Bnd_Box box;
    bool looked_at = false;
    occ::handle<IntCurvesFace_Intersector> crossings;
    std::vector<Stretch> stretches;
    std::unique_ptr<BRepTopAdaptor_FClass2d> outline;
  };

  // Where the line meets a face: along the line, and on the face's surface;
  // within the face, or on its outline.
  struct Meeting {
    double at;
    double u;
    double v;
    TopAbs_State state;
    std::size_t stretch;
  };

  // Where the line crosses the boundary, and whether it leaves the body.
  struct Crossing {
    double at;
    bool leaves;
  };

  // What finds the crossings with stretch `k` of the face, made or still held; the
  // one not asked for longest, of any face, is let go for it where as many are held
  // as may be.
  const occ::handle<IntCurvesFace_Intersector>& search(FaceLines& of, std::size_t k) {
    Stretch& stretch = of.stretches[k];
    const auto at = std::find(m_held.begin(), m_held.end(), &stretch);
    if (at != m_held.end()) {
      std::rotate(at, at + 1, m_held.end());
      return stretch.crossings;
    }
    if (m_held.size() >= kHeldSearches) {
      m_held.front()->crossings.Nullify();
      m_held.erase(m_held.begin());
    }
    stretch.crossings = crossings_over(of.face, stretch.range);
    m_held.push_back(&stretch);
    return stretch.crossings;
  }

  // Where the line meets the face (m_meetings); false where the kernel fails.
  bool meet(FaceLines& of, const gp_Lin& line) {
    m_meetings.clear();
    if (!of.looked_at) {
      of.stretches = stretches_of(of.face);
      of.looked_at = true;
    }
    if (of.stretches.empty()) {
      if (of.crossings.IsNull()) {
        of.crossings = new IntCurvesFace_Intersector(of.face, Precision::Confusion());
      }
      return add_meetings(*of.crossings, line, 0, nullptr);
    }
    if (!of.outline) {
      of.outline = std::make_unique<BRepTopAdaptor_FClass2d>(of.face, outline_tolerance(of.face));
    }
    for (std::size_t k = 0; k < of.stretches.size(); ++k) {
      const Stretch& stretch = of.stretches[k];
      if (stretch.box.IsOut(line)) {
        continue;
      }
      const occ::handle<IntCurvesFace_Intersector>& found = search(of, k);
      if (found.IsNull() || !add_meetings(*found, line, k, of.outline.get())) {
        return false;
      }
    }
    return true;
  }

  // Those of one search: over the whole face, or with an `outline` over a
  // stretch of it, whose own ends bound nothing.
  bool add_meetings(IntCurvesFace_Intersector& crossings, const gp_Lin& line, std::size_t stretch,
                    const BRepTopAdaptor_FClass2d* outline) {
    crossings.Perform(line, -m_through, m_through);
    if (!crossings.IsDone()) {
      return false;
    }
    for (int i = 1; i <= crossings.NbPnt(); ++i) {
      Meeting meeting{crossings.WParameter(i), crossings.UParameter(i), crossings.VParameter(i), crossings.State(i),
                      stretch};
      if (outline != nullptr) {
        const bool known = std::any_of(m_meetings.begin(), m_meetings.end(), [&](const Meeting& other) {
          return other.stretch != stretch && std::abs(other.at - meeting.at) <= kSame;
        });
        if (known) {
          continue;
        }
        meeting.state = outline->Perform(gp_Pnt2d(meeting.u, meeting.v));
        if (meeting.state == TopAbs_OUT) {
          continue;
        }
      }
      m_meetings.push_back(meeting);
    }
    return true;
  }

  // By the whole line. (Asked from the point on, a free-form face just beyond
  // it may be missed: its crossings are looked for on a mesh of it first.)
  Told along(const gp_Lin& line, double depth) {
    if (!(m_through > 0.0)) {
      return Told::Nothing;
    }
    m_crossings.clear();
    bool clear = true;
    for (FaceLines& of : m_faces) {
      if (of.box.IsOut(line)) {
        continue;
      }
      if (!meet(of, line)) {
        return Told::Nothing;
      }
      for (const Meeting& meeting : m_meetings) {
        if (std::abs(meeting.at) <= depth) {
          return Told::Near;
        }
        gp_Vec outward;
        if (meeting.state != TopAbs_IN ||
            !detail::unit_normal(BRepAdaptor_Surface(of.face, false), meeting.u, meeting.v, outward)) {
          clear = false;
          continue;
        }
        const double out = outward.Dot(gp_Vec(line.Direction()));
        if (std::abs(out) < kGrazing) {
          clear = false;
          continue;
        }
        m_crossings.push_back({meeting.at, (out > 0.0) != (of.face.Orientation() == TopAbs_REVERSED)});
      }
    }
    if (!clear) {
      return Told::Nothing;
    }
    std::sort(m_crossings.begin(), m_crossings.end(),
              [](const Crossing& a, const Crossing& b) { return a.at < b.at; });
    bool in = false;
    bool inside = false;
    for (const Crossing& crossing : m_crossings) {
      if (crossing.leaves != in) {
        return Told::Nothing;
      }
      in = !in;
      if (crossing.at < 0.0) {
        inside = in;
      }
    }
    if (in) {
      return Told::Nothing;
    }
    return inside ? Told::Inside : Told::Outside;
  }

  std::vector<FaceLines> m_faces;
  std::vector<Stretch*> m_held; // those of m_faces with their searches, the last asked last
  Bnd_Box m_box;
  double m_through = 0.0; // past the body from any point in its box; 0: unbounded
  std::vector<Meeting> m_meetings;
  std::vector<Crossing> m_crossings;
};

SolidLines::SolidLines(const TopoDS_Shape& solid) : m_lines(std::make_unique<Lines>(solid)) {}
SolidLines::SolidLines(SolidLines&& other) noexcept = default;
SolidLines& SolidLines::operator=(SolidLines&& other) noexcept = default;
SolidLines::~SolidLines() = default;

SolidLines::Told SolidLines::told(const gp_Pnt& point, double depth) { return m_lines->told(point, depth); }

std::size_t SolidLines::held_searches() const { return m_lines->held_searches(); }

namespace detail {

bool unit_normal(const BRepAdaptor_Surface& surface, double u, double v, gp_Vec& normal) {
  gp_Pnt point;
  gp_Vec du;
  gp_Vec dv;
  surface.D1(u, v, point, du, dv);
  normal = du.Crossed(dv);
  const double size = normal.Magnitude();
  if (size <= 1.0e-12 * (1.0 + du.SquareMagnitude() + dv.SquareMagnitude())) {
    return false;
  }
  normal.Divide(size);
  return true;
}

} // namespace detail

} // namespace mitcad::analysis
