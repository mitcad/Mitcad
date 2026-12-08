// SPDX-License-Identifier: MIT
// Remembered values of command panels (mitcad#1028): a new feature's OK
// keeps the fields' values in the settings (commands/<command>/<input>),
// an edit and Cancel keep nothing; a new panel starts with the value read
// back, or with the default when none is kept or it does not evaluate in
// the design at hand. A choice marked so keeps its option (mitcad#1868),
// a check on or off (mitcad#3642: Extrude's Manual Profile Selection).
#include "UnitTests.hpp"
#include "framework/RememberedValues.hpp"

#include <cmath>
#include <cstdio>
#include <limits>
#include <optional>

#include <QByteArray>
#include <QChar>
#include <QCoreApplication>
#include <QPair>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVector>
#include <QtGlobal>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "remembered_values.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const QString kFillet = QStringLiteral("solid.fillet");
const QString kChamfer = QStringLiteral("solid.chamfer");
const QString kRadius = QStringLiteral("radius");

QVector<QPair<QString, QString>> fields(const QString& input, const QString& text) {
  QVector<QPair<QString, QString>> result;
  result.append(qMakePair(input, text));
  return result;
}

// A design whose parameters are `depth` only: an expression naming another
// one does not evaluate.
bool evaluatesHere(const QString& text) { return !text.contains(QStringLiteral("width")); }

void textTests() {
  // The expression is kept, also for a bare number that got its unit; the
  // text while there is no expression; a parameter's name left out.
  CHECK(mitcad::rememberedText(QStringLiteral("3"), QStringLiteral("3 mm")) == QStringLiteral("3 mm"));
  CHECK(mitcad::rememberedText(QStringLiteral(" 3 mm "), QString()) == QStringLiteral("3 mm"));
  CHECK(mitcad::rememberedText(QStringLiteral("r = 3"), QStringLiteral("r = 3 mm")) == QStringLiteral("3 mm"));
  CHECK(mitcad::rememberedText(QStringLiteral("depth / 2"), QStringLiteral("depth / 2")) ==
        QStringLiteral("depth / 2"));
  // A comparison is no name.
  CHECK(mitcad::rememberedText(QStringLiteral("a == b"), QString()) == QStringLiteral("a == b"));
  CHECK(mitcad::rememberedText(QString(), QString()).isEmpty());
  CHECK(mitcad::rememberedValueKey(kFillet, kRadius) == QStringLiteral("commands/solid.fillet/radius"));
}

