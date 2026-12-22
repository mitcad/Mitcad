// SPDX-License-Identifier: MIT
// Frames along sketch lines deleted whole (browser/BuildMembers,
// mitcad#5893): the frames read from the model's build_parts answer (rows
// of `frame_kind` `lines`, by their lead), a frame found by a profile or
// by its own component, a frame deleted whole only when every profile's
// derived part goes, and its build_remove with `set` on the lead.
#include "UnitTests.hpp"
#include "browser/BuildMembers.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "build_line_frames.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A profile of a frame along sketch lines (or of a timber frame, `kind`).
QJsonObject profile(const QString& component, const QString& part, const QString& lead, const QString& kind,
                    const QString& frameComponent, const QString& frameName) {
  return QJsonObject{{QStringLiteral("component"), component},
                     {QStringLiteral("part"), part},
                     {QStringLiteral("frame"), lead},
                     {QStringLiteral("frame_kind"), kind},
                     {QStringLiteral("frame_component"), frameComponent},
                     {QStringLiteral("frame_name"), frameName}};
}

// Frame 1 (C2 to C5 in C1), Frame 2 (C7 and C8 in C6), a timber frame's
// member (C9) and a profile in no frame (C10).
QJsonArray parts() {
  const QString lines = QStringLiteral("lines");
  const QString frame1 = QStringLiteral("Frame 1");
  const QString frame2 = QStringLiteral("Frame 2");
  return QJsonArray{
      profile(QStringLiteral("C2"), QStringLiteral("F3"), QStringLiteral("C2"), lines, QStringLiteral("C1"), frame1),
      profile(QStringLiteral("C3"), QStringLiteral("F7"), QStringLiteral("C2"), lines, QStringLiteral("C1"), frame1),
      profile(QStringLiteral("C7"), QStringLiteral("F30"), QStringLiteral("C7"), lines, QStringLiteral("C6"), frame2),
      profile(QStringLiteral("C4"), QStringLiteral("F11"), QStringLiteral("C2"), lines, QStringLiteral("C1"), frame1),
      profile(QStringLiteral("C5"), QStringLiteral("F15"), QStringLiteral("C2"), lines, QStringLiteral("C1"), frame1),
      profile(QStringLiteral("C8"), QStringLiteral("F34"), QStringLiteral("C7"), lines, QStringLiteral("C6"), frame2),
      profile(QStringLiteral("C9"), QStringLiteral("F40"), QStringLiteral("C9"), QStringLiteral("timber"),
              QStringLiteral("C11"), QStringLiteral("Wall 1")),
      QJsonObject{{QStringLiteral("component"), QStringLiteral("C10")},
                  {QStringLiteral("part"), QStringLiteral("F50")},
                  {QStringLiteral("frame"), QJsonValue::Null},
                  {QStringLiteral("frame_kind"), QJsonValue::Null}}};
}

QStringList leads(const QVector<BuildLineFrame>& frames) {
  QStringList out;
  for (const BuildLineFrame& frame : frames) {
    out << frame.lead;
  }
  return out;
}

void readTests() {
  const QVector<BuildLineFrame> frames = buildLineFrames(parts());
  CHECK(leads(frames) == (QStringList{QStringLiteral("C2"), QStringLiteral("C7")}));
  if (frames.size() != 2) {
    return;
  }
  const BuildLineFrame& first = frames.at(0);
  CHECK(first.component == QStringLiteral("C1"));
  CHECK(first.name == QStringLiteral("Frame 1"));
  CHECK(first.members == (QStringList{QStringLiteral("C2"), QStringLiteral("C3"), QStringLiteral("C4"),
                                      QStringLiteral("C5")}));
  CHECK(first.parts == (QStringList{QStringLiteral("F3"), QStringLiteral("F7"), QStringLiteral("F11"),
                                    QStringLiteral("F15")}));
  // Found by a profile or by its own component; not by a timber frame's
  // member or a profile in no frame.
  const BuildLineFrame* byProfile = buildLineFrameOf(frames, QStringLiteral("C4"));
  CHECK(byProfile != nullptr && byProfile->lead == QStringLiteral("C2"));
  const BuildLineFrame* byComponent = buildLineFrameOf(frames, QStringLiteral("C6"));
  CHECK(byComponent != nullptr && byComponent->lead == QStringLiteral("C7"));
  CHECK(buildLineFrameOf(frames, QStringLiteral("C9")) == nullptr);
  CHECK(buildLineFrameOf(frames, QStringLiteral("C10")) == nullptr);
  CHECK(buildLineFrameOf(frames, QString()) == nullptr);
  CHECK(buildLineFrames({}).isEmpty());
}

void wholeTests() {
  const QVector<BuildLineFrame> frames = buildLineFrames(parts());
  // Its timeline group: every profile's derived part among the features,
  // with its other features beside them.
  const QStringList group{QStringLiteral("F1"),  QStringLiteral("F2"),  QStringLiteral("F3"),  QStringLiteral("F4"),
                          QStringLiteral("F7"),  QStringLiteral("F11"), QStringLiteral("F15"), QStringLiteral("F16")};
  CHECK(leads(wholeLineFrames(frames, group)) == QStringList{QStringLiteral("C2")});
  // Some of its profiles: none whole, they go one by one.
  CHECK(wholeLineFrames(frames, {QStringLiteral("F3"), QStringLiteral("F7")}).isEmpty());
  CHECK(wholeLineFrames(frames, {QStringLiteral("F3")}).isEmpty());
  // Both frames together.
  QStringList both = group;
  both << QStringLiteral("F30") << QStringLiteral("F34") << QStringLiteral("F50");
  CHECK(leads(wholeLineFrames(frames, both)) == (QStringList{QStringLiteral("C2"), QStringLiteral("C7")}));
  CHECK(wholeLineFrames(frames, {}).isEmpty());
  // The command: the lead with `set`.
  const QJsonObject command = buildRemoveFrameCommand(frames.at(0));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("build_remove"));
  CHECK(command.value(QStringLiteral("component")).toString() == QStringLiteral("C2"));
  CHECK(command.value(QStringLiteral("set")).toBool());
  CHECK(command.size() == 3);
}

} // namespace

int buildLineFramesTests() {
  failures = 0;
  readTests();
  wholeTests();
  return failures;
}
MITCAD_UNIT_TEST(buildLineFramesTests);
