// SPDX-License-Identifier: MIT
#include "CutListTables.hpp"

#include <algorithm>
#include <cmath>
#include <limits>

#include <QCoreApplication>
#include <QHash>
#include <QList>
#include <QObject>
#include <QStringList>

#include "TimberSections.hpp"

namespace mitcad::build {
namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kNaN = std::numeric_limits<double>::quiet_NaN();

// The imperial quantities (the international foot and pound).
constexpr double kMillimetresPerFoot = 304.8;
constexpr double kMetresPerFoot = 0.3048;
constexpr double kKilogramsPerPound = 0.45359237;
constexpr double kSquareMetresPerSquareFoot = kMetresPerFoot * kMetresPerFoot;
constexpr double kCubicMetresPerCubicFoot = kSquareMetresPerSquareFoot * kMetresPerFoot;
// A board foot: 144 cubic inches.
constexpr double kCubicMetresPerBoardFoot = 144.0 * 0.0254 * 0.0254 * 0.0254;
constexpr double kSquareMillimetresPerSquareInch = 25.4 * 25.4;
constexpr double kCubicMillimetresPerCubicInch = 25.4 * 25.4 * 25.4;

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// A length of the answers in mm: a number, or build_preview's {"value",
// "target", "mode"} (BuildModel.hpp's lengthOf).
double lengthOf(const QJsonValue& value) {
  if (value.isDouble()) {
    return value.toDouble();
  }
  const QJsonValue number = value.toObject().value(QStringLiteral("value"));
  return number.isDouble() ? number.toDouble() : kNaN;
}

// A length in mm with one decimal, as the cut list always showed it.
QString millimetresText(double value) {
  if (!std::isfinite(value)) {
    return QString();
  }
  return QString::number(std::round(value * 10.0) / 10.0, 'f', 1);
}

// A number with `decimals` decimals; empty for no number.
QString fixed(const QJsonValue& value, int decimals, double scale = 1.0) {
  return value.isDouble() ? QString::number(value.toDouble() / scale, 'f', decimals) : QString();
}

QString unitOf(const LengthFormat& units) { return units.unit.isEmpty() ? QStringLiteral("mm") : units.unit; }

// Where a panel row's panels lie on the design's nests (mitcad#2604, step
// 5; the cut list's `nested`): "Nest 1: S01-1, S01-2", nests apart by
// "; "; empty when none is nested.
QString nestedText(const QJsonObject& row) {
  QStringList nests;
  QHash<QString, QStringList> keys;
  for (const QJsonValue& value : row.value(QStringLiteral("nested")).toArray()) {
    const QJsonObject copy = value.toObject();
    const QString nest = copy.value(QStringLiteral("name")).toString();
    if (!keys.contains(nest)) {
      nests << nest;
    }
    keys[nest] << copy.value(QStringLiteral("key")).toString();
  }
  QStringList parts;
  for (const QString& nest : nests) {
    parts << QStringLiteral("%1: %2").arg(nest, keys.value(nest).join(QStringLiteral(", ")));
  }
  return parts.join(QStringLiteral("; "));
}

// A cut's angle (radians, as the replies give angles) in degrees: "45 deg",
// or "0".
QString angleText(const QJsonValue& angle) {
  const double degrees = angle.toDouble() * 180.0 / kPi;
  if (!angle.isDouble() || !std::isfinite(degrees) || std::abs(degrees) < 1e-6) {
    return QStringLiteral("0");
  }
  return QStringLiteral("%1 deg").arg(QString::number(std::round(degrees * 10.0) / 10.0, 'g', 6));
}

// An end of a cut part: "square", or "45 deg (x)".
QString endText(const QJsonValue& value) {
  const QJsonObject end = value.toObject();
  const QString shown = angleText(end.value(QStringLiteral("angle")));
  if (shown == QStringLiteral("0")) {
    return QObject::tr("square");
  }
  const QString tilt = text(end, "tilt");
  return tilt.isEmpty() ? shown : QStringLiteral("%1 (%2)").arg(shown, tilt);
}

// The holes machined into a part: "D6.8 x 15 M8 at end_a" in a mm design,
// the sizes in the design's unit in another. The cut list's are flat, {at,
// diameter, depth, thread, connector}; build_edit's {end, hole: {...}}.
QString machiningText(const QJsonValue& value, const LengthFormat& units) {
  QStringList holes;
  for (const QJsonValue& entry : value.toArray()) {
    const QJsonObject item = entry.toObject();
    // A joinery cut (mitcad#478): {kind, size, with}, "half_lap 148 x 24 x 148".
    if (!text(item, "kind").isEmpty()) {
      QStringList size;
      for (const QJsonValue& side : item.value(QStringLiteral("size")).toArray()) {
        size << listLengthText(side.toDouble(kNaN), units);
      }
      holes << QStringLiteral("%1 %2").arg(text(item, "kind"), size.join(QStringLiteral(" x "))).trimmed();
      continue;
    }
    const QJsonObject hole = item.value(QStringLiteral("hole")).isObject() ? item.value(QStringLiteral("hole")).toObject() : item;
    QString shown = QStringLiteral("D%1").arg(listLengthText(hole.value(QStringLiteral("diameter")).toDouble(kNaN), units));
    const double depth = hole.value(QStringLiteral("depth")).toDouble(kNaN);
    if (std::isfinite(depth)) {
      shown += QStringLiteral(" x %1").arg(listLengthText(depth, units));
    }
    if (!text(hole, "thread").isEmpty()) {
      shown += QLatin1Char(' ') + text(hole, "thread");
    }
    if (!text(item, "end").isEmpty()) {
      shown += QObject::tr(" at end %1").arg(text(item, "end"));
    } else if (!text(item, "at").isEmpty()) {
      shown += QObject::tr(" at %1").arg(text(item, "at"));
    }
    holes << shown;
  }
  return holes.join(QStringLiteral("; "));
}

// The running length of timber given in metres: metres with three
// decimals, or feet with two in an imperial list.
QString runningText(const QJsonValue& metres, const LengthFormat& units) {
  return imperialLists(units) ? fixed(metres, 2, kMetresPerFoot) : fixed(metres, 3);
}
// A timber volume given in m³: m³ with four decimals, or board feet with
// two in an imperial list.
QString timberVolumeText(const QJsonValue& volume, const LengthFormat& units) {
  return imperialLists(units) ? fixed(volume, 2, kCubicMetresPerBoardFoot) : fixed(volume, 4);
}
// An area given in m²: m² with three decimals, or ft² with two in an
// imperial list (mitcad#477's covered area, the panels' area).
QString largeAreaText(const QJsonValue& area, const LengthFormat& units) {
  return imperialLists(units) ? fixed(area, 2, kSquareMetresPerSquareFoot) : fixed(area, 3);
}
// An area given in mm²: mm² with `millimetreDecimals`, or in² with three
// in an imperial list.
QString smallAreaText(const QJsonValue& area, const LengthFormat& units, int millimetreDecimals) {
  return imperialLists(units) ? fixed(area, 3, kSquareMillimetresPerSquareInch) : fixed(area, millimetreDecimals);
}

// A timber section's actual size, thickness first: "38.1x88.9" in a mm
// design (as before), "1.5x3.5" in an inch one, `1 1/2" x 3 1/2"` in
// fractional inches.
QString actualText(const QJsonValue& value, const LengthFormat& units) {
  if (millimetreLists(units)) {
    return sectionText(value);
  }
  const QJsonObject section = value.toObject();
  const double width = section.value(QStringLiteral("width")).toDouble(kNaN);
  const double height = section.value(QStringLiteral("height")).toDouble(kNaN);
  if (!std::isfinite(width) || !std::isfinite(height)) {
    return QString();
  }
  const QString separator = units.display == LengthDisplay::Decimal ? QStringLiteral("x") : QStringLiteral(" x ");
  return listLengthText(height, units) + separator + listLengthText(width, units);
}

// A cut row's timber columns (mitcad#478; reference/build.md, "BUILD: timber
// construction", *Lists*): material, grade, finish, nominal and actual
// section, running length, volume; empty for a row that is no timber.
QStringList timberCells(const QJsonObject& row, bool namedNominal, const LengthFormat& units) {
  if (text(row, "kind") != QStringLiteral("timber")) {
    return QStringList(7, QString());
  }
  const QJsonObject material = row.value(QStringLiteral("material")).toObject();
  return {text(material, "species"),
          text(material, "grade"),
          text(material, "finish"),
          sectionText(row.value(QStringLiteral("nominal")), namedNominal),
          actualText(row.value(QStringLiteral("section")), units),
          runningText(row.value(QStringLiteral("running_metres")), units),
          timberVolumeText(row.value(QStringLiteral("volume")), units)};
}

// A cut row's profiled board columns (mitcad#477; reference/build.md, "BUILD:
// timber construction", *Profiled boards*): the profile, the cover width
// and the area covered; empty for a row that is no profiled board.
QStringList boardCells(const QJsonObject& row, const LengthFormat& units) {
  if (text(row, "profile").isEmpty()) {
    return QStringList(3, QString());
  }
  return {text(row, "profile").replace(QLatin1Char('_'), QLatin1Char(' ')),
          listLengthText(row.value(QStringLiteral("cover")).toDouble(kNaN), units),
          largeAreaText(row.value(QStringLiteral("area")), units)};
}

QString countText(const QJsonValue& value) {
  if (value.isDouble()) {
    return QString::number(value.toInt());
  }
  if (value.isArray()) {
    return QString::number(value.toArray().size());
  }
  return value.toString();
}

} // namespace

