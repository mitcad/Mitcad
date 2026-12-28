// SPDX-License-Identifier: MIT
#pragma once

// Simulate's player for milling setups (app/COMMANDS.md "The CNC group",
// docs/cam.md "Simulation playback"): the setup's timeline (`cam_timeline`)
// read once, a time on it turned into the place of the program (the moves
// done and the share of the move in flight, which `cam_playback` cuts),
// what happens then (the move or what the post writes between the
// operations), the places the transport jumps to, and the readouts' words.
// Plain Qt Core and arithmetic: no widgets, no model.

#include <optional>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include "CamToolpaths.hpp"

namespace mitcad::cam {

// A move of the program on the timeline (`cam_timeline`'s moves).
struct TimedMove {
  double start = 0.0;
  double duration = 0.0;
  int operation = 0; // index into PlayerTimeline::operations
  int move = 0;      // in its operation
  QString kind;      // rapid, line, plunge, arc, thread
  double feed = 0.0; // mm/min
  Point3 to{0.0, 0.0, 0.0};
  double rpm = 0.0;    // turning: the spindle's speed during it; 0 none
  double perRev = 0.0; // turning: the feed per revolution (a thread's lead); 0 none
};

struct TimedOperation {
  int id = 0;
  QString name;
  int tool = 0;
  QString toolName;
  double spindleRpm = 0.0;
  double start = 0.0; // its first move
  double end = 0.0;   // its last move's end
  int first = 0;      // its first move's index in the program
  int moves = 0;
};

// What the post writes between the moves: retract, tool_change, spin_up,
// park, reposition (a lathe's rapid to its tool change position, `to`).
struct TimedEvent {
  QString kind;
  double start = 0.0;
  double duration = 0.0;
  int tool = 0;
  QString name;   // a tool change's tool
  QString change; // manual, controller, program
  double rpm = 0.0;
  double z = 0.0; // a retract's height
  std::optional<Point3> to; // a reposition's end
};

// The place a time is at.
struct PlayerPlace {
  double time = 0.0;
  int done = 0;          // moves of the program done
  double fraction = 0.0; // of the next one
  int operation = -1;    // the operation of the move in flight or next; -1 none
  int move = -1;         // the move in flight in its operation; -1 between moves
  int event = -1;        // the event going on; -1 none
  bool atEnd = false;
};

struct PlayerTimeline {
  bool turning = false; // a lathe setup's: X a radius, written as a diameter
  double total = 0.0;
  int toolChanges = 0;
  int operatorStops = 0;
  std::optional<Point3> machineOrigin;
  std::vector<TimedOperation> operations;
  std::vector<TimedMove> moves;
  std::vector<TimedEvent> events;

  static PlayerTimeline of(const QJsonObject& timeline);
  bool empty() const { return moves.empty(); }

  PlayerPlace at(double time) const;
  // Where the transport jumps from `time` (the next is the end, the
  // previous the start when there is none).
  double nextMove(double time) const;
  double previousMove(double time) const;
  double nextOperation(double time) const;
  double previousOperation(double time) const;
  double nextToolChange(double time) const;
  double previousToolChange(double time) const;
};

// "1:05.3", "1:02:05": a time of the timeline.
QString timeText(double seconds);

// The readouts' words at a place, the tip in work coordinates.
struct PlayerReadout {
  QString time;      // "1:05.3 / 12:40.0 + 3 tool changes"
  QString work;      // "X 12.000  Y -3.500  Z 2.000"; a lathe's "X 24.000 (Ø)  Z -3.000"
  QString machine;   // the same in machine coordinates; "—" not known
  QString unit = QStringLiteral("mm"); // the length unit of work, machine and feed
  QString feed;      // "F 800 mm/min", "F 0.25 mm/rev (900 mm/min)", "Rapid 6,000 mm/min", "—"
  QString spindle;   // "S 9,000 rpm", "—"
  QString tool;      // "T3 6 mm end mill"
  QString operation; // "Pocket 1, move 12 of 40"
  QString action;    // "Feed", "Plunge", "Tool change (by hand)", "End"…
};
// `unit`: the length unit the program is written in, by the setup's Program
// Units ("mm" or "in", programLengthUnit of CamProgramUnits.hpp;
// mitcad#6456). In inches the coordinates have four decimals, as the
// program: "X 0.5906  Y 0.0000  Z -0.0787", "F 23.62 in/min".
PlayerReadout readout(const PlayerTimeline& timeline, const PlayerPlace& place, const Point3& tip,
                      const QString& unit = QStringLiteral("mm"));

// Where the tool is at a place: `answered`, the model's (on a move and
// before one), or between the operations where the moves and the post
// take it: up the retract from where the last move ended (milling), along
// the rapid to the change position (turning), and at the end where the
// last of them left it.
Point3 tipAt(const PlayerTimeline& timeline, const PlayerPlace& place, const Point3& answered);

// "CAM player at 12.3 s of 45.6: Pocket 1, move 12 of 40", for the UI
// tests.
QString playerLog(const PlayerTimeline& timeline, const PlayerPlace& place);

// A problem the simulation found (simulation S5, `cam_playback`'s
// problems), on the timeline: from the start of its first move to the end
// of its last.
struct PlayerProblem {
  QString kind;    // stock, rapid, gouge, spindle, feed, travel, zone; loose: a piece cut free
  QString message; // in words: "Pocket 1: the tool cuts into the part, 0.50 mm deep."
  int index = 0;   // its first move in the program
  int last = 0;    // its last move
  double time = 0.0;
  double end = 0.0;
};

// The answer's problems on the timeline, in its order; those whose moves
// the timeline has not are left out.
std::vector<PlayerProblem> problemsOf(const QJsonArray& problems, const PlayerTimeline& timeline);

// A `cam_playback` answer's `problems` with its `loose_pieces` among them, of
// kind "loose" (mitcad#7308): each at the last move of the operation that
// frees it, after that move's own problems; one free before the program at
// its first move. The model keeps them apart, as they hold no post.
QJsonArray withLoosePieces(const QJsonArray& problems, const QJsonArray& pieces);

} // namespace mitcad::cam
