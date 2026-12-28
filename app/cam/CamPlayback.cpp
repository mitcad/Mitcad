// SPDX-License-Identifier: MIT
// Simulate's player for milling setups (CamPlayback.hpp).
#include "CamPlayback.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QLocale>

#include "../framework/LengthUnits.hpp"

namespace mitcad::cam {
namespace {

// Times this close are the same (seconds).
constexpr double kSame = 1e-6;

QString tr(const char* text) { return QCoreApplication::translate("mitcad::cam", text); }

Point3 point(const QJsonValue& value) {
  const QJsonArray a = value.toArray();
  return {a.at(0).toDouble(), a.at(1).toDouble(), a.at(2).toDouble()};
}

QString grouped(double value) { return QLocale().toString(std::round(value), 'f', 0); }

QString spindleText(double rpm) { return unitsJoined(tr("S %1 rpm"), "1").arg(grouped(rpm)); }

// A coordinate in the program's unit: three decimals of a millimetre, four
// of an inch.
QString coordinate(double millimetres, const QString& unit) {
  return QString::number(millimetres / lengthUnitSize(unit), 'f', millimetreUnit(unit) ? 3 : 4);
}

QString coordinates(const Point3& p, const QString& unit) {
  return QStringLiteral("X %1  Y %2  Z %3").arg(coordinate(p[0], unit), coordinate(p[1], unit), coordinate(p[2], unit));
}

// A lathe's: X as the program writes it, a diameter.
QString latheCoordinates(const Point3& p, const QString& unit) {
  return QStringLiteral("X %1 (Ø)  Z %2").arg(coordinate(2.0 * p[0], unit), coordinate(p[2], unit));
}

} // namespace

PlayerTimeline PlayerTimeline::of(const QJsonObject& timeline) {
  PlayerTimeline out;
  out.turning = timeline.value(QStringLiteral("turning")).toBool();
  out.total = timeline.value(QStringLiteral("total")).toDouble();
  out.toolChanges = timeline.value(QStringLiteral("tool_changes")).toInt();
  out.operatorStops = timeline.value(QStringLiteral("operator_stops")).toInt();
  if (timeline.value(QStringLiteral("machine_origin")).isArray()) {
    out.machineOrigin = point(timeline.value(QStringLiteral("machine_origin")));
  }
  int first = 0;
  for (const QJsonValue& value : timeline.value(QStringLiteral("operations")).toArray()) {
    const QJsonObject op = value.toObject();
    TimedOperation timed;
    timed.id = op.value(QStringLiteral("id")).toInt();
    timed.name = op.value(QStringLiteral("name")).toString();
    const QJsonObject tool = op.value(QStringLiteral("tool")).toObject();
    timed.tool = tool.value(QStringLiteral("number")).toInt();
    timed.toolName = tool.value(QStringLiteral("name")).toString();
    timed.spindleRpm = op.value(QStringLiteral("spindle_rpm")).toDouble();
    timed.start = op.value(QStringLiteral("start")).toDouble();
    timed.first = first;
    const int index = static_cast<int>(out.operations.size());
    const QJsonArray moves = op.value(QStringLiteral("moves")).toArray();
    // [start, duration, kind, feed, x, y, z]
    for (int k = 0; k < moves.size(); ++k) {
      const QJsonArray m = moves.at(k).toArray();
      TimedMove timedMove;
      timedMove.start = m.at(0).toDouble();
      timedMove.duration = m.at(1).toDouble();
      timedMove.kind = m.at(2).toString();
      timedMove.feed = m.at(3).toDouble();
      timedMove.to = {m.at(4).toDouble(), m.at(5).toDouble(), m.at(6).toDouble()};
      // Turning: [.., rpm, feed per rev], null for a rapid.
      timedMove.rpm = m.at(7).toDouble();
      timedMove.perRev = m.at(8).toDouble();
      timedMove.operation = index;
      timedMove.move = k;
      out.moves.push_back(timedMove);
    }
    timed.moves = static_cast<int>(moves.size());
    timed.end = moves.isEmpty() ? timed.start : out.moves.back().start + out.moves.back().duration;
    first += timed.moves;
    out.operations.push_back(timed);
  }
  for (const QJsonValue& value : timeline.value(QStringLiteral("events")).toArray()) {
    const QJsonObject e = value.toObject();
    TimedEvent event;
    event.kind = e.value(QStringLiteral("kind")).toString();
    event.start = e.value(QStringLiteral("start")).toDouble();
    event.duration = e.value(QStringLiteral("duration")).toDouble();
    event.tool = e.value(QStringLiteral("tool")).toInt();
    event.name = e.value(QStringLiteral("name")).toString();
    event.change = e.value(QStringLiteral("change")).toString();
    event.rpm = e.value(QStringLiteral("rpm")).toDouble();
    event.z = e.value(QStringLiteral("z")).toDouble();
    if (e.value(QStringLiteral("to")).isArray()) {
      event.to = point(e.value(QStringLiteral("to")));
    }
    out.events.push_back(event);
  }
  return out;
}

PlayerPlace PlayerTimeline::at(double time) const {
  PlayerPlace place;
  place.time = std::clamp(time, 0.0, total);
  const int count = static_cast<int>(moves.size());
  // The last move starting at or before the time (of moves starting at
  // the same time, the last: those before it take no time).
  const auto after = std::upper_bound(moves.begin(), moves.end(), place.time + kSame,
                                      [](double t, const TimedMove& m) { return t < m.start; });
  const int last = static_cast<int>(after - moves.begin()) - 1;
  if (last >= 0) {
    const TimedMove& m = moves.at(static_cast<std::size_t>(last));
    if (place.time < m.start + m.duration - kSame) {
      place.done = last;
      place.fraction = m.duration > 0.0 ? std::clamp((place.time - m.start) / m.duration, 0.0, 1.0) : 0.0;
      place.operation = m.operation;
      place.move = m.move;
    } else {
      place.done = last + 1;
    }
  }
  if (place.move < 0) {
    place.atEnd = place.done >= count && place.time >= total - kSame;
    // Between moves: what goes on, and the operation next (or the last);
    // at the very end nothing (a last retract taking no time ends there).
    for (int k = 0; !place.atEnd && k < static_cast<int>(events.size()); ++k) {
      const TimedEvent& e = events.at(static_cast<std::size_t>(k));
      // One taking no time (a tool change, counted not timed) at its
      // very time: the transport's tool change jumps land there.
      const bool during = place.time < e.start + e.duration - kSame ||
                          (e.duration <= 0.0 && std::abs(place.time - e.start) <= kSame);
      if (place.time + kSame >= e.start && during) {
        place.event = k;
        break;
      }
    }
    if (place.done < count) {
      place.operation = moves.at(static_cast<std::size_t>(place.done)).operation;
    } else {
      place.operation = count > 0 ? moves.back().operation : -1;
    }
  }
  return place;
}

double PlayerTimeline::nextMove(double time) const {
  for (const TimedMove& m : moves) {
    if (m.start > time + kSame) {
      return m.start;
    }
  }
  return total;
}

double PlayerTimeline::previousMove(double time) const {
  for (auto m = moves.rbegin(); m != moves.rend(); ++m) {
    if (m->start < time - kSame) {
      return m->start;
    }
  }
  return 0.0;
}

double PlayerTimeline::nextOperation(double time) const {
  for (const TimedOperation& op : operations) {
    if (op.moves > 0 && op.start > time + kSame) {
      return op.start;
    }
  }
  return total;
}

double PlayerTimeline::previousOperation(double time) const {
  for (auto op = operations.rbegin(); op != operations.rend(); ++op) {
    if (op->moves > 0 && op->start < time - kSame) {
      return op->start;
    }
  }
  return 0.0;
}

double PlayerTimeline::nextToolChange(double time) const {
  for (const TimedEvent& e : events) {
    if (e.kind == QStringLiteral("tool_change") && e.start > time + kSame) {
      return e.start;
    }
  }
  return total;
}

double PlayerTimeline::previousToolChange(double time) const {
  for (auto e = events.rbegin(); e != events.rend(); ++e) {
    if (e->kind == QStringLiteral("tool_change") && e->start < time - kSame) {
      return e->start;
    }
  }
  return 0.0;
}

QString timeText(double seconds) {
  // Tenths, rounded down so that the end shows only at the end.
  const long long tenths = static_cast<long long>(std::floor(std::max(0.0, seconds) * 10.0 + 1e-6));
  const long long whole = tenths / 10;
  const long long hours = whole / 3600;
  const long long minutes = (whole / 60) % 60;
  const long long secs = whole % 60;
  if (hours > 0) {
    return QStringLiteral("%1:%2:%3")
        .arg(hours)
        .arg(minutes, 2, 10, QLatin1Char('0'))
        .arg(secs, 2, 10, QLatin1Char('0'));
  }
  return QStringLiteral("%1:%2.%3").arg(minutes).arg(secs, 2, 10, QLatin1Char('0')).arg(tenths % 10);
}

PlayerReadout readout(const PlayerTimeline& timeline, const PlayerPlace& place, const Point3& tip,
                      const QString& unit) {
  PlayerReadout out;
  out.unit = unit;
  out.time = QStringLiteral("%1 / %2").arg(timeText(place.time), timeText(timeline.total));
  if (timeline.toolChanges > 0) {
    out.time += QLatin1Char(' ') +
                QCoreApplication::translate("CamPlayer", "+ %n tool change(s)", nullptr, timeline.toolChanges);
  }
  out.work = timeline.turning ? latheCoordinates(tip, unit) : coordinates(tip, unit);
  if (timeline.machineOrigin && !timeline.turning) {
    const Point3& o = *timeline.machineOrigin;
    out.machine = coordinates({tip[0] + o[0], tip[1] + o[1], tip[2] + o[2]}, unit);
  } else {
    out.machine = QStringLiteral("—");
  }
  out.feed = QStringLiteral("—");
  out.spindle = QStringLiteral("—");
  const TimedOperation* op = place.operation >= 0 && place.operation < static_cast<int>(timeline.operations.size())
                                 ? &timeline.operations.at(static_cast<std::size_t>(place.operation))
                                 : nullptr;
  const TimedEvent* event = place.event >= 0 ? &timeline.events.at(static_cast<std::size_t>(place.event)) : nullptr;
  if (op != nullptr) {
    out.tool = QStringLiteral("T%1 %2").arg(op->tool).arg(op->toolName).trimmed();
    out.operation = place.move >= 0 ? tr("%1, move %2 of %3").arg(op->name).arg(place.move + 1).arg(op->moves)
                                    : op->name;
  }
  const bool changing = event != nullptr && event->kind == QStringLiteral("tool_change");
  if (op != nullptr && op->spindleRpm > 0.0 && !changing) {
    out.spindle = spindleText(op->spindleRpm);
  }
  if (place.move >= 0) {
    const TimedMove& m = timeline.moves.at(static_cast<std::size_t>(place.done));
    const QString feed = roundedFeedInUnit(m.feed, unit);
    if (m.kind == QStringLiteral("rapid")) {
      out.feed = tr("Rapid %1").arg(feed);
      out.action = tr("Rapid");
    } else {
      out.feed = m.perRev > 0.0 ? tr("F %1 (%2)").arg(feedPerTurnInUnit(m.perRev, unit), feed) : tr("F %1").arg(feed);
      out.action = m.kind == QStringLiteral("plunge")   ? tr("Plunge")
                   : m.kind == QStringLiteral("arc")    ? tr("Arc")
                   : m.kind == QStringLiteral("thread") ? tr("Thread")
                                                        : tr("Feed");
    }
    // Turning: the spindle's speed there (a constant surface speed's
    // changes with the radius).
    if (m.rpm > 0.0) {
      out.spindle = spindleText(m.rpm);
    }
  } else if (event != nullptr) {
    if (changing) {
      out.tool = QStringLiteral("T%1 %2").arg(event->tool).arg(event->name).trimmed();
      out.action = event->change == QStringLiteral("manual") ? tr("Tool change (by hand: the program stops)")
                                                             : tr("Tool change");
    } else if (event->kind == QStringLiteral("spin_up")) {
      out.spindle = spindleText(event->rpm);
      out.action = tr("Spindle speeding up");
    } else if (event->kind == QStringLiteral("retract")) {
      out.action = tr("Retract");
    } else if (event->kind == QStringLiteral("park")) {
      out.action = tr("Park");
    } else if (event->kind == QStringLiteral("reposition")) {
      out.action = tr("To the tool change position");
    }
  } else if (place.atEnd) {
    out.action = tr("End");
    out.spindle = QStringLiteral("—");
  } else if (place.done == 0) {
    out.action = tr("Start");
  }
  return out;
}

Point3 tipAt(const PlayerTimeline& timeline, const PlayerPlace& place, const Point3& answered) {
  if (place.move >= 0) {
    return answered;
  }
  const int count = static_cast<int>(timeline.moves.size());
  // Where the last move ended (none before the first: the model's).
  const bool started = place.done > 0 && place.done <= count;
  Point3 at = started ? timeline.moves.at(static_cast<std::size_t>(place.done - 1)).to : answered;
  const double lastEnd =
      started ? timeline.moves.at(static_cast<std::size_t>(place.done - 1)).start +
                    timeline.moves.at(static_cast<std::size_t>(place.done - 1)).duration
              : 0.0;
  // The events since the last move up to the time, in order: each takes
  // the tool on.
  for (const TimedEvent& e : timeline.events) {
    if (e.start > place.time + kSame) {
      break;
    }
    if (e.start + kSame < lastEnd) {
      continue;
    }
    const double f =
        e.duration > 0.0 ? std::clamp((place.time - e.start) / e.duration, 0.0, 1.0) : (place.time >= e.start ? 1.0 : 0.0);
    if (e.kind == QStringLiteral("retract")) {
      at[2] += (e.z - at[2]) * f;
    } else if (e.kind == QStringLiteral("reposition") && e.to) {
      for (int k = 0; k < 3; ++k) {
        at[k] += ((*e.to)[k] - at[k]) * f;
      }
    }
  }
  // After a tool change the model's place (above the next operation's
  // first point, or the change position): where the next move starts.
  if (place.event >= 0) {
    const TimedEvent& e = timeline.events.at(static_cast<std::size_t>(place.event));
    if (e.kind == QStringLiteral("tool_change") || e.kind == QStringLiteral("spin_up")) {
      return answered;
    }
  } else if (!place.atEnd && place.done < count) {
    return answered;
  }
  return at;
}

QString playerLog(const PlayerTimeline& timeline, const PlayerPlace& place) {
  QString what;
  if (place.atEnd) {
    what = QStringLiteral("end");
  } else if (place.operation >= 0) {
    const TimedOperation& op = timeline.operations.at(static_cast<std::size_t>(place.operation));
    if (place.move >= 0) {
      what = QStringLiteral("%1, move %2 of %3").arg(op.name).arg(place.move + 1).arg(op.moves);
    } else if (place.done >= op.first + op.moves) {
      what = QStringLiteral("%1, after its last move").arg(op.name);
    } else {
      what = QStringLiteral("%1, before move %2").arg(op.name).arg(place.done - op.first + 1);
    }
  }
  return QStringLiteral("CAM player at %1 s of %2: %3")
      .arg(QString::number(place.time, 'f', 1), QString::number(timeline.total, 'f', 1), what);
}

std::vector<PlayerProblem> problemsOf(const QJsonArray& problems, const PlayerTimeline& timeline) {
  std::vector<PlayerProblem> out;
  const int count = static_cast<int>(timeline.moves.size());
  for (const QJsonValue& value : problems) {
    const QJsonObject p = value.toObject();
    PlayerProblem problem;
    problem.kind = p.value(QStringLiteral("kind")).toString();
    problem.message = p.value(QStringLiteral("message")).toString();
    problem.index = p.value(QStringLiteral("index")).toInt(-1);
    problem.last = std::max(problem.index, p.value(QStringLiteral("last")).toInt(problem.index));
    if (problem.index < 0 || problem.last >= count) {
      continue;
    }
    const TimedMove& first = timeline.moves.at(static_cast<std::size_t>(problem.index));
    const TimedMove& last = timeline.moves.at(static_cast<std::size_t>(problem.last));
    problem.time = first.start;
    problem.end = last.start + last.duration;
    out.push_back(problem);
  }
  return out;
}

QJsonArray withLoosePieces(const QJsonArray& problems, const QJsonArray& pieces) {
  std::vector<QJsonObject> all;
  for (const QJsonValue& value : problems) {
    all.push_back(value.toObject());
  }
  for (const QJsonValue& value : pieces) {
    QJsonObject piece = value.toObject();
    piece.insert(QStringLiteral("kind"), QStringLiteral("loose"));
    piece.insert(QStringLiteral("index"), piece.value(QStringLiteral("index")).toInt(0));
    all.push_back(piece);
  }
  std::stable_sort(all.begin(), all.end(), [](const QJsonObject& a, const QJsonObject& b) {
    return a.value(QStringLiteral("index")).toInt() < b.value(QStringLiteral("index")).toInt();
  });
  QJsonArray out;
  for (const QJsonObject& problem : all) {
    out.append(problem);
  }
  return out;
}

} // namespace mitcad::cam
