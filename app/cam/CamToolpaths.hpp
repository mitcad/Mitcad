// SPDX-License-Identifier: MIT
#pragma once

// Toolpaths in the 3D view (mitcad#1013, app/COMMANDS.md "The CNC group"):
// the moves of the `cam_toolpaths` query (work coordinates, millimetres)
// turned into line segments in the design's coordinates by the setup's
// work frame, sorted by how the tool moves (rapids, cuts, and the moves
// down into the material: plunges, ramps and helixes), and the tool tip's
// places along them for Simulate. Plain Qt Core and arithmetic: no view,
// no model.

#include <array>
#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

namespace mitcad::cam {

using Point3 = std::array<double, 3>;

// A setup's work frame in the design: the `work` object of `cam_setups`
// and `cam_toolpaths` (`origin`, `x`, `y`, `z` in model coordinates);
// invalid when the setup's frame could not be found (its `error`).
struct WorkFrame {
  Point3 origin{0.0, 0.0, 0.0};
  Point3 x{1.0, 0.0, 0.0};
  Point3 y{0.0, 1.0, 0.0};
  Point3 z{0.0, 0.0, 1.0};
  bool valid = false;

  static WorkFrame of(const QJsonObject& work);
  // A point of the work coordinates in the design's.
  Point3 toModel(const Point3& p) const;
  // A direction of the work coordinates in the design's.
  Point3 directionToModel(const Point3& d) const;
  // A design point and direction in the work coordinates (the frame's
  // axes are square to each other and of unit length).
  Point3 toWork(const Point3& p) const;
  Point3 directionToWork(const Point3& d) const;
};

// How the tool moves along a segment.
enum class MoveStyle {
  Rapid, // through the air at the rapid rate (drawn dashed)
  Feed,  // a cut
  Entry, // a cut going straight down: a plunge
  Ramp,  // a cut going down along the way: a ramp, a helix, a ramp down the contour (mitcad#3017)
};

// A toolpath's moves as segments (six numbers each: from x, y, z, to x, y,
// z; design coordinates), by style, with the moves counted.
struct PathLines {
  std::vector<float> rapids;
  std::vector<float> feeds;
  std::vector<float> entries;
  // The cuts going down along the way (MoveStyle::Ramp), apart from the
  // plunges only when asked (pathLines' `ramps`).
  std::vector<float> ramps;
  // The feed of each segment of the feeds, entries and ramps (as the moves
  // have it: mm per minute, a lathe's per revolution), for Color by Feed
  // (mitcad#8014).
  std::vector<float> feedRates;
  std::vector<float> entryRates;
  std::vector<float> rampRates;
  int moves = 0;
  int rapidMoves = 0;
  int feedMoves = 0;
  int entryMoves = 0;
  int rampMoves = 0;

  int segments() const {
    return static_cast<int>((rapids.size() + feeds.size() + entries.size() + ramps.size()) / 6);
  }
};

// The style of a move from `from` to `to` (work coordinates): a rapid
// whatever its way, a cut that ends lower than it starts a ramp when it
// goes along the way (an arc always: a whole turn of a helix ends over its
// start) and
// else an entry (a plunge), any other cut a feed.
MoveStyle styleOf(const QString& kind, const Point3& from, const Point3& to);

// The points of an arc move (work coordinates) after `from`, ending at
// `to`: about `center` (X and Y) in the XY plane, counter-clockwise when
// `ccw`, Z going evenly from `from`'s to `to`'s (a helix); `to` equal to
// `from` in X and Y is a full turn. At most 5 degrees apart.
std::vector<Point3> arcPoints(const Point3& from, const Point3& to, const std::array<double, 2>& center, bool ccw);

// The segments of a toolpath's moves (`cam_toolpaths`' `toolpath.moves`),
// starting where the tool is (`at`, work coordinates; none: the first
// move's end, its way there not drawn), which is left where the last move
// ends. The ramps are drawn apart from the plunges only when `ramps` (a
// milling setup's toolpaths, mitcad#3017); else they are entries, as a
// lathe's toolpaths and the points profiles always were.
PathLines pathLines(const QJsonArray& moves, const WorkFrame& frame, std::optional<Point3>& at, bool ramps = false);

// Color by Feed (mitcad#8014): the feeds that have a color of their own (mm
// per minute), the slowest first: every feed there is, or with more than
// kColors of them that many evenly from the slowest to the fastest.
struct FeedScale {
  static constexpr std::size_t kColors = 12;
  std::vector<double> feeds;

