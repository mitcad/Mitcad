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
#include <QList>
#include <QString>
#include <QStringList>

namespace mitcad::cam {

// The cutters an operation takes.
enum class Cutters {
  Any,           // Drill: every tool (it starts with a drill)
  EndMill,       // a flat or bull nose end mill
  Facing,        // Facing: a flat or bull nose end mill or a face mill
  EndMillOrVBit, // Contour on the line: also an engraving cutter or a chamfer mill
  Finishing,     // Slope Finishing: a flat, ball or bull nose end mill
  Surfacing,     // Raster, Waterline and Round Finishing: also a tapered mill with a ball tip
  Roughing,      // 3D Roughing: a flat or bull nose end mill or a tapered mill with a ball tip
  VBit,          // 2D Chamfer: a chamfer mill or an engraving cutter
  Engraver,      // V-Carve, Inlay: an engraving cutter or a chamfer mill, not a countersink
  FlatEndMill,   // V-Carve Clearance (mitcad#5844): a flat end mill only
  ThreadMill,    // Thread Milling: a thread mill
  Deburring,     // Deburr: a chamfer mill, an engraving cutter or a ball end mill
  Tracing,       // Trace: a flat, ball or bull nose end mill, an engraving cutter or a chamfer mill
  Texturing,     // Texture: a ball end mill, an engraving cutter or a chamfer mill
};

// The cutters of an operation of `type` (the model's kind: `facing`,
// `contour`, `pocket`, ...) whose contour runs on `side` (`outside`,
// `inside`, `on`), an Inlay's by its walls (`sloping`, `straight`); other
// kinds ignore it.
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
// Drill (else the first tool), an engraving cutter for a Trace when there is
// one (else the first that fits), a ball end mill for the finishing and a
// Texture when there is one, else the first tool that fits; empty when none fits.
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

// V-Carve Clearance (mitcad#5844): the end mills that clear a V-Carve's
// flat floors before its V-bit, each an operation of its own
// (`v_carve_clearance`, its `kind.v_carve` the V-Carve's id) before the
// V-Carve, largest first. A setup's operations are the snapshot's (`id`,
// `name`, `tool`, `kind`).

// The flat end mills of `tools` the V-Carve panel's Clearance Tools list,
// largest first; equal ones in the machine's order.
QJsonArray clearanceMills(const QJsonArray& tools);

// Whether `op` is a V-Carve Clearance of the V-Carve `carve`.
bool clearsFor(const QJsonObject& op, int carve);

// Where among `operations` a new V-Carve Clearance of `carve` cutting with
// a tool `diameter` wide goes, largest first: before the first clearance
// of `carve` with a smaller tool, else right before `carve`; -1 when
// `carve` is not among them.
int clearanceIndex(const QJsonArray& operations, int carve, double diameter, const QJsonArray& tools);

// What the V-Carve panel's Finish does to the V-Carve Clearances of `carve`
// (in the setup `setup` of `setups`, its machine's `tools`) so that they
// are those of the tools `ticked` (numbers): `commands` (cam_operation_delete
// and cam_operation_add, with `index`, in that order), and the operations
// and tools in words for the log. A clearance in another setup goes; one of
// a tool the list does not show (not a flat end mill) stays as it is; the
// ones that stay keep their feeds and Allowance.
struct ClearancePlan {
  QJsonArray commands;
  QStringList added;   // the tools of the clearances added
  QStringList kept;    // the names of the clearances kept
  QStringList deleted; // the names of the clearances deleted
};
ClearancePlan clearancePlan(const QJsonArray& setups, int setup, int carve, const QList<int>& ticked,
                            const QJsonArray& tools);

} // namespace mitcad::cam
