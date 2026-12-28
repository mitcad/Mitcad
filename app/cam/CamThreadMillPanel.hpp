// SPDX-License-Identifier: MIT
// Thread Milling's own rows in its operation panel (docs/cam.md, "Thread
// Milling"): the thread (the picked holes' own, a standard's or a diameter
// and pitch typed), its side and hand, the cutter's tip radius, the depth and
// its passes, and Already Drilled; and their values in the model's
// `thread_mill` kind. The rows it shares with the other operations (its
// holes, tool, feeds, Top, Bottom, Allowance, Direction and heights) are
// camOperationCommand's.
#pragma once

#include "framework/Command.hpp"

#include <functional>

#include <QJsonObject>
#include <QString>
#include <QVector>

namespace mitcad::cam {

// An Auto value of the operation as the model works it out
// (`cam_operation_auto`): its value and where it comes from.
using ThreadAuto = std::function<QJsonObject(const char* key, const CommandState&, const CommandContext&)>;

// What an operation panel says where its thread is not the one the model has
// on the picks, from the model's `thread_notice` (mitcad#7221): the
// difference as a warning and, when the operation can cut it, the button that
// takes the model's. Nothing without a notice.
InputNote threadDiffersNote(const QJsonObject& notice, const QString& unit);

// The `thread_notice` of the operation as its panel has it now.
using ThreadNotice = std::function<QJsonObject(const CommandState&)>;

// The rows of the thread itself, below the picks; `unit`: the design's.
void appendThreadRows(QVector<InputDef>& inputs, const ThreadAuto& worked, const ThreadNotice& differs,
                      const std::function<QString()>& unit);

// The rows of its depth, passes and drilled holes.
void appendThreadDepthRows(QVector<InputDef>& inputs, const ThreadAuto& worked);

// The standards and sizes of the thread table into the state, which the rows
// offer; called as the panel opens.
void prepareThreadRows(CommandState& state, const CommandContext& context);

// Reads a length field: null when empty.
using ThreadLength = std::function<QJsonValue(const char* id, const QString& label)>;

// The rows' values into the operation's `kind`, each written only when it is
// not the default; why not (at `input`) when they do not go together.
void threadFields(const CommandState& state, const ThreadLength& length, QJsonObject& kind, QString* why,
                  QString* input);

// A saved Thread Milling's `kind` back into the rows; `load` sets a length
// field.
void loadThread(CommandState& state, const QJsonObject& kind,
                const std::function<void(const char* id, const QJsonValue& value)>& load);

} // namespace mitcad::cam