int listLengthDecimals(const QString& unit) {
  const double steps = std::ceil(std::log10(lengthUnitSize(unit)) - 1e-9);
  return std::clamp(1 + static_cast<int>(steps), 0, 12);
}

bool imperialLists(const LengthFormat& units) {
  static const QStringList imperial{QStringLiteral("in"), QStringLiteral("ft"), QStringLiteral("mil"),
                                    QStringLiteral("yd")};
  return units.display != LengthDisplay::Decimal || imperial.contains(units.unit);
}

bool millimetreLists(const LengthFormat& units) {
  return units.display == LengthDisplay::Decimal && millimetreUnit(units.unit);
}

QString listLengthUnit(const LengthFormat& units) {
  switch (units.display) {
  case LengthDisplay::FractionalInches:
    return QStringLiteral("in");
  case LengthDisplay::FeetInches:
    return QStringLiteral("ft, in");
  case LengthDisplay::Decimal:
    break;
  }
  return millimetreUnit(units.unit) ? QStringLiteral("mm") : unitOf(units);
}

QString listLengthText(double millimetres, const LengthFormat& units) {
  return listLengthText(millimetres, units, millimetresText(millimetres));
}

QString listLengthText(double millimetres, const LengthFormat& units, const QString& millimetreText) {
  if (!std::isfinite(millimetres)) {
    return QString();
  }
  if (millimetreLists(units)) {
    return millimetreText;
  }
  if (units.display != LengthDisplay::Decimal) {
    const QString fractional = fractionalLengthText(millimetres, units.display);
    if (!fractional.isEmpty()) {
      return fractional;
    }
  }
  const QString unit = unitOf(units);
  return plainDecimal(millimetres / lengthUnitSize(unit), listLengthDecimals(unit));
}

