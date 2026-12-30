// SPDX-License-Identifier: MIT
#pragma once

// The lines of Wall, Floor / Roof and Timber Frame that name the frame's
// members (mitcad#7707): in the interface's language as the panel shows
// them, in English as the log has them. Plain Qt Core, read by the unit
// test timber_frame_texts.

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace mitcad::build {

// A line as the panel shows it, and its log form.
struct FrameText {
  QString shown;
  QString logged;
};

// A member's role ("king stud", "joist") in the interface's language.
QString frameMemberName(const QString& role);

// The members by role (the preview's `roles`): "5 stud, 2 king stud",
// logged the same in English. Empty without members.
FrameText frameMemberCounts(const QJsonObject& roles);

// A wall's plates made of pieces (the answer's `splices`, mitcad#536):
// "Spliced over studs, pieces up to 5400 mm: top plate at 5400 mm; top
// plate at 4800 mm; bottom plate at 5400 mm", logged as "top plate 5400,
// top plate 4800, bottom plate 5400". Empty without splices.
FrameText frameSplices(const QJsonArray& splices);

} // namespace mitcad::build
