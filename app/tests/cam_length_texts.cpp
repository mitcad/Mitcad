// SPDX-License-Identifier: MIT
// The CNC dialogs' lengths and feeds in the design's length unit
// (mitcad#6456, app/COMMANDS.md "CNC dialogs in the design's unit"):
//   1. the feed's texts and a field's length (framework/LengthUnits.hpp);
//   2. the length field of Nest Parts and Simulate (cam/CamLengthBox.hpp):
//      a millimetre design's as before, inches shown and taken, a length
//      left as shown kept exactly; Simulate's section distance in the
//      player itself (cam/CamPlayerDock.hpp, mitcad#6621);
//   3. the model's sentences with a length in them (cam/CamMessages.hpp),
//      in English and in every catalogue of the build; the problems of an
//      open player in another unit, the time and their places kept
//      (mitcad#6636);
//   4. what Simulate says of the stock (cam/CamStockWords.hpp) and the
//      refusal of Edit Tools' fields (cam/CamMachinesShared.hpp), the
//      refusal in every catalogue too (mitcad#6774), its examples 25 mm and
//      1 in in each (mitcad#6780).
// A text to read joins a number and its unit with a nonbreaking space, a
// field's text has the ordinary space and is read back (mitcad#6662). In the
// expected texts here a '_' is the nonbreaking space.
#include "UnitTests.hpp"
#include "cam/CamLengthBox.hpp"
#include "cam/CamMachinesShared.hpp"
#include "cam/CamMessages.hpp"
#include "cam/CamPlayerDock.hpp"
#include "cam/CamStockWords.hpp"
#include "framework/LengthUnits.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <optional>
#include <vector>

#include <QAction>
#include <QColor>
#include <QCoreApplication>
#include <QDir>
#include <QHelpEvent>
#include <QJsonObject>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QLocale>
#include <QMenu>
#include <QObject>
#include <QPoint>
#include <QRegularExpression>
#include <QSlider>
#include <QString>
#include <QStringList>
#include <QToolButton>
#include <QToolTip>
#include <QTranslator>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_length_texts.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// `text` with a nonbreaking space for each '_'.
QString kept(const char* text) { return QString::fromUtf8(text).replace(QLatin1Char('_'), QChar(0x00A0)); }

// A text compared with what is expected ('_' the nonbreaking space), printed
// when it differs.
void expectText(const QString& text, const char* expected, int line) {
  const QString got = QString(text).replace(QChar(0x00A0), QLatin1Char('_'));
  if (got != QString::fromUtf8(expected)) {
    std::fprintf(stderr, "cam_length_texts.cpp:%d: \"%s\", not \"%s\"\n", line, got.toUtf8().constData(), expected);
    ++failures;
  }
}

#define EXPECT_TEXT(got, expected) expectText((got), expected, __LINE__)

const QString kMm = QStringLiteral("mm");
const QString kCm = QStringLiteral("cm");
const QString kIn = QStringLiteral("in");

void feedTests() {
  const QLocale english(QLocale::English, QLocale::UnitedStates);
  // The labels' unit.
  EXPECT_TEXT(mitcad::feedUnit(kMm), "mm/min");
  EXPECT_TEXT(mitcad::feedUnit(kIn), "in/min");
  EXPECT_TEXT(mitcad::feedUnit(QString()), "mm/min");
  EXPECT_TEXT(mitcad::feedPerTurnUnit(kMm), "mm/rev");
  EXPECT_TEXT(mitcad::feedPerTurnUnit(kIn), "in/rev");
  // A feed with as many decimals as a field shows.
  EXPECT_TEXT(mitcad::feedInUnit(800.0, kMm), "800_mm/min");
  EXPECT_TEXT(mitcad::feedInUnit(800.0, kIn), "31.4961_in/min");
  EXPECT_TEXT(mitcad::feedInUnit(800.0, kCm), "80_cm/min");
  EXPECT_TEXT(mitcad::feedInUnit(762.0, kIn), "30_in/min");
  // A feed to read.
  EXPECT_TEXT(mitcad::roundedFeedInUnit(6000.0, kMm, english), "6,000_mm/min");
  EXPECT_TEXT(mitcad::roundedFeedInUnit(599.6, kMm, english), "600_mm/min");
  EXPECT_TEXT(mitcad::roundedFeedInUnit(600.0, kIn, english), "23.62_in/min");
  EXPECT_TEXT(mitcad::roundedFeedInUnit(762.0, kIn, english), "30_in/min");
  EXPECT_TEXT(mitcad::roundedFeedInUnit(50800.0, kIn, english), "2,000_in/min");
  // Per turn of a lathe's spindle.
  EXPECT_TEXT(mitcad::feedPerTurnInUnit(0.25, kMm), "0.25_mm/rev");
  EXPECT_TEXT(mitcad::feedPerTurnInUnit(0.2, kIn), "0.007874_in/rev");
  // The calculator's cutting speed.
  EXPECT_TEXT(mitcad::surfaceSpeedInUnit(120.0, kMm, english), "120.0_m/min");
  EXPECT_TEXT(mitcad::surfaceSpeedInUnit(120.0, kIn, english), "394_ft/min");
  // A length in a field, and the decimals that show as much of it.
  EXPECT_TEXT(mitcad::fieldLengthInUnit(6.0, kMm), "6 mm");
  EXPECT_TEXT(mitcad::fieldLengthInUnit(6.0, kIn), "0.2362 in");
  EXPECT_TEXT(mitcad::fieldLengthInUnit(600.0, kIn), "23.622 in");
  EXPECT_TEXT(mitcad::fieldNumberInUnit(25.4, kIn), "1");
  // The same to read, and the units of the dialogs' own sentences: only
  // after the placeholders named.
  EXPECT_TEXT(mitcad::lengthToRead(6.0, kMm), "6_mm");
  EXPECT_TEXT(mitcad::lengthToRead(6.0, kIn), "0.2362_in");
  EXPECT_TEXT(mitcad::unitsJoined(QStringLiteral(", power %1 kW in a full-width cut %2 %3 deep"), "12")
                  .arg(QStringLiteral("1.5"), QStringLiteral("0.0787"), kIn),
              ", power 1.5_kW in a full-width cut 0.0787_in deep");
  EXPECT_TEXT(mitcad::unitsJoined(QStringLiteral("%1 U/min, %2, Eintauchen %3"), "1"), "%1_U/min, %2, Eintauchen %3");
  EXPECT_TEXT(mitcad::withPlainSpaces(kept("0.2362_in deep")), "0.2362 in deep");
  CHECK(mitcad::decimalsInUnit(1, kMm) == 1);
  CHECK(mitcad::decimalsInUnit(1, kCm) == 2);
  CHECK(mitcad::decimalsInUnit(1, kIn) == 3);
  CHECK(mitcad::decimalsInUnit(0, QStringLiteral("m")) == 3);
}

// The number box with its line to type into.
class CamLengthBoxField : public mitcad::cam::CamLengthBox {
public:
  CamLengthBoxField() : CamLengthBox(1.0, 100000.0, 1, 1.0, kIn) {}
  void type(const QString& typed) {
    lineEdit()->setText(typed);
    interpretText();
  }
};

void boxTests() {
  using mitcad::cam::CamLengthBox;
  // A millimetre design's: Nest Parts' stock width as it was.
  CamLengthBox width(1.0, 100000.0, 1, 1.0);
  width.setMillimetres(2440.0);
  EXPECT_TEXT(width.text(), "2440.0 mm");
  CHECK(width.millimetres() == 2440.0);
  CHECK(width.singleStep() == 1.0 && width.decimals() == 1);
  CHECK(width.minimum() == 1.0 && width.maximum() == 100000.0);
  // The same width in inches: 96.063 in shown, 2440 mm still.
  int changes = 0;
  QObject::connect(&width, &QDoubleSpinBox::valueChanged, &width, [&changes] { ++changes; });
  width.setUnit(kIn);
  EXPECT_TEXT(width.text(), "96.063 in");
  CHECK(width.millimetres() == 2440.0);
  CHECK(changes == 0);
  width.setUnit(kMm);
  EXPECT_TEXT(width.text(), "2440.0 mm");
  CHECK(width.millimetres() == 2440.0);
  CHECK(changes == 0);
  // A number entered is in the unit shown, in mm again after a change.
  width.setUnit(kIn);
  width.setValue(40.0);
  CHECK(changes == 1);
  EXPECT_TEXT(width.text(), "40 in");
  CHECK(std::abs(width.millimetres() - 1016.0) < 1e-9);
  width.setUnit(kMm);
  EXPECT_TEXT(width.text(), "1016.0 mm");
  width.setUnit(kCm);
  EXPECT_TEXT(width.text(), "101.6 cm");
  // Stepped away and back, the length it was set to.
  CamLengthBox spacing(0.0, 1000.0, 1, 1.0, kIn);
  spacing.setMillimetres(6.0);
  EXPECT_TEXT(spacing.text(), "0.2362 in");
  spacing.stepUp();
  CHECK(spacing.millimetres() > 6.0);
  spacing.stepDown();
  CHECK(spacing.millimetres() == 6.0);
  // Simulate's Tolerance: the default 0.05 mm shown to the last decimal
  // that matters, and given back exactly.
  CamLengthBox tolerance(0.001, 100.0, 3, 0.05);
  tolerance.setMillimetres(0.05);
  EXPECT_TEXT(tolerance.text(), "0.050 mm");
  tolerance.setUnit(kIn);
  EXPECT_TEXT(tolerance.text(), "0.001969 in");
  CHECK(tolerance.millimetres() == 0.05);
}