  static FeedScale of(std::vector<double> rates);
  // The feed `rate` is shown as (the nearest).
  std::size_t stepOf(double rate) const;
  // Where a step is on the color scale: 0 the slowest, 1 the fastest.
  double share(std::size_t step) const;
};

// The different feeds of these lines' cuts, added to `rates`.
void addRates(const PathLines& lines, std::vector<double>& rates);

// An operation's lines as the view keeps them (mitcad#6622): of the
// toolpath with the fingerprint `generated`, in the work frame `frame`,
// from where the tool was then (`start`, work coordinates; none: the
// setup's first toolpath) to its last point (`end`), where the next
// operation's first rapid starts.
struct KeptToolpath {
  QString generated;
  WorkFrame frame;
  std::optional<Point3> start;
  std::optional<Point3> end;
  PathLines lines;
};

// Per operation id, the newest first, at most three.
using KeptToolpaths = QHash<int, QList<KeptToolpath>>;

// An operation whose toolpath is up to date: its id and the fingerprint
// Generate recorded.
struct GeneratedOperation {
  int id = 0;
  QString generated;
};

// Brings `kept` up to date with a setup's up-to-date operations, in the
// setup's order (`frame`: its work frame). `read` gives the
// `cam_toolpaths` answer of the operations asked, and is asked only for
// those without lines of their fingerprint in that frame, then for those
// whose lines start where the tool no longer is: the operation before
// ends elsewhere, or is another one since a reorder. The lines are the
// ones reading every operation would give. Gives the operations whose
// moves were read, in the setup's order; what `read` throws comes out
// with `kept` as it was.
QList<int> keepToolpaths(const QList<GeneratedOperation>& operations, const WorkFrame& frame,
                         const std::function<QJsonObject(const QJsonArray& ids)>& read, KeptToolpaths& kept);

// The kept lines of an operation with this fingerprint; null: none.
const KeptToolpath* keptToolpath(const KeptToolpaths& kept, int operation, const QString& generated);

// Whether a setup (of `cam_setups`) plays in Simulate's own window, which
// draws the moves of `cam_toolpaths` itself: a lathe setup with an
// operation of a live tool or on the sub-spindle that is not suppressed.
bool playsMillTurn(const QJsonObject& setup);

// Whether an operation of `cam_toolpaths` has a toolpath with moves: their
// list, or their number (asked with `"moves": false`).
bool hasMoves(const QJsonObject& operation);

// A place of the tool tip along a setup's toolpaths, for Simulate: where
// (design coordinates), in which operation (its index in the playback's
// operations) and at which of its moves; where in the work coordinates
// too (the turret drawn round it, mitcad#2412).
struct PlaybackPoint {
  Point3 at{0.0, 0.0, 0.0};
  int operation = 0;
  int move = 0;
  Point3 work{0.0, 0.0, 0.0};
  // Simulate's readouts (mitcad#3629): the tool tip in the coordinates
  // the program has at this place (its work offset's: on a lathe's
  // sub-spindle the sub-spindle's, not the drawn ones), and the feed of
  // the move that brings the tool here (mm per minute, or per revolution
  // where the operation says so), none on a rapid.
  Point3 program{0.0, 0.0, 0.0};
  std::optional<double> feed;
};

// The tool tip's places along the moves (arcs at most 5 degrees apart),
// appended to `points`; `at` as for pathLines.
void appendPlayback(const QJsonArray& moves, const WorkFrame& frame, int operation, std::optional<Point3>& at,
                    std::vector<PlaybackPoint>& points);

// The same for one operation of `cam_toolpaths` (mitcad#3629): its
// `toolpath.moves` drawn, each place's move its source move where the
// operation has `source_moves` (a lathe's arcs and a live tool's unrolled
// moves drawn as short lines are one move each), the program's
// coordinates from `work_toolpath` where it has them (a lathe's
// sub-spindle), the feeds with them. Gives the number of source moves.
int appendPlayback(const QJsonObject& operation, const WorkFrame& frame, int index, std::optional<Point3>& at,
                   std::vector<PlaybackPoint>& points);

// The places where a move ends (mitcad#3629, Simulate's Next Move): the
// last place of each run of places with the same operation and move, in
// order; the playback's last place always among them.
std::vector<int> moveEnds(const std::vector<PlaybackPoint>& points);

// Where Next Move takes the slider from `index`: the next move end after
// it (the end of the move it is part way along, else the end of the next
// move, across operations), the last place at the end.
int nextMoveEnd(const std::vector<int>& ends, int index, int last);

// How many places Play moves the slider on at a step of its timer for a
// playback of `points` places at `rate` times the normal pace (mitcad#3629;
// at 1 about 660 steps from start to end, as before): whole places, the
// part of a place left over kept in `carry` for the next step.
int playbackAdvance(int points, double rate, double& carry);

// The playback rates Simulate offers, the normal pace (1) among them.
const std::vector<double>& playbackRates();

// The holder and the spindle body above a milling tool as one cylinder
// (the machine's spindle nose, mitcad#3629), as Simulate draws it: from
// the gauge line `toolLength` above the tip `tip` along `axis` (design
// coordinates), `length` up, `diameter` across; two circles and four
// lines between them, segments in the design's coordinates. Empty
// without a diameter or a length.
std::vector<float> spindleNoseLines(const Point3& tip, const Point3& axis, double toolLength, double diameter,
                                    double length);

// The spindle's speed (rpm) of a lathe operation's `spindle` (`{kind:
// rpm, rpm}`, or `{kind: css, surface_speed, max_rpm}`: the constant
// surface speed in m/min at the tool's `radius`, mm, never over the
// limit), mitcad#3629; none for anything else.
std::optional<double> latheSpindleRpm(const QJsonObject& spindle, double radius);

// A setup's estimated run time (mitcad#3629) from `cam_toolpaths`'
// operations: the sum of the `duration`s (minutes) of the operations with
// a toolpath, partial when one of them has an `error`.
struct RunTime {
  double minutes = 0.0;
  bool partial = false;
};
RunTime runTimeOf(const QJsonArray& operations);

// What the 3D view draws (OcctViewer::setCamToolpaths): groups of
// segments by their look, and the tool where Simulate has it. Empty: none.
struct ToolpathScene {
  enum class Look {
    Rapid,        // dashed, thin
    Feed,         // solid
    Entry,        // solid, the entries' colour
    Stale,        // an operation out of date: dotted, muted
    Current,      // the current operation's cuts: thicker, the selection's colour
    CurrentRapid, // its rapids
    Profile,      // a lathe setup's points profile shown (mitcad#2767): faint, dash-dot, geometry not a cut
    Ramp,         // solid, the ramps' colour: cuts going down along the way (mitcad#3017)
    CurrentEntry, // the current operation's plunges: the entries' colour, over its cuts (S4b)
    CurrentRamp,  // the current operation's ramps: the ramps' colour, over its cuts (S4b)
    ByFeed,       // Color by Feed: solid, the colour of the group's share of the scale (mitcad#8014)
  };
  struct Group {
    Look look = Look::Feed;
    std::vector<float> segments;
    double share = 0.0; // ByFeed: FeedScale::share
  };
  // The tool as a cylinder: its tip, its axis (up, out of the material),
  // its diameter and the length drawn. Not drawn as lines when Simulate
  // draws it as solids (`lines` false, S4a); its tip marked with a cross
  // when the programmed point is shown (`point`).
  struct Tool {
    Point3 tip{0.0, 0.0, 0.0};
    Point3 axis{0.0, 0.0, 1.0};
    double diameter = 0.0;
    double length = 0.0;
    bool lines = true;
    bool point = false;
  };
  std::vector<Group> groups;
  std::optional<Tool> tool;
  // The machine's parts Simulate draws where they are as the tool cuts
  // (mitcad#2405: a lathe's sub-spindle; mitcad#2412: its zones, its
  // turret), as segments (six numbers each, design coordinates); not
  // counted in the log line.
  std::vector<float> machine;
  // A place Simulate points at (S6-3: the worst leftover or gouge framed),
  // as segments; the log line names them and the middle of their box.
  std::vector<float> marks;

