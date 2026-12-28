// SPDX-License-Identifier: MIT
// What the Text tool and Edit Text send (mitcad#2029, GitHub
// mitcad/Mitcad#453): a text drawn in a frame wraps to its width, a
// clicked one is placed at its point; Edit Text's Wrap in Frame is shown
// for a text in a frame not on a path and sends `wrap` only when it
// changed it; the Text box's line breaks reach the model as `\n`.
// Edit Text sends Line Spacing, Width Scale (%), Frame Margin and Fit to
// Frame and says the height Fit to Frame used (mitcad#5708).
// The Text tool's panel opens with a new text's settings, and its Angle
// turns the drawn frame about its corner (mitcad#6990).
#include "UnitTests.hpp"
#include "sketch/TextCommands.hpp"

#include <array>
#include <cmath>
#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_text_commands.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

void toolTests() {
  // A drag from upper right to lower left: the frame from its lower left
  // corner, the text at its top and wrapped.
  QJsonObject framed;
  insertNewTextPlace(framed, V2{40, 30}, V2{-10, 5}, true);
  const QJsonObject frame = framed.value(QStringLiteral("frame")).toObject();
  CHECK(frame.value(QStringLiteral("corner")).toArray() == (QJsonArray{-10.0, 5.0}));
  CHECK(frame.value(QStringLiteral("diagonal")).toArray() == (QJsonArray{40.0, 30.0}));
  CHECK(framed.value(QStringLiteral("valign")).toString() == QStringLiteral("top"));
  CHECK(framed.value(QStringLiteral("wrap")).toBool(false));
  CHECK(!framed.contains(QStringLiteral("at")));
  // A click: the text at its point, nothing wrapped.
  QJsonObject placed;
  insertNewTextPlace(placed, V2{3, 4}, V2{3, 4}, false);
  CHECK(placed.value(QStringLiteral("at")).toArray() == (QJsonArray{3.0, 4.0}));
  CHECK(!placed.contains(QStringLiteral("wrap")));
  CHECK(!placed.contains(QStringLiteral("frame")));
  CHECK(!placed.contains(QStringLiteral("valign")));
}

void wrapTests() {
  TextData placed;
  placed.id = QStringLiteral("t1");
  TextData drawn = placed;
  drawn.frame = {QStringLiteral("p1"), QStringLiteral("p2"), QStringLiteral("p3")};
  drawn.wrap = true;
  TextData imported = drawn;
  imported.wrap = false;
  TextData onPath = placed;
  onPath.path = QStringLiteral("c1");
  // Shown for a text in a frame only, and not while it is put on a path.
  CHECK(wrapInFrameShown(drawn, false));
  CHECK(wrapInFrameShown(imported, false));
  CHECK(!wrapInFrameShown(drawn, true));
  CHECK(!wrapInFrameShown(placed, false));
  CHECK(!wrapInFrameShown(onPath, true));
  // Left as the text has it: nothing sent, either way.
  CHECK(!changedTextWrap(drawn, false, true));
  CHECK(!changedTextWrap(imported, false, false));
  // Turned off or on: sent.
  CHECK(changedTextWrap(drawn, false, false) == std::optional<bool>(false));
  CHECK(changedTextWrap(imported, false, true) == std::optional<bool>(true));
  // Not shown: never sent.
  CHECK(!changedTextWrap(placed, false, true));
  CHECK(!changedTextWrap(drawn, true, false));
}

void lineTests() {
  // Enter in the box gives `\n`; the other breaks become it too.
  CHECK(textWithLineBreaks(QStringLiteral("First\nSecond")) == QStringLiteral("First\nSecond"));
  CHECK(textWithLineBreaks(QStringLiteral("A\r\nB\rC")) == QStringLiteral("A\nB\nC"));
  CHECK(textWithLineBreaks(QStringLiteral("A") + QChar(QChar::LineSeparator) + QStringLiteral("B") +
                           QChar(QChar::ParagraphSeparator) + QStringLiteral("C")) == QStringLiteral("A\nB\nC"));
  CHECK(textWithLineBreaks(QStringLiteral("One line")) == QStringLiteral("One line"));
}