// A field's text is typed over and read back: the ordinary space, and the
// length it shows.
void fieldTests() {
  for (const QString& unit : {kMm, kCm, kIn}) {
    for (const double length : {6.0, 600.0, 0.05}) {
      const QString shown = mitcad::fieldLengthInUnit(length, unit);
      CHECK(!shown.contains(QChar(0x00A0)));
      // As the design reads it, to the four decimals shown.
      const std::optional<double> read = mitcad::plainLength(shown, unit);
      CHECK(read.has_value() && std::abs(*read - length) <= 0.00005 * mitcad::lengthUnitSize(unit) + 1e-9);
      // Left as shown, and the same text typed again: the length itself.
      QLineEdit field;
      mitcad::cammachines::showLength(&field, shown, length);
      CHECK(mitcad::cammachines::shownLength(&field) == std::optional<double>(length));
      field.setText(QStringLiteral("1"));
      CHECK(!mitcad::cammachines::shownLength(&field).has_value());
      field.setText(mitcad::fieldNumberInUnit(length, unit) + QLatin1Char(' ') + unit);
      CHECK(mitcad::cammachines::shownLength(&field) == std::optional<double>(length));
    }
  }
  // The number box, typed into with the space its text has.
  CamLengthBoxField box;
  box.setMillimetres(2440.0);
  EXPECT_TEXT(box.text(), "96.063 in");
  box.type(QStringLiteral("96.063 in"));
  CHECK(box.millimetres() == 2440.0);
  box.type(QStringLiteral("40 in"));
  CHECK(std::abs(box.millimetres() - 1016.0) < 1e-9);
}

// Simulate's section distance (mitcad#6621), in the player: a stock 101.6 mm
// (4 in) deep along Y, the section's axis at first.
void sectionBoxTests() {
  mitcad::CamPlayerDock dock;
  auto* box = dynamic_cast<mitcad::cam::CamLengthBox*>(
      dock.findChild<QDoubleSpinBox*>(QStringLiteral("camPlayerSectionAt")));
  auto* slider = dock.findChild<QSlider*>(QStringLiteral("camPlayerSectionSlider"));
  auto* section = dock.findChild<QToolButton*>(QStringLiteral("camPlayerSectionOn"));
  CHECK(box != nullptr && slider != nullptr && section != nullptr);
  if (box == nullptr || slider == nullptr || section == nullptr) {
    return;
  }
  section->setChecked(true); // the box and the slider take input
  int changes = 0;
  QObject::connect(&dock, &mitcad::CamPlayerDock::sectionChanged, &dock, [&changes] { ++changes; });
  // A millimetre design's, as it was: the middle, three decimals, half a
  // millimetre a step.
  dock.setSectionRange({0.0, 0.0, -10.0}, {200.0, 101.6, 0.0});
  EXPECT_TEXT(box->text(), "50.800 mm");
  CHECK(box->minimum() == 0.0 && box->maximum() == 101.6 && box->singleStep() == 0.5);
  slider->setValue(250);
  EXPECT_TEXT(box->text(), "25.400 mm");
  CHECK(std::abs(dock.section().at - 25.4) < 1e-9);
  CHECK(changes == 1);
  // The design's unit changed with the player open: the box in inches, the
  // plane and the slider where they were, nothing sent.
  dock.setLengthUnit(kIn);
  EXPECT_TEXT(box->text(), "1 in");
  CHECK(std::abs(box->maximum() - 4.0) < 1e-9 && std::abs(box->singleStep() - 0.01) < 1e-9);
  CHECK(std::abs(dock.section().at - 25.4) < 1e-9 && slider->value() == 250);
  CHECK(changes == 1);
  // 2 typed over the number and Enter: 2 in, 50.8 mm.
  box->selectAll();
  QKeyEvent two(QEvent::KeyPress, Qt::Key_2, Qt::NoModifier, QStringLiteral("2"));
  QCoreApplication::sendEvent(box, &two);
  QKeyEvent enter(QEvent::KeyPress, Qt::Key_Return, Qt::NoModifier, QStringLiteral("\r"));
  QCoreApplication::sendEvent(box, &enter);
  EXPECT_TEXT(box->text(), "2 in");
  CHECK(std::abs(dock.section().at - 50.8) < 1e-9);
  CHECK(slider->value() == 500);
  CHECK(changes == 2);
  // A step, and the slider's end: the stock's edge exactly.
  box->stepUp();
  CHECK(std::abs(dock.section().at - 2.01 * 25.4) < 1e-9);
  slider->setValue(1000);
  EXPECT_TEXT(box->text(), "4 in");
  CHECK(dock.section().at == 101.6);
  dock.setLengthUnit(kMm);
  EXPECT_TEXT(box->text(), "101.600 mm");
  CHECK(dock.section().at == 101.6);
}

// The tips the player's slider has for its problems' marks, from its left
// end to its right.
QStringList markTips(QSlider& slider) {
  QStringList tips;
  for (int x = 0; x < slider.width(); ++x) {
    const QPoint at(x, slider.height() / 2);
    QHelpEvent help(QEvent::ToolTip, at, slider.mapToGlobal(at));
    QCoreApplication::sendEvent(&slider, &help);
    const QString tip = QToolTip::text();
    if (tip != slider.toolTip() && !tip.isEmpty() && !tips.contains(tip)) {
      tips.append(tip);
    }
  }
  QToolTip::hideText();
  for (QString& tip : tips) {
    tip = mitcad::withPlainSpaces(tip);
  }
  return tips;
}

// Simulate's problems and the stock's words in another unit while the
// player is open (mitcad#6636): a program of 10 s with a cut into the part
// from 4 to 6 s and a shank too close at 8 s, the time at 5 s.
void playerWordsTests() {
  mitcad::cam::PlayerTimeline timeline;
  timeline.total = 10.0;
  timeline.moves.resize(1);
  const std::vector<mitcad::cam::PlayerProblem> problems{
      {QStringLiteral("gouge"), QStringLiteral("Pocket 1: the tool cuts into the part, 0.50 mm deep, moves 3 to 40."),
       2, 39, 4.0, 6.0},
      {QStringLiteral("holder"), QStringLiteral("Pocket 1: the shank comes within 2 mm of the stock."), 50, 50, 8.0,
       8.5}};
  mitcad::CamPlayerDock dock;
  dock.resize(1200, 300);
  const auto* line = dock.findChild<QLabel*>(QStringLiteral("camPlayerProblem"));
  const auto* menu = dock.findChild<QMenu*>(QStringLiteral("camPlayerProblemsMenu"));
  const auto* words = dock.findChild<QLabel*>(QStringLiteral("camPlayerRemaining"));
  const auto* legend = dock.findChild<QLabel*>(QStringLiteral("camPlayerLegend"));
  auto* slider = dock.findChild<QSlider*>(QStringLiteral("camPlayerSlider"));
  CHECK(line != nullptr && menu != nullptr && words != nullptr && legend != nullptr && slider != nullptr);
  if (line == nullptr || menu == nullptr || words == nullptr || legend == nullptr || slider == nullptr) {
    return;
  }
  slider->resize(600, 24);
  dock.setTimeline(timeline, QStringLiteral("Setup 1"));
  dock.setTime(5.0);
  dock.setProblems(mitcad::cam::problemsInUnit(problems, kMm));
  dock.setComparison(QStringLiteral("up to 25.4 mm left."), {{QColor(Qt::red), QStringLiteral("cut into the part")}});
  const QString colours = legend->text();
  int moved = 0;
  QObject::connect(&dock, &mitcad::CamPlayerDock::timeChanged, &dock, [&moved] { ++moved; });
  const auto shows = [&](const char* gouge, const char* shank) {
    const QString first = QString::fromUtf8(gouge);
    const QString second = QString::fromUtf8(shank);
    CHECK(mitcad::withPlainSpaces(line->text()) == QStringLiteral("⚠ ") + first);
    CHECK(menu->actions().size() == 2);
    if (menu->actions().size() == 2) {
      CHECK(mitcad::withPlainSpaces(menu->actions().at(0)->text()).endsWith(first));
      CHECK(mitcad::withPlainSpaces(menu->actions().at(1)->text()).endsWith(second));
    }
    CHECK(markTips(*slider) == (QStringList{first, second}));
    // Where they are and the time: as they were, nothing asked again.
    CHECK(dock.problems().size() == 2 && dock.problems().at(0).time == 4.0 && dock.problems().at(0).end == 6.0 &&
          dock.problems().at(1).time == 8.0 && dock.problems().at(1).index == 50);
    CHECK(dock.time() == 5.0 && moved == 0);
  };
  shows("Pocket 1: the tool cuts into the part, 0.50 mm deep, moves 3 to 40.",
        "Pocket 1: the shank comes within 2 mm of the stock.");
  dock.setProblems(mitcad::cam::problemsInUnit(problems, kIn));
  dock.setStockWords(QStringLiteral("up to 1 in left."));
  shows("Pocket 1: the tool cuts into the part, 0.0197 in deep, moves 3 to 40.",
        "Pocket 1: the shank comes within 0.0787 in of the stock.");
  EXPECT_TEXT(words->text(), "up to 1 in left.");
  CHECK(!words->isHidden() && !legend->isHidden() && legend->text() == colours);
  // Back in millimetres: the model's own numbers, not the inches' rounded.
  dock.setProblems(mitcad::cam::problemsInUnit(problems, kMm));
  shows("Pocket 1: the tool cuts into the part, 0.50 mm deep, moves 3 to 40.",
        "Pocket 1: the shank comes within 2 mm of the stock.");
}