void storeTests() {
  QSettings().remove(QStringLiteral("commands"));
  // Nothing kept: the default.
  CHECK(mitcad::rememberedValue(kFillet, kRadius).isEmpty());
  mitcad::PanelStart start = mitcad::panelStartText(kFillet, kRadius, QStringLiteral("2 mm"), evaluatesHere);
  CHECK(start.text == QStringLiteral("2 mm"));
  CHECK(!start.fromMemory);
  CHECK(start.remembered.isEmpty());

  // Cancel keeps nothing, nor does an edit's OK.
  mitcad::rememberPanelValues(kFillet, fields(kRadius, QStringLiteral("3 mm")), false, false);
  CHECK(mitcad::rememberedValue(kFillet, kRadius).isEmpty());
  mitcad::rememberPanelValues(kFillet, fields(kRadius, QStringLiteral("3 mm")), true, true);
  CHECK(mitcad::rememberedValue(kFillet, kRadius).isEmpty());

  // A new feature's OK keeps it, read back by the next panel.
  mitcad::rememberPanelValues(kFillet, fields(kRadius, QStringLiteral("3 mm")), true, false);
  CHECK(mitcad::rememberedValue(kFillet, kRadius) == QStringLiteral("3 mm"));
  CHECK(QSettings().value(QStringLiteral("commands/solid.fillet/radius")).toString() == QStringLiteral("3 mm"));
  start = mitcad::panelStartText(kFillet, kRadius, QStringLiteral("2 mm"), evaluatesHere);
  CHECK(start.text == QStringLiteral("3 mm"));
  CHECK(start.fromMemory);
  // Another command's input of the same id keeps its own.
  CHECK(mitcad::panelStartText(kChamfer, kRadius, QStringLiteral("1 mm"), evaluatesHere).text ==
        QStringLiteral("1 mm"));

  // An edit and a Cancel afterwards leave it as it was.
  mitcad::rememberPanelValues(kFillet, fields(kRadius, QStringLiteral("5 mm")), true, true);
  mitcad::rememberPanelValues(kFillet, fields(kRadius, QStringLiteral("6 mm")), false, false);
  CHECK(mitcad::rememberedValue(kFillet, kRadius) == QStringLiteral("3 mm"));
  // An empty field keeps what was kept.
  mitcad::rememberPanelValues(kFillet, fields(kRadius, QString()), true, false);
  CHECK(mitcad::rememberedValue(kFillet, kRadius) == QStringLiteral("3 mm"));

  // An expression kept: used where it evaluates, the default without an
  // error where it does not (a parameter the design lacks).
  mitcad::rememberPanelValues(kFillet, fields(kRadius, QStringLiteral("width / 4")), true, false);
  start = mitcad::panelStartText(kFillet, kRadius, QStringLiteral("2 mm"), evaluatesHere);
  CHECK(start.text == QStringLiteral("2 mm"));
  CHECK(!start.fromMemory);
  CHECK(start.remembered == QStringLiteral("width / 4"));
  start = mitcad::panelStartText(kFillet, kRadius, QStringLiteral("2 mm"),
                                 [](const QString&) { return true; });
  CHECK(start.text == QStringLiteral("width / 4"));
  CHECK(start.fromMemory);

  // Several fields of one OK (Chamfer's Distance and Distance 2).
  QVector<QPair<QString, QString>> sizes = fields(QStringLiteral("distance"), QStringLiteral("2.5 mm"));
  sizes.append(qMakePair(QStringLiteral("distance2"), QStringLiteral("4 mm")));
  mitcad::rememberPanelValues(kChamfer, sizes, true, false);
  CHECK(mitcad::rememberedValue(kChamfer, QStringLiteral("distance")) == QStringLiteral("2.5 mm"));
  CHECK(mitcad::rememberedValue(kChamfer, QStringLiteral("distance2")) == QStringLiteral("4 mm"));
  CHECK(mitcad::rememberedValue(kChamfer, QStringLiteral("angle")).isEmpty());
  QSettings().remove(QStringLiteral("commands"));
}

