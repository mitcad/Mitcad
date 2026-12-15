// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QString>
#include <QStringList>

namespace mitcad {
class CommandLayout;
}

namespace mitcad::sketch {

// Cycling the sketch's drawing-tool families from the keyboard
// (mitcad#4711, GitHub mitcad/Mitcad#1606, app/COMMANDS.md "Cycling the
// sketch tool families"). A family is a submenu of the Sketch tab's Create
// group with variants of one tool: Lines, Rectangles, Circles and Arcs,
// their variants in the submenu's order in the layout ("SKETCH/CREATE/
// Rectangles": 2-Point Rectangle, 3-Point Rectangle, Center Rectangle,
// 2-Point Rounded Rectangle, Center Rounded Rectangle).
//
// Cycle Lines, Cycle Rectangles, Cycle Circles and Cycle Arcs (no default
// keys): a press while a variant of the family runs starts the next one,
// the last one followed by the first; otherwise the family's entry
// variant. Next Sketch Tool and Previous Sketch Tool step in the family of
// the variant that runs, forwards or backwards, and do nothing while none
// runs. A variant that does not apply (a 2D tool in a 3D sketch) is
// skipped. No position is stored: the variant that runs is the position.
// Plain Qt Core: the unit test sketch_tool_cycle reads it.

// The family commands, in the families' order, and their layout paths.
QStringList toolCycleCommands();
// The family path of a family command ("SKETCH/CREATE/Rectangles"), "" for
// another id.
QString toolCycleFamilyPath(const QString& command);
// Next Sketch Tool and Previous Sketch Tool.
inline constexpr const char* kNextSketchToolCommand = "sketch.next_tool";
inline constexpr const char* kPreviousSketchToolCommand = "sketch.previous_tool";
// A family command, Next Sketch Tool or Previous Sketch Tool.
bool isToolCycleCommand(const QString& id);

// The family's variants: the commands of its submenu in the layout, in
// order; empty when the layout has no such submenu.
QStringList toolCycleVariants(const CommandLayout& layout, const QString& path);
// The family path whose variants hold `id`, "" when none does.
QString toolCycleFamilyOf(const CommandLayout& layout, const QString& id);

// The variant a family press enters at while none of the family runs: the
// variant remembered for the family when Remember variants and Share
// variants with toolbar are both on (ToolVariants), else "" (the first).
QString toolCycleEntry(bool remember, bool shared, const QString& chosen);

// The variant a press starts. `active` is the variant that runs ("" for
// none); `step` is +1 (a family press, Next Sketch Tool) or -1 (Previous
// Sketch Tool).
// - `active` among `variants`: the next available one in the step's
//   direction after it, wrapping at either end; "" when no other is
//   available.
// - Otherwise, for a family press (`entering`): `entry` when it is an
//   available variant, else the first available one in the order; "" when
//   none is. Not entering (Next or Previous with no variant running): "".
QString toolCycleTarget(const QStringList& variants, const QString& active, const QString& entry, int step,
                        bool entering, const std::function<bool(const QString&)>& available);

} // namespace mitcad::sketch