// The sentences as the model writes them, in a millimetre and in an inch
// design.
struct Sentence {
  const char* english;
  const char* millimetres;
  const char* inches;
};

const Sentence kSentences[] = {
    {"Pocket 1: the tool cuts into the part, 0.50 mm deep, moves 3 to 40.",
     "Pocket 1: the tool cuts into the part, 0.50_mm deep, moves 3 to 40.",
     "Pocket 1: the tool cuts into the part, 0.0197_in deep, moves 3 to 40."},
    {"5000 mm/min is the machine's fastest feed: the chip is thinner than the table's.",
     "5000_mm/min is the machine's fastest feed: the chip is thinner than the table's.",
     "196.85_in/min is the machine's fastest feed: the chip is thinner than the table's."},
    // A range labelled once, at its end.
    {"ER20 grips shanks of 2 to 13 mm, not 20 mm.", "ER20 grips shanks of 2 to 13_mm, not 20_mm.",
     "ER20 grips shanks of 0.0787 to 0.5118_in, not 0.7874_in."},
    // The power stays in kW; a cutting speed is in ft/min in an inch design.
    {"The stepdown is cut back to 2 mm to stay within the spindle's 1.5 kW.",
     "The stepdown is cut back to 2_mm to stay within the spindle's 1.5_kW.",
     "The stepdown is cut back to 0.0787_in to stay within the spindle's 1.5_kW."},
    {"24000 rpm is the machine's top speed: this 3 mm tool runs at 226 m/min instead of 400; the feed follows.",
     "24000_rpm is the machine's top speed: this 3_mm tool runs at 226_m/min instead of 400; the feed follows.",
     "24000_rpm is the machine's top speed: this 0.1181_in tool runs at 741_ft/min instead of 1312; the feed follows."},
};

// More of them, for what an inch design makes of them; only the words are
// compared here, the nonbreaking spaces are kSentences'. In millimetres the
// model's words stay.
struct Converted {
  const char* english;
  const char* inches;
};

