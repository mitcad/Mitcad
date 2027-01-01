// SPDX-License-Identifier: MIT
// Trace's own rows in its operation panel (docs/cam.md, "Trace"): Sideways
// Compensation, Line Width, Axial Offset, Both Ways, Repeat Passes, Order by
// Depth, Preserve Order, its entry, Pass Extension and fades; and their values
// in the model's `trace` kind. The rows a Trace shares with the other
// operations (its picks and typed text, tool, feeds, Top, Bottom, Step Down
// and heights) are camOperationCommand's.
#pragma once

#include "framework/Command.hpp"

#include <functional>

#include <QJsonObject>
#include <QString>
#include <QVector>

namespace mitcad::cam {

// What a row's empty field shows, or its tooltip, for an Auto value's key.
using TraceAuto = std::function<std::function<QString(const CommandState&, const CommandContext&)>(const char*)>;

// The rows, with `worked` and `source` as the panel has them for its Auto
// values.
void appendTraceRows(QVector<InputDef>& inputs, const TraceAuto& worked, const TraceAuto& source);

// Reads a length field: null when empty.
using TraceLength = std::function<QJsonValue(const char* id, const QString& label)>;

// The rows' values into the operation's `kind`, each written only when it is
// not the default, and `order_by_depth` into `op`; why not (at `input`) when
// they do not go together or with `tool`.
void traceFields(const CommandState& state, const QJsonObject& tool, const TraceLength& length, QJsonObject& kind,
                 QJsonObject& op, QString* why, QString* input);

// A saved Trace's `kind` back into the rows; `load` sets a length field.
void loadTrace(CommandState& state, const QJsonObject& kind,
               const std::function<void(const char* id, const QJsonValue& value)>& load);

} // namespace mitcad::cam