// A remembered length in a design of another unit (mitcad#3032): kept with
// the unit of its design and its size in mm, it starts a panel in another
// unit at the same length, in that unit.
void lengthTests() {
  QSettings().remove(QStringLiteral("commands"));
  const QString mm = QStringLiteral("mm");
  const QString in = QStringLiteral("in");
  const auto length = [](const QString& unit, double millimetres) {
    mitcad::RememberedLength kept;
    kept.unit = unit;
    kept.millimetres = millimetres;
    return QVector<QPair<QString, mitcad::RememberedLength>>{qMakePair(kRadius, kept)};
  };
  // Nothing kept yet; Cancel and an edit keep nothing.
  CHECK(!mitcad::rememberedLength(kFillet, kRadius));
  mitcad::rememberPanelLengths(kFillet, length(mm, 2.0), false, false);
  mitcad::rememberPanelLengths(kFillet, length(mm, 2.0), true, true);
  CHECK(!mitcad::rememberedLength(kFillet, kRadius));

  // A 2 mm fillet's OK in a design in mm, read back beside the text.
  mitcad::rememberPanelValues(kFillet, fields(kRadius, QStringLiteral("2 mm")), true, false);
  mitcad::rememberPanelLengths(kFillet, length(mm, 2.0), true, false);
  std::optional<mitcad::RememberedLength> kept = mitcad::rememberedLength(kFillet, kRadius);
  CHECK(kept && kept->unit == mm && std::abs(kept->millimetres - 2.0) < 1e-12);
  CHECK(QSettings().value(QStringLiteral("commands/solid.fillet/lengths/radius/unit")).toString() == mm);
  // Beside the remembered value, which stays as it was.
  CHECK(mitcad::rememberedValue(kFillet, kRadius) == QStringLiteral("2 mm"));
  // Another command's input keeps nothing.
  CHECK(!mitcad::rememberedLength(kChamfer, kRadius));

  // A design in inches: the same 2 mm, in inches (0.0787401575 in is
  // 2.0000000005 mm); also a bare 2 typed in the design in mm.
  CHECK(mitcad::rememberedLengthText(QStringLiteral("2 mm"), kept, in, false) == QStringLiteral("0.0787401575 in"));
  CHECK(mitcad::rememberedLengthText(QStringLiteral("2"), kept, in, false) == QStringLiteral("0.0787401575 in"));
  // The design in mm again: as remembered.
  CHECK(mitcad::rememberedLengthText(QStringLiteral("2 mm"), kept, mm, false) == QStringLiteral("2 mm"));
  CHECK(mitcad::rememberedLengthText(QStringLiteral("2"), kept, mm, false) == QStringLiteral("2"));
  // cm: the exact value.
  CHECK(mitcad::rememberedLengthText(QStringLiteral("2 mm"), kept, QStringLiteral("cm"), false) ==
        QStringLiteral("0.2 cm"));

  // The other way: 0.1 in given in a design in inches is 2.54 mm in mm.
  const std::optional<mitcad::RememberedLength> inches = length(in, 2.54).first().second;
  CHECK(mitcad::rememberedLengthText(QStringLiteral("0.1 in"), inches, mm, false) == QStringLiteral("2.54 mm"));
  CHECK(mitcad::rememberedLengthText(QStringLiteral("0.1"), inches, mm, false) == QStringLiteral("2.54 mm"));
  CHECK(mitcad::rememberedLengthText(QStringLiteral("0.1 in"), inches, in, false) == QStringLiteral("0.1 in"));
  // A converted value given back in its first unit is its short text again.
  const std::optional<mitcad::RememberedLength> back = length(in, 0.0787401575 * 25.4).first().second;
  CHECK(mitcad::rememberedLengthText(QStringLiteral("0.0787401575 in"), back, mm, false) == QStringLiteral("2 mm"));

  // A unit typed in place of the design's: as typed (5 mm in a design in
  // inches stays 5 mm everywhere).
  const std::optional<mitcad::RememberedLength> typedMm = length(in, 5.0).first().second;
  CHECK(mitcad::rememberedLengthText(QStringLiteral("5 mm"), typedMm, mm, false) == QStringLiteral("5 mm"));
  CHECK(mitcad::rememberedLengthText(QStringLiteral("5 mm"), typedMm, in, false) == QStringLiteral("5 mm"));
  // An expression naming parameters: as remembered.
  CHECK(mitcad::rememberedLengthText(QStringLiteral("depth / 2"), kept, in, true) == QStringLiteral("depth / 2"));
  // An expression without parameters given in mm: its size in inches.
  const std::optional<mitcad::RememberedLength> sum = length(mm, 3.0).first().second;
  CHECK(mitcad::rememberedLengthText(QStringLiteral("2 + 1"), sum, in, false) == QStringLiteral("0.118110236 in"));
  CHECK(mitcad::rememberedLengthText(QStringLiteral("2 + 1"), sum, mm, false) == QStringLiteral("2 + 1"));

  // A value kept before the units were: its written unit counts as its
  // design's; a bare number stays as it is (its unit is not known).
  CHECK(mitcad::rememberedLengthText(QStringLiteral("2 mm"), std::nullopt, in, false) ==
        QStringLiteral("0.0787401575 in"));
  CHECK(mitcad::rememberedLengthText(QStringLiteral("2"), std::nullopt, in, false) == QStringLiteral("2"));
  CHECK(mitcad::rememberedLengthText(QStringLiteral("2 + 1"), std::nullopt, in, false) == QStringLiteral("2 + 1"));
  // A design unit not in the table: as remembered.
  CHECK(mitcad::rememberedLengthText(QStringLiteral("2 mm"), kept, QStringLiteral("parsec"), false) ==
        QStringLiteral("2 mm"));

  // The next OK replaces the unit and the size; one without a known size
  // keeps the unit only.
  mitcad::rememberPanelLengths(kFillet, length(in, 2.54), true, false);
  kept = mitcad::rememberedLength(kFillet, kRadius);
  CHECK(kept && kept->unit == in && std::abs(kept->millimetres - 2.54) < 1e-12);
  mitcad::rememberPanelLengths(kFillet, length(mm, std::numeric_limits<double>::quiet_NaN()), true, false);
  kept = mitcad::rememberedLength(kFillet, kRadius);
  CHECK(kept && kept->unit == mm && std::isnan(kept->millimetres));
  QSettings().remove(QStringLiteral("commands"));
}