const Converted kConverted[] = {
    // A piece cut free (mitcad#7308), X and Y without a unit.
    {"Contour 2 cuts free a piece of 50.8 × 63.5 mm at X25.4 Y-12.7 with nothing holding it. Add tabs, or leave a thin "
     "skin.",
     "Contour 2 cuts free a piece of 2 × 2.5 in at X1 Y-0.5 with nothing holding it. Add tabs, or leave a thin skin."},
    {"A piece of 50.8 × 63.5 mm at X25.4 Y-12.7 is cut free with nothing holding it. Add tabs, or leave a thin skin.",
     "A piece of 2 × 2.5 in at X1 Y-0.5 is cut free with nothing holding it. Add tabs, or leave a thin skin."},
    // In groups, as the model writes a feed (mitcad#6458).
    {"5,000 mm/min is the machine's fastest feed: the feed per turn is less than the table's.",
     "196.85 in/min is the machine's fastest feed: the feed per turn is less than the table's."},
    // A cutting speed too, its unit written once or beside its only one.
    {"24,000 rpm is the machine's top speed: this 3 mm tool runs at 226 m/min instead of 300; the feed follows.",
     "24,000 rpm is the machine's top speed: this 0.1181 in tool runs at 741 ft/min instead of 984; the feed "
     "follows."},
    {"8,000 rpm is the machine's slowest speed: this 6 mm tool runs faster than the table's 60 m/min, so it wears "
     "faster.",
     "8,000 rpm is the machine's slowest speed: this 0.2362 in tool runs faster than the table's 197 ft/min, so it "
     "wears faster."},
    {"The stepdown 20 mm is deeper than the tool's 18 mm flutes.",
     "The stepdown 0.7874 in is deeper than the tool's 0.7087 in flutes."},
    // A Contour's Height of Cut, the calculator's refusal.
    {"The Height of Cut 30 mm is taller than the tool's 25 mm flutes.",
     "The Height of Cut 1.1811 in is taller than the tool's 0.9843 in flutes."},
    // The drill for a setup's holes (mitcad#6478): the diameters, which have
    // no unit, too, and those of the sentence's parts.
    {"T5 Ø6.35 drill for the 4 Ø6.35 holes.", "T5 Ø0.25 drill for the 4 Ø0.25 holes."},
    {"T5 Ø6.35 drill for the 1 Ø6.35 hole. Also a Ø12.7 drill: the crib's T9.",
     "T5 Ø0.25 drill for the 1 Ø0.25 hole. Also a Ø0.5 drill: the crib's T9."},
    {"T5 Ø5.08 drill for the 2 M6x1 - 6H holes (tap drill Ø5).",
     "T5 Ø0.2 drill for the 2 M6x1 - 6H holes (tap drill Ø0.1969)."},
    {"Ø12.7 drill for Ø12 holes (T3): 0.7 mm oversize. OK for clearance holes?",
     "Ø0.5 drill for Ø0.4724 holes (T3): 0.0276 in oversize. OK for clearance holes?"},
    {"No Ø6.35 drill long enough: the holes need 25.4 mm of flute, T5 has 12.7 mm.",
     "No Ø0.25 drill long enough: the holes need 1 in of flute, T5 has 0.5 in."},
    {"No Ø6.35 drill (or up to the oversize) in the places searched.",
     "No Ø0.25 drill (or up to the oversize) in the places searched."},
    // The Spot's tool, also with a shorter one passed over.
    {"T4 Ø12.7 spot drill spots every hole to Ø6.35 (3.175 mm deep).",
     "T4 Ø0.5 spot drill spots every hole to Ø0.25 (0.125 in deep)."},
    {"T4 Ø12.7 spot drill spots every hole to Ø6.35 (3.175 mm deep). Not T3: T3 has 2.54 mm of flute, the spot needs "
     "5.08 mm.",
     "T4 Ø0.5 spot drill spots every hole to Ø0.25 (0.125 in deep). Not T3: T3 has 0.1 in of flute, the spot needs "
     "0.2 in."},
    {"No spot drill or chamfer mill with flutes long enough for a Ø6.35 spot: T3 has 2.54 mm of flute, the spot needs "
     "5.08 mm.",
     "No spot drill or chamfer mill with flutes long enough for a Ø0.25 spot: T3 has 0.1 in of flute, the spot needs "
     "0.2 in."},
    {"No spot drill or chamfer mill with flutes long enough for a Ø6.35 spot: T3 has 2.54 mm of flute, the spot needs "
     "30.48 mm from the stock top, 25.4 mm over the holes' top.",
     "No spot drill or chamfer mill with flutes long enough for a Ø0.25 spot: T3 has 0.1 in of flute, the spot needs "
     "1.2 in from the stock top, 1 in over the holes' top."},
    {"No spot drill or chamfer mill for a Ø6.35 spot in the places searched: the spotting is made without a tool.",
     "No spot drill or chamfer mill for a Ø0.25 spot in the places searched: the spotting is made without a tool."},
    // What a drilling's check and Make Hole Operations say.
    {"Drill 1: Ø12.7 drill for Ø12 holes: 0.7 mm oversize. Tick Accept Oversize in the drilling if it is meant "
     "(clearance holes).",
     "Drill 1: Ø0.5 drill for Ø0.4724 holes: 0.0276 in oversize. Tick Accept Oversize in the drilling if it is meant "
     "(clearance holes)."},
    {"Drill 1: the Ø5.08 drill is over the tap drill Ø5 of its M6 holes: the thread would be shallow.",
     "Drill 1: the Ø0.2 drill is over the tap drill Ø0.1969 of its M6 holes: the thread would be shallow."},
    {"The Spot is left out: T4 has 5.08 mm of flute, the spot needs 12.7 mm from the stock top. Choose a spot tool "
     "with longer flutes.",
     "The Spot is left out: T4 has 0.2 in of flute, the spot needs 0.5 in from the stock top. Choose a spot tool with "
     "longer flutes."},
    {"Spots left out: 1 of 2. T4 has 5.08 mm of flute, the deepest spot needs 12.7 mm from the stock top. Choose a "
     "spot tool with longer flutes.",
     "Spots left out: 1 of 2. T4 has 0.2 in of flute, the deepest spot needs 0.5 in from the stock top. Choose a spot "
     "tool with longer flutes."},
    {"No drill this large (the largest searched is Ø25.4): use a Pocket or a Helical Bore.",
     "No drill this large (the largest searched is Ø1): use a Pocket or a Helical Bore."},
    {"M6: tap drill only, tapping later. Stepped (counterbore Ø12.7): drilled only, the counterbore later.",
     "M6: tap drill only, tapping later. Stepped (counterbore Ø0.5): drilled only, the counterbore later."},
    {"6.35 mm drill (made, check)", "0.25 in drill (made, check)"},
    {"9 mm spot drill (made, check)", "0.3543 in spot drill (made, check)"},
    {"a 6.35 mm drill made", "a 0.25 in drill made"},
    // The stock in a Slope Finishing's way, its place too.
    {"Slope 1: not roughed before it: more than 2.54 mm of stock stands over the tool, the most at X12.7 Y25.4 (5.08 "
     "mm). It is cut all the same.",
     "Slope 1: not roughed before it: more than 0.1 in of stock stands over the tool, the most at X0.5 Y1 (0.2 in). It "
     "is cut all the same."},
    {"Slope 1: not roughed before it in the pattern Domes: more than 2.54 mm of stock stands over the tool, the most "
     "at X12.7 Y25.4 (5.08 mm). It is cut all the same.",
     "Slope 1: not roughed before it in the pattern Domes: more than 0.1 in of stock stands over the tool, the most at "
     "X0.5 Y1 (0.2 in). It is cut all the same."},
    {"Slope 1: the roughing before it leaves more than 2.54 mm of stock over the tool, the most at X12.7 Y25.4 (5.08 mm). "
     "It is cut all the same.",
     "Slope 1: the roughing before it leaves more than 0.1 in of stock over the tool, the most at X0.5 Y1 (0.2 in). It is "
     "cut all the same."},
    // Why an operation cannot be computed, and its notes (mitcad#6495).
    {"The stepover must not be more than the flat of the tool's end, 6.35 mm (its diameter less twice its corner "
     "radius): wider passes leave ridges on the floor between them.",
     "The stepover must not be more than the flat of the tool's end, 0.25 in (its diameter less twice its corner "
     "radius): wider passes leave ridges on the floor between them."},
    // The model writes this one with three decimals always.
    {"The chamfer is wider than the chamfer mill's cone: at most 2.540 mm fits with this tip offset.",
     "The chamfer is wider than the chamfer mill's cone: at most 0.1 in fits with this tip offset."},
    {"Strokes of the letter “i” of the text 12.7 mm high are narrower than the V-bit's flat tip: they are not cut "
     "there. Use a V-bit with a smaller tip or a larger text.",
     "Strokes of the letter “i” of the text 0.5 in high are narrower than the V-bit's flat tip: they are not cut "
     "there. Use a V-bit with a smaller tip or a larger text."},
    // A digit engraved stays the digit.
    {"Strokes of the letter “8” of the text 12.7 mm high are narrower than the V-bit's flat tip: they are not cut "
     "there. Use a V-bit with a smaller tip or a larger text.",
     "Strokes of the letter “8” of the text 0.5 in high are narrower than the V-bit's flat tip: they are not cut "
     "there. Use a V-bit with a smaller tip or a larger text."},
    {"Parts of the outlines are wider than the V-bit cuts: they are cut flat at 5.08 mm deep, as deep as its cone and "
     "flutes reach. Set a Flat Depth or use a larger V-bit.",
     "Parts of the outlines are wider than the V-bit cuts: they are cut flat at 0.2 in deep, as deep as its cone and "
     "flutes reach. Set a Flat Depth or use a larger V-bit."},
    {"The flat floor is left with ridges up to 0.254 mm high between the V-bit's passes: clear it with an end mill (a "
     "V-Carve Clearance before the V-Carve), or use a V-bit with a flat tip as wide as the Flat Stepover.",
     "The flat floor is left with ridges up to 0.01 in high between the V-bit's passes: clear it with an end mill (a "
     "V-Carve Clearance before the V-Carve), or use a V-bit with a flat tip as wide as the Flat Stepover."},
    {"The flat floor is left with ridges up to 0.254 mm high, more than the Bottom Gap of 0.127 mm: set a smaller Flat "
     "Stepover.",
     "The flat floor is left with ridges up to 0.01 in high, more than the Bottom Gap of 0.005 in: set a smaller Flat "
     "Stepover."},
    {"The helix into this area cannot be made: the Minimum Ramp Diameter is 12.7 mm, and at most 6.35 mm fits here. "
     "Use a smaller tool or a smaller Minimum Ramp Diameter.",
     "The helix into this area cannot be made: the Minimum Ramp Diameter is 0.5 in, and at most 0.25 in fits here. "
     "Use a smaller tool or a smaller Minimum Ramp Diameter."},
    {"After the roughing before it, 2.54 mm (radius) is left in the undercut, 1.27 mm more than the insert's depth of "
     "cut (1.27 mm): let the roughing plunge as far as the finish or leave less stock, or finish it with Don't plunge.",
     "After the roughing before it, 0.1 in (radius) is left in the undercut, 0.05 in more than the insert's depth of "
     "cut (0.05 in): let the roughing plunge as far as the finish or leave less stock, or finish it with Don't "
     "plunge."},
    {"The undercut is 5.08 mm deep (radius), 2.54 mm deeper than the insert's depth of cut (2.54 mm): rough it first "
     "with a Turn Roughing that plunges, finish it with Don't plunge, or with an insert that cuts that deep.",
     "The undercut is 0.2 in deep (radius), 0.1 in deeper than the insert's depth of cut (0.1 in): rough it first "
     "with a Turn Roughing that plunges, finish it with Don't plunge, or with an insert that cuts that deep."},
    // V-Carve's limits (mitcad#6503): the least Tolerance is no 0 in inches.
    {"An area of the V-Carve is too large to carve: at most 2000000 mm across.",
     "An area of the V-Carve is too large to carve: at most 78740.1575 in across."},
    {"The V-Carve's tolerance must be from 0.0001 to 1 mm.",
     "The V-Carve's tolerance must be from 0.000003937 to 0.0394 in."},
    {"Hole Selection found a hole 6.35 mm deep: the drilling's Bottom goes deeper. Tick Only Same Hole Depth, or set "
     "the Bottom.",
     "Hole Selection found a hole 0.25 in deep: the drilling's Bottom goes deeper. Tick Only Same Hole Depth, or set "
     "the Bottom."},
    {"The bar (38.1 mm) is thinner than the part (40 mm).", "The bar (1.5 in) is thinner than the part (1.5748 in)."},
    {"The bar (50.8 mm) is shorter than the part and the stock in front of its face (63.5 mm).",
     "The bar (2 in) is shorter than the part and the stock in front of its face (2.5 in)."},
    // The newer operations' (mitcad#6644): Adaptive Clearing, with an area.
    {"Left for a smaller tool: 1 place too tight for this one, 129 mm² of floor in all, the largest up to 12.7 mm "
     "wide. To clear it, add an Adaptive Clearing with a smaller tool and tick Rest Machining.",
     "Left for a smaller tool: 1 place too tight for this one, 0.19995 in² of floor in all, the largest up to 0.5 in "
     "wide. To clear it, add an Adaptive Clearing with a smaller tool and tick Rest Machining."},
    {"The Minimum Cutting Radius leaves no way to keep the load in places: 1.27 mm is used there.",
     "The Minimum Cutting Radius leaves no way to keep the load in places: 0.05 in is used there."},
    {"The tool goes straight down at a predrill position: drill a hole there first, at least 6.35 mm wide and down to "
     "Z-5.08 mm.",
     "The tool goes straight down at a predrill position: drill a hole there first, at least 0.25 in wide and down to "
     "Z-0.2 in."},
    // Deburr; the model writes two decimals always.
    {"The break is wider than the chamfer mill's cone: 2.54 mm of its radius are cone, make the break narrower or use "
     "a larger tool.",
     "The break is wider than the chamfer mill's cone: 0.1 in of its radius are cone, make the break narrower or use "
     "a larger tool."},
    {"The break is too wide for a ball of 12.70 mm: make it narrower or use a larger tool.",
     "The break is too wide for a ball of 0.5 in: make it narrower or use a larger tool."},
    // Trace.
    {"The V-bit's flat tip is 0.254 mm wide: it cuts no line 0.127 mm wide. Make the Line Width larger or use a finer "
     "V-bit.",
     "The V-bit's flat tip is 0.01 in wide: it cuts no line 0.005 in wide. Make the Line Width larger or use a finer "
     "V-bit."},
    {"The V-bit is 6.35 mm across: it cuts no line 12.7 mm wide.",
     "The V-bit is 0.25 in across: it cuts no line 0.5 in wide."},
    {"Letters 5.08 mm high run together with lines 1.27 mm wide: use a finer tool, less depth or larger letters.",
     "Letters 0.2 in high run together with lines 0.05 in wide: use a finer tool, less depth or larger letters."},
    {"The trace goes 12.7 mm deep below its Top, but the tool's flutes are 6.35 mm long: its shank can rub.",
     "The trace goes 0.5 in deep below its Top, but the tool's flutes are 0.25 in long: its shank can rub."},
    // Thread Milling; a thread of a standard by its name, one typed by its
    // diameter and pitch.
    {"Tool 3's teeth are 1.27 mm apart, the thread's pitch is 2.54 mm: choose a thread mill of that pitch, or one with "
     "a single row of teeth.",
     "Tool 3's teeth are 0.05 in apart, the thread's pitch is 0.1 in: choose a thread mill of that pitch, or one with "
     "a single row of teeth."},
    {"The thread's bottom is 50.8 mm below its top, but the tool sticks out 25.4 mm: its holder would touch the part.",
     "The thread's bottom is 2 in below its top, but the tool sticks out 1 in: its holder would touch the part."},
    {"The Ø12.7 shank does not go into the Ø10.16 hole, and the thread's bottom is 25.4 mm deep, past the tool's 12.7 "
     "mm of teeth and neck: choose a thread mill with a longer neck or a thinner shank.",
     "The Ø0.5 shank does not go into the Ø0.4 hole, and the thread's bottom is 1 in deep, past the tool's 0.5 in of "
     "teeth and neck: choose a thread mill with a longer neck or a thinner shank."},
    {"The thread's bottom is 25.4 mm below its top, past the tool's 12.7 mm of teeth and neck: its shank can rub on the "
     "thread.",
     "The thread's bottom is 1 in below its top, past the tool's 0.5 in of teeth and neck: its shank can rub on the "
     "thread."},
    {"The picked hole is Ø6.35 mm, M6x1 - 6H wants Ø5.08 mm: drill it to that before the thread.",
     "The picked hole is Ø0.25 in, M6x1 - 6H wants Ø0.2 in: drill it to that before the thread."},
    {"The picked hole is Ø25.4 mm, 25.4 x 2.54 wants Ø22.86 mm: drill it to that before the thread.",
     "The picked hole is Ø1 in, 1 x 0.1 wants Ø0.9 in: drill it to that before the thread."},
    {"The picked boss is Ø6.35 mm, 1/4-20 UNC wants Ø5.08 mm.", "The picked boss is Ø0.25 in, 1/4-20 UNC wants Ø0.2 in."},
    // A lathe's drilling on center.
    {"The hole is deeper than the tool sticks out of its holder (50.8 mm): the holder would run into the part.",
     "The hole is deeper than the tool sticks out of its holder (2 in): the holder would run into the part."},
    {"The drill comes out 2.54 mm behind the stock, inside the chuck: check that no part stop is there and that the "
     "chuck's bore is wider than 12.7 mm.",
     "The drill comes out 0.1 in behind the stock, inside the chuck: check that no part stop is there and that the "
     "chuck's bore is wider than 0.5 in."},
    // A Contour's calculator.
    {"The Height of Cut 25.4 mm is taller than the tool's 12.7 mm flutes.",
     "The Height of Cut 1 in is taller than the tool's 0.5 in flutes."},
    // A machine's tool in the place of a template's.
    {"Its diameter is 12.7 mm where the template's is 6.35 mm: the toolpath changes.",
     "Its diameter is 0.5 in where the template's is 0.25 in: the toolpath changes."},
    {"Its flutes are 12.7 mm long where the template's are 25.4 mm: a cut as deep may rub the shank.",
     "Its flutes are 0.5 in long where the template's are 1 in: a cut as deep may rub the shank."},
    {"It sticks out 38.1 mm where the template's tool sticks out 50.8 mm: the holder comes closer to the part.",
     "It sticks out 1.5 in where the template's tool sticks out 2 in: the holder comes closer to the part."},
    // The remaining ones (mitcad#6648). Adaptive Clearing's areas left, the
    // refusal's reason a part; one without a length as it is.
    {"Left uncut: 1 area. The helix into this area cannot be made: the Minimum Ramp Diameter is 12.7 mm, and at most "
     "6.35 mm fits here. Use a smaller tool or a smaller Minimum Ramp Diameter.",
     "Left uncut: 1 area. The helix into this area cannot be made: the Minimum Ramp Diameter is 0.5 in, and at most "
     "0.25 in fits here. Use a smaller tool or a smaller Minimum Ramp Diameter."},
    {"Left uncut: 2 areas too narrow for this tool to go down into and clear within its load. Clear them with a "
     "smaller tool.",
     "Left uncut: 2 areas too narrow for this tool to go down into and clear within its load. Clear them with a "
     "smaller tool."},
    // Drilling: the flutes and the Auto Top.
    {"The holes go 50.8 mm deep from Z-2.54 mm, past the tool's 25.4 mm flutes: check the chips clear and the holder "
     "keeps off the part.",
     "The holes go 2 in deep from Z-0.1 in, past the tool's 1 in flutes: check the chips clear and the holder keeps "
     "off the part."},
    {"Starts at Z-5.08 mm, where the earlier operations cut the stock down to (Auto Top).",
     "Starts at Z-0.2 in, where the earlier operations cut the stock down to (Auto Top)."},
    {"The earlier operations already cut the stock down to Z-5.08 mm here, below this drilling's Bottom: it only "
     "drills air.",
     "The earlier operations already cut the stock down to Z-0.2 in here, below this drilling's Bottom: it only drills "
     "air."},
    // A tap for the holes, its thread's name as it is.
    {"T5's 12.7 mm flutes are shorter than the 25.4 mm thread: an M6x1 tap is made to the holes (check it).",
     "T5's 0.5 in flutes are shorter than the 1 in thread: an M6x1 tap is made to the holes (check it)."},
    // Where nothing was drilled, what to do a part; also after the
    // operation's name, as Post Process has it.
    {"Tool 3 would cut into undrilled material: the stock there is at Z0 mm, it goes to Z-12.7 mm. Drill Ø5.08 below "
     "Z-12.7 mm first, in an earlier operation of this setup.",
     "Tool 3 would cut into undrilled material: the stock there is at Z0 in, it goes to Z-0.5 in. Drill Ø0.2 below "
     "Z-0.5 in first, in an earlier operation of this setup."},
    {"Drill 2: Tool 3 would cut into undrilled material: the stock there is at Z2.54 mm, it goes to Z-12.7 mm. Drill "
     "Ø5.08 below Z-12.7 mm first, in an earlier operation of this setup, or tick Already Drilled.",
     "Drill 2: Tool 3 would cut into undrilled material: the stock there is at Z0.1 in, it goes to Z-0.5 in. Drill "
     "Ø0.2 below Z-0.5 in first, in an earlier operation of this setup, or tick Already Drilled."},
    {"Tool 3 would cut into undrilled material: the stock there is at Z2.54 mm, it goes to Z-12.7 mm. Clear the stock "
     "round the boss down to Z-12.7 mm first, in an earlier operation of this setup, or tick Already Drilled.",
     "Tool 3 would cut into undrilled material: the stock there is at Z0.1 in, it goes to Z-0.5 in. Clear the stock "
     "round the boss down to Z-0.5 in first, in an earlier operation of this setup, or tick Already Drilled."},
    {"The Ø12.7 thread mill does not go into the Ø6.35 hole: choose a narrower one.",
     "The Ø0.5 thread mill does not go into the Ø0.25 hole: choose a narrower one."},
    // The Clamp Height.
    {"Its Clearance Height Z12.7 mm is below the setup's Clamp Height: raised to Z25.4 mm.",
     "Its Clearance Height Z0.5 in is below the setup's Clamp Height: raised to Z1 in."},
    {"Clamp Height: 1 move across lifted to Z25.4 mm.", "Clamp Height: 1 move across lifted to Z1 in."},
    {"Clamp Height: 4 moves across lifted to Z25.4 mm.", "Clamp Height: 4 moves across lifted to Z1 in."},
    // A mill's Clearance Height in the stock.
    {"The Clearance Height Z12.7 mm must be above the stock's top, Z25.4 mm.",
     "The Clearance Height Z0.5 in must be above the stock's top, Z1 in."},
    // A lathe's boring and tapping.
    {"The drilled hole is not deep enough for the boring bar: its full diameter ends at Z -25.4 mm. Drill deeper, or "
     "stop the boring there.",
     "The drilled hole is not deep enough for the boring bar: its full diameter ends at Z -1 in. Drill deeper, or stop "
     "the boring there."},
    {"Tapping 1: the hole drilled before it is 6.35 mm wide, narrower than the tap's drill (12.7 mm).",
     "Tapping 1: the hole drilled before it is 0.25 in wide, narrower than the tap's drill (0.5 in)."},
    {"Tapping 1: the hole drilled before it ends at Z -12.7 mm, the tap goes to Z -25.4 mm.",
     "Tapping 1: the hole drilled before it ends at Z -0.5 in, the tap goes to Z -1 in."},
    // A tool in words, also with its holder.
    {"T1 Ø12.7 flat end mill, 2 flutes, 25.4 mm flutes, 38.1 mm out",
     "T1 Ø0.5 flat end mill, 2 flutes, 1 in flutes, 1.5 in out"},
    {"T12 Ø6.35 ball end mill, 4 flutes, 12.7 mm flutes, 25.4 mm out, BT40-ER32-70",
     "T12 Ø0.25 ball end mill, 4 flutes, 0.5 in flutes, 1 in out, BT40-ER32-70"},
    // Those mitcad#6616 brought: a rigid tap's start, a shank wider than the
    // cutter, floors between the levels, a thread mill that just fits.
    {"The tap starts 2.54 mm above the hole. A rigid tap needs about 5.08 mm, three of its pitches, to get in step with "
     "the spindle: raise the Retract Height.",
     "The tap starts 0.1 in above the hole. A rigid tap needs about 0.2 in, three of its pitches, to get in step with "
     "the spindle: raise the Retract Height."},
    {"The tool's shank is wider than its cutter: along 254 mm of the cut it would touch the part, so the tool keeps off "
     "and leaves material there. A tool with a longer neck or a thinner shank gets closer.",
     "The tool's shank is wider than its cutter: along 10 in of the cut it would touch the part, so the tool keeps off "
     "and leaves material there. A tool with a longer neck or a thinner shank gets closer."},
    {"Up to 12.7 mm of metal stays on 2 floors too small for a level of its own. Tick Fine Stepdown to take it down in "
     "steps, or clear it before the finishing.",
     "Up to 0.5 in of metal stays on 2 floors too small for a level of its own. Tick Fine Stepdown to take it down in "
     "steps, or clear it before the finishing."},
    {"The thread mill goes into the hole with only 0.254 mm to spare across: a hole drilled a little too small or out "
     "of its place would hold it. Check the hole first, or choose a narrower thread mill.",
     "The thread mill goes into the hole with only 0.01 in to spare across: a hole drilled a little too small or out "
     "of its place would hold it. Check the hole first, or choose a narrower thread mill."},
    {"The Ø12.7 shank is wider than the Ø6.35 thread mill, and the thread's bottom is 25.4 mm deep, past the tool's 12.7 "
     "mm of teeth and neck: the shank would cut into the thread. Choose a thread mill with a longer neck or a thinner "
     "shank.",
     "The Ø0.5 shank is wider than the Ø0.25 thread mill, and the thread's bottom is 1 in deep, past the tool's 0.5 in "
     "of teeth and neck: the shank would cut into the thread. Choose a thread mill with a longer neck or a thinner "
     "shank."},
    // Those about a place name neither a height nor a coordinate.
    {"The tool goes straight down into the material in 2 places: no helix fits there. Set a Minimum Ramp Diameter to "
     "leave such an area for a smaller tool.",
     "The tool goes straight down into the material in 2 places: no helix fits there. Set a Minimum Ramp Diameter to "
     "leave such an area for a smaller tool."},
    {"A predrill position is not used: it is outside the areas.",
     "A predrill position is not used: it is outside the areas."},
    // A rigid tap's room to start, the shank that keeps a finishing off the
    // part, the floors without a level (mitcad#6890).
    {"The tap starts 2.54 mm above the hole. A rigid tap needs about 3.81 mm, three of its pitches, to get in step with "
     "the spindle: raise the Retract Height.",
     "The tap starts 0.1 in above the hole. A rigid tap needs about 0.15 in, three of its pitches, to get in step with "
     "the spindle: raise the Retract Height."},
    {"The tool's shank is wider than its cutter: along 127 mm of the cut it would touch the part, so the tool keeps off "
     "and leaves material there. A tool with a longer neck or a thinner shank gets closer.",
     "The tool's shank is wider than its cutter: along 5 in of the cut it would touch the part, so the tool keeps off "
     "and leaves material there. A tool with a longer neck or a thinner shank gets closer."},
    {"Up to 12.7 mm of metal stays on 1 floor too small for a level of its own. Tick Fine Stepdown to take it down in "
     "steps, or clear it before the finishing.",
     "Up to 0.5 in of metal stays on 1 floor too small for a level of its own. Tick Fine Stepdown to take it down in "
     "steps, or clear it before the finishing."},
    // A tight thread mill; one with a shank wider than its cutter, the
    // diameters without a unit.
    {"The thread mill goes into the hole with only 0.127 mm to spare across: a hole drilled a little too small or out "
     "of its place would hold it. Check the hole first, or choose a narrower thread mill.",
     "The thread mill goes into the hole with only 0.005 in to spare across: a hole drilled a little too small or out "
     "of its place would hold it. Check the hole first, or choose a narrower thread mill."},
    {"The Ø12.7 shank is wider than the Ø10.16 thread mill, and the thread's bottom is 50.8 mm deep, past the tool's "
     "25.4 mm of teeth and neck: the shank would cut into the thread. Choose a thread mill with a longer neck or a "
     "thinner shank.",
     "The Ø0.5 shank is wider than the Ø0.4 thread mill, and the thread's bottom is 2 in deep, past the tool's 1 in of "
     "teeth and neck: the shank would cut into the thread. Choose a thread mill with a longer neck or a thinner "
     "shank."},
};