QString listLengthWithUnit(double millimetres, const LengthFormat& units) {
  const QString shown = listLengthText(millimetres, units);
  if (shown.isEmpty() || units.display != LengthDisplay::Decimal) {
    return shown;
  }
  return shown + QLatin1Char(' ') + listLengthUnit(units);
}

QString listMassText(const QJsonValue& kilograms, const LengthFormat& units) {
  return imperialLists(units) ? fixed(kilograms, 3, kKilogramsPerPound) : fixed(kilograms, 3);
}

QString listMassUnit(const LengthFormat& units) {
  return imperialLists(units) ? QStringLiteral("lb") : QStringLiteral("kg");
}

QString lengthHeader(const QString& unit, const char* millimetres, const char* pattern) {
  return unit == QLatin1String("mm") ? QCoreApplication::translate("QObject", millimetres)
                                     : QCoreApplication::translate("QObject", pattern).arg(unit);
}

QString massHeader(const QString& unit, const char* kilograms, const char* pattern) {
  return unit == QLatin1String("kg") ? QCoreApplication::translate("QObject", kilograms)
                                     : QCoreApplication::translate("QObject", pattern).arg(unit);
}

std::optional<double> kerfMillimetres(const QString& typed, const QString& unit) {
  QString plain = typed.trimmed();
  plain.replace(QLatin1Char(','), QLatin1Char('.'));
  return plainLength(plain, unit.isEmpty() ? QStringLiteral("mm") : unit);
}