// A choice marked to remember (mitcad#1868): Flange's Measured and
// Position keep the option chosen on a new flange's OK, used where the
// choice offers it.
void choiceTests() {
  QSettings().remove(QStringLiteral("commands"));
  const QString flange = QStringLiteral("sheet.flange");
  const QString position = QStringLiteral("position");
  const QStringList offered = {QStringLiteral("bend_line"), QStringLiteral("inside"), QStringLiteral("outside")};
  // Nothing kept: the default.
  mitcad::PanelStart start = mitcad::panelStartChoice(flange, position, QStringLiteral("bend_line"), offered);
  CHECK(start.text == QStringLiteral("bend_line"));
  CHECK(!start.fromMemory);

  // An edit and Cancel keep nothing; a new flange's OK keeps the option.
  mitcad::rememberPanelValues(flange, fields(position, QStringLiteral("outside")), true, true);
  mitcad::rememberPanelValues(flange, fields(position, QStringLiteral("inside")), false, false);
  CHECK(mitcad::rememberedValue(flange, position).isEmpty());
  mitcad::rememberPanelValues(flange, fields(position, QStringLiteral("outside")), true, false);
  CHECK(QSettings().value(QStringLiteral("commands/sheet.flange/position")).toString() == QStringLiteral("outside"));
  start = mitcad::panelStartChoice(flange, position, QStringLiteral("bend_line"), offered);
  CHECK(start.text == QStringLiteral("outside"));
  CHECK(start.fromMemory);

  // An option the choice no longer offers: the default, without an error.
  start = mitcad::panelStartChoice(flange, position, QStringLiteral("bend_line"),
                                   {QStringLiteral("bend_line"), QStringLiteral("inside")});
  CHECK(start.text == QStringLiteral("bend_line"));
  CHECK(!start.fromMemory);
  CHECK(start.remembered == QStringLiteral("outside"));
  QSettings().remove(QStringLiteral("commands"));
}

// A check marked to remember (mitcad#3642): Extrude's Manual Profile
// Selection, off until a new extrusion's OK keeps it on; an edit and Cancel
// keep nothing, and a kept text that is no check's is the default.
void checkTests() {
  QSettings().remove(QStringLiteral("commands"));
  const QString extrude = QStringLiteral("solid.extrude");
  const QString manual = QStringLiteral("manual_profiles");
  mitcad::PanelStart start = mitcad::panelStartCheck(extrude, manual, false);
  CHECK(start.text == mitcad::rememberedCheckText(false));
  CHECK(!start.fromMemory);
  mitcad::rememberPanelValues(extrude, fields(manual, mitcad::rememberedCheckText(true)), true, true);
  mitcad::rememberPanelValues(extrude, fields(manual, mitcad::rememberedCheckText(true)), false, false);
  CHECK(mitcad::rememberedValue(extrude, manual).isEmpty());
  mitcad::rememberPanelValues(extrude, fields(manual, mitcad::rememberedCheckText(true)), true, false);
  CHECK(QSettings().value(QStringLiteral("commands/solid.extrude/manual_profiles")).toString() == QStringLiteral("on"));
  start = mitcad::panelStartCheck(extrude, manual, false);
  CHECK(start.text == QStringLiteral("on"));
  CHECK(start.fromMemory);
  // Turned off on the next OK: off again.
  mitcad::rememberPanelValues(extrude, fields(manual, mitcad::rememberedCheckText(false)), true, false);
  start = mitcad::panelStartCheck(extrude, manual, false);
  CHECK(start.text == QStringLiteral("off"));
  CHECK(start.fromMemory);
  // Not a check's text: the default.
  QSettings().setValue(QStringLiteral("commands/solid.extrude/manual_profiles"), QStringLiteral("maybe"));
  start = mitcad::panelStartCheck(extrude, manual, true);
  CHECK(start.text == QStringLiteral("on"));
  CHECK(!start.fromMemory);
  QSettings().remove(QStringLiteral("commands"));
}