void sentenceTests() {
  for (const Sentence& sentence : kSentences) {
    const QString english = QString::fromUtf8(sentence.english);
    EXPECT_TEXT(mitcad::cam::camMessage(english, kMm), sentence.millimetres);
    EXPECT_TEXT(mitcad::cam::camMessage(english, kIn), sentence.inches);
  }
  for (const Converted& sentence : kConverted) {
    const QString english = QString::fromUtf8(sentence.english);
    EXPECT_TEXT(mitcad::withPlainSpaces(mitcad::cam::camMessage(english, kMm)), sentence.english);
    EXPECT_TEXT(mitcad::withPlainSpaces(mitcad::cam::camMessage(english, kIn)), sentence.inches);
  }
  const auto plain = [](const QString& shown) { return mitcad::withPlainSpaces(shown); };
  // Centimetres keep a cutting speed in m/min.
  const QString topSpeed = QString::fromUtf8(
      "24,000 rpm is the machine's top speed: this 3 mm tool runs at 226 m/min instead of 300; the feed follows.");
  EXPECT_TEXT(plain(mitcad::cam::camMessage(topSpeed, kCm)),
              "24,000 rpm is the machine's top speed: this 0.3 cm tool runs at 226 m/min instead of 300; the feed "
              "follows.");
  // An area in square centimetres (mitcad#6644).
  EXPECT_TEXT(plain(mitcad::cam::camMessage(
                  QString::fromUtf8("Left for a smaller tool: 2 places too tight for this one, 129 mm² of floor in all, "
                                    "the largest up to 4.5 mm wide. To clear it, add an Adaptive Clearing with a smaller "
                                    "tool and tick Rest Machining."),
                  kCm)),
              "Left for a smaller tool: 2 places too tight for this one, 1.29 cm² of floor in all, the largest up to "
              "0.45 cm wide. To clear it, add an Adaptive Clearing with a smaller tool and tick Rest Machining.");
  // The pieces cut free as one text (mitcad#7308): each of the first five,
  // then how many more there are.
  const QString piece =
      QString::fromUtf8("A piece of 50 × 60 mm at X%1 Y90 is cut free with nothing holding it. Add tabs, or leave a thin "
                        "skin.");
  QStringList pieces;
  for (int i = 1; i <= 5; ++i) {
    pieces << piece.arg(i);
  }
  CHECK(plain(mitcad::cam::loosePiecesText(pieces, kMm)) == pieces.join(QLatin1Char(' ')));
  pieces << piece.arg(6) << piece.arg(7);
  const QString shortened = plain(mitcad::cam::loosePiecesText(pieces, kMm));
  CHECK(shortened.contains(piece.arg(5)) && !shortened.contains(piece.arg(6)));
  CHECK(shortened.contains(QStringLiteral("Problems in Simulate lists 2 more piece")));
  CHECK(mitcad::cam::loosePiecesText({}, kMm).isEmpty());
  // A length four decimals write as 0 in a larger metric unit too, and a 0
  // stays one (mitcad#6503).
  EXPECT_TEXT(plain(mitcad::cam::camMessage(QStringLiteral("The V-Carve's tolerance must be from 0.0001 to 1 mm."), kCm)),
              "The V-Carve's tolerance must be from 0.00001 to 0.1 cm.");
  EXPECT_TEXT(plain(mitcad::cam::camMessage(QStringLiteral("The V-Carve's tolerance must be from 0 to 1 mm."), kIn)),
              "The V-Carve's tolerance must be from 0 to 0.0394 in.");
  // A sentence that is not one of the list stays as the model writes it.
  EXPECT_TEXT(mitcad::cam::camMessage(QStringLiteral("no sentence of the model, 3 mm"), kIn),
              "no sentence of the model, 3 mm");
  // Nor one with a name before it.
  EXPECT_TEXT(mitcad::cam::camMessage(QStringLiteral("Drill 2: no sentence of the model, 3 mm"), kIn),
              "Drill 2: no sentence of the model, 3 mm");
  // Nor one with a diameter that cannot be told: no inches beside it.
  EXPECT_TEXT(mitcad::cam::camMessage(QString::fromUtf8("Ø set has 5 mm of flute, the spot needs 8 mm."), kIn),
              "Ø set has 5_mm of flute, the spot needs 8_mm.");
  // A boring tool in its bore, and an Adaptive Clearing's levels.
  EXPECT_TEXT(mitcad::cam::camMessage(
                  QStringLiteral("Boring 1: its tool needs a bore of at least 14 mm, and goes into one of 12.7 mm."), kIn),
              "Boring 1: its tool needs a bore of at least 0.5512_in, and goes into one of 0.5_in.");
  EXPECT_TEXT(mitcad::cam::camMessage(
                  QStringLiteral("Boring 1: its bar is 25.4 mm thick, and goes into a bore of 12.7 mm."), kIn),
              "Boring 1: its bar is 1_in thick, and goes into a bore of 0.5_in.");
  EXPECT_TEXT(mitcad::cam::camMessage(
                  QStringLiteral("Up to 0.35 mm of metal stays on floors with a little fall: levels closer to each other "
                                 "would be more than 500. Use a larger tool, or clear those floors in an operation of "
                                 "their own."),
                  kIn),
              "Up to 0.0138_in of metal stays on floors with a little fall: levels closer to each other would be more "
              "than 500. Use a larger tool, or clear those floors in an operation of their own.");
  // Each of the list is a template of the model: one reworded in core/ is
  // reworded in the list too, or its lengths would stay in mm.
  const std::vector<const char*> all = mitcad::modelMessageTemplates();
  for (int i = 0; i < mitcad::cam::kCamLengthMessageCount; ++i) {
    const char* const source = mitcad::cam::kCamLengthMessages[i].source;
    const bool found =
        std::any_of(all.begin(), all.end(), [source](const char* known) { return std::strcmp(known, source) == 0; });
    if (!found) {
      std::fprintf(stderr, "cam_length_texts.cpp: not a template of the model: %s\n", source);
      ++failures;
    }
  }
}

