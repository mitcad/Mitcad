// SPDX-License-Identifier: MIT
#pragma once

// What the Text tool and Edit Text send for a text's place, its wrap and
// its lines (mitcad#2029): on the sketch model's data only, plain Qt Core.

#include <array>
#include <optional>

#include <QJsonObject>
#include <QString>

#include "SketchModel.hpp"

namespace mitcad::sketch {

// The Text tool's place of a new text into its `sketch.add_text`: a drag
// from `from` to `to` (`framed`) is a frame, from its lower left corner to
// its upper right, the text at its top and wrapped to its width; a click
// is the text's `at` (`from`), one line unless the text breaks it. `turn`
// (radians, mitcad#6990) turns the frame as drawn about its corner; the
// command's `angle` is then the same.
void insertNewTextPlace(QJsonObject& cmd, const V2& from, const V2& to, bool framed, double turn = 0.0);

// A text the Text tool has placed and not added yet (mitcad#6990): what its
// panel sets and what adding it needs.
struct NewText {
  // Its settings as the panel opens with them, as Edit Text reads them from
  // a text of the sketch: a drawn frame's text at its top and wrapped, its
  // `frame` three empty ids until the model makes the frame's points.
  TextData text;
  V2 from; // the click, or where the drag of the frame began
  V2 to;   // where the drag ended
  bool framed = false;
  // The model's answer to the panel's last preview, which OK keeps; empty
  // without one.
  QJsonObject answer;
};
// A text placed by a click at `from`, or in the frame dragged from `from` to
// `to` (`framed`), `height` mm high.
NewText newText(const V2& from, const V2& to, bool framed, double height);
// The id of the text the last preview added ("t5"); empty without one.
QString addedText(const NewText& text);

// The corners of a frame dragged from `from` to `to`, turned by `turn`
// (radians) about its corner, the lower left one as it was drawn: that
// corner, then counter-clockwise (mitcad#6990).
std::array<V2, 4> frameCorners(const V2& from, const V2& to, double turn);

// An angle as Edit Text's Angle shows it ("30 deg"), without the last digits
// of the sketch's solve for the direction of a text's frame (`solved`).
QString angleFieldText(double radians, bool solved);

// Edit Text's Wrap in Frame is shown for a text in a frame that is not on
// a path (`onPath`: the panel's Path, as it is now).
bool wrapInFrameShown(const TextData& text, bool onPath);

// The `wrap` Edit Text sends: the check box's state when it is shown and
// differs from the text's own, so that an edit that leaves it alone keeps
// the wrap a text had (an imported one's); none otherwise.
std::optional<bool> changedTextWrap(const TextData& text, bool onPath, bool checked);

// A text as typed or pasted with its line breaks as `\n`, the model's
// (Windows' `\r\n`, a lone `\r`, and the Unicode line and paragraph
// separators a text box may give).
QString textWithLineBreaks(const QString& typed);

// Edit Text's layout values (mitcad#5708): each field's expression as the
// panel has it, empty for an empty field, none for a field whose text is no
// value (left as the text has it).
struct TextLayoutInput {
  std::optional<QString> lineSpacing;
  std::optional<QString> widthScale;
  std::optional<QString> frameMargin;
  bool fitFrame = false;
};

// Inserts Edit Text's Line Spacing, Width Scale (%), Frame Margin and Fit to
// Frame into its `sketch.edit_text` (mitcad#5708): an empty Line Spacing or
// Frame Margin as 0 (the font's spacing, no margin), an empty Width Scale
// as 100; Line Spacing only off a path, Frame Margin and Fit to Frame only
// where they are shown (as Wrap in Frame, wrapInFrameShown).
void insertTextLayout(QJsonObject& cmd, const TextData& text, bool onPath, const TextLayoutInput& input);

// What Edit Text says under Fit to Frame (mitcad#5708): the height the text
// is laid out at where Fit to Frame made it smaller than its Height, in the
// document's length unit (`unitMillimetres` mm to one `unit`); empty where
// it keeps its Height.
QString fittedHeightText(const TextData& text, double unitMillimetres, const QString& unit);

} // namespace mitcad::sketch
