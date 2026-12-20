// SPDX-License-Identifier: MIT
#pragma once

// The clipboard of sketch geometry (mitcad#788, SketchClipboard.cpp), shared
// by a 2D sketch's Copy, Cut and Paste and a 3D sketch's (mitcad#1661,
// Sketch3dClipboard.cpp): the model's `sketch_fragment` answer as JSON under
// the type application/x-mitcad-sketch-fragment+json, nothing else; and a
// drawing's drafting clip (mitcad#4750) under application/x-mitcad-drafting,
// which a sketch's Paste takes too (mitcad#4754). The clipboard holds the
// latest copy of either (SketchClipboardData.cpp).

#include <vector>

#include <QByteArray>
#include <QJsonObject>
#include <QString>

#include "SketchGeometry.hpp"

namespace mitcad::sketch {

// Puts a `sketch_fragment` answer on the clipboard, and keeps it in the
// application for a session whose clipboard cannot be written.
void putSketchFragment(const QByteArray& json);
// The answer the clipboard holds, empty when it holds none; `source` says
// where it was found, for the log.
QByteArray sketchFragmentOnClipboard(QString* source = nullptr);

// Puts a drafting clip (the JSON of the model's clip) on the clipboard, and
// keeps it in the application for a session whose clipboard cannot be
// written (mitcad#4754).
void putDraftingClip(const QByteArray& json);
// The drafting clip the clipboard holds, empty when it holds none.
QByteArray draftingClipOnClipboard(QString* source = nullptr);
// The drafting clip of a `sketch_fragment` answer (its `clip`: the copied
// curves as drafting entities), empty when it has none.
QByteArray draftingClipOfFragment(const QByteArray& answer);

// A polyline of a Paste preview, and whether it is construction geometry
// (mitcad#5190).
struct PastePath {
  std::vector<V2> points;
  bool construction = false;
};

// What a Paste preview draws of a `sketch_fragment` answer or a
// `drafting_clip_outline` answer: its `outline` polylines, and of the
// latter its `construction` ones too (a sketch's construction geometry and
// center lines copied through a drawing, mitcad#5190), each of at least
// two points; and its lone points, `points` and `construction_points`.
std::vector<PastePath> pastePaths(const QJsonObject& answer);
std::vector<V2> pastePoints(const QJsonObject& answer);

} // namespace mitcad::sketch