// A panel's settings kept by size (mitcad#1298): Thread's whole panel with
// the face's diameter and side.
const QString kThread = QStringLiteral("solid.thread");

mitcad::PanelSizeKey sizeKey(double diameter, const QString& side) {
  mitcad::PanelSizeKey key;
  key.diameter = diameter;
  key.side = side;
  return key;
}

// An M10 modelled left-hand thread 12 mm long in a Ø8.5 hole.
mitcad::PanelSettings m10Settings() {
  mitcad::PanelSettings settings;
  settings.key = sizeKey(8.5, QStringLiteral("internal"));
  settings.values.insert(QStringLiteral("length"), QStringLiteral("12 mm"));
  settings.values.insert(QStringLiteral("offset"), QStringLiteral("0 mm"));
  settings.choices.insert(QStringLiteral("standard"), QStringLiteral("iso_metric"));
  settings.choices.insert(QStringLiteral("designation"), QStringLiteral("M10x1.5"));
  settings.choices.insert(QStringLiteral("class"), QStringLiteral("6H"));
  settings.choices.insert(QStringLiteral("direction"), QStringLiteral("left"));
  settings.checks.insert(QStringLiteral("modeled"), true);
  settings.checks.insert(QStringLiteral("full_length"), false);
  return settings;
}

void sizeKeyTests() {
  CHECK(sizeKey(8.5, QStringLiteral("internal")).text() == QStringLiteral("%1%2").arg(QChar(0x00D8)).arg(QStringLiteral("8.5 internal")));
  CHECK(sizeKey(6.8000004, QStringLiteral("external")).text() ==
        QStringLiteral("%1%2").arg(QChar(0x00D8)).arg(QStringLiteral("6.8 external")));
  // Within 0.001 mm and on the same side only.
  CHECK(sizeKey(8.5, QStringLiteral("internal")).matches(sizeKey(8.5, QStringLiteral("internal"))));
  CHECK(sizeKey(8.5, QStringLiteral("internal")).matches(sizeKey(8.5009, QStringLiteral("internal"))));
  CHECK(sizeKey(8.5, QStringLiteral("internal")).matches(sizeKey(8.499, QStringLiteral("internal"))));
  CHECK(!sizeKey(8.5, QStringLiteral("internal")).matches(sizeKey(8.502, QStringLiteral("internal"))));
  CHECK(!sizeKey(8.5, QStringLiteral("internal")).matches(sizeKey(6.8, QStringLiteral("internal"))));
  CHECK(!sizeKey(8.5, QStringLiteral("internal")).matches(sizeKey(8.5, QStringLiteral("external"))));
  CHECK(!sizeKey(8.5, QString()).matches(sizeKey(8.5, QString())));
  CHECK(mitcad::panelSettingsGroup(kThread) == QStringLiteral("commands/solid.thread/last_settings"));
}