// A place of the comparison's report with its `value` in mm.
QJsonObject place(double value) { return {{QStringLiteral("value"), value}}; }

// What Simulate says of the stock (mitcad#6774), in a millimetre and in an
// inch design.
void stockWordsTests() {
  using mitcad::cam::compareText;
  using mitcad::cam::stockToModelText;
  using mitcad::cam::turnedText;
  // Every sentence with a length in it, the area not judged too.
  QJsonObject report{{QStringLiteral("worst_left"), place(1.25)},
                     {QStringLiteral("worst_gouge"), place(0.3)},
                     {QStringLiteral("worst_over"), place(0.2)},
                     {QStringLiteral("area"), QJsonObject{{QStringLiteral("not_judged"), 12.5}}}};
  QJsonObject compare{{QStringLiteral("leftover"), 0.5},
                      {QStringLiteral("tolerance"), 0.05},
                      {QStringLiteral("accuracy"), 0.065},
                      {QStringLiteral("report"), report}};
  EXPECT_TEXT(compareText(compare, kMm),
              "Compared with the part, Leftover Stock 0.5_mm ± 0.05_mm: up to 1.25_mm left. The part is cut into by up "
              "to 0.3_mm. Less left than the leftover in places: down to 0.2_mm. 12.5_mm² under overhangs not judged. "
              "Accuracy ±0.065_mm. The tolerance is finer than the stock's detail can show: choose Display ▸ Stock "
              "Detail ▸ Fine and Simulate again.");
  EXPECT_TEXT(compareText(compare, kIn),
              "Compared with the part, Leftover Stock 0.0197_in ± 0.002_in: up to 0.0492_in left. The part is cut into "
              "by up to 0.0118_in. Less left than the leftover in places: down to 0.0079_in. 0.019375_in² under "
              "overhangs not judged. Accuracy ±0.0026_in. The tolerance is finer than the stock's detail can show: "
              "choose Display ▸ Stock Detail ▸ Fine and Simulate again.");
  // More left than the comparison looks for, and nothing else to say.
  report = {{QStringLiteral("worst_left"), place(10.0)}, {QStringLiteral("left_beyond_reach"), true}};
  compare.insert(QStringLiteral("report"), report);
  compare.insert(QStringLiteral("accuracy"), 0.05);
  EXPECT_TEXT(compareText(compare, kMm),
              "Compared with the part, Leftover Stock 0.5_mm ± 0.05_mm: more than 10_mm left in places. No cut into the "
              "part. Accuracy ±0.05_mm.");
  EXPECT_TEXT(compareText(compare, kIn),
              "Compared with the part, Leftover Stock 0.0197_in ± 0.002_in: more than 0.3937_in left in places. No cut "
              "into the part. Accuracy ±0.002_in.");
  // A lathe's turned part.
  EXPECT_TEXT(turnedText(0.4, false, kMm),
              "The turned part: at most 0.4_mm of material left over it. No tool cuts into the part.");
  EXPECT_TEXT(turnedText(0.4, true, kIn),
              "The turned part: at most 0.0157_in of material left over it. The tools cut into the part.");
  EXPECT_TEXT(turnedText(0.0, false, kIn), "The turned part: no material left over it. No tool cuts into the part.");
  // Stock to Model.
  const QJsonObject over{{QStringLiteral("distance"), 0.42}};
  const QJsonObject under{{QStringLiteral("distance"), -0.3}};
  const QJsonObject beyond{{QStringLiteral("distance"), 10.0}, {QStringLiteral("beyond_reach"), true}};
  EXPECT_TEXT(stockToModelText(over, kMm), "+0.42_mm");
  EXPECT_TEXT(stockToModelText(over, kIn), "+0.0165_in");
  EXPECT_TEXT(stockToModelText(under, kMm), "-0.3_mm (cut into the part)");
  EXPECT_TEXT(stockToModelText(under, kIn), "-0.0118_in (cut into the part)");
  EXPECT_TEXT(stockToModelText(beyond, kMm), "more than 10_mm");
  EXPECT_TEXT(stockToModelText(beyond, kIn), "more than 0.3937_in");
  EXPECT_TEXT(stockToModelText({}, kMm), "no material");
  EXPECT_TEXT(stockToModelText({{QStringLiteral("distance"), 0.42}, {QStringLiteral("judged"), false}}, kMm),
              "not judged (under an overhang)");
}

