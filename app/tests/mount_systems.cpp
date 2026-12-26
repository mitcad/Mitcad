// SPDX-License-Identifier: MIT
// The component picker's System choice from the systems of the components'
// mount frames (mitcad#3997): a grid's `system`, a foot's `systems` and a
// configured board's `system_options` beside the Build systems, so that
// one choice shows the boards and the snaps of a system and hides the
// others; a configured board shows under each system it offers, a part of
// no system under every choice (core/vcs/src/library/mounts.rs writes the
// block, core/model-tests/joints/src/mount_system_3997_tests.rs checks the
// model's side).
#include "UnitTests.hpp"
#include "library/MountFrames.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMap>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "mount_systems.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonArray parse(const char* text) { return QJsonDocument::fromJson(QByteArray(text)).array(); }

// The components a picker lists, by id: their systems as the picker reads
// them from a manifest's `build` systems text and `mounts` block.
QMap<QString, QString> listed() {
  QMap<QString, QString> parts;
  parts.insert(QStringLiteral("board-lite"),
               pickerSystems(QString(), mountSystemsOf(parse(R"([
      {"name": "openGrid", "kind": "grid", "pitch": [28, 28], "cells": [3, 2], "system": "openGrid Lite"},
      {"name": "LeftEdge", "kind": "face"}])"))));
  parts.insert(QStringLiteral("board-full"),
               pickerSystems(QString(), mountSystemsOf(parse(R"([
      {"name": "openGrid", "kind": "grid", "pitch": [28, 28], "cells": [3, 2], "system": "openGrid"}])"))));
  // A board whose System parameter chooses its system: each of them.
  parts.insert(QStringLiteral("board-configured"),
               pickerSystems(QString(), mountSystemsOf(parse(R"([
      {"name": "openGrid", "kind": "grid", "pitch": [28, 28], "cells": [3, 2], "system": "openGrid",
       "system_options": ["openGrid", "openGrid Lite", "openGrid Heavy"]}])"))));
  parts.insert(QStringLiteral("snap-lite"),
               pickerSystems(QString(), mountSystemsOf(parse(R"([
      {"name": "Snap", "kind": "foot", "footprint": [1, 1], "pitch": [28, 28], "systems": ["openGrid Lite"]}])"))));
  parts.insert(QStringLiteral("snap-full"),
               pickerSystems(QString(), mountSystemsOf(parse(R"([
      {"name": "Snap", "kind": "foot", "footprint": [1, 1], "pitch": [28, 28],
       "systems": ["openGrid", "OPENGRID HEAVY"]}])"))));
  // A foot without systems fits any grid: it shows under every choice.
  parts.insert(QStringLiteral("hook"),
               pickerSystems(QString(), mountSystemsOf(parse(R"([
      {"name": "Snap", "kind": "foot", "footprint": [1, 1], "pitch": [28, 28]}])"))));
  // A Build profile of the slot system B8 (Part::systemText).
  parts.insert(QStringLiteral("profile-b8"), pickerSystems(QStringLiteral("B8 30"), {}));
  return parts;
}

// The ids the choice shows.
QStringList shown(const QString& chosen) {
  QStringList ids;
  const QMap<QString, QString> parts = listed();
  for (auto it = parts.constBegin(); it != parts.constEnd(); ++it) {
    if (systemChoiceShows(it.value(), chosen)) {
      ids << it.key();
    }
  }
  return ids;
}

} // namespace

int mountSystemsTests() {
  // The block's systems, each once and case aside, in its order.
  const QStringList systems = mountSystemsOf(parse(R"([
      {"name": "grid", "kind": "grid", "system": "openGrid", "system_options": ["openGrid", "openGrid Lite"]},
      {"name": "foot", "kind": "foot", "systems": ["OpenGrid Heavy", " openGrid lite "]},
      {"name": "base", "kind": "face"}])"));
  CHECK(systems == (QStringList{QStringLiteral("openGrid"), QStringLiteral("openGrid Lite"),
                                QStringLiteral("OpenGrid Heavy")}));
  CHECK(mountSystemsOf(QJsonValue()).isEmpty());
  CHECK(mountSystemsOf(parse(R"([{"name": "base", "kind": "face"}])")).isEmpty());
  // Build systems first, then the frames', each once.
  CHECK(pickerSystems(QStringLiteral("B8 30, I5 20"), {QStringLiteral("openGrid"), QStringLiteral("b8 30")}) ==
        QStringLiteral("B8 30, I5 20, openGrid"));
  CHECK(pickerSystems(QString(), {}).isEmpty());

  // openGrid Lite: the Lite board, the Lite snap, the configured board
  // and the part of no system; not the openGrid board, its snap or the
  // profile.
  CHECK(shown(QStringLiteral("openGrid Lite")) ==
        (QStringList{QStringLiteral("board-configured"), QStringLiteral("board-lite"), QStringLiteral("hook"),
                     QStringLiteral("snap-lite")}));
  // openGrid Heavy, written in another case by the snap.
  CHECK(shown(QStringLiteral("openGrid Heavy")) ==
        (QStringList{QStringLiteral("board-configured"), QStringLiteral("hook"), QStringLiteral("snap-full")}));
  CHECK(shown(QStringLiteral("openGrid")) ==
        (QStringList{QStringLiteral("board-configured"), QStringLiteral("board-full"), QStringLiteral("hook"),
                     QStringLiteral("snap-full")}));
  // The slot system B8 as before: the profile and the part of no system.
  CHECK(shown(QStringLiteral("B8 30")) == (QStringList{QStringLiteral("hook"), QStringLiteral("profile-b8")}));
  // All systems: everything.
  CHECK(shown(QString()).size() == listed().size());

  // A slot profile of Build (no `mounts`, its frames `build.frames`) goes in
  // at the origin on Place Component's card, not placed by frames
  // (mitcad#6923); a board is placed by its frames.
  const QJsonObject profile = QJsonDocument::fromJson(QByteArray(R"({
      "id": "profile-b8", "name": "Profile 30x30 B8",
      "build": {"role": "profile", "system": {"type": "B", "slot": 8, "grid": 30},
                "frames": [{"name": "end_a"}, {"name": "slot_x+_1"}]}})"))
                                  .object();
  CHECK(!insertPlacesByFrames(profile.value(QStringLiteral("mounts"))));
  CHECK(mountSystemsOf(profile.value(QStringLiteral("mounts"))).isEmpty());
  CHECK(insertPlacesByFrames(parse(R"([{"name": "openGrid", "kind": "grid", "system": "openGrid"}])")));
  return failures;
}
MITCAD_UNIT_TEST(mountSystemsTests);