void panelSettingsTests() {
  QSettings().remove(QStringLiteral("commands"));
  CHECK(!mitcad::keptPanelSettings(kThread).has_value());

  // Cancel keeps nothing, nor does an edit's OK.
  mitcad::keepPanelSettings(kThread, m10Settings(), false, false);
  CHECK(!mitcad::keptPanelSettings(kThread).has_value());
  mitcad::keepPanelSettings(kThread, m10Settings(), true, true);
  CHECK(!mitcad::keptPanelSettings(kThread).has_value());

  // A new thread's OK keeps values, choices and checks, read back.
  mitcad::keepPanelSettings(kThread, m10Settings(), true, false);
  std::optional<mitcad::PanelSettings> kept = mitcad::keptPanelSettings(kThread);
  CHECK(kept.has_value());
  if (kept) {
    CHECK(kept->key.matches(sizeKey(8.5, QStringLiteral("internal"))));
    CHECK(kept->key.side == QStringLiteral("internal"));
    CHECK(kept->values.value(QStringLiteral("length")) == QStringLiteral("12 mm"));
    CHECK(kept->values.value(QStringLiteral("offset")) == QStringLiteral("0 mm"));
    CHECK(kept->choices.value(QStringLiteral("designation")) == QStringLiteral("M10x1.5"));
    CHECK(kept->choices.value(QStringLiteral("class")) == QStringLiteral("6H"));
    CHECK(kept->choices.value(QStringLiteral("direction")) == QStringLiteral("left"));
    CHECK(kept->checks.contains(QStringLiteral("modeled")) && kept->checks.value(QStringLiteral("modeled")));
    CHECK(kept->checks.contains(QStringLiteral("full_length")) && !kept->checks.value(QStringLiteral("full_length")));
    CHECK(mitcad::changedSettings(*kept, m10Settings()).isEmpty());
  }
  CHECK(QSettings().value(QStringLiteral("commands/solid.thread/last_settings/choices/direction")).toString() ==
        QStringLiteral("left"));
  // Beside the remembered values, not one of them.
  CHECK(mitcad::rememberedValue(kThread, QStringLiteral("length")).isEmpty());

  // An edit and a Cancel afterwards leave them as they were.
  mitcad::PanelSettings other = m10Settings();
  other.choices.insert(QStringLiteral("direction"), QStringLiteral("right"));
  mitcad::keepPanelSettings(kThread, other, true, true);
  mitcad::keepPanelSettings(kThread, other, false, false);
  kept = mitcad::keptPanelSettings(kThread);
  CHECK(kept && kept->choices.value(QStringLiteral("direction")) == QStringLiteral("left"));
  // Settings without a size keep nothing either.
  other.key = sizeKey(6.8, QString());
  mitcad::keepPanelSettings(kThread, other, true, false);
  kept = mitcad::keptPanelSettings(kThread);
  CHECK(kept && kept->key.matches(sizeKey(8.5, QStringLiteral("internal"))));

  // The next OK replaces them, whatever their size: a Ø6.8 cosmetic thread
  // without a length leaves none of the M10's.
  mitcad::PanelSettings m8;
  m8.key = sizeKey(6.8, QStringLiteral("internal"));
  m8.choices.insert(QStringLiteral("designation"), QStringLiteral("M8x1.25"));
  m8.checks.insert(QStringLiteral("modeled"), false);
  mitcad::keepPanelSettings(kThread, m8, true, false);
  kept = mitcad::keptPanelSettings(kThread);
  CHECK(kept.has_value());
  if (kept) {
    CHECK(!kept->key.matches(sizeKey(8.5, QStringLiteral("internal"))));
    CHECK(kept->key.matches(sizeKey(6.8, QStringLiteral("internal"))));
    CHECK(!kept->values.contains(QStringLiteral("length")));
    CHECK(!kept->choices.contains(QStringLiteral("direction")));
    CHECK(kept->choices.value(QStringLiteral("designation")) == QStringLiteral("M8x1.25"));
    CHECK(kept->checks.contains(QStringLiteral("modeled")) && !kept->checks.value(QStringLiteral("modeled")));
  }
  QSettings().remove(QStringLiteral("commands"));
}

