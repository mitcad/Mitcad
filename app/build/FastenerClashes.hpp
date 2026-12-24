// SPDX-License-Identifier: MIT
#pragma once

// The warning about a connector's fasteners that touch (mitcad#3655,
// mitcad#6316; app/COMMANDS.md "A connector's fasteners that touch"): read
// from the model's answers and shown in the message band with the fasteners
// as its places. Plain Qt Core.

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace mitcad {

class CommandContext;
class DocumentHost;

namespace build {

// The notices of a connector's fasteners that touch, when the answer has
// `clashes`: those with places.
QJsonArray clashNotices(const QJsonObject& answer);
// The notices' messages as the user reads them.
QStringList noticeTexts(const QJsonArray& notices);
// Says such notices in one warning of the message band, their places the
// fasteners; nothing for none.
void showClashNotices(DocumentHost& host, const QJsonArray& notices);
// Says which fasteners of these components (connectors, or fasteners of
// theirs; others are left out) touch now, after the commands that placed
// them (the build_clashes query).
void warnOfClashes(DocumentHost& host, const CommandContext& model, const QStringList& components);

} // namespace build
} // namespace mitcad
