// SPDX-License-Identifier: MIT
#pragma once

// What Simulate's player says of the stock beside its time (docs/cam.md
// "Simulation playback"), in the design's length `unit`: the stock compared
// with the part, a lathe's turned part at the end, and the Stock to Model
// reading. Texts to read: a number and its unit are joined with a nonbreaking
// space (mitcad#6774, framework/LengthUnits.hpp). Plain Qt Core: no view, no
// model.

#include <QJsonObject>
#include <QString>

namespace mitcad::cam {

// The stock compared with the part (S6) in words, from the `compare` of a
// `cam_playback` answer: the leftover and tolerance, the most left, the
// deepest cut into the part, the least left where more was removed than the
// leftover, the area not judged, the accuracy, and a note when the tolerance
// is finer than the stock's detail can show.
QString compareText(const QJsonObject& compare, const QString& unit);
// A lathe's turned part at the end: at most `left` mm over it, and whether
// the tools cut into it.
QString turnedText(double left, bool gouged, const QString& unit);
// A Stock to Model reading (the `stock_to_model` of a `cam_playback` answer).
QString stockToModelText(const QJsonObject& reading, const QString& unit);

} // namespace mitcad::cam