// Thread's settings kept by size in another design's unit (mitcad#3065):
// a custom M10x1.5 thread 12 mm long given in a design in mm, kept with
// each length's unit and size, starts at the same lengths in a design in
// inches; back in mm they are the short texts again.
void keptLengthTests() {
  QSettings().remove(QStringLiteral("commands"));
  const QString mm = QStringLiteral("mm");
  const QString in = QStringLiteral("in");
  const auto length = [](const QString& unit, double millimetres) {
    mitcad::RememberedLength kept;
    kept.unit = unit;
    kept.millimetres = millimetres;
    return kept;
  };
  mitcad::PanelSettings given = m10Settings();
  given.values.insert(QStringLiteral("thread_major"), QStringLiteral("10 mm"));
  given.values.insert(QStringLiteral("thread_pitch"), QStringLiteral("1.5"));
  given.values.insert(QStringLiteral("radial_clearance"), QStringLiteral("0.1 mm"));
  given.values.insert(QStringLiteral("starts"), QStringLiteral("2"));
  given.lengths.insert(QStringLiteral("length"), length(mm, 12.0));
  given.lengths.insert(QStringLiteral("offset"), length(mm, 0.0));
  given.lengths.insert(QStringLiteral("thread_major"), length(mm, 10.0));
  given.lengths.insert(QStringLiteral("thread_pitch"), length(mm, 1.5));
  given.lengths.insert(QStringLiteral("radial_clearance"), length(mm, 0.1));
  // A length without a value keeps nothing beside it.
  given.lengths.insert(QStringLiteral("flank_clearance"), length(mm, 0.2));
  mitcad::keepPanelSettings(kThread, given, true, false);
  CHECK(QSettings().value(QStringLiteral("commands/solid.thread/last_settings/lengths/length/unit")).toString() == mm);
  CHECK(QSettings().value(QStringLiteral("commands/solid.thread/last_settings/lengths/length/mm")).toDouble() == 12.0);
  const std::optional<mitcad::PanelSettings> kept = mitcad::keptPanelSettings(kThread);
  CHECK(kept.has_value());
  if (kept) {
    CHECK(kept->lengths.size() == 5);
    CHECK(!kept->lengths.contains(QStringLiteral("flank_clearance")));
    CHECK(!kept->lengths.contains(QStringLiteral("starts")));
    CHECK(kept->lengths.value(QStringLiteral("thread_pitch")).unit == mm);
    CHECK(kept->lengths.value(QStringLiteral("thread_pitch")).millimetres == 1.5);
    // The kept lengths do not count as changed settings.
    CHECK(mitcad::changedSettings(*kept, given).isEmpty());

    // In a design in inches each length starts at the same length.
    CHECK(mitcad::keptLengthText(*kept, QStringLiteral("length"), in, false) == QStringLiteral("0.472440945 in"));
    CHECK(mitcad::keptLengthText(*kept, QStringLiteral("offset"), in, false) == QStringLiteral("0 in"));
    CHECK(mitcad::keptLengthText(*kept, QStringLiteral("thread_major"), in, false) ==
          QStringLiteral("0.3937007874 in"));
    CHECK(mitcad::keptLengthText(*kept, QStringLiteral("thread_pitch"), in, false) ==
          QStringLiteral("0.059055118 in"));
    CHECK(mitcad::keptLengthText(*kept, QStringLiteral("radial_clearance"), in, false) ==
          QStringLiteral("0.003937008 in"));
    // In the design's own unit, as given (the bare pitch too).
    CHECK(mitcad::keptLengthText(*kept, QStringLiteral("length"), mm, false) == QStringLiteral("12 mm"));
    CHECK(mitcad::keptLengthText(*kept, QStringLiteral("thread_pitch"), mm, false) == QStringLiteral("1.5"));
  }

  // Kept in a design in inches: back in mm the short texts; a unit typed in
  // place of the design's and an expression naming parameters stay.
  mitcad::PanelSettings inches = m10Settings();
  inches.values.insert(QStringLiteral("length"), QStringLiteral("0.472440945 in"));
  inches.values.insert(QStringLiteral("offset"), QStringLiteral("5 mm"));
  inches.values.insert(QStringLiteral("thread_major"), QStringLiteral("depth / 2"));
  inches.lengths.insert(QStringLiteral("length"), length(in, 12.0));
  inches.lengths.insert(QStringLiteral("offset"), length(in, 5.0));
  inches.lengths.insert(QStringLiteral("thread_major"), length(in, 10.0));
  mitcad::keepPanelSettings(kThread, inches, true, false);
  const std::optional<mitcad::PanelSettings> back = mitcad::keptPanelSettings(kThread);
  CHECK(back.has_value());
  if (back) {
    CHECK(mitcad::keptLengthText(*back, QStringLiteral("length"), mm, false) == QStringLiteral("12 mm"));
    CHECK(mitcad::keptLengthText(*back, QStringLiteral("offset"), mm, false) == QStringLiteral("5 mm"));
    CHECK(mitcad::keptLengthText(*back, QStringLiteral("offset"), in, false) == QStringLiteral("5 mm"));
    CHECK(mitcad::keptLengthText(*back, QStringLiteral("thread_major"), mm, true) == QStringLiteral("depth / 2"));
    // The M10's mm lengths went with the set it replaced.
    CHECK(!back->lengths.contains(QStringLiteral("thread_pitch")));
  }

  // Settings kept before mitcad#3065 have no units beside them: a written
  // unit counts as the design's, a bare number stays.
  mitcad::PanelSettings old = m10Settings();
  old.values.insert(QStringLiteral("thread_pitch"), QStringLiteral("1.5"));
  CHECK(old.lengths.isEmpty());
  CHECK(mitcad::keptLengthText(old, QStringLiteral("length"), in, false) == QStringLiteral("0.472440945 in"));
  CHECK(mitcad::keptLengthText(old, QStringLiteral("thread_pitch"), in, false) == QStringLiteral("1.5"));
  QSettings().remove(QStringLiteral("commands"));
}