QVector<ListTable> cutListTables(const QJsonObject& answer, const LengthFormat& units) {
  const QString unit = listLengthUnit(units);
  const QString mass = listMassUnit(units);
  const bool imperial = imperialLists(units);
  // Timber (mitcad#478): its columns only when the design has timber.
  const bool timber = answer.value(QStringLiteral("timber")).toBool();
  ListTable rows{QObject::tr("Cut List"),
                 {QObject::tr("Quantity"), QObject::tr("Component"),
                  lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Length (mm)"),
                               QT_TRANSLATE_NOOP("QObject", "Length (%1)")),
                  QObject::tr("End A"), QObject::tr("End B"), QObject::tr("Machining"), QObject::tr("Own Features"),
                  QObject::tr("Supplier"), QObject::tr("Part Number"),
                  massHeader(mass, QT_TRANSLATE_NOOP("QObject", "Mass Each (kg)"),
                             QT_TRANSLATE_NOOP("QObject", "Mass Each (%1)"))},
                 {}};
  rows.nameColumn = 1;
  // US lumber by its name (2x4) among the rows: the Nominal column names
  // no unit and its metric sizes carry " mm" (mitcad#3372).
  const bool namedNominal = timber && namedNominals(answer.value(QStringLiteral("rows")).toArray());
  if (timber) {
    rows.columns << QObject::tr("Material") << QObject::tr("Grade") << QObject::tr("Finish")
                 << nominalHeader(namedNominal)
                 << lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Actual (mm)"),
                                 QT_TRANSLATE_NOOP("QObject", "Actual (%1)"))
                 << (imperial ? QObject::tr("Running Feet (ft)") : QObject::tr("Running Meters (m)"))
                 << (imperial ? QObject::tr("Volume (board feet)") : QObject::tr("Volume (m³)"));
  }
  // Profiled boards (mitcad#477): their columns only when the design has
  // them.
  const bool profiled = timber && answer.value(QStringLiteral("profiled")).toBool();
  if (profiled) {
    rows.columns << QObject::tr("Profile")
                 << lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Cover Width (mm)"),
                                 QT_TRANSLATE_NOOP("QObject", "Cover Width (%1)"))
                 << (imperial ? QObject::tr("Area Covered (ft²)") : QObject::tr("Area Covered (m²)"));
  }
  // The timber frames' members by frame (mitcad#522): the last column, only
  // when the design has frames.
  const QJsonArray answerRows = answer.value(QStringLiteral("rows")).toArray();
  const bool frames = std::any_of(answerRows.begin(), answerRows.end(), [](const QJsonValue& value) {
    return !value.toObject().value(QStringLiteral("frame")).toString().isEmpty();
  });
  if (frames) {
    rows.columns << QObject::tr("Frame");
  }
  for (const QJsonValue& value : answerRows) {
    const QJsonObject row = value.toObject();
    const QJsonObject ends = row.value(QStringLiteral("ends")).toObject();
    QStringList cells{countText(row.value(QStringLiteral("quantity"))), text(row, "designation"),
                      listLengthText(lengthOf(row.value(QStringLiteral("length"))), units),
                      endText(ends.value(QStringLiteral("a"))), endText(ends.value(QStringLiteral("b"))),
                      machiningText(row.value(QStringLiteral("machining")), units),
                      countText(row.value(QStringLiteral("features"))), text(row, "supplier"),
                      text(row, "part_number"), listMassText(row.value(QStringLiteral("mass")), units)};
    if (timber) {
      cells << timberCells(row, namedNominal, units);
    }
    if (profiled) {
      cells << boardCells(row, units);
    }
    if (frames) {
      cells << text(row, "frame");
    }
    rows.rows.append(cells);
  }
  if (timber) {
    // The totals of the timber rows.
    const QJsonObject totals = answer.value(QStringLiteral("totals")).toObject();
    QStringList total(rows.columns.size(), QString());
    total[1] = QObject::tr("Total timber");
    total[9] = listMassText(totals.value(QStringLiteral("mass")), units);
    total[15] = runningText(totals.value(QStringLiteral("running_metres")), units);
    total[16] = timberVolumeText(totals.value(QStringLiteral("volume")), units);
    if (profiled) {
      total[19] = largeAreaText(totals.value(QStringLiteral("area")), units);
    }
    rows.rows.append(total);
  }
  // With timber the longest stock length, what the pieces are fitted into,
  // is named apart from the lengths used (mitcad#7302).
  const QString stockLength = timber ? lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Maximum Stock Length (mm)"),
                                                    QT_TRANSLATE_NOOP("QObject", "Maximum Stock Length (%1)"))
                                     : lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Stock Length (mm)"),
                                                    QT_TRANSLATE_NOOP("QObject", "Stock Length (%1)"));
  ListTable stock{QObject::tr("Stock"),
                  {QObject::tr("Component"),
                   stockLength,
                   lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Pieces (mm, in cutting order; | between stock pieces)"),
                                QT_TRANSLATE_NOOP("QObject", "Pieces (%1, in cutting order; | between stock pieces)")),
                   QObject::tr("Stock Pieces"),
                   lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Offcut (mm)"),
                                QT_TRANSLATE_NOOP("QObject", "Offcut (%1)")),
                   lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Too Long for the Stock (mm)"),
                                QT_TRANSLATE_NOOP("QObject", "Too Long for the Stock (%1)"))},
                  {}};
  stock.nameColumn = 0;
  if (timber) {
    // Stock per size, each piece's stock length (mitcad#478).
    stock.columns << QObject::tr("Size")
                  << lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Stock Lengths Used (mm)"),
                                  QT_TRANSLATE_NOOP("QObject", "Stock Lengths Used (%1)"));
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("stock")).toArray()) {
    // {source, designation, stock_length, pieces, bars, needed, offcut, too_long}
    const QJsonObject entry = value.toObject();
    const QJsonArray pieces = entry.value(QStringLiteral("pieces")).toArray();
    // `bars`: where each stock piece's cuts end in `pieces`.
    QList<int> ends;
    for (const QJsonValue& end : entry.value(QStringLiteral("bars")).toArray()) {
      ends << end.toInt();
    }
    QStringList bars;
    QStringList bar;
    for (int i = 0; i < pieces.size(); ++i) {
      bar << listLengthText(lengthOf(pieces[i]), units);
      if (ends.contains(i + 1)) {
        bars << bar.join(QStringLiteral(", "));
        bar.clear();
      }
    }
    if (!bar.isEmpty()) {
      bars << bar.join(QStringLiteral(", "));
    }
    const QJsonValue tooLong = entry.value(QStringLiteral("too_long"));
    QStringList longer;
    for (const QJsonValue& piece : tooLong.toArray()) {
      longer << listLengthText(lengthOf(piece), units);
    }
    if (tooLong.isDouble() && tooLong.toDouble() > 0.0) {
      longer << QString::number(tooLong.toInt());
    } else if (tooLong.isBool() && tooLong.toBool()) {
      longer << QObject::tr("yes");
    }
    const QString part = text(entry, "designation").isEmpty() ? text(entry, "source") : text(entry, "designation");
    QStringList cells{part, listLengthText(lengthOf(entry.value(QStringLiteral("stock_length"))), units),
                      bars.join(QStringLiteral(" | ")), countText(entry.value(QStringLiteral("needed"))),
                      listLengthText(lengthOf(entry.value(QStringLiteral("offcut"))), units),
                      longer.join(QStringLiteral(", "))};
    if (timber) {
      QStringList lengths;
      for (const QJsonValue& length : entry.value(QStringLiteral("stock_lengths")).toArray()) {
        lengths << listLengthText(lengthOf(length), units);
      }
      cells << text(entry, "config") << lengths.join(QStringLiteral(", "));
    }
    stock.rows.append(cells);
  }
  ListTable other{QObject::tr("Other Components"),
                  {QObject::tr("Quantity"), QObject::tr("Component"), QObject::tr("Supplier"),
                   QObject::tr("Part Number")},
                  {}};
  other.nameColumn = 1;
  // The gear drive a part belongs to (mitcad#2827): the last column, only
  // when the design has gear drives.
  const QJsonArray others = answer.value(QStringLiteral("other")).toArray();
  const bool drives = std::any_of(others.begin(), others.end(), [](const QJsonValue& value) {
    return value.toObject().value(QStringLiteral("gear_drive")).isObject();
  });
  if (drives) {
    other.columns << QObject::tr("Gear Drive");
  }
  for (const QJsonValue& value : others) {
    const QJsonObject row = value.toObject();
    QStringList cells{countText(row.value(QStringLiteral("quantity"))),
                      text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation"),
                      text(row, "supplier"), text(row, "part_number")};
    if (drives) {
      cells << text(row.value(QStringLiteral("gear_drive")).toObject(), "name");
    }
    other.rows.append(cells);
  }
  QVector<ListTable> tables{rows, stock, other};
  // End caps' plates (mitcad#2243): a fourth table, only when the design
  // has them.
  const QJsonArray plates = answer.value(QStringLiteral("plates")).toArray();
  if (!plates.isEmpty()) {
    ListTable plate{QObject::tr("End Cap Plates"),
                    {QObject::tr("Quantity"), QObject::tr("Plate"),
                     lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Width (mm)"),
                                  QT_TRANSLATE_NOOP("QObject", "Width (%1)")),
                     lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Height (mm)"),
                                  QT_TRANSLATE_NOOP("QObject", "Height (%1)")),
                     lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Thickness (mm)"),
                                  QT_TRANSLATE_NOOP("QObject", "Thickness (%1)")),
                     imperial ? QObject::tr("Area (in²)") : QObject::tr("Area (mm²)"), QObject::tr("Material"),
                     massHeader(mass, QT_TRANSLATE_NOOP("QObject", "Mass Each (kg)"),
                                QT_TRANSLATE_NOOP("QObject", "Mass Each (%1)"))},
                    {}};
    plate.nameColumn = 1;
    for (const QJsonValue& value : plates) {
      const QJsonObject row = value.toObject();
      plate.rows.append({countText(row.value(QStringLiteral("quantity"))), text(row, "designation"),
                         listLengthText(lengthOf(row.value(QStringLiteral("width"))), units),
                         listLengthText(lengthOf(row.value(QStringLiteral("height"))), units),
                         listLengthText(lengthOf(row.value(QStringLiteral("thickness"))), units),
                         smallAreaText(QJsonValue(row.value(QStringLiteral("area")).toDouble()), units, 1),
                         text(row, "material"), listMassText(row.value(QStringLiteral("mass")), units)});
    }
    tables.append(plate);
  }
  // The panels as cut (mitcad#2604): a table of their own, only when the
  // design has them; their sizes include the parts in their joints.
  const QJsonArray sheets = answer.value(QStringLiteral("sheets")).toArray();
  if (!sheets.isEmpty()) {
    ListTable sheet{QObject::tr("Panels"),
                    {QObject::tr("Quantity"), QObject::tr("Panel"),
                     lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Width (mm)"),
                                  QT_TRANSLATE_NOOP("QObject", "Width (%1)")),
                     lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Height (mm)"),
                                  QT_TRANSLATE_NOOP("QObject", "Height (%1)")),
                     lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Thickness (mm)"),
                                  QT_TRANSLATE_NOOP("QObject", "Thickness (%1)")),
                     QObject::tr("Grain"), QObject::tr("Material"), QObject::tr("Joinery"),
                     QObject::tr("Edge Banding"),
                     lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Size Before Banding (mm)"),
                                  QT_TRANSLATE_NOOP("QObject", "Size Before Banding (%1)")),
                     imperial ? QObject::tr("Area (ft²)") : QObject::tr("Area (m²)"),
                     imperial ? QObject::tr("Volume (ft³)") : QObject::tr("Volume (m³)"), QObject::tr("Board Feet"),
                     massHeader(mass, QT_TRANSLATE_NOOP("QObject", "Mass Each (kg)"),
                                QT_TRANSLATE_NOOP("QObject", "Mass Each (%1)")),
                     QObject::tr("Nested")},
                    {}};
    sheet.nameColumn = 1;
    for (const QJsonValue& value : sheets) {
      const QJsonObject row = value.toObject();
      const QJsonObject material = row.value(QStringLiteral("material")).toObject();
      const QString species = text(material, "species");
      QStringList joinery;
      for (const QJsonValue& cut : row.value(QStringLiteral("machining")).toArray()) {
        const QJsonObject item = cut.toObject();
        QStringList size;
        for (const QJsonValue& v : item.value(QStringLiteral("size")).toArray()) {
          size << listLengthText(v.toDouble(), units);
        }
        joinery << QStringLiteral("%1 %2").arg(text(item, "kind").replace(QLatin1Char('_'), QLatin1Char(' ')),
                                               size.join(QStringLiteral(" x ")));
      }
      const QString grain = text(row, "grain") == QStringLiteral("height") ? QObject::tr("Along height")
                                                                           : QObject::tr("Along width");
      // Its edge banding (mitcad#2604, step 5): the banded edges, the
      // band's thickness and length over the quantity (m, or ft in an
      // imperial list), and the size to cut before banding.
      const QJsonObject banding = row.value(QStringLiteral("edge_banding")).toObject();
      QString bands;
      QString beforeBanding;
      if (!banding.isEmpty()) {
        QStringList edges;
        for (const QJsonValue& edge : banding.value(QStringLiteral("edges")).toArray()) {
          const QString name = edge.toString();
          const QString number = name.section(QLatin1Char('_'), 1);
          edges << (name.startsWith(QStringLiteral("height")) ? QObject::tr("Height %1").arg(number)
                                                               : QObject::tr("Width %1").arg(number));
        }
        const double banded =row.value(QStringLiteral("banding_length")).toDouble();
        const QString bandLength = imperial ? QString::number(banded / kMillimetresPerFoot, 'f', 2) + QStringLiteral(" ft")
                                            : QString::number(banded / 1000.0, 'f', 2) + QStringLiteral(" m");
        bands = QObject::tr("%1; %2 thick; %3")
                    .arg(edges.join(QStringLiteral(", ")),
                         listLengthWithUnit(banding.value(QStringLiteral("thickness")).toDouble(), units), bandLength);
        beforeBanding =
            QStringLiteral("%1 x %2").arg(listLengthText(row.value(QStringLiteral("cut_width")).toDouble(), units),
                                          listLengthText(row.value(QStringLiteral("cut_height")).toDouble(), units));
      }
      sheet.rows.append({countText(row.value(QStringLiteral("quantity"))), text(row, "designation"),
                         listLengthText(lengthOf(row.value(QStringLiteral("width"))), units),
                         listLengthText(lengthOf(row.value(QStringLiteral("height"))), units),
                         listLengthText(lengthOf(row.value(QStringLiteral("thickness"))), units), grain,
                         species.isEmpty() ? text(material, "product") : species,
                         joinery.join(QStringLiteral(", ")), bands, beforeBanding,
                         largeAreaText(QJsonValue(row.value(QStringLiteral("area")).toDouble()), units),
                         imperial ? fixed(QJsonValue(row.value(QStringLiteral("volume")).toDouble()), 3,
                                          kCubicMetresPerCubicFoot)
                                  : fixed(QJsonValue(row.value(QStringLiteral("volume")).toDouble()), 4),
                         QString::number(row.value(QStringLiteral("board_feet")).toDouble(), 'f', 2),
                         listMassText(row.value(QStringLiteral("mass")), units), nestedText(row)});
    }
    tables.append(sheet);
  }
  return tables;
}