// Edit Tools' refusal of a field without a length (mitcad#6774): only the
// numbers of the sentence are joined to what follows, not the field's name.
void refusalTests() {
  using mitcad::cammachines::lengthRefusal;
  const QString field = QStringLiteral("Size 2 of 3");
  EXPECT_TEXT(lengthRefusal(field, kMm), "Size 2 of 3 needs a length, such as 25_mm or 1_in.");
  EXPECT_TEXT(lengthRefusal(field, QString()), "Size 2 of 3 needs a length, such as 25_mm or 1_in.");
  EXPECT_TEXT(lengthRefusal(field, kIn), "Size 2 of 3 needs a length, such as 1_in.");
  EXPECT_TEXT(lengthRefusal(field, kCm), "Size 2 of 3 needs a length, such as 1_cm.");
}

// A language's text of a template of the model, empty when it has none.
using Templates = mitcad::ModelMessageCatalogue::Translate;

// What a language makes of the list's sentences in an inch design. Through
// its own templates: modelMessage leaves a text in English here, where the
// interface is.
struct LanguageCheck {
  QStringList millimetres; // the sentences still in mm
  int own = 0;             // how many are in the language, not in English
};

// Whether `shown`, a sentence of an inch design, still has a millimetre or a
// speed in m/min.
bool stillMetric(const QString& shown) {
  // (Not the letters inside a word between accented ones; a word may follow
  // without a space in Korean and Japanese.)
  static const QRegularExpression millimetre(
      QStringLiteral("(?<!\\p{L})(mm|мм|[mм]\\s*/\\s*(min|мин))(?![\\p{Latin}\\p{Cyrillic}])"),
      QRegularExpression::UseUnicodePropertiesOption);
  return shown.contains(millimetre);
}

LanguageCheck checkLanguage(const Templates& templates) {
  static const std::vector<const char*> sources = mitcad::modelMessageTemplates();
  static const mitcad::ModelMessageCatalogue model(sources.data(), static_cast<int>(sources.size()));
  const auto translated = [&templates](const QString& english) { return model.translate(english, templates); };
  const QStringList values{QStringLiteral("12"), QStringLiteral("13"), QStringLiteral("14"), QStringLiteral("15"),
                           QStringLiteral("16"), QStringLiteral("17"), QStringLiteral("18")};
  LanguageCheck result;
  for (int i = 0; i < mitcad::cam::kCamLengthMessageCount; ++i) {
    const mitcad::cam::CamLengthMessage& message = mitcad::cam::kCamLengthMessages[i];
    const QString english = mitcad::fillTemplate(QString::fromUtf8(message.source), values);
    if (translated(english) != english) {
      ++result.own;
    }
    const QString shown = mitcad::cam::camMessage(english, kIn, translated);
    bool metric = stillMetric(shown);
    // Its diameters, which have no unit to look for, converted too.
    for (const char* place = message.diameters; *place != '\0'; ++place) {
      const QRegularExpression whole(QStringLiteral("(?<![\\d.])%1(?![\\d.]*\\d)").arg(values.at(*place - '1')));
      metric = metric || shown.contains(whole);
    }
    if (metric) {
      result.millimetres << shown;
    }
  }
  return result;
}

