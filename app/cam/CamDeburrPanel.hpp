// SPDX-License-Identifier: MIT
// Deburr's own rows in its operation panel (docs/cam.md, "Deburr"): which
// edges (all, the outside or the holes; the picked ones or all but them),
// Break Width, Tip Offset, Minimum Edge Angle, Exclude Circular Holes,
// Fixture Clearance and Number of Passes; and their
// values in the model's `deburr` kind. The rows it shares with the other
// operations (its bodies and picks, tool, feeds, Bottom, Direction and
// heights) are camOperationCommand's.
#pragma once

#include "framework/Command.hpp"

#include <functional>

#include <QJsonObject>
#include <QString>
#include <QVector>

namespace mitcad::cam {

// An Auto value of the operation as the model works it out
// (`cam_operation_auto`): its value and where it comes from.
using DeburrAuto = std::function<QJsonObject(const char* key, const CommandState&, const CommandContext&)>;

// The rows of the edges, below the picks, and of the break.
void appendDeburrRows(QVector<InputDef>& inputs, const DeburrAuto& worked);

// Reads a length or an angle field: null when empty.
using DeburrValue = std::function<QJsonValue(const char* id, ValueKind kind, const QString& label)>;

// The rows' values into the operation's `kind`, each written only when it is
// not the default; why not (at `input`) when they do not go together.
void deburrFields(const CommandState& state, const DeburrValue& value, QJsonObject& kind, QString* why,
                  QString* input);

// A saved Deburr's `kind` back into the rows; `load` sets a length or an
// angle field.
void loadDeburr(CommandState& state, const QJsonObject& kind,
                const std::function<void(const char* id, const QJsonValue& value, ValueKind kind)>& load);

} // namespace mitcad::cam
