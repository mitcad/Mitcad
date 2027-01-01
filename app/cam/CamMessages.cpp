// SPDX-License-Identifier: MIT
#include "CamMessages.hpp"

#include <algorithm>
#include <cstddef>
#include <iterator>
#include <optional>
#include <vector>

#include <QChar>
#include <QCoreApplication>
#include <QLocale>
#include <QRegularExpression>
#include <QStringList>
#include <QStringView>

#include "../framework/LengthUnits.hpp"
#include "../framework/UserText.hpp"

namespace mitcad::cam {

const CamLengthMessage kCamLengthMessages[] = {
    // The calculator's notes (core/cam/src/cutting_data.rs).
    {"The stepdown is held at the flute length, %1 mm.", "1"},
    {"The stepdown %1 mm is deeper than the tool's %2 mm flutes.", "12"},
    {"The stepdown is cut back to %1 mm to stay within the spindle's %2 kW.", "1"},
    {"%1 rpm is the machine's top speed: this %2 mm tool runs at %3 m/min instead of %4; the feed follows.", "2",
     "34"},
    {"%1 rpm is the machine's slowest speed: this %2 mm tool runs at %3 m/min instead of %4, so it wears faster.",
     "2", "34"},
    {"%1 rpm is the machine's slowest speed: this %2 mm tool runs faster than the table's %3 m/min, so it wears "
     "faster.",
     "2", "3"},
    {"%1 mm/min is the machine's fastest feed: the chip is thinner than the table's.", "1"},
    {"%1 mm/min is the machine's fastest feed: the feed per turn is less than the table's.", "1"},
    {"This tap needs %1 mm/min, more than the machine's fastest feed.", "1"},
    {"%1 mm/min is the machine's maximum Z feed: the plunge feed is held to it.", "1"},
    {"%1 mm/min is the machine's maximum Z feed: the feed per turn is less than the table's.", "1"},
    {"This tap needs %1 mm/min, more than the machine's maximum Z feed.", "1"},
    // A tool's holder (core/cam/src/holder.rs) and its own sizes
    // (core/model/src/cam/mod.rs).
    {"%1 grips shanks of %2 to %3 mm, not %4 mm.", "234"},
    {"A %1 %2 holder needs a gauge length of %3 to %4 mm.", "34"},
    {"Tool %1 is set to %2 mm, outside the bores it takes (%3 to %4 mm).", "234"},
    {"Tool %1's diameter must be its router bit's cutting diameter, %2 mm.", "2"},
    {"Tool %1's taper is %2 mm across at the top of its flutes: its diameter must be at least that.", "2"},
    // Simulate's problems (core/model-cam/src/document/cam/playback.rs,
    // core/cam/src/collision).
    {"%1: the tool cuts into the part, %2 mm deep%3.", "2"},
    {"%1: %2 comes within %3 mm of %4.", "3"},
    // A piece cut free with nothing holding it (core/cam/src/stock/loose.rs,
    // mitcad#7308): X and Y have no unit.
    {"%1 cuts free a piece of %2 × %3 mm at X%4 Y%5 with nothing holding it. Add tabs, or leave a thin skin.", "23", "",
     "45"},
    {"A piece of %1 × %2 mm at X%3 Y%4 is cut free with nothing holding it. Add tabs, or leave a thin skin.", "12", "",
     "34"},
    // The drill for the holes, a Spot's tool (core/model-cam/src/cam/hole_tools.rs)
    // and Make Hole Operations (core/model-cam/src/document/cam/holes.rs), with
    // the tools it makes (mitcad#6478).
    {"%1 Ø%2 drill for the %3 %4.", "", "", "2", "4"},
    {"%1 %2 (tap drill Ø%3)", "", "", "3"},
    {"Ø%1 drill for Ø%2 %3 (%4): %5 mm oversize. OK for clearance holes?", "5", "", "12"},
    {"No Ø%1 %2 long enough: the %3 %4 %5 mm of flute, %6 has %7 mm.", "57", "", "1"},
    {"No Ø%1 %2%3 in the places searched.", "", "", "1"},
    {"%1 Ø%2 %3 spots every hole to Ø%4 (%5 mm deep).", "5", "", "24"},
    {"%1 has %2 mm of flute, the spot needs %3 mm from the stock top, %4 mm over the holes' top.", "234", "", "", "1"},
    {"%1 has %2 mm of flute, the spot needs %3 mm.", "23", "", "", "1"},
    {"No spot drill or chamfer mill with flutes long enough for a Ø%1 spot: %2", "", "", "1", "2"},
    {"No spot drill or chamfer mill for a Ø%1 spot in the places searched: the spotting is made without a tool.", "",
     "", "1"},
    {"The Spot is left out: T%1 has %2 mm of flute, the spot needs %3 mm from the stock top. Choose a spot tool with "
     "longer flutes.",
     "23"},
    {"Spots left out: %1 of %2. T%3 has %4 mm of flute, the deepest spot needs %5 mm from the stock top. Choose a "
     "spot tool with longer flutes.",
     "45"},
    {"%1: Ø%2 drill for Ø%3 holes: %4 mm oversize. Tick Accept Oversize in the drilling if it is meant (clearance "
     "holes).",
     "4", "", "23"},
    {"%1: the Ø%2 drill is over the tap drill Ø%3 of its %4 holes: the thread would be shallow.", "", "", "23"},
    {"No drill this large (the largest searched is Ø%1): use a Pocket or a Helical Bore.", "", "", "1"},
    {"%1Stepped (counterbore Ø%2): drilled only, the counterbore later.", "", "", "2"},
    {"Stepped (counterbore Ø%1): the narrow hole only, the counterbore later.", "", "", "1"},
    {"%1 mm drill (made, check)", "1"},
    {"%1 mm spot drill (made, check)", "1"},
    {"a %1 mm drill made", "1"},
    {"a %1 mm spot drill made", "1"},
    // The stock in a Slope Finishing's way
    // (core/model-cam/src/document/cam/not_roughed.rs): X and Y have no unit.
    {"%1: not roughed before it: more than %2 mm of stock stands over the tool, the most at X%3 Y%4 (%5 mm). It is "
     "cut all the same.",
     "25", "", "34"},
    {"%1: not roughed before it in the pattern %2: more than %3 mm of stock stands over the tool, the most at X%4 "
     "Y%5 (%6 mm). It is cut all the same.",
     "36", "", "45"},
    {"%1: the roughing before it leaves more than %2 mm of stock over the tool, the most at X%3 Y%4 (%5 mm). It is cut "
     "all the same.",
     "25", "", "34"},
    // An operation's refusal and notes after Generate (mitcad#6495): the
    // operations of core/cam/src/ops, Turn Finishing's undercut
    // (core/cam/src/turning/ops.rs).
    {"The stepover must not be more than the flat of the tool's end, %1 mm (its diameter less twice its corner "
     "radius): wider passes leave ridges on the floor between them.",
     "1"},
    {"The chamfer is wider than the chamfer mill's cone: at most %1 mm fits with this tip offset.", "1"},
    {"Strokes of the letter “%1” of the text %2 mm high are narrower than the V-bit's flat tip: they are not cut "
     "there. Use a V-bit with a smaller tip or a larger text.",
     "2"},
    {"Parts of the outlines are wider than the V-bit cuts: they are cut flat at %1 mm deep, as deep as its cone and "
     "flutes reach. Set a Flat Depth or use a larger V-bit.",
     "1"},
    {"The flat floor is left with ridges up to %1 mm high between the V-bit's passes: clear it with an end mill (a "
     "V-Carve Clearance before the V-Carve), or use a V-bit with a flat tip as wide as the Flat Stepover.",
     "1"},
    {"The helix into this area cannot be made: the Minimum Ramp Diameter is %1 mm, and at most %2 mm fits here. "
     "Use a smaller tool or a smaller Minimum Ramp Diameter.",
     "12"},
    {"After the roughing before it, %1 mm (radius) is left in the undercut, %2 mm more than the insert's depth of cut "
     "(%3 mm): let the roughing plunge as far as the finish or leave less stock, or finish it with Don't plunge.",
     "123"},
    {"The undercut is %1 mm deep (radius), %2 mm deeper than the insert's depth of cut (%3 mm): rough it first with a "
     "Turn Roughing that plunges, finish it with Don't plunge, or with an insert that cuts that deep.",
     "123"},
    // V-Carve's limits (core/cam/src/ops/vcarve.rs, mitcad#6503): Generate's
    // of an area, the panel's of its Tolerance.
    {"An area of the V-Carve is too large to carve: at most %1 mm across.", "1"},
    // An Inlay's V-bit too small for it, and its ridges (inlay.rs and
    // vcarve.rs, mitcad#8015).
    {"The V-bit's cone is %1 mm high and has to reach %2 mm deep: use a larger V-bit or %3.", "12"},
    {"The V-bit's flutes are %1 mm long and have to reach %2 mm deep: use a V-bit with longer flutes or %3.", "12"},
    {"The flat floor is left with ridges up to %1 mm high, more than the %2 of %3 mm: set a smaller Flat Stepover.",
     "13"},
    {"The V-Carve's tolerance must be from %1 to %2 mm.", "12"},
    // Hole Selection's (core/model/src/document/cam/holes.rs), also under the
    // Drill panel's Selection Mode.
    {"Hole Selection found a hole %1 mm deep: the drilling's Bottom goes deeper. Tick Only Same Hole Depth, or set "
     "the Bottom.",
     "1"},
    // A lathe setup's bar (core/model/src/document/cam/turning.rs).
    {"The bar (%1 mm) is thinner than the part (%2 mm).", "12"},
    {"The bar (%1 mm) is shorter than the part and the stock in front of its face (%2 mm).", "12"},
    // A mill's round bar (core/model-cam/src/document/cam/round_stock.rs,
    // GitHub #2061).
    {"The bodies do not fit in the round bar: it needs a Diameter of at least %1 mm.", "1"},
    {"The bodies do not fit in the round bar: it needs a Length of at least %1 mm.", "1"},
    {"The bodies do not fit in the round bar: it needs a Diameter of at least %1 mm and a Length of at least %2 mm.",
     "12"},
    {"The bodies stick out of the round bar: it needs a Top Offset of at least %1 mm.", "1"},
    {"The bodies stick out of the round bar: it needs a Top Offset of at most %1 mm.", "1"},
    // The newer operations (mitcad#6644). Adaptive Clearing
    // (core/cam/src/ops/adaptive.rs, core/model/src/document/cam.rs): the
    // place each of the two is about is painted, not named.
    {"Left for a smaller tool: %1 too tight for this one, %2 mm² of floor in all, the largest up to %3 mm wide. To "
     "clear it, add an Adaptive Clearing with a smaller tool and tick Rest Machining.",
     "3", "", "", "", "2"},
    {"The Minimum Cutting Radius leaves no way to keep the load in places: %1 mm is used there.", "1"},
    {"The tool goes straight down at a predrill position: drill a hole there first, at least %1 mm wide and down to "
     "Z%2 mm.",
     "12"},
    // Deburr (core/cam/src/ops/deburr.rs).
    {"The break is wider than the chamfer mill's cone: %1 mm of its radius are cone, make the break narrower or use a "
     "larger tool.",
     "1"},
    {"The break is too wide for a ball of %1 mm: make it narrower or use a larger tool.", "1"},
    // Trace (core/cam/src/ops/trace.rs, core/model/src/document/cam/trace.rs).
    {"The V-bit's flat tip is %1 mm wide: it cuts no line %2 mm wide. Make the Line Width larger or use a finer "
     "V-bit.",
     "12"},
    {"The V-bit is %1 mm across: it cuts no line %2 mm wide.", "12"},
    {"Letters %1 mm high run together with lines %2 mm wide: use a finer tool, less depth or larger letters.", "12"},
    {"The trace goes %1 mm deep below its Top, but the tool's flutes are %2 mm long: its shank can rub.", "12"},
    // Texture (core/cam/src/ops/texture.rs).
    {"The Max Cut Depth is more than the Step Down of %1 mm, and a Texture is cut in one pass: lower the Max Cut Depth, "
     "or raise the Step Down if the tool can take it.",
     "1"},
    {"The Max Cut Depth is more than the tool's flutes, which are %1 mm long: lower it, or use a tool with longer "
     "flutes.",
     "1"},
    // Thread Milling (core/model/src/document/cam/thread_mill.rs).
    {"Tool %1's teeth are %2 mm apart, the thread's pitch is %3 mm: choose a thread mill of that pitch, or one with a "
     "single row of teeth.",
     "23"},
    {"The thread's bottom is %1 mm below its top, but the tool sticks out %2 mm: its holder would touch the part.",
     "12"},
    {"The Ø%1 shank does not go into the Ø%2 hole, and the thread's bottom is %3 mm deep, past the tool's %4 mm of "
     "teeth and neck: choose a thread mill with a longer neck or a thinner shank.",
     "34", "", "12"},
    {"The thread's bottom is %1 mm below its top, past the tool's %2 mm of teeth and neck: its shank can rub on the "
     "thread.",
     "12"},
    {"The picked hole is Ø%1 mm, %2 wants Ø%3 mm: drill it to that before the thread.", "13", "", "", "2"},
    {"The picked boss is Ø%1 mm, %2 wants Ø%3 mm.", "13", "", "", "2"},
    // A lathe's drilling on center (core/model/src/document/cam/turning.rs).
    {"The hole is deeper than the tool sticks out of its holder (%1 mm): the holder would run into the part.", "1"},
    {"The drill comes out %1 mm behind the stock, inside the chuck: check that no part stop is there and that the "
     "chuck's bore is wider than %2 mm.",
     "12"},
    // A Contour's calculator (core/model/src/document/cam/cutting_calc.rs).
    {"The Height of Cut %1 mm is taller than the tool's %2 mm flutes.", "12"},
    // A machine's tool in the place of a template's (core/model/src/cam/templates.rs).
    {"Its diameter is %1 mm where the template's is %2 mm: the toolpath changes.", "12"},
    {"Its flutes are %1 mm long where the template's are %2 mm: a cut as deep may rub the shank.", "12"},
    {"It sticks out %1 mm where the template's tool sticks out %2 mm: the holder comes closer to the part.", "12"},
    // The remaining ones (mitcad#6648). Adaptive Clearing's areas left with
    // the refusal's reason as a part (core/model/src/document/cam.rs).
    {"Left uncut: %1. %2", "", "", "", "2"},
    // Drilling: the flutes, the Auto Top (core/model/src/document/cam.rs),
    // the tap for the holes (core/model/src/cam/hole_tools.rs).
    {"The holes go %1 mm deep from Z%2 mm, past the tool's %3 mm flutes: check the chips clear and the holder keeps off "
     "the part.",
     "123"},
    {"Starts at Z%1 mm, where the earlier operations cut the stock down to (Auto Top).", "1"},
    {"The earlier operations already cut the stock down to Z%1 mm here, below this drilling's Bottom: it only drills "
     "air.",
     "1"},
    {"%1's %2 mm flutes are shorter than the %3 mm thread: an %4 tap is made to the holes (check it).", "23"},
    // A tap, a reamer, a boring head or a thread mill where nothing was
    // drilled (core/model/src/document/cam/drilled_first.rs), with what to do
    // as a part (thread_mill.rs has the two with Already Drilled).
    {"Tool %1 would cut into undrilled material: the stock there is at Z%2 mm, it goes to Z%3 mm. %4", "23", "", "",
     "4"},
    {"Drill Ø%1 below Z%2 mm first, in an earlier operation of this setup.", "2", "", "1"},
    {"Drill Ø%1 below Z%2 mm first, in an earlier operation of this setup, or tick Already Drilled.", "2", "", "1"},
    {"Clear the stock round the boss down to Z%1 mm first, in an earlier operation of this setup, or tick Already "
     "Drilled.",
     "1"},
    {"The Ø%1 thread mill does not go into the Ø%2 hole: choose a narrower one.", "", "", "12"},
    // The Clamp Height (core/model/src/document/cam.rs).
    {"Its Clearance Height Z%1 mm is below the setup's Clamp Height: raised to Z%2 mm.", "12"},
    {"Clamp Height: %1 move%2 across lifted to Z%3 mm.", "3"},
    // A mill's Clearance Height in the stock (core/model-cam/src/document/cam.rs).
    {"The Clearance Height Z%1 mm must be above the stock's top, Z%2 mm.", "12"},
    // A lathe's boring and tapping (core/cam/src/turning/drill.rs,
    // core/model/src/document/cam/turning.rs).
    {"The drilled hole is not deep enough for the boring bar: its full diameter ends at Z %1 mm. Drill deeper, or stop "
     "the boring there.",
     "1"},
    {"%1: the hole drilled before it is %2 mm wide, narrower than the tap's drill (%3 mm).", "23"},
    {"%1: the hole drilled before it ends at Z %2 mm, the tap goes to Z %3 mm.", "23"},
    // A tool in words, without and with a holder (core/model/src/cam/templates.rs).
    {"T%1 Ø%2 %3, %4 flutes, %5 mm flutes, %6 mm out", "56", "", "2"},
    {"T%1 Ø%2 %3, %4 flutes, %5 mm flutes, %6 mm out, %7", "56", "", "2"},
    // A rigid tap's room to start, the shank that keeps a finishing off the
    // part and the floors without a level (core/model/src/document/cam.rs,
    // mitcad#6890).
    {"The tap starts %1 mm above the hole. A rigid tap needs about %2 mm, three of its pitches, to get in step with the "
     "spindle: raise the Retract Height.",
     "12"},
    {"The tool's shank is wider than its cutter: along %1 mm of the cut it would touch the part, so the tool keeps off "
     "and leaves material there. A tool with a longer neck or a thinner shank gets closer.",
     "1"},
    {"Up to %1 mm of metal stays on %2 too small for a level of its own. Tick Fine Stepdown to take it down in steps, "
     "or clear it before the finishing.",
     "1"},
    // A thread that is not the model's
    // (core/model-cam/src/document/cam/model_threads.rs, mitcad#7221).
    {"The thread is %1 in the operation and %2 in the model.", "", "", "", "12"},
    {"The thread's pitch is %1 mm in the operation and %2 mm in the model.", "12"},
    // A tight thread mill and one with a wider shank
    // (core/model/src/document/cam/thread_mill.rs, mitcad#6890).
    {"The thread mill goes into the hole with only %1 mm to spare across: a hole drilled a little too small or out of "
     "its place would hold it. Check the hole first, or choose a narrower thread mill.",
     "1"},
    {"The Ø%1 shank is wider than the Ø%2 thread mill, and the thread's bottom is %3 mm deep, past the tool's %4 mm of "
     "teeth and neck: the shank would cut into the thread. Choose a thread mill with a longer neck or a thinner shank.",
     "34", "", "12"},
    // 3D Adaptive Clearing's levels (core/model-cam/src/document/cam.rs).
    {"Up to %1 mm of metal stays on floors with a little fall: levels closer to each other would be more than 500. "
     "Use a larger tool, or clear those floors in an operation of their own.",
     "1"},
    // A boring tool in its bore (core/model-cam/src/document/cam/turning.rs).
    {"%1: its tool needs a bore of at least %2 mm, and goes into one of %3 mm.", "23"},
    {"%1: its bar is %2 mm thick, and goes into a bore of %3 mm.", "23"},
};
const int kCamLengthMessageCount = static_cast<int>(std::size(kCamLengthMessages));

namespace {

// What the sentences above have as a part that is no sentence of the model's
// own list of messages, and so in English in every language (hole_tools.rs).
const CamLengthMessage kCamLengthPieces[] = {
    {"Ø%1 hole", "", "", "1"},
    {"Ø%1 holes", "", "", "1"},
    {"Ø%1 hole. Also a Ø%2 drill: %3", "", "", "12"},
    {"Ø%1 holes. Also a Ø%2 drill: %3", "", "", "12"},
    // A shorter tool passed over: the sentence before "T3 has 5 mm of flute".
    {"%1 Ø%2 %3 spots every hole to Ø%4 (%5 mm deep). Not %6: %7", "5", "", "24"},
    // A thread typed by its diameter and pitch (thread_mill.rs, mitcad#6644).
    {"%1 x %2", "", "", "12"},
};

template <std::size_t Count> ModelMessageCatalogue catalogueOf(const CamLengthMessage (&messages)[Count]) {
  std::vector<const char*> sources;
  for (const CamLengthMessage& message : messages) {
    sources.push_back(message.source);
  }
  return ModelMessageCatalogue(sources.data(), static_cast<int>(sources.size()));
}

const ModelMessageCatalogue& catalogue() {
  static const ModelMessageCatalogue list = catalogueOf(kCamLengthMessages);
  return list;
}

const ModelMessageCatalogue& pieces() {
  static const ModelMessageCatalogue list = catalogueOf(kCamLengthPieces);
  return list;
}

// What stands for the value `index` of a sentence while it is translated: a
// character of the private use area, in no name and no translation.
QChar mark(int index) { return QChar(static_cast<char16_t>(0xE000 + index)); }

// The same for its cutting speeds, after the marks of the lengths, for its
// diameters, for its parts, for the other numbers that have a unit and for
// its areas.
QChar speedMark(int index) { return mark(0x100 + index); }
QChar diameterMark(int index) { return mark(0x200 + index); }
QChar partMark(int index) { return mark(0x300 + index); }
QChar otherMark(int index) { return mark(0x400 + index); }
QChar areaMark(int index) { return mark(0x500 + index); }

// Whether `text` is a number, which the model may write in groups
// ("5,000 mm/min"); `value` gets it.
bool isNumber(QString text, double* value = nullptr) {
  bool number = false;
  const double parsed = text.remove(QLatin1Char(',')).toDouble(&number);
  if (value != nullptr) {
    *value = parsed;
  }
  return number;
}

// Whether `source` writes a unit after its value `index` ("%2 kW").
bool unitFollows(const QString& source, int index) {
  const QString place = QLatin1Char('%') + QString::number(index + 1) + QLatin1Char(' ');
  const qsizetype at = source.indexOf(place);
  if (at < 0) {
    return false;
  }
  const QStringView rest = QStringView(source).mid(at + place.size());
  return rest.startsWith(QLatin1String("mm")) || rest.startsWith(QLatin1String("kW")) ||
         rest.startsWith(QLatin1String("rpm")) || rest.startsWith(QLatin1String("m/min"));
}

// What a language writes between a number and its unit, a space made
// nonbreaking ("6-mm-…" stays).
QString joined(const QString& between) {
  return !between.isEmpty() && between.trimmed().isEmpty() ? QString(kNoBreakSpace) : between;
}

// The values a message names ("34") replaced by their marks; their numbers.
// None when one is no number.
std::optional<std::vector<double>> takeNumbers(const char* places, QStringList& values, QChar (*markOf)(int)) {
  std::vector<double> numbers;
  for (const char* place = places; *place != '\0'; ++place) {
    const int index = *place - '1';
    double value = 0.0;
    if (!isNumber(values.value(index), &value)) {
      return std::nullopt;
    }
    values[index] = QString(markOf(static_cast<int>(numbers.size())));
    numbers.push_back(value);
  }
  return numbers;
}

// The marks of the cutting speeds in `shown` replaced by the speeds in the
// unit's ft/min. A sentence may give its unit once ("at 226 m/min instead of
// 300"): false when it gives none after a speed.
bool fillSpeeds(QString& shown, const std::vector<double>& speeds, const QString& unit) {
  const QString label = surfaceSpeedUnit(unit);
  bool labelled = speeds.empty();
  for (std::size_t i = 0; i < speeds.size(); ++i) {
    const QRegularExpression written(
        QString(speedMark(static_cast<int>(i))) +
            QStringLiteral("(?:([\\s-]*)(?:m|м)\\s*/\\s*(?:min|мин)(?![a-zA-Zа-яА-Я]))?"),
        QRegularExpression::UseUnicodePropertiesOption);
    const QRegularExpressionMatch match = written.match(shown);
    if (!match.hasMatch()) {
      return false;
    }
    // The number: the speed's text without the space and the unit.
    QString value = surfaceSpeedInUnit(speeds[i], unit, QLocale::c()).chopped(label.size() + 1);
    if (match.capturedStart(1) >= 0) {
      value += joined(match.captured(1)) + label;
      labelled = true;
    }
    shown.replace(match.capturedStart(), match.capturedLength(), value);
  }
  return labelled;
}

// The marks of the areas in `shown`, each with the mm² after it, replaced by
// the areas in the unit's square; false when one has no mm² after it.
bool fillAreas(QString& shown, const std::vector<double>& areas, const QString& unit) {
  for (std::size_t i = 0; i < areas.size(); ++i) {
    const QRegularExpression written(QString(areaMark(static_cast<int>(i))) +
                                         QStringLiteral("([\\s-]*)(?:mm|мм)\\s*\\x{00B2}"),
                                     QRegularExpression::UseUnicodePropertiesOption);
    const QRegularExpressionMatch match = written.match(shown);
    if (!match.hasMatch()) {
      return false;
    }
    // "0.25 in²": the number and the label, with the language's own space.
    const QString area = areaInUnit(areas[i], unit);
    const qsizetype space = area.indexOf(QLatin1Char(' '));
    shown.replace(match.capturedStart(), match.capturedLength(),
                  area.left(space) + joined(match.captured(1)) + area.mid(space + 1));
  }
  return true;
}

// A length of a sentence as a number in `unit`: a field's (four decimals),
// and one those would write as 0 with the decimals it needs (V-Carve's least
// Tolerance, 0.0001 mm, is 0.000003937 in).
QString lengthNumber(double millimetres, const QString& unit) {
  const QString number = fieldNumberInUnit(millimetres, unit);
  return number == QLatin1String("0") ? exactLengthText(millimetres, unit).section(QLatin1Char(' '), 0, 0) : number;
}

// How deep a sentence's parts have parts: a spot refused, why its tool is
// too short, that tool's sentence.
constexpr int kMostParts = 3;

std::optional<QString> inUnit(const QString& english, const QString& unit, const MessageTranslation& translated,
                              int depth);

// A text matched to `message` of the list, or of the pieces (`piece`: not
// translated), with its lengths, areas, diameters, feeds and speeds in `unit`,
// each number joined to its unit with a nonbreaking space; `depth` as inUnit has
// it. In mm the model's numbers stay as written. None when one of them cannot
// be told.
std::optional<QString> matchedInUnit(const ModelMessageMatch& found, const CamLengthMessage* message, bool piece,
                                     const QString& unit, const MessageTranslation& translated, int depth) {
  // The same sentence translated with a mark in the place of each length,
  // then each mark and the mm after it replaced by the length in the unit.
  // The cutting speeds the same way, unless the unit keeps them in m/min.
  const bool inMillimetres = millimetreUnit(unit);
  QStringList values = found.values;
  QStringList parts;
  for (const char* place = message->parts; *place != '\0'; ++place) {
    const int index = *place - '1';
    const QString value = values.value(index);
    if (const std::optional<QString> part =
            depth < kMostParts ? inUnit(value, unit, translated, depth + 1) : std::nullopt) {
      values[index] = QString(partMark(static_cast<int>(parts.size())));
      parts << *part;
    } else if (!inMillimetres && value.contains(QChar(0x00D8))) {
      // A diameter in mm without its unit must not stand among inches.
      return std::nullopt;
    }
  }
  const std::optional<std::vector<double>> taken = takeNumbers(message->lengths, values, mark);
  const bool metric = surfaceSpeedUnit(unit) == QLatin1String("m/min");
  const std::optional<std::vector<double>> speeds = takeNumbers(metric ? "" : message->speeds, values, speedMark);
  const std::optional<std::vector<double>> diameters =
      takeNumbers(inMillimetres ? "" : message->diameters, values, diameterMark);
  const std::optional<std::vector<double>> areas =
      takeNumbers(inMillimetres ? "" : message->areas, values, areaMark);
  if (!taken || !speeds || !diameters || !areas) {
    return std::nullopt;
  }
  const std::vector<double>& lengths = *taken;
  // The numbers left as written that have a unit ("%2 kW"; a value replaced
  // by a mark above is no number).
  const QString source = QString::fromUtf8(message->source);
  std::vector<int> others;
  for (int index = 0; index < values.size(); ++index) {
    if (unitFollows(source, index) && isNumber(values.at(index))) {
      others.push_back(index);
      values[index] = QString(otherMark(index));
    }
  }
  const QString filled = fillTemplate(source, values);
  QString shown = piece ? filled : translated(filled);
  for (const int index : others) {
    const QString& number = found.values.at(index);
    shown.replace(QString(otherMark(index)) + QLatin1Char(' '), number + kNoBreakSpace);
    shown.replace(QString(otherMark(index)), number);
  }
  bool labelled = true; // whether the length after this one has its unit
  for (int i = static_cast<int>(lengths.size()) - 1; i >= 0; --i) {
    const QString& asWritten = found.values.at(message->lengths[i] - '1');
    // What the language writes between the number and mm stays ("6-mm-…"),
    // a space made nonbreaking.
    const QRegularExpression written(QString(mark(i)) +
                                         QStringLiteral("([\\s-]*)((?:mm|мм)(/(?:min|мин))?)(?![a-zA-Zа-яА-Я])"),
                                     QRegularExpression::UseUnicodePropertiesOption);
    const QRegularExpressionMatch match = written.match(shown);
    const double millimetres = lengths[static_cast<std::size_t>(i)];
    if (match.hasMatch()) {
      const bool feed = !match.captured(3).isEmpty();
      const QString label = inMillimetres ? match.captured(2) : feed ? feedUnit(unit) : unit;
      // The feed's number: its text without the space and the unit.
      const QString value = inMillimetres ? asWritten
                            : feed        ? roundedFeedInUnit(millimetres, unit).chopped(label.size() + 1)
                                          : lengthNumber(millimetres, unit);
      shown.replace(match.capturedStart(), match.capturedLength(), value + joined(match.captured(1)) + label);
      labelled = true;
      continue;
    }
    // The first length of a range, "2 to 20 mm": its unit is the next one's.
    const qsizetype at = shown.indexOf(mark(i));
    if (at < 0 || (!inMillimetres && (!labelled || i + 1 >= static_cast<int>(lengths.size())))) {
      return std::nullopt;
    }
    shown.replace(at, 1, inMillimetres ? asWritten : lengthNumber(millimetres, unit));
    labelled = false;
  }
  if (!fillSpeeds(shown, *speeds, unit) || !fillAreas(shown, *areas, unit)) {
    return std::nullopt;
  }
  for (int i = 0; i < static_cast<int>(diameters->size()); ++i) {
    shown.replace(diameterMark(i), lengthNumber((*diameters)[static_cast<std::size_t>(i)], unit));
  }
  for (int i = 0; i < static_cast<int>(parts.size()); ++i) {
    shown.replace(partMark(i), parts.at(i));
  }
  return shown;
}

// `english` in the interface language with its lengths, areas, diameters,
// feeds and speeds in `unit`; `depth` 0 for a sentence, more for a part of
// one. None when it is not listed, or a length in it cannot be told.
std::optional<QString> inUnit(const QString& english, const QString& unit, const MessageTranslation& translated,
                              int depth) {
  if (depth > 0) {
    const ModelMessageMatch piece = pieces().match(english);
    if (piece.found()) {
      if (const std::optional<QString> shown =
              matchedInUnit(piece, &kCamLengthPieces[piece.index], true, unit, translated, depth)) {
        return shown;
      }
    }
  }
  const ModelMessageMatch found = catalogue().match(english);
  return found.found() ? matchedInUnit(found, &kCamLengthMessages[found.index], false, unit, translated, depth)
                       : std::nullopt;
}

// A listed sentence after the name of what it is about ("Tapping 1: Tool 3
// would cut into …", as Post Process has a failed operation's refusal and an
// operation's warning, mitcad#6648). None when `english` is itself a sentence
// of the list, or no part of it after a colon is one.
std::optional<QString> inUnitAfterName(const QString& english, const QString& unit,
                                       const MessageTranslation& translated) {
  const QLatin1String separator(": ");
  if (catalogue().match(english).found()) {
    return std::nullopt;
  }
  for (qsizetype colon = english.indexOf(separator); colon >= 0; colon = english.indexOf(separator, colon + 2)) {
    if (const std::optional<QString> sentence = inUnit(english.mid(colon + 2), unit, translated, 0)) {
      // What stands before it translated with a mark in the sentence's
      // place.
      QString shown = translated(english.left(colon + 2) + partMark(0));
      return shown.replace(partMark(0), *sentence);
    }
  }
  return std::nullopt;
}

} // namespace

QString camMessage(const QString& english, const QString& unit) {
  return camMessage(english, unit, [](const QString& sentence) { return modelMessage(sentence); });
}

QString camMessage(const QString& english, const QString& unit, const MessageTranslation& translated) {
  if (const std::optional<QString> shown = inUnit(english, unit, translated, 0)) {
    return *shown;
  }
  if (const std::optional<QString> shown = inUnitAfterName(english, unit, translated)) {
    return *shown;
  }
  // A sentence whose lengths cannot be put in the unit keeps them in mm.
  return millimetreUnit(unit) ? translated(english) : camMessage(english, QStringLiteral("mm"), translated);
}

std::vector<PlayerProblem> problemsInUnit(std::vector<PlayerProblem> problems, const QString& unit) {
  for (PlayerProblem& problem : problems) {
    problem.message = camMessage(userText(problem.message), unit);
  }
  return problems;
}

QString loosePiecesText(const QStringList& messages, const QString& unit) {
  constexpr qsizetype kNamed = 5;
  QStringList shown;
  for (const QString& message : messages.first(std::min(kNamed, messages.size()))) {
    shown << camMessage(userText(message), unit);
  }
  if (messages.size() > kNamed) {
    shown << QCoreApplication::translate("mitcad::MainWindow", "Problems in Simulate lists %n more piece(s) cut free.",
                                         nullptr, static_cast<int>(messages.size() - kNamed));
  }
  return shown.join(QLatin1Char(' '));
}

QString toolChangesNotChecked(const QJsonObject& answer) {
  QStringList shown;
  const QString why = userText(answer.value(QStringLiteral("tool_changes_not_checked")).toString());
  for (const QString& line : why.split(QLatin1Char('\n'), Qt::SkipEmptyParts)) {
    shown << modelMessage(line);
  }
  return shown.join(QLatin1Char(' '));
}

} // namespace mitcad::cam