QVector<ListTable> sheetMetalTables(const QJsonObject& answer, const LengthFormat& units) {
  const QString unit = listLengthUnit(units);
  ListTable sheets{QObject::tr("Sheet Parts"),
                   {QObject::tr("Quantity"), QObject::tr("Component"), QObject::tr("Body"),
                    lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Thickness (mm)"),
                                 QT_TRANSLATE_NOOP("QObject", "Thickness (%1)")),
                    QObject::tr("Material"),
                    lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Flat Width (mm)"),
                                 QT_TRANSLATE_NOOP("QObject", "Flat Width (%1)")),
                    lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Flat Height (mm)"),
                                 QT_TRANSLATE_NOOP("QObject", "Flat Height (%1)")),
                    imperialLists(units) ? QObject::tr("Area (in²)") : QObject::tr("Area (mm²)"), QObject::tr("Bends"),
                    QObject::tr("Flat Pattern")},
                   {}};
  sheets.nameColumn = 1;
  // A length of the row in the list's unit; in a mm design with
  // `decimals`, as before.
  const auto length = [&units](const QJsonValue& value, int decimals) {
    return value.isDouble() ? listLengthText(value.toDouble(), units, QString::number(value.toDouble(), 'f', decimals))
                            : QString();
  };
  for (const QJsonValue& value : answer.value(QStringLiteral("rows")).toArray()) {
    const QJsonObject row = value.toObject();
    sheets.rows.append({countText(row.value(QStringLiteral("quantity"))), text(row, "component_name"), text(row, "name"),
                        length(row.value(QStringLiteral("thickness")), 2), text(row, "material"),
                        length(row.value(QStringLiteral("width")), 1), length(row.value(QStringLiteral("height")), 1),
                        smallAreaText(row.value(QStringLiteral("area")), units, 1),
                        row.value(QStringLiteral("bends")).isDouble() ? countText(row.value(QStringLiteral("bends")))
                                                                     : QString(),
                        text(row, "problem")});
  }
  return {sheets};
}