void changedTests() {
  // What differs from where a panel started: a changed value, choice or
  // check, and one only one side has; sorted, each once.
  const mitcad::PanelSettings start = m10Settings();
  CHECK(mitcad::changedSettings(start, start).isEmpty());
  mitcad::PanelSettings now = start;
  now.values.insert(QStringLiteral("length"), QStringLiteral("14 mm"));
  now.choices.insert(QStringLiteral("direction"), QStringLiteral("right"));
  now.checks.insert(QStringLiteral("modeled"), false);
  now.checks.insert(QStringLiteral("chamfer"), true);
  CHECK(mitcad::changedSettings(start, now) ==
        QStringList({QStringLiteral("chamfer"), QStringLiteral("direction"), QStringLiteral("length"),
                     QStringLiteral("modeled")}));
  CHECK(mitcad::changedSettings(now, start) == mitcad::changedSettings(start, now));
}

void switchTests() {
  // On unless MITCAD_REMEMBER_PANEL_VALUES is 0 (the UI test libraries').
  const QByteArray before = qgetenv("MITCAD_REMEMBER_PANEL_VALUES");
  const bool had = qEnvironmentVariableIsSet("MITCAD_REMEMBER_PANEL_VALUES");
  qunsetenv("MITCAD_REMEMBER_PANEL_VALUES");
  CHECK(mitcad::panelValuesRemembered());
  qputenv("MITCAD_REMEMBER_PANEL_VALUES", "1");
  CHECK(mitcad::panelValuesRemembered());
  qputenv("MITCAD_REMEMBER_PANEL_VALUES", "0");
  CHECK(!mitcad::panelValuesRemembered());
  if (had) {
    qputenv("MITCAD_REMEMBER_PANEL_VALUES", before);
  } else {
    qunsetenv("MITCAD_REMEMBER_PANEL_VALUES");
  }
}

} // namespace

int rememberedValuesTests() {
  textTests();
  sizeKeyTests();
  changedTests();
  switchTests();
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("remembered_values"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  CHECK(QSettings().fileName().startsWith(directory.path()));
  storeTests();
  lengthTests();
  choiceTests();
  checkTests();
  panelSettingsTests();
  keptLengthTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(rememberedValuesTests);