  // Nothing to draw: no segment, no tool, no machine's part and no mark.
  bool empty() const;
  // All but the groups: what moves or changes while the lines stay (S4d),
  // which the view draws as an object of its own (mitcad#6619).
  ToolpathScene moving() const;
  // "CAM toolpath overlay: 3 groups, 412 segments (rapid 40, feed 300,
  // entry 72); profile 8; tool at 10, 20, 5; marks 3 at 12, 8, -2" (profile
  // only while points profiles are drawn, marks only while a place is
  // marked), "CAM toolpath overlay: none": the view's log line (UI tests).
  QString log() const;
};

// The cuts of these lines by their feeds: a group for each step of `scale`
// that has some.
std::vector<ToolpathScene::Group> groupsByFeed(const std::vector<const PathLines*>& lines, const FeedScale& scale);

// "Contour 1: 120 moves (rapid 12, feed 96, entry 12), 118 segments": an
// operation's line of the log.
QString pathLinesLog(const QString& name, const PathLines& lines);

// "Contour 1 from 0, 0, 5 to 40, 30, 15, 118 segments" ("from none": the
// setup's first toolpath): where kept lines start and end (work
// coordinates), for the log.
QString toolpathLinkLog(const QString& name, const KeptToolpath& kept);

// A number for the log, without trailing zeros ("12.5", "3").
QString shortNumber(double value);

// Whether an operation panel's operation would come on the main spindle
// after the sub-spindle's in a lathe setup (mitcad#2392), which Generate
// refuses: none when it is on the sub-spindle (`sub`); the operation
// `edited` (its id) where it is in `setup`'s `operations` (each `id`,
// `sub_spindle`, `suppressed`), a new one or one moved in from another
// setup last.
bool mainAfterSub(const QJsonObject& setup, int edited, bool sub);

// A lathe's sub-spindle as Simulate draws it (mitcad#2405): the
// `sub_spindle` of `cam_simulate`, its `outline` (parts, each `[behind,
// radius]` points along the spindle axis behind its jaws' face) revolved
// about the work Z with its jaws' face at work Z `face`: a circle at each
// point and four lines between a part's points, as segments in the
// design's coordinates. Empty without an outline.
std::vector<float> subSpindleLines(const QJsonObject& subSpindle, double face, const WorkFrame& frame);

// Where `cam_simulate`'s `sub_spindle` has its jaws' face (work Z, on the
// part where the view draws it) while the operation `operation` (its id)
// cuts; none where that is not known or the operation is not listed.
std::optional<double> subSpindleFace(const QJsonObject& subSpindle, int operation);

// The entry of the operation `operation` (its `id`) in a list of
// `cam_simulate`'s per operation (`zones`, `turret`, mitcad#2412); empty
// when it is not listed.
QJsonObject operationEntry(const QJsonArray& list, int operation);

// A lathe's zones as Simulate draws them (mitcad#2412): `cam_simulate`'s
// `zones` of one operation (each `{name, moving, min, max}`, work
// coordinates where the view draws the operation) as boxes of twelve
// edges, a zone without depth in Y as the rectangle of its four, in the
// design's coordinates.
std::vector<float> zoneLines(const QJsonArray& zones, const WorkFrame& frame);

// The turret's body round the tool as Simulate draws it (mitcad#2412):
// `cam_simulate`'s `turret` entry of one operation (`x` and `z` from the
// tool's point, X along `x_axis` in the work X and Y, or away from the
// spindle axis through the tool where it is null; Z along the work Z) as
// the rectangle of its four edges round the tool at `tip` (work
// coordinates), in the design's coordinates. Empty without `x` and `z`.
std::vector<float> turretLines(const QJsonObject& turret, const Point3& tip, const WorkFrame& frame);

} // namespace mitcad::cam