// Edit Text's Line Spacing, Width Scale (%), Frame Margin and Fit to Frame
// (mitcad#5708): sent as typed, an empty field as its default, a field that
// is no value not at all; the frame's only for a text in a frame off a
// path; the height Fit to Frame used said in the document's unit.
void layoutTests() {
  TextData placed;
  placed.id = QStringLiteral("t1");
  TextData drawn = placed;
  drawn.frame = {QStringLiteral("p1"), QStringLiteral("p2"), QStringLiteral("p3")};
  TextLayoutInput input;
  input.lineSpacing = QStringLiteral("6 mm");
  input.widthScale = QStringLiteral("80");
  input.frameMargin = QStringLiteral("Margin");
  input.fitFrame = true;
  QJsonObject framed;
  insertTextLayout(framed, drawn, false, input);
  CHECK(framed.value(QStringLiteral("line_spacing")).toString() == QStringLiteral("6 mm"));
  CHECK(framed.value(QStringLiteral("width_scale")).toString() == QStringLiteral("80"));
  CHECK(framed.value(QStringLiteral("frame_margin")).toString() == QStringLiteral("Margin"));
  CHECK(framed.value(QStringLiteral("fit_frame")).toBool(false));
  // Without a frame: no margin and no Fit to Frame.
  QJsonObject free;
  insertTextLayout(free, placed, false, input);
  CHECK(free.contains(QStringLiteral("line_spacing")));
  CHECK(free.contains(QStringLiteral("width_scale")));
  CHECK(!free.contains(QStringLiteral("frame_margin")));
  CHECK(!free.contains(QStringLiteral("fit_frame")));
  // Put on a path: one row, no line spacing; no frame either.
  QJsonObject onPath;
  insertTextLayout(onPath, drawn, true, input);
  CHECK(!onPath.contains(QStringLiteral("line_spacing")));
  CHECK(onPath.contains(QStringLiteral("width_scale")));
  CHECK(!onPath.contains(QStringLiteral("frame_margin")));
  CHECK(!onPath.contains(QStringLiteral("fit_frame")));
  // Empty fields: the font's spacing, the font's width, no margin; a field
  // that is no value: left as the text has it.
  TextLayoutInput empty;
  empty.lineSpacing = QString();
  empty.widthScale = QStringLiteral("  ");
  empty.frameMargin = std::nullopt;
  QJsonObject defaults;
  insertTextLayout(defaults, drawn, false, empty);
  CHECK(defaults.value(QStringLiteral("line_spacing")).toDouble(-1.0) == 0.0);
  CHECK(defaults.value(QStringLiteral("width_scale")).toDouble(-1.0) == 100.0);
  CHECK(!defaults.contains(QStringLiteral("frame_margin")));
  CHECK(!defaults.value(QStringLiteral("fit_frame")).toBool(true));
  // The height used: only where Fit to Frame made it smaller.
  TextData fitted = drawn;
  fitted.fitFrame = true;
  fitted.height = 5.0;
  CHECK(fittedHeightText(fitted, 1.0, QStringLiteral("mm")).isEmpty());
  fitted.heightUsed = 3.25;
  CHECK(fittedHeightText(fitted, 1.0, QStringLiteral("mm")).contains(QStringLiteral("3.25 mm")));
  CHECK(fittedHeightText(fitted, 25.4, QStringLiteral("in")).contains(QStringLiteral("0.128 in")));
  fitted.fitFrame = false;
  CHECK(fittedHeightText(fitted, 1.0, QStringLiteral("mm")).isEmpty());
}

bool near(const V2& a, const V2& b) { return std::abs(a.x - b.x) <= 1e-9 && std::abs(a.y - b.y) <= 1e-9; }

// The text the Text tool placed as its panel opens with it, the frame its
// Angle turns and the Angle's text (mitcad#6990).
void newTextTests() {
  const double quarter = std::acos(0.0);
  // A click: at its point, on its baseline, as a text without a frame.
  const NewText clicked = newText(V2{3, 4}, V2{3, 4}, false, 5.0);
  CHECK(clicked.text.height == 5.0);
  CHECK(near(clicked.text.at, V2{3, 4}));
  CHECK(clicked.text.frame.isEmpty());
  CHECK(clicked.text.valign == TextData().valign);
  CHECK(!wrapInFrameShown(clicked.text, false));
  CHECK(addedText(clicked).isEmpty());
  // A drag: a framed text, at its frame's top and wrapped, so that the
  // panel shows the frame's settings.
  NewText drawn = newText(V2{40, 30}, V2{-10, 5}, true, 5.0);
  CHECK(near(drawn.text.at, V2{-10, 5}));
  CHECK(drawn.text.frame.size() == 3);
  CHECK(drawn.text.valign == QStringLiteral("top"));
  CHECK(wrapInFrameShown(drawn.text, false));
  CHECK(!changedTextWrap(drawn.text, false, true));
  // The text of the last preview, by the model's answer.
  drawn.answer = QJsonObject{{QStringLiteral("made"), QJsonArray{QStringLiteral("t7")}}};
  CHECK(addedText(drawn) == QStringLiteral("t7"));
  // The frame from its lower left corner, whichever way it was dragged; a
  // quarter turn about that corner.
  const std::array<V2, 4> level = frameCorners(V2{40, 30}, V2{-10, 5}, 0.0);
  CHECK(near(level[0], V2{-10, 5}) && near(level[1], V2{40, 5}));
  CHECK(near(level[2], V2{40, 30}) && near(level[3], V2{-10, 30}));
  const std::array<V2, 4> turned = frameCorners(V2{40, 30}, V2{-10, 5}, quarter);
  CHECK(near(turned[0], V2{-10, 5}) && near(turned[1], V2{-10, 55}));
  CHECK(near(turned[2], V2{-35, 55}) && near(turned[3], V2{-35, 5}));
  // As the model takes it: two opposite corners of the turned frame.
  QJsonObject cmd;
  insertNewTextPlace(cmd, V2{40, 30}, V2{-10, 5}, true, quarter);
  const QJsonObject frame = cmd.value(QStringLiteral("frame")).toObject();
  const QJsonArray corner = frame.value(QStringLiteral("corner")).toArray();
  const QJsonArray diagonal = frame.value(QStringLiteral("diagonal")).toArray();
  CHECK(near(V2{corner.at(0).toDouble(), corner.at(1).toDouble()}, V2{-10, 5}));
  CHECK(near(V2{diagonal.at(0).toDouble(), diagonal.at(1).toDouble()}, V2{-35, 55}));
  // The Angle as the panel shows it: the solve's last digits of a frame's
  // direction left out, a text's own angle as it is.
  CHECK(angleFieldText(quarter / 3.0 + 1e-10, true) == QStringLiteral("30 deg"));
  CHECK(angleFieldText(-1e-12, true) == QStringLiteral("0 deg"));
  CHECK(angleFieldText(0.0, false) == QStringLiteral("0 deg"));
  CHECK(angleFieldText(quarter, false) == QStringLiteral("90 deg"));
}

} // namespace

int sketchTextCommandsTests() {
  failures = 0;
  toolTests();
  wrapTests();
  lineTests();
  layoutTests();
  newTextTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchTextCommandsTests);