QVector<ListTable> weldsTables(const QJsonArray& welds, const LengthFormat& units) {
  if (welds.isEmpty()) {
    return {};
  }
  const QString unit = listLengthUnit(units);
  const bool imperial = imperialLists(units);
  ListTable table{QObject::tr("Welds"),
                  {QObject::tr("Weld"), QObject::tr("Type"), QObject::tr("Parts"), QObject::tr("Side"),
                   // A weld's bead, apart from the sheet-metal Bead
                   // (QObject) in the catalogues (mitcad#4598).
                   QCoreApplication::translate("WeldLabel", "Bead"),
                   lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Size (mm)"),
                                QT_TRANSLATE_NOOP("QObject", "Size (%1)")),
                   QObject::tr("Welds"),
                   lengthHeader(unit, QT_TRANSLATE_NOOP("QObject", "Length (mm)"),
                                QT_TRANSLATE_NOOP("QObject", "Length (%1)")),
                   imperial ? QObject::tr("Volume (in³)") : QObject::tr("Volume (mm³)"),
                   massHeader(listMassUnit(units), QT_TRANSLATE_NOOP("QObject", "Mass (kg)"),
                              QT_TRANSLATE_NOOP("QObject", "Mass (%1)")),
                   QObject::tr("Process"), QObject::tr("Not built")},
                  {}};
  table.nameColumn = 0;
  // A length of the row in the list's unit; in a mm design with one
  // decimal, as before.
  const auto length = [&units](const QJsonValue& value) {
    return value.isDouble() ? listLengthText(value.toDouble(), units, QString::number(value.toDouble(), 'f', 1))
                            : QString();
  };
  // A filler volume given in mm³: whole mm³, or in³ with three decimals.
  const auto volumeText = [imperial](const QJsonValue& value) {
    return imperial ? fixed(value, 3, kCubicMillimetresPerCubicInch) : fixed(value, 0);
  };
  // The model's keys in words; a fillet weld in the weld symbol's words
  // (DrawingTools), not the edge rounding (QObject, mitcad#4598).
  const QHash<QString, QString> words{{QStringLiteral("fillet"),
                                       QCoreApplication::translate("DrawingTools", "Fillet")},
                                      {QStringLiteral("groove"), QObject::tr("Groove")},
                                      {QStringLiteral("spot"), QObject::tr("Spot")},
                                      {QStringLiteral("stake"), QObject::tr("Stake")},
                                      {QStringLiteral("arrow"), QObject::tr("Arrow side")},
                                      {QStringLiteral("other"), QObject::tr("Other side")},
                                      {QStringLiteral("both"), QObject::tr("Both sides")},
                                      {QStringLiteral("solid"), QObject::tr("Solid")},
                                      {QStringLiteral("cosmetic"), QObject::tr("Cosmetic")}};
  double total = 0.0;
  double volume = 0.0;
  double mass = 0.0;
  for (const QJsonValue& value : welds) {
    const QJsonObject row = value.toObject();
    const bool built = text(row, "status") == QStringLiteral("ok");
    QStringList parts;
    for (const QJsonValue& part : row.value(QStringLiteral("parts")).toArray()) {
      parts << part.toString();
    }
    // A spot weld counts its spots, the others their welds.
    const QJsonValue count =
        text(row, "kind") == QStringLiteral("spot") ? row.value(QStringLiteral("spots")) : row.value(QStringLiteral("welds"));
    QString problem;
    if (!built) {
      problem = row.contains(QStringLiteral("error")) ? text(row, "error") : QObject::tr("Suppressed or rolled back");
    }
    // A fillet's two legs where they differ (mitcad#6571): "6.0 × 4.0".
    QString size = length(row.value(QStringLiteral("size")));
    const QString leg2 = length(row.value(QStringLiteral("leg2")));
    if (!leg2.isEmpty() && leg2 != size) {
      size += QStringLiteral(" × ") + leg2;
    }
    table.rows.append({text(row, "name"), words.value(text(row, "kind"), text(row, "kind")),
                       parts.join(QStringLiteral(" / ")), words.value(text(row, "side"), text(row, "side")),
                       words.value(text(row, "bead"), text(row, "bead")), size,
                       built ? countText(count) : QString(), built ? length(row.value(QStringLiteral("length"))) : QString(),
                       built ? volumeText(row.value(QStringLiteral("volume"))) : QString(),
                       built ? listMassText(row.value(QStringLiteral("mass")), units) : QString(), text(row, "process"),
                       problem});
    if (built) {
      total += row.value(QStringLiteral("length")).toDouble();
      volume += row.value(QStringLiteral("volume")).toDouble();
      mass += row.value(QStringLiteral("mass")).toDouble();
    }
  }
  table.rows.append({QObject::tr("Total"), QString(), QString(), QString(), QString(), QString(), QString(),
                     length(QJsonValue(total)), volumeText(QJsonValue(volume)), listMassText(QJsonValue(mass), units),
                     QString(), QString()});
  return {table};
}

} // namespace mitcad::build
