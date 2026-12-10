// SPDX-License-Identifier: MIT
#pragma once

// Which of a machine's tools a milling operation's panel offers and starts
// with (mitcad#2590, GitHub mitcad/Mitcad#748; app/COMMANDS.md "The CNC
// group"): the cutters its toolpath's generator takes (core/cam/src/ops:
// `check_mill` and `check_cutter` of the 2.5-axis operations,
// `SurfaceCutter::of_tool` of the finishing). Tools are the `cam_machines`
// query's (`number`, `name`, `shape.kind`: `flat`, `ball`, `bull`, `drill`,
// `chamfer`, `engraver`, `countersink`, the other milling kinds and the
// lathe's tools). Plain Qt Core: no panel, no
// model.

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace mitcad::cam {

// The cutters an operation takes.
enum class Cutters {
  Any,           // Drill: every tool (it starts with a drill)
  EndMill,       // a flat or bull nose end mill
  EndMillOrVBit, // Contour on the line: also an engraving cutter or a chamfer mill
  Finishing,     // a flat, ball or bull nose end mill
  VBit,          // 2D Chamfer: a chamfer mill or an engraving cutter
};

// The cutters of an operation of `type` (the model's kind: `facing`,
// `contour`, `pocket`, ...) whose contour runs on `side` (`outside`,
// `inside`, `on`; other kinds ignore it).
Cutters cuttersOf(const QString& type, const QString& side);

// Whether `tool` is one of `cutters`.
bool toolFits(const QJsonObject& tool, Cutters cutters);

// Whether `tool` is an engraving cutter or a chamfer mill.
bool isVBit(const QJsonObject& tool);

// The tool of `number` among `tools`; empty when there is none.
QJsonObject toolOf(const QJsonArray& tools, int number);

// The tools the panel offers, in the machine's order: those of `cutters`,
// and the one of `current` too when it does not fit (a saved operation's,
// kept in sight to be replaced).
QJsonArray offeredTools(const QJsonArray& tools, Cutters cutters, int current);

// The number (as text) of the tool an operation starts with: a drill for
// Drill (else the first tool), a ball end mill for the finishing when there
// is one, else the first tool that fits; empty when none fits.
QString defaultTool(const QJsonArray& tools, const QString& type, const QString& side);

// Rest Machining's Bigger Tool (mitcad#2822, GitHub mitcad/Mitcad#881):
// whether `bigger` can be the tool whose leftovers a rest machining cut with
// `cutter` clears, by the rest engine's check (core/cam/src/ops/rest.rs
// `rest_paths`: a finite diameter larger than the cutter's). False when
// either is empty.
bool cutsBefore(const QJsonObject& bigger, const QJsonObject& cutter);

// The tools Bigger Tool offers for the cutter of number `cutter`, in the
// machine's order: those larger than it (cutsBefore), and the one of
// `current` too when it is not (a saved operation's, kept in sight to be
// replaced). Only `current`'s, if any, when `cutter` is not among `tools`.
QJsonArray biggerTools(const QJsonArray& tools, int cutter, int current);

} // namespace mitcad::cam