// The check itself: a language made for the test with one sentence that
// writes its mm away from the length, which cannot be put in inches, is
// found; the same sentence with mm after the length is not.
void languageCheckTests() {
  const char* const source = "%1: %2 comes within %3 mm of %4.";
  const auto language = [source](const char* text) {
    return Templates([source, text](const char* asked, int) {
      return std::strcmp(asked, source) == 0 ? QString::fromUtf8(text) : QString();
    });
  };
  const LanguageCheck apart = checkLanguage(language("%1: %2, Abstand in mm: %3, zu %4."));
  CHECK(apart.own == 1);
  CHECK(apart.millimetres.size() == 1);
  EXPECT_TEXT(apart.millimetres.join(QLatin1Char('|')), "12: 13, Abstand in mm: 14, zu 15.");
  const LanguageCheck converted = checkLanguage(language("%1: %2, Abstand %3 mm, zu %4."));
  CHECK(converted.own == 1);
  CHECK(converted.millimetres.isEmpty());
}

#ifdef MITCAD_TEST_TRANSLATIONS_DIR
// V-Carve's limits (mitcad#6503) in a language's own words: their numbers in
// a millimetre design as the model writes them, in an inch design in inches.
void vcarveLimitTests(const QString& file, const mitcad::cam::MessageTranslation& translated) {
  struct Limit {
    const char* english;
    QStringList millimetres;
    QStringList inches;
  };
  const Limit limits[] = {
      {"An area of the V-Carve is too large to carve: at most 2000000 mm across.",
       {QStringLiteral("2000000")},
       {QStringLiteral("78740.1575")}},
      {"The V-Carve's tolerance must be from 0.0001 to 1 mm.",
       {QStringLiteral("0.0001"), QStringLiteral("1")},
       {QStringLiteral("0.000003937"), QStringLiteral("0.0394")}},
  };
  for (const Limit& limit : limits) {
    for (const QString& unit : {kMm, kIn}) {
      const QStringList& numbers = unit == kMm ? limit.millimetres : limit.inches;
      const QString shown = mitcad::cam::camMessage(QString::fromUtf8(limit.english), unit, translated);
      // The last number has its unit after it, as the language writes it.
      const QString label = unit == kMm ? QStringLiteral("[\\s-]*(?:mm|мм)(?![a-zA-Zа-яА-Я])")
                                        : QStringLiteral("[\\s-]*in(?![a-zA-Z])");
      bool right = true;
      for (const QString& number : numbers) {
        const QString after = number == numbers.last() ? label : QStringLiteral("(?![\\d.])");
        const QString before = QStringLiteral("(?<![\\d.])");
        const QRegularExpression written(before + QRegularExpression::escape(number) + after,
                                         QRegularExpression::UseUnicodePropertiesOption);
        right = right && shown.contains(written);
      }
      if (!right) {
        std::fprintf(stderr, "cam_length_texts.cpp: %s: not in %s: %s\n", file.toUtf8().constData(),
                     unit.toUtf8().constData(), shown.toUtf8().constData());
        ++failures;
      }
    }
  }
}

// Every sentence of the list in the words of the language of `file`: no
// millimetre, no square millimetre either, left in an inch design.
void languageSentenceTests(const QString& file, const QTranslator& translator) {
  const Templates templates = [&translator](const char* source, int count) {
    return translator.translate("ModelMessage", source, nullptr, count);
  };
  LanguageCheck result = checkLanguage(templates);
  // The sentences above with their parts.
  const std::vector<const char*> sources = mitcad::modelMessageTemplates();
  const mitcad::ModelMessageCatalogue model(sources.data(), static_cast<int>(sources.size()));
  const auto translated = [&](const QString& english) { return model.translate(english, templates); };
  vcarveLimitTests(file, translated);
  for (const Converted& sentence : kConverted) {
    const QString shown = mitcad::cam::camMessage(QString::fromUtf8(sentence.english), kIn, translated);
    if (stillMetric(shown)) {
      result.millimetres << shown;
    }
  }
  for (const Sentence& sentence : kSentences) {
    const QString shown = mitcad::cam::camMessage(QString::fromUtf8(sentence.english), kIn, translated);
    if (stillMetric(shown)) {
      result.millimetres << shown;
    }
  }
  for (const QString& shown : result.millimetres) {
    std::fprintf(stderr, "cam_length_texts.cpp: %s: still in mm: %s\n", file.toUtf8().constData(),
                 shown.toUtf8().constData());
    ++failures;
  }
  // Not one in the language's own words: the check would read English.
  if (result.own == 0) {
    std::fprintf(stderr, "cam_length_texts.cpp: %s: every sentence in English\n", file.toUtf8().constData());
    ++failures;
  }
}

// Every language of the build: the sentences above, and Edit Tools' refusal,
// which the tests' pseudo-language is read for too (mitcad#6894).
void languageTests() {
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  const QStringList files = folder.entryList({QStringLiteral("mitcad_*.qm")}, QDir::Files, QDir::Name);
  // Edit Tools' refusal: a number with an ordinary space after it, and the
  // two examples with their units as they are typed (mitcad#6780), not a word
  // that begins with one ("1 inç"); Japanese and Korean write on without a
  // space.
  static const QRegularExpression apart(QStringLiteral("[0-9] "));
  static const QRegularExpression millimetres(kept("(?<![0-9])25_mm(?!\\p{Latin})"));
  static const QRegularExpression inch(kept("(?<![0-9])1_in(?!\\p{Latin})"));
  // The tests' pseudo-language is no language: accents on the letters of its
  // inch ("1 íñ") are no fault. Its numbers are joined all the same.
  static const QRegularExpression pseudoInch(kept("(?<![0-9])1_"));
  const QString field = QStringLiteral("X");
  const QString english = mitcad::cammachines::lengthRefusal(field, kMm);
  CHECK(!files.isEmpty());
  int languages = 0;
  bool pseudoRead = false;
  for (const QString& file : files) {
    if (file == QLatin1String("mitcad_en.qm")) {
      continue; // only English's plural forms: sentenceTests
    }
    QTranslator translator;
    const bool loaded = translator.load(folder.filePath(file));
    CHECK(loaded);
    const bool pseudo = file == QLatin1String("mitcad_xx.qm");
    if (!pseudo) {
      languageSentenceTests(file, translator); // the pseudo-language's accented letters are no unit
    }
    CHECK(QCoreApplication::installTranslator(&translator));
    const QString refusal = mitcad::cammachines::lengthRefusal(field, kMm);
    const QString inches = mitcad::cammachines::lengthRefusal(field, kIn);
    QCoreApplication::removeTranslator(&translator);
    const QRegularExpression& example = pseudo ? pseudoInch : inch;
    if (refusal == english || refusal.contains(apart) || !refusal.contains(millimetres) || !refusal.contains(example) ||
        !inches.contains(inch)) {
      std::fprintf(stderr, "cam_length_texts.cpp: %s: not 25 mm and 1 in, each joined to its unit: %s | %s\n",
                   file.toUtf8().constData(), refusal.toUtf8().constData(), inches.toUtf8().constData());
      ++failures;
    }
    pseudoRead = pseudoRead || pseudo;
    ++languages;
  }
  CHECK(languages > 0);
  CHECK(pseudoRead);
}
#endif

// Why a rack changer's moves were not checked (mitcad#6865): every reason of
// the answer, a line each, as one text; none when all of them were.
void changerWordsTests() {
  const QJsonObject both{{QStringLiteral("tool_changes_not_checked"), QStringLiteral("The first.\nThe second.")}};
  CHECK(mitcad::cam::toolChangesNotChecked(both) == QStringLiteral("The first. The second."));
  const QJsonObject all{{QStringLiteral("spatial_checks_skipped"), false}};
  CHECK(mitcad::cam::toolChangesNotChecked(all).isEmpty());
}

} // namespace

int camLengthTextsTests() {
  failures = 0;
  // The fields and the feeds to read write numbers as the user's language
  // does: the same on every machine here.
  const QLocale before;
  QLocale::setDefault(QLocale::c());
  feedTests();
  boxTests();
  fieldTests();
  sectionBoxTests();
  playerWordsTests();
  changerWordsTests();
  sentenceTests();
  stockWordsTests();
  refusalTests();
  languageCheckTests();
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  languageTests();
#endif
  QLocale::setDefault(before);
  return failures;
}
MITCAD_UNIT_TEST(camLengthTextsTests);
