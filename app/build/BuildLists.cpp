// SPDX-License-Identifier: MIT
#include "BuildLists.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <limits>
#include <memory>
#include <utility>

#include <QApplication>
#include <QClipboard>
#include <QCheckBox>
#include <QComboBox>
#include <QDate>
#include <QDialogButtonBox>
#include <QDir>
#include <QDoubleSpinBox>
#include <QFileInfo>
#include <QFont>
#include <QFontMetrics>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHash>
#include <QHeaderView>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QPageLayout>
#include <QPageSize>
#include <QPainter>
#include <QPair>
#include <QPrinter>
#include <QPushButton>
#include <QShortcut>
#include <QStandardPaths>
#include <QSettings>
#include <QSaveFile>
#include <QTabWidget>
#include <QTableWidget>
#include <QTimer>
#include <QVBoxLayout>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../framework/Command.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/IdleCall.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "BuildModel.hpp"
#include "TimberSections.hpp"
#include "../library/SupplierShops.hpp"
#include "../printing/PaperPrint.hpp"

#include "../platform/MacDialogs.hpp"

namespace mitcad::build {
namespace {

// The parts list's property columns as last typed (mitcad#496), for the
// next time the list opens in this session.
QString& lastPropertyColumns() {
  static QString columns;
  return columns;
}

constexpr double kPi = 3.14159265358979323846;
constexpr double kNaN = std::numeric_limits<double>::quiet_NaN();

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

QString millimetresText(double value) {
  if (!std::isfinite(value)) {
    return QString();
  }
  return QString::number(std::round(value * 10.0) / 10.0, 'f', 1);
}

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

// The holes machined into a part in millimetres: "D6.8 x 15 M8 at end_a".
// The cut list's are flat, {at, diameter, depth, thread, connector};
// build_edit's {end, hole: {...}}.
QString machiningText(const QJsonValue& value) {
  QStringList holes;
  for (const QJsonValue& entry : value.toArray()) {
    const QJsonObject item = entry.toObject();
    // A joinery cut (mitcad#478): {kind, size, with}, "half_lap 148 x 24 x 148".
    if (!text(item, "kind").isEmpty()) {
      QStringList size;
      for (const QJsonValue& side : item.value(QStringLiteral("size")).toArray()) {
        size << millimetresText(side.toDouble(kNaN));
      }
      holes << QStringLiteral("%1 %2").arg(text(item, "kind"), size.join(QStringLiteral(" x "))).trimmed();
      continue;
    }
    const QJsonObject hole = item.value(QStringLiteral("hole")).isObject() ? item.value(QStringLiteral("hole")).toObject() : item;
    QString shown = QStringLiteral("D%1").arg(millimetresText(hole.value(QStringLiteral("diameter")).toDouble(kNaN)));
    const double depth = hole.value(QStringLiteral("depth")).toDouble(kNaN);
    if (std::isfinite(depth)) {
      shown += QStringLiteral(" x %1").arg(millimetresText(depth));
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

// A mass in kilograms.
QString massText(const QJsonValue& mass) {
  return mass.isDouble() ? QString::number(mass.toDouble(), 'f', 3) : QString();
}

// Running metres, three decimals; a volume in m³, four.
QString metresText(const QJsonValue& metres) {
  return metres.isDouble() ? QString::number(metres.toDouble(), 'f', 3) : QString();
}
QString volumeText(const QJsonValue& volume) {
  return volume.isDouble() ? QString::number(volume.toDouble(), 'f', 4) : QString();
}

// A cut row's timber columns (mitcad#478; commands.md, "BUILD: timber
// construction", *Lists*): material, grade, finish, nominal and actual
// section, running metres, volume; empty for a row that is no timber.
QStringList timberCells(const QJsonObject& row, bool namedNominal) {
  if (text(row, "kind") != QStringLiteral("timber")) {
    return QStringList(7, QString());
  }
  const QJsonObject material = row.value(QStringLiteral("material")).toObject();
  return {text(material, "species"),
          text(material, "grade"),
          text(material, "finish"),
          sectionText(row.value(QStringLiteral("nominal")), namedNominal),
          sectionText(row.value(QStringLiteral("section"))),
          metresText(row.value(QStringLiteral("running_metres"))),
          volumeText(row.value(QStringLiteral("volume")))};
}

// A covered area in m², three decimals (mitcad#477).
QString areaText(const QJsonValue& area) {
  return area.isDouble() ? QString::number(area.toDouble(), 'f', 3) : QString();
}

// A cut row's profiled board columns (mitcad#477; commands.md, "BUILD:
// timber construction", *Profiled boards*): the profile, the cover width
// and the area covered; empty for a row that is no profiled board.
QStringList boardCells(const QJsonObject& row) {
  if (text(row, "profile").isEmpty()) {
    return QStringList(3, QString());
  }
  return {text(row, "profile").replace(QLatin1Char('_'), QLatin1Char(' ')),
          millimetresText(row.value(QStringLiteral("cover")).toDouble(kNaN)), areaText(row.value(QStringLiteral("area")))};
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

void fill(QTableWidget* table, const ListTable& list) {
  table->clear();
  table->setColumnCount(static_cast<int>(list.columns.size()));
  table->setHorizontalHeaderLabels(list.columns);
  table->setRowCount(static_cast<int>(list.rows.size()));
  for (int r = 0; r < list.rows.size(); ++r) {
    const QStringList& cells = list.rows[r];
    for (int c = 0; c < cells.size() && c < list.columns.size(); ++c) {
      auto* item = new QTableWidgetItem(cells[c]);
      item->setToolTip(list.tooltips.value(r));
      table->setItem(r, c, item);
    }
  }
  table->resizeColumnsToContents();
}

QTableWidget* newTable(const QString& name) {
  auto* table = new QTableWidget;
  table->setObjectName(name);
  table->setEditTriggers(QAbstractItemView::NoEditTriggers);
  table->setSelectionBehavior(QAbstractItemView::SelectRows);
  table->horizontalHeader()->setStretchLastSection(true);
  table->verticalHeader()->setVisible(false);
  mac::styleListTable(table);
  return table;
}

// The lines of a list's text (CRLF ends, mitcad#1641), blank ones left out,
// for the log.
QStringList logLines(const QString& text) {
  return text.split(QStringLiteral("\r\n"), Qt::SkipEmptyParts);
}

} // namespace

QVector<ListTable> cutListTables(const QJsonObject& answer) {
  // Timber (mitcad#478): its columns only when the design has timber.
  const bool timber = answer.value(QStringLiteral("timber")).toBool();
  ListTable rows{QObject::tr("Cut List"),
                 {QObject::tr("Quantity"), QObject::tr("Component"), QObject::tr("Length (mm)"), QObject::tr("End A"),
                  QObject::tr("End B"), QObject::tr("Machining"), QObject::tr("Own Features"), QObject::tr("Supplier"),
                  QObject::tr("Part Number"), QObject::tr("Mass Each (kg)")},
                 {}};
  rows.nameColumn = 1;
  // US lumber by its name (2x4) among the rows: the Nominal column names
  // no unit and its metric sizes carry " mm" (mitcad#3372).
  const bool namedNominal = timber && namedNominals(answer.value(QStringLiteral("rows")).toArray());
  if (timber) {
    rows.columns << QObject::tr("Material") << QObject::tr("Grade") << QObject::tr("Finish")
                 << nominalHeader(namedNominal) << QObject::tr("Actual (mm)")
                 << QObject::tr("Running Meters (m)") << QObject::tr("Volume (m³)");
  }
  // Profiled boards (mitcad#477): their columns only when the design has
  // them.
  const bool profiled = timber && answer.value(QStringLiteral("profiled")).toBool();
  if (profiled) {
    rows.columns << QObject::tr("Profile") << QObject::tr("Cover Width (mm)") << QObject::tr("Area Covered (m²)");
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
                      millimetresText(lengthOf(row.value(QStringLiteral("length")))),
                      endText(ends.value(QStringLiteral("a"))), endText(ends.value(QStringLiteral("b"))),
                      machiningText(row.value(QStringLiteral("machining"))),
                      countText(row.value(QStringLiteral("features"))), text(row, "supplier"),
                      text(row, "part_number"), massText(row.value(QStringLiteral("mass")))};
    if (timber) {
      cells << timberCells(row, namedNominal);
    }
    if (profiled) {
      cells << boardCells(row);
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
    total[9] = massText(totals.value(QStringLiteral("mass")));
    total[15] = metresText(totals.value(QStringLiteral("running_metres")));
    total[16] = volumeText(totals.value(QStringLiteral("volume")));
    if (profiled) {
      total[19] = areaText(totals.value(QStringLiteral("area")));
    }
    rows.rows.append(total);
  }
  ListTable stock{QObject::tr("Stock"),
                  {QObject::tr("Component"), QObject::tr("Stock Length (mm)"),
                   QObject::tr("Pieces (mm, in cutting order; | between stock pieces)"), QObject::tr("Stock Pieces"),
                   QObject::tr("Offcut (mm)"), QObject::tr("Too Long for the Stock (mm)")},
                  {}};
  stock.nameColumn = 0;
  if (timber) {
    // Stock per size, each piece's stock length (mitcad#478).
    stock.columns << QObject::tr("Size") << QObject::tr("Stock Lengths (mm)");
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
      bar << millimetresText(lengthOf(pieces[i]));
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
      longer << millimetresText(lengthOf(piece));
    }
    if (tooLong.isDouble() && tooLong.toDouble() > 0.0) {
      longer << QString::number(tooLong.toInt());
    } else if (tooLong.isBool() && tooLong.toBool()) {
      longer << QObject::tr("yes");
    }
    const QString part = text(entry, "designation").isEmpty() ? text(entry, "source") : text(entry, "designation");
    QStringList cells{part, millimetresText(lengthOf(entry.value(QStringLiteral("stock_length")))),
                      bars.join(QStringLiteral(" | ")), countText(entry.value(QStringLiteral("needed"))),
                      millimetresText(lengthOf(entry.value(QStringLiteral("offcut")))), longer.join(QStringLiteral(", "))};
    if (timber) {
      QStringList lengths;
      for (const QJsonValue& length : entry.value(QStringLiteral("stock_lengths")).toArray()) {
        lengths << millimetresText(lengthOf(length));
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
                    {QObject::tr("Quantity"), QObject::tr("Plate"), QObject::tr("Width (mm)"),
                     QObject::tr("Height (mm)"), QObject::tr("Thickness (mm)"), QObject::tr("Area (mm²)"),
                     QObject::tr("Material"), QObject::tr("Mass Each (kg)")},
                    {}};
    plate.nameColumn = 1;
    for (const QJsonValue& value : plates) {
      const QJsonObject row = value.toObject();
      plate.rows.append({countText(row.value(QStringLiteral("quantity"))), text(row, "designation"),
                         millimetresText(lengthOf(row.value(QStringLiteral("width")))),
                         millimetresText(lengthOf(row.value(QStringLiteral("height")))),
                         millimetresText(lengthOf(row.value(QStringLiteral("thickness")))),
                         QString::number(row.value(QStringLiteral("area")).toDouble(), 'f', 1), text(row, "material"),
                         massText(row.value(QStringLiteral("mass")))});
    }
    tables.append(plate);
  }
  // The panels as cut (mitcad#2604): a table of their own, only when the
  // design has them; their sizes include the parts in their joints.
  const QJsonArray sheets = answer.value(QStringLiteral("sheets")).toArray();
  if (!sheets.isEmpty()) {
    ListTable sheet{QObject::tr("Panels"),
                    {QObject::tr("Quantity"), QObject::tr("Panel"), QObject::tr("Width (mm)"),
                     QObject::tr("Height (mm)"), QObject::tr("Thickness (mm)"), QObject::tr("Grain"),
                     QObject::tr("Material"), QObject::tr("Joinery"), QObject::tr("Edge Banding"),
                     QObject::tr("Size Before Banding (mm)"), QObject::tr("Area (m²)"), QObject::tr("Volume (m³)"),
                     QObject::tr("Board Feet"), QObject::tr("Mass Each (kg)"), QObject::tr("Nested")},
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
          size << millimetresText(v.toDouble());
        }
        joinery << QStringLiteral("%1 %2").arg(text(item, "kind").replace(QLatin1Char('_'), QLatin1Char(' ')),
                                               size.join(QStringLiteral(" x ")));
      }
      const QString grain = text(row, "grain") == QStringLiteral("height") ? QObject::tr("Along height")
                                                                           : QObject::tr("Along width");
      // Its edge banding (mitcad#2604, step 5): the banded edges, the
      // band's thickness and length over the quantity, and the size to cut
      // before banding.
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
        bands = QObject::tr("%1; %2 mm thick; %3 m")
                    .arg(edges.join(QStringLiteral(", ")),
                         millimetresText(banding.value(QStringLiteral("thickness")).toDouble()),
                         QString::number(row.value(QStringLiteral("banding_length")).toDouble() / 1000.0, 'f', 2));
        beforeBanding = QStringLiteral("%1 x %2").arg(millimetresText(row.value(QStringLiteral("cut_width")).toDouble()),
                                                      millimetresText(row.value(QStringLiteral("cut_height")).toDouble()));
      }
      sheet.rows.append({countText(row.value(QStringLiteral("quantity"))), text(row, "designation"),
                         millimetresText(lengthOf(row.value(QStringLiteral("width")))),
                         millimetresText(lengthOf(row.value(QStringLiteral("height")))),
                         millimetresText(lengthOf(row.value(QStringLiteral("thickness")))), grain,
                         species.isEmpty() ? text(material, "product") : species,
                         joinery.join(QStringLiteral(", ")), bands, beforeBanding,
                         QString::number(row.value(QStringLiteral("area")).toDouble(), 'f', 3),
                         QString::number(row.value(QStringLiteral("volume")).toDouble(), 'f', 4),
                         QString::number(row.value(QStringLiteral("board_feet")).toDouble(), 'f', 2),
                         massText(row.value(QStringLiteral("mass"))), nestedText(row)});
    }
    tables.append(sheet);
  }
  return tables;
}

QStringList propertyKeys(const QString& typed) {
  QStringList keys;
  for (const QString& key : typed.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
    if (!key.trimmed().isEmpty()) {
      keys << key.trimmed();
    }
  }
  return keys;
}

QVector<ListTable> partsListTables(const QJsonObject& answer, const QJsonObject& cut, const QStringList& keys) {
  ListTable parts{QObject::tr("Bill of Materials"),
                  {QObject::tr("Quantity"), QObject::tr("Component"), QObject::tr("Supplier"),
                   QObject::tr("Part Number"),
                   QObject::tr("Supplier Part Numbers"), QObject::tr("Library"), QObject::tr("Version"),
                   QObject::tr("License")},
                  {}};
  // Timber (mitcad#478): the material and grade of the cut list's timber
  // rows, by the components they list; the columns only with timber.
  const bool timber = cut.value(QStringLiteral("timber")).toBool();
  QHash<QString, QJsonObject> material;
  if (timber) {
    parts.columns << QObject::tr("Material") << QObject::tr("Grade");
    for (const QJsonValue& value : cut.value(QStringLiteral("rows")).toArray()) {
      const QJsonObject row = value.toObject();
      if (text(row, "kind") != QStringLiteral("timber")) {
        continue;
      }
      for (const QJsonValue& component : row.value(QStringLiteral("components")).toArray()) {
        material.insert(component.toString(), row.value(QStringLiteral("material")).toObject());
      }
    }
  }
  // The product links in the region chosen in Preferences (mitcad#950),
  // after the suppliers' part numbers, when a row has any.
  const QJsonArray listed = answer.value(QStringLiteral("rows")).toArray();
  const bool linked = std::any_of(listed.cbegin(), listed.cend(),
                                  [](const QJsonValue& row) { return !productUrls(row.toObject()).isEmpty(); });
  if (linked) {
    parts.columns.insert(5, QObject::tr("Product Pages"));
  }
  // A structured or parts-only view (mitcad#1985): each row's item number
  // first and its mass of one after the component, indented by its level
  // in the structured view.
  const QString view = answer.value(QStringLiteral("view")).toString();
  const bool numbered = view == QStringLiteral("structured") || view == QStringLiteral("parts");
  if (numbered) {
    parts.columns.insert(2, QObject::tr("Mass (kg)"));
    parts.columns.prepend(QObject::tr("Item"));
  }
  // The gear drive a part belongs to (mitcad#2827), before the property
  // columns, only when the design has gear drives.
  const bool drives = std::any_of(listed.cbegin(), listed.cend(), [](const QJsonValue& row) {
    return row.toObject().value(QStringLiteral("gear_drive")).isObject();
  });
  if (drives) {
    parts.columns << QObject::tr("Gear Drive");
  }
  parts.columns << keys;
  parts.nameColumn = numbered ? 2 : 1;
  // The Project scope (mitcad#3538): a Design column first, so that rows of
  // equal names in several designs are told apart.
  const bool project = answer.value(QStringLiteral("project")).toBool();
  if (project) {
    parts.columns.prepend(QObject::tr("Design"));
    ++parts.nameColumn;
  }
  for (const QJsonValue& value : listed) {
    const QJsonObject row = value.toObject();
    // The suppliers' articles of the part's row (mitcad#949): "Würth 0084 6
    // 8 (8.8 zinc-plated); ...".
    QStringList cells{countText(row.value(QStringLiteral("quantity"))),
                      text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation"),
                      text(row, "supplier"),
                      text(row, "part_number"),
                      text(row, "supplier_parts_text"),
                      text(row, "library"),
                      text(row, "version"),
                      text(row, "license")};
    if (linked) {
      cells.insert(5, productUrls(row).join(QLatin1Char(' ')));
    }
    if (timber) {
      const QJsonObject own = material.value(text(row, "component"));
      cells << text(own, "species") << text(own, "grade");
    }
    if (numbered) {
      const int level = std::max(1, row.value(QStringLiteral("level")).toInt(1));
      cells[1] = QString(2 * (level - 1), QLatin1Char(' ')) + cells[1];
      // A Reference counts for no quantity (mitcad#1985).
      if (text(row, "bom_structure") == QStringLiteral("Reference")) {
        cells[0] = QObject::tr("Ref");
      }
      cells.insert(2, massText(row.value(QStringLiteral("mass"))));
      cells.prepend(text(row, "item"));
    }
    if (drives) {
      cells << text(row.value(QStringLiteral("gear_drive")).toObject(), "name");
    }
    // The chosen property keys (mitcad#496): empty where the part has none.
    const QJsonObject properties = row.value(QStringLiteral("properties")).toObject();
    for (const QString& key : keys) {
      cells << properties.value(key).toString();
    }
    // The Project scope (mitcad#3538): the row's design first.
    if (project) {
      cells.prepend(text(row, "design"));
    }
    parts.rows.append(cells);
    QStringList names;
    for (const QJsonValue& name : row.value(QStringLiteral("group_names")).toArray()) {
      names << name.toString();
    }
    parts.tooltips.append(names.join(QLatin1Char('\n')));
  }
  return {parts};
}

QVector<ListTable> sheetMetalTables(const QJsonObject& answer) {
  ListTable sheets{QObject::tr("Sheet Parts"),
                   {QObject::tr("Quantity"), QObject::tr("Component"), QObject::tr("Body"), QObject::tr("Thickness (mm)"),
                    QObject::tr("Material"), QObject::tr("Flat Width (mm)"), QObject::tr("Flat Height (mm)"),
                    QObject::tr("Area (mm²)"), QObject::tr("Bends"), QObject::tr("Flat Pattern")},
                   {}};
  sheets.nameColumn = 1;
  const auto number = [](const QJsonValue& value, int decimals) {
    return value.isDouble() ? QString::number(value.toDouble(), 'f', decimals) : QString();
  };
  for (const QJsonValue& value : answer.value(QStringLiteral("rows")).toArray()) {
    const QJsonObject row = value.toObject();
    sheets.rows.append({countText(row.value(QStringLiteral("quantity"))), text(row, "component_name"), text(row, "name"),
                        number(row.value(QStringLiteral("thickness")), 2), text(row, "material"),
                        number(row.value(QStringLiteral("width")), 1), number(row.value(QStringLiteral("height")), 1),
                        number(row.value(QStringLiteral("area")), 1),
                        row.value(QStringLiteral("bends")).isDouble() ? countText(row.value(QStringLiteral("bends")))
                                                                     : QString(),
                        text(row, "problem")});
  }
  return {sheets};
}

QVector<ListTable> weldsTables(const QJsonArray& welds) {
  if (welds.isEmpty()) {
    return {};
  }
  ListTable table{QObject::tr("Welds"),
                  {QObject::tr("Weld"), QObject::tr("Type"), QObject::tr("Parts"), QObject::tr("Side"),
                   QObject::tr("Bead"), QObject::tr("Size (mm)"), QObject::tr("Welds"), QObject::tr("Length (mm)"),
                   QObject::tr("Volume (mm³)"), QObject::tr("Mass (kg)"), QObject::tr("Process"),
                   QObject::tr("Not built")},
                  {}};
  table.nameColumn = 0;
  const auto number = [](const QJsonValue& value, int decimals) {
    return value.isDouble() ? QString::number(value.toDouble(), 'f', decimals) : QString();
  };
  // The model's keys in words.
  const QHash<QString, QString> words{{QStringLiteral("fillet"), QObject::tr("Fillet")},
                                      {QStringLiteral("groove"), QObject::tr("Groove")},
                                      {QStringLiteral("spot"), QObject::tr("Spot")},
                                      {QStringLiteral("stake"), QObject::tr("Stake")},
                                      {QStringLiteral("arrow"), QObject::tr("Arrow side")},
                                      {QStringLiteral("other"), QObject::tr("Other side")},
                                      {QStringLiteral("both"), QObject::tr("Both sides")},
                                      {QStringLiteral("solid"), QObject::tr("Solid")},
                                      {QStringLiteral("cosmetic"), QObject::tr("Cosmetic")}};
  double length = 0.0;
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
    table.rows.append({text(row, "name"), words.value(text(row, "kind"), text(row, "kind")),
                       parts.join(QStringLiteral(" / ")), words.value(text(row, "side"), text(row, "side")),
                       words.value(text(row, "bead"), text(row, "bead")), number(row.value(QStringLiteral("size")), 1),
                       built ? countText(count) : QString(), built ? number(row.value(QStringLiteral("length")), 1) : QString(),
                       built ? number(row.value(QStringLiteral("volume")), 0) : QString(),
                       built ? massText(row.value(QStringLiteral("mass"))) : QString(), text(row, "process"), problem});
    if (built) {
      length += row.value(QStringLiteral("length")).toDouble();
      volume += row.value(QStringLiteral("volume")).toDouble();
      mass += row.value(QStringLiteral("mass")).toDouble();
    }
  }
  table.rows.append({QObject::tr("Total"), QString(), QString(), QString(), QString(), QString(), QString(),
                     QString::number(length, 'f', 1), QString::number(volume, 'f', 0), QString::number(mass, 'f', 3),
                     QString(), QString()});
  return {table};
}

BuildListsDialog::BuildListsDialog(const CommandContext& model, const QString& design, Page page, QWidget* parent,
                                   DocumentHost* host)
    : QDialog(parent), m_model(model), m_host(host), m_design(design) {
  // The project the design is in, for the Project scope and part numbering
  // (mitcad#3538).
  if (m_host != nullptr) {
    m_project = m_host->projectBom();
  }
  setWindowTitle(page == Page::CutList      ? tr("Cut List")
                 : page == Page::SheetMetal ? tr("Sheet Parts")
                 : page == Page::Welds      ? tr("Welds")
                                            : tr("Bill of Materials"));
  resize(980, 600);
  auto* layout = new QVBoxLayout(this);
  m_tabs = new QTabWidget;
  layout->addWidget(m_tabs, 1);

  auto* cutPage = new QWidget;
  auto* cut = new QVBoxLayout(cutPage);
  auto* options = new QFormLayout;
  m_kerf = new QDoubleSpinBox;
  m_kerf->setObjectName(QStringLiteral("cutListKerf"));
  m_kerf->setRange(0.0, 20.0);
  m_kerf->setDecimals(1);
  m_kerf->setSingleStep(0.5);
  m_kerf->setSuffix(QStringLiteral(" mm"));
  m_kerf->setValue(3.0);
  m_kerf->setToolTip(tr("What each saw cut takes from the stock, for the stock pieces needed"));
  options->addRow(tr("&Kerf:"), m_kerf);
  cut->addLayout(options);
  const QStringList names{QStringLiteral("cutListRows"), QStringLiteral("cutListStock"), QStringLiteral("cutListOther")};
  const QStringList headings{tr("Cut components"), tr("Stock"), tr("Other components")};
  for (int i = 0; i < names.size(); ++i) {
    cut->addWidget(new QLabel(QStringLiteral("<b>%1</b>").arg(headings[i])));
    QTableWidget* table = newTable(names[i]);
    m_cutTables.append(table);
    cut->addWidget(table, i == 0 ? 3 : 1);
  }
  // End caps' plates (mitcad#2243), shown when the design has them.
  m_platesBox = new QWidget;
  auto* platesLayout = new QVBoxLayout(m_platesBox);
  platesLayout->setContentsMargins(0, 0, 0, 0);
  platesLayout->addWidget(new QLabel(QStringLiteral("<b>%1</b>").arg(tr("End cap plates"))));
  QTableWidget* platesTable = newTable(QStringLiteral("cutListPlates"));
  m_cutTables.append(platesTable);
  platesLayout->addWidget(platesTable);
  cut->addWidget(m_platesBox, 1);
  m_platesBox->setVisible(false);
  // The panels as cut (mitcad#2604), shown when the design has them.
  m_panelsBox = new QWidget;
  auto* panelsLayout = new QVBoxLayout(m_panelsBox);
  panelsLayout->setContentsMargins(0, 0, 0, 0);
  panelsLayout->addWidget(new QLabel(QStringLiteral("<b>%1</b>").arg(tr("Panels"))));
  QTableWidget* panelsTable = newTable(QStringLiteral("cutListPanels"));
  m_cutTables.append(panelsTable);
  panelsLayout->addWidget(panelsTable);
  // Shop drawings of the wooden parts (mitcad#2604, step 5): a drawing
  // with a sheet per part, its joints in its views and notes.
  auto* shopRow = new QHBoxLayout;
  auto* shopButton = new QPushButton(tr("&Shop Drawings"));
  shopButton->setObjectName(QStringLiteral("cutListShopDrawings"));
  shopButton->setToolTip(tr("Makes a drawing with a sheet for each wooden part, its joints shown and listed"));
  m_shopNote = new QLabel;
  m_shopNote->setObjectName(QStringLiteral("cutListShopNote"));
  shopRow->addWidget(shopButton);
  shopRow->addWidget(m_shopNote, 1);
  panelsLayout->addLayout(shopRow);
  connect(shopButton, &QPushButton::clicked, this, &BuildListsDialog::addShopDrawings);
  cut->addWidget(m_panelsBox, 1);
  m_panelsBox->setVisible(false);
  m_tabs->addTab(cutPage, tr("Cut List"));

  auto* partsPage = new QWidget;
  auto* parts = new QVBoxLayout(partsPage);
  // Columns of property values (mitcad#496): the keys typed here.
  auto* columns = new QFormLayout;
  m_columns = new QLineEdit(lastPropertyColumns());
  m_columns->setObjectName(QStringLiteral("buildPartsColumns"));
  m_columns->setPlaceholderText(tr("Property keys, separated by commas: Mark, Pset_WallCommon/FireRating, Mass"));
  m_columns->setToolTip(tr("A column per key with each component's value: its own, its library's or computed"));
  columns->addRow(tr("Property co&lumns:"), m_columns);
  parts->addLayout(columns);
  m_groupIdentical = new QCheckBox(tr("Group identical parts"));
  m_groupIdentical->setObjectName(QStringLiteral("buildPartsGroupIdentical"));
  m_groupIdentical->setToolTip(tr("Combine equal measured geometry and material in this report; the design is unchanged"));
  m_groupIdentical->setChecked(QSettings().value(QStringLiteral("build/groupIdenticalParts"), false).toBool());
  parts->addWidget(m_groupIdentical);
  // The view (mitcad#1985): every component as before, or as the assembly
  // nests them, or the parts only, both applying the BOM Structures; the
  // rows of one kind (mitcad#1980) and of one BOM Structure (the model's
  // `parts_list` filters them).
  auto* filters = new QHBoxLayout;
  // The Scope (mitcad#3538): this design's parts, or those of every design
  // of its project; only for a design in a project.
  m_scope = new QComboBox;
  m_scope->setObjectName(QStringLiteral("buildPartsScope"));
  m_scope->setToolTip(tr("Lists this design's parts, or the parts of every design of its project"));
  m_scope->addItem(tr("Design"), QStringLiteral("design"));
  m_scope->addItem(tr("Project"), QStringLiteral("project"));
  auto* scopeLabel = new QLabel(tr("Sc&ope:"));
  scopeLabel->setBuddy(m_scope);
  const bool inProject = m_project && !m_project->root.isEmpty() && m_project->designs && m_project->read;
  scopeLabel->setVisible(inProject);
  m_scope->setVisible(inProject);
  filters->addWidget(scopeLabel);
  filters->addWidget(m_scope);
  if (inProject) {
    filters->addSpacing(12);
  }
  m_view = new QComboBox;
  m_view->setObjectName(QStringLiteral("buildPartsView"));
  m_view->setToolTip(tr("Lists every component, the components as the assembly nests them, or only the parts"));
  m_view->addItem(tr("Every component"), QStringLiteral("list"));
  m_view->addItem(tr("Structured"), QStringLiteral("structured"));
  m_view->addItem(tr("Parts only"), QStringLiteral("parts"));
  auto* viewLabel = new QLabel(tr("&View:"));
  viewLabel->setBuddy(m_view);
  filters->addWidget(viewLabel);
  filters->addWidget(m_view);
  filters->addSpacing(12);
  m_kind = new QComboBox;
  m_kind->setObjectName(QStringLiteral("buildPartsKind"));
  m_kind->setToolTip(tr("Lists only the components of the kind chosen, such as sheet parts or library parts"));
  m_kind->addItem(tr("All kinds"), QString());
  // Shown in words, sent as the model names them.
  const QList<QPair<QString, QString>> kinds{
      {tr("Sheet part"), QStringLiteral("Sheet part")}, {tr("Build profile"), QStringLiteral("Build profile")},
      {tr("Library part"), QStringLiteral("Library part")}, {tr("Imported"), QStringLiteral("Imported")},
      {tr("Solid"), QStringLiteral("Solid")},             {tr("Mixed"), QStringLiteral("Mixed")},
      {tr("Assembly"), QStringLiteral("Assembly")}};
  for (const auto& kind : kinds) {
    m_kind->addItem(kind.first, kind.second);
  }
  auto* kindLabel = new QLabel(tr("Kin&d:"));
  kindLabel->setBuddy(m_kind);
  m_structure = new QComboBox;
  m_structure->setObjectName(QStringLiteral("buildPartsStructure"));
  m_structure->setToolTip(tr("Lists only the components of the BOM Structure chosen, such as Normal or Purchased"));
  m_structure->addItem(tr("All structures"), QString());
  const QList<QPair<QString, QString>> structures{
      {tr("Normal"), QStringLiteral("Normal")},       {tr("Purchased"), QStringLiteral("Purchased")},
      {tr("Phantom"), QStringLiteral("Phantom")},     {tr("Reference"), QStringLiteral("Reference")},
      {tr("Inseparable"), QStringLiteral("Inseparable")}};
  for (const auto& structure : structures) {
    m_structure->addItem(structure.first, structure.second);
  }
  auto* structureLabel = new QLabel(tr("BOM &Structure:"));
  structureLabel->setBuddy(m_structure);
  filters->addWidget(kindLabel);
  filters->addWidget(m_kind);
  filters->addSpacing(12);
  filters->addWidget(structureLabel);
  filters->addWidget(m_structure);
  filters->addStretch(1);
  parts->addLayout(filters);
  m_partsTable = newTable(QStringLiteral("buildPartsList"));
  parts->addWidget(m_partsTable, 1);
  // Editing (mitcad#3538): a Part Number, Supplier or property cell that
  // can be set is typed in place; why another cannot, in its tooltip and
  // the note below the table after a try.
  m_partsNote = new QLabel;
  m_partsNote->setObjectName(QStringLiteral("buildPartsNote"));
  m_partsNote->setWordWrap(true);
  m_partsNote->setTextFormat(Qt::PlainText);
  m_partsNote->setVisible(false);
  m_assign = new QPushButton(tr("Assign &Missing Part Numbers"));
  m_assign->setObjectName(QStringLiteral("buildPartsAssign"));
  m_assign->setToolTip(tr("Gives each part listed without a part number the next number of the project's "
                          "part numbering"));
  m_assign->setVisible(false);
  if (m_host != nullptr) {
    m_partsTable->setEditTriggers(QAbstractItemView::DoubleClicked | QAbstractItemView::EditKeyPressed |
                                  QAbstractItemView::AnyKeyPressed);
    auto* noteRow = new QHBoxLayout;
    noteRow->addWidget(m_partsNote, 1);
    noteRow->addWidget(m_assign);
    parts->addLayout(noteRow);
  } else {
    parts->addWidget(m_partsNote);
    m_assign->setParent(partsPage);
  }
  m_tabs->addTab(partsPage, tr("Bill of Materials"));

  // The Sheet Metal list (mitcad#1980): each sheet part's developed blank.
  auto* sheetPage = new QWidget;
  auto* sheet = new QVBoxLayout(sheetPage);
  m_sheetTable = newTable(QStringLiteral("buildSheetMetalList"));
  sheet->addWidget(m_sheetTable, 1);
  auto* toSheet = new QHBoxLayout;
  m_cutSheet = new QComboBox;
  m_cutSheet->setObjectName(QStringLiteral("sheetMetalCutSheet"));
  m_cutSheet->setToolTip(tr("The cut sheet the Flat Patterns go onto: a new one or one of the design's"));
  auto* cutSheetLabel = new QLabel(tr("Cut s&heet:"));
  cutSheetLabel->setBuddy(m_cutSheet);
  auto* addButton = new QPushButton(tr("&Add All to Cut Sheet"));
  addButton->setObjectName(QStringLiteral("sheetMetalAddToCutSheet"));
  addButton->setToolTip(tr("Puts every sheet part's Flat Pattern on the cut sheet, as many as the design has"));
  m_sheetNote = new QLabel;
  m_sheetNote->setObjectName(QStringLiteral("sheetMetalNote"));
  toSheet->addWidget(cutSheetLabel);
  toSheet->addWidget(m_cutSheet);
  toSheet->addWidget(addButton);
  toSheet->addWidget(m_sheetNote, 1);
  sheet->addLayout(toSheet);
  m_tabs->addTab(sheetPage, tr("Sheet Parts"));
  // The Welds list (mitcad#2644): the design's welds with their lengths
  // and masses, and their totals.
  auto* weldsPage = new QWidget;
  auto* weldsLayout = new QVBoxLayout(weldsPage);
  m_weldsTable = newTable(QStringLiteral("buildWeldsList"));
  weldsLayout->addWidget(m_weldsTable, 1);
  m_weldsTotal = new QLabel;
  m_weldsTotal->setObjectName(QStringLiteral("buildWeldsTotal"));
  weldsLayout->addWidget(m_weldsTotal);
  m_tabs->addTab(weldsPage, tr("Welds"));
  m_tabs->setCurrentIndex(page == Page::CutList      ? 0
                          : page == Page::SheetMetal ? 2
                          : page == Page::Welds      ? 3
                                                     : 1);

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close);
  auto* copy = buttons->addButton(tr("Copy as &CSV"), QDialogButtonBox::ActionRole);
  copy->setObjectName(QStringLiteral("listCopyCsv"));
  auto* saveCsv = buttons->addButton(tr("Save as CSV…"), QDialogButtonBox::ActionRole);
  saveCsv->setObjectName(QStringLiteral("listSaveCsv"));
  // The tables as aligned plain text, for an email (mitcad#1641).
  auto* copyTextButton = buttons->addButton(tr("Copy as &Text"), QDialogButtonBox::ActionRole);
  copyTextButton->setObjectName(QStringLiteral("listCopyText"));
  copyTextButton->setToolTip(tr("Copies the tab shown as plain text with its columns aligned, for an email"));
  auto* saveTextButton = buttons->addButton(tr("Save as Text…"), QDialogButtonBox::ActionRole);
  saveTextButton->setObjectName(QStringLiteral("listSaveText"));
  saveTextButton->setToolTip(tr("Saves the tab shown as a text file with its columns aligned"));
  auto* pdf =buttons->addButton(tr("Save as &PDF…"), QDialogButtonBox::ActionRole);
  pdf->setObjectName(QStringLiteral("listSavePdf"));
  // File › Print for the list (mitcad#1089): the window is modal, so it has
  // the button and the key itself.
  auto* printButton = buttons->addButton(tr("Pr&int…"), QDialogButtonBox::ActionRole);
  printButton->setObjectName(QStringLiteral("listPrint"));
  printButton->setToolTip(tr("Prints the tab shown as its PDF lays it out"));
  auto* printKey = new QShortcut(QKeySequence::Print, this);
  connect(printKey, &QShortcut::activated, this, &BuildListsDialog::print);
  connect(printButton, &QPushButton::clicked, this, &BuildListsDialog::print);
  mac::styleDialogButtons(buttons);
  layout->addWidget(buttons);
  connect(copy, &QPushButton::clicked, this, &BuildListsDialog::copyCsv);
  connect(saveCsv, &QPushButton::clicked, this, &BuildListsDialog::saveCsv);
  connect(copyTextButton, &QPushButton::clicked, this, &BuildListsDialog::copyText);
  connect(saveTextButton, &QPushButton::clicked, this, &BuildListsDialog::saveText);
  connect(m_groupIdentical, &QCheckBox::toggled, this, [this](bool checked) {
    QSettings().setValue(QStringLiteral("build/groupIdenticalParts"), checked);
    load();
  });
  connect(pdf, &QPushButton::clicked, this, &BuildListsDialog::savePdf);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  // A double click or Return on a row's product pages opens one (a menu
  // of them when there are several, mitcad#950).
  connect(m_partsTable, &QAbstractItemView::activated, this, [this](const QModelIndex& index) {
    const QTableWidgetItem* heading = m_partsTable->horizontalHeaderItem(index.column());
    if (heading == nullptr || heading->text() != QObject::tr("Product Pages")) {
      return;
    }
    const QRect cell = m_partsTable->visualRect(index);
    openProductLinks(this, m_partsTable->viewport()->mapToGlobal(cell.bottomLeft()),
                     index.data().toString().split(QLatin1Char(' '), Qt::SkipEmptyParts));
  });
  connect(m_kerf, &QDoubleSpinBox::valueChanged, this, [this] { load(); });
  connect(m_kind, &QComboBox::currentIndexChanged, this, [this] { load(); });
  connect(m_structure, &QComboBox::currentIndexChanged, this, [this] { load(); });
  connect(m_view, &QComboBox::currentIndexChanged, this, [this] { load(); });
  // Editing and the Project scope (mitcad#3538).
  connect(m_scope, &QComboBox::currentIndexChanged, this, [this] {
    qInfo().noquote() << QStringLiteral("Build BOM scope: %1").arg(m_scope->currentData().toString());
    m_partsNote->clear();
    m_partsNote->setVisible(false);
    load();
  });
  connect(m_partsTable, &QTableWidget::itemChanged, this, &BuildListsDialog::cellChanged);
  connect(m_assign, &QPushButton::clicked, this, &BuildListsDialog::assignMissingNumbers);
  connect(addButton, &QPushButton::clicked, this, &BuildListsDialog::addToCutSheet);
  connect(m_columns, &QLineEdit::editingFinished, this, [this] {
    if (propertyKeys(m_columns->text()) != propertyKeys(lastPropertyColumns())) {
      lastPropertyColumns() = m_columns->text();
      load();
    }
  });
  connect(m_tabs, &QTabWidget::currentChanged, this, [this](int index) {
    qInfo().noquote() << QStringLiteral("Build lists tab: %1").arg(m_tabs->tabText(index).remove(QLatin1Char('&')));
    QTimer::singleShot(0, this, &BuildListsDialog::logLayout);
  });
  loadCutSheets();
  readNumbering();
  load();
  mac::styleDialog(this);
}

void BuildListsDialog::load() {
  const QStringList keys = propertyKeys(m_columns->text());
  QJsonObject cut;
  QJsonObject parts;
  try {
    cut = m_model.queryObject({{QStringLiteral("query"), QStringLiteral("build_cut_list")},
                               {QStringLiteral("kerf"), m_kerf->value()},
                               {QStringLiteral("welds"), true}});
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Cut list not read: %1").arg(errorText(error));
  }
  try {
    // Group identical parts combines equal parts in every view: the list,
    // the parts-only view across the design, the structured view among
    // siblings (mitcad#2215).
    const QString view = m_view->currentData().toString();
    QJsonObject query{{QStringLiteral("query"), QStringLiteral("parts_list")},
                      {QStringLiteral("group_identical"), m_groupIdentical->isChecked()},
                      {QStringLiteral("view"), view}};
    if (!keys.isEmpty()) {
      query.insert(QStringLiteral("properties"), QJsonArray::fromStringList(keys));
    }
    // The filters (mitcad#1980).
    const QString kind = m_kind->currentData().toString();
    if (!kind.isEmpty()) {
      QJsonArray kinds;
      kinds.append(kind);
      query.insert(QStringLiteral("kind"), kinds);
    }
    const QString structure = m_structure->currentData().toString();
    if (!structure.isEmpty()) {
      QJsonArray wanted;
      wanted.append(structure);
      query.insert(QStringLiteral("bom_structure"), wanted);
    }
    // The Project scope (mitcad#3538): every design's rows.
    parts = projectScope() ? projectParts(query) : m_model.queryObject(query);
    // The articles' product links (mitcad#950).
    parts.insert(QStringLiteral("rows"), rowsWithProductLinks(parts.value(QStringLiteral("rows")).toArray()));
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Parts list not read: %1").arg(errorText(error));
  }
  QJsonObject sheets;
  try {
    sheets = m_model.queryObject({{QStringLiteral("query"), QStringLiteral("sheet_metal_list")}});
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Sheet metal list not read: %1").arg(errorText(error));
  }
  m_sheetRows = sheets.value(QStringLiteral("rows")).toArray();
  m_cut = cutListTables(cut);
  m_parts = partsListTables(parts, cut, keys);
  m_sheets = sheetMetalTables(sheets);
  fill(m_sheetTable, m_sheets.first());
  // The welds (mitcad#2644), as the cut list's answer carries them.
  const QJsonArray welds = cut.value(QStringLiteral("welds")).toArray();
  m_welds = weldsTables(welds);
  fill(m_weldsTable, m_welds.isEmpty() ? ListTable{} : m_welds.first());
  if (m_welds.isEmpty()) {
    m_weldsTotal->setText(tr("The design has no welds."));
  } else {
    const QStringList& total = m_welds.first().rows.last();
    m_weldsTotal->setText(tr("%n weld(s): %1 mm long, %2 kg of filler", nullptr, static_cast<int>(welds.size()))
                              .arg(total.value(7), total.value(9)));
  }
  if (!m_welds.isEmpty()) {
    for (const QStringList& row : std::as_const(m_welds.first().rows)) {
      qInfo().noquote() << QStringLiteral("Welds row: %1: %2, %3, %4 mm, %5 weld(s), %6 mm, %7 kg%8")
                               .arg(row.value(0), row.value(1), row.value(4), row.value(5), row.value(6),
                                    row.value(7), row.value(9),
                                    row.value(11).isEmpty() ? QString() : QStringLiteral(": ") + row.value(11));
    }
  }
  qInfo().noquote() << QStringLiteral("Welds list: %1 weld(s)").arg(welds.size());
  for (int i = 0; i < 3 && i < m_cut.size() && i < m_cutTables.size(); ++i) {
    fill(m_cutTables[i], m_cut[i]);
  }
  // End caps' plates (mitcad#2243) and the panels (mitcad#2604): the tables
  // after the first three, each when there are any, found by their titles.
  const auto extra = [this](const QString& title) -> const ListTable* {
    for (int i = 3; i < m_cut.size(); ++i) {
      if (m_cut[i].heading == title) {
        return &m_cut[i];
      }
    }
    return nullptr;
  };
  const ListTable* plates = extra(QObject::tr("End Cap Plates"));
  const ListTable* panels = extra(QObject::tr("Panels"));
  if (m_cutTables.size() > 4) {
    fill(m_cutTables[3], plates != nullptr ? *plates : ListTable{});
    fill(m_cutTables[4], panels != nullptr ? *panels : ListTable{});
  }
  if (m_platesBox != nullptr) {
    m_platesBox->setVisible(plates != nullptr);
  }
  if (m_panelsBox != nullptr) {
    m_panelsBox->setVisible(panels != nullptr);
  }
  if (plates != nullptr) {
    for (const QStringList& row : plates->rows) {
      qInfo().noquote() << QStringLiteral("Cut list plates: %1 x %2, %3 mm, %4").arg(row[0], row[1], row[4], row[6]);
    }
  }
  if (panels != nullptr) {
    for (const QStringList& row : panels->rows) {
      qInfo().noquote() << QStringLiteral("Cut list panel: %1 x %2, %3 x %4 x %5 mm, grain %6, joinery %7")
                               .arg(row[0], row[1], row[2], row[3], row[4], row[5],
                                    row[7].isEmpty() ? QStringLiteral("none") : row[7]);
      // Its edge banding (mitcad#2604, step 5).
      if (!row[8].isEmpty()) {
        qInfo().noquote() << QStringLiteral("Cut list panel banding: %1: %2, before banding %3 mm").arg(row[1], row[8], row[9]);
      }
    }
  }
  // The rows as listed, for editing (mitcad#3538).
  m_partRows.clear();
  for (const QJsonValue& value : parts.value(QStringLiteral("rows")).toArray()) {
    m_partRows.append(value.toObject());
  }
  m_partKeys = keys;
  {
    const bool blocked = m_partsTable->blockSignals(true);
    fill(m_partsTable, m_parts.first());
    m_partsTable->blockSignals(blocked);
  }
  markEditableCells();
  // For UI tests: what the lists hold; a frame's members with their frame
  // (mitcad#522, the last column).
  const bool byFrame = !m_cut[0].columns.isEmpty() && m_cut[0].columns.last() == QObject::tr("Frame");
  for (const QStringList& row : std::as_const(m_cut[0].rows)) {
    if (row[0].isEmpty()) {
      continue; // the timber's totals (mitcad#478)
    }
    const QString frame = byFrame && !row.last().isEmpty() ? QStringLiteral(", frame ") + row.last() : QString();
    qInfo().noquote() << QStringLiteral("Cut list row: %1 x %2, %3 mm, A %4, B %5%6%7")
                             .arg(row[0], row[1], row[2], row[3], row[4],
                                  row[5].isEmpty() ? QString() : QStringLiteral(", machining ") + row[5], frame);
  }
  for (const QStringList& row : std::as_const(m_cut[1].rows)) {
    qInfo().noquote() << QStringLiteral("Cut list stock: %1, %2 mm stock x %3, pieces %4, offcut %5")
                             .arg(row[0], row[1], row[3], row[2], row[4]);
  }
  // Timber (mitcad#478): its columns, the totals and the stock per size.
  if (cut.value(QStringLiteral("timber")).toBool()) {
    for (const QStringList& row : std::as_const(m_cut[0].rows)) {
      if (row.size() > 16 && !row[10].isEmpty()) {
        qInfo().noquote() << QStringLiteral("Cut list timber row: %1: %2 %3 %4, nominal %5, actual %6, %7 m, %8 m3")
                                 .arg(row[1], row[10], row[11].isEmpty() ? QStringLiteral("(no grade)") : row[11], row[12],
                                      row[13], row[14], row[15], row[16]);
      }
    }
    const QJsonObject totals = cut.value(QStringLiteral("totals")).toObject();
    qInfo().noquote() << QStringLiteral("Cut list timber: %1 m, %2 m3, %3 kg; columns %4")
                             .arg(metresText(totals.value(QStringLiteral("running_metres"))),
                                  volumeText(totals.value(QStringLiteral("volume"))),
                                  massText(totals.value(QStringLiteral("mass"))), m_cut[0].columns.join(QStringLiteral(", ")));
    for (const QStringList& row : std::as_const(m_cut[1].rows)) {
      if (row.size() > 7) {
        qInfo().noquote() << QStringLiteral("Cut list timber stock: %1 %2: %3").arg(row[0], row[6], row[7]);
      }
    }
    // Profiled boards (mitcad#477): the profile, cover width and area.
    if (cut.value(QStringLiteral("profiled")).toBool()) {
      for (const QStringList& row : std::as_const(m_cut[0].rows)) {
        if (row.size() > 19 && !row[17].isEmpty()) {
          qInfo().noquote() << QStringLiteral("Cut list profiled row: %1: %2, cover %3 mm, %4 m2")
                                   .arg(row[1], row[17], row[18], row[19]);
        }
      }
      qInfo().noquote() << QStringLiteral("Cut list profiled boards: %1 m2")
                               .arg(areaText(totals.value(QStringLiteral("area"))));
    }
  } else {
    qInfo().noquote() << QStringLiteral("Cut list: no timber columns");
  }
  qInfo().noquote() << QStringLiteral("Cut list: %1 row(s), %2 stock, %3 other part(s), kerf %4 mm")
                           .arg(m_cut[0].rows.size())
                           .arg(m_cut[1].rows.size())
                           .arg(m_cut[2].rows.size())
                           .arg(m_kerf->value());
  qInfo().noquote() << QStringLiteral("Build parts list: %1 row(s)").arg(m_parts.first().rows.size());
  // The filters (mitcad#1980).
  qInfo().noquote() << QStringLiteral("Build parts list filter: kind %1, structure %2")
                           .arg(m_kind->currentData().toString().isEmpty() ? QStringLiteral("all")
                                                                         : m_kind->currentData().toString(),
                                m_structure->currentData().toString().isEmpty()
                                    ? QStringLiteral("all")
                                    : m_structure->currentData().toString());
  // The view (mitcad#1985): its rows with their items, quantities and
  // structures, indented by level, and the design's totals.
  const bool numbered = m_view->currentData().toString() != QStringLiteral("list");
  // The Project scope's Design column comes first (mitcad#3538).
  const int at = (numbered ? 1 : 0) + (parts.value(QStringLiteral("project")).toBool() ? 1 : 0);
  qInfo().noquote() << QStringLiteral("Build parts list view: %1").arg(m_view->currentData().toString());
  if (numbered) {
    const QJsonArray viewRows = parts.value(QStringLiteral("rows")).toArray();
    for (const QJsonValue& value : viewRows) {
      const QJsonObject row = value.toObject();
      const int level = std::max(1, row.value(QStringLiteral("level")).toInt(1));
      const QString item = text(row, "item").isEmpty() ? QStringLiteral("-") : text(row, "item");
      qInfo().noquote() << QStringLiteral("Build BOM item: %1%2 %3 x %4 (%5)")
                               .arg(QString(2 * (level - 1), QLatin1Char(' ')), item,
                                    text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation"),
                                    countText(row.value(QStringLiteral("quantity"))), text(row, "bom_structure"));
    }
    const QJsonObject totals = parts.value(QStringLiteral("totals")).toObject();
    qInfo().noquote() << QStringLiteral("Build BOM totals: %1 kg").arg(massText(totals.value(QStringLiteral("mass"))));
  }
  // The Sheet Metal list (mitcad#1980).
  for (const QStringList& row : std::as_const(m_sheets.first().rows)) {
    const QString problem = row.value(9).isEmpty() ? QString() : QStringLiteral(": ") + row.value(9);
    qInfo().noquote() << QStringLiteral("Sheet metal row: %1 x %2 / %3: %4 mm %5, %6 x %7 mm, %8 mm2, %9 bend(s)")
                                 .arg(row.value(0), row.value(1), row.value(2), row.value(3), row.value(4), row.value(5),
                                      row.value(6), row.value(7), row.value(8)) +
                             problem;
  }
  qInfo().noquote() << QStringLiteral("Sheet metal list: %1 row(s)").arg(m_sheets.first().rows.size());
  const qsizetype pages = m_parts.first().columns.indexOf(QObject::tr("Product Pages"));
  if (pages >= 0) {
    for (const QStringList& row : std::as_const(m_parts.first().rows)) {
      if (!row.value(pages).isEmpty()) {
        qInfo().noquote() << QStringLiteral("Build BOM product pages: %1: %2")
                                 .arg(row.value(1 + at).trimmed(), row.value(pages));
      }
    }
  }
  for (const QStringList& row : std::as_const(m_parts.first().rows)) {
    qInfo().noquote() << QStringLiteral("Build BOM row: %1 x %2").arg(row.value(at), row.value(1 + at).trimmed());
  }
  // The Project scope's rows by design, and each row's number (mitcad#3538).
  if (parts.value(QStringLiteral("project")).toBool()) {
    for (const QStringList& row : std::as_const(m_parts.first().rows)) {
      qInfo().noquote() << QStringLiteral("Build BOM project row: %1: %2 x %3")
                               .arg(row.value(0), row.value(at), row.value(1 + at).trimmed());
    }
  }
  for (const QJsonObject& row : std::as_const(m_partRows)) {
    if (!text(row, "owner").isEmpty()) {
      qInfo().noquote() << QStringLiteral("Build BOM part number: %1%2: %3")
                               .arg(text(row, "design").isEmpty() ? QString() : text(row, "design") + QLatin1Char('/'),
                                    text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation"),
                                    text(row, "part_number").isEmpty() ? QStringLiteral("(none)")
                                                                       : text(row, "part_number"));
    }
  }
  // The property columns (mitcad#496): the keys and each row's values.
  if (!keys.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Build parts list columns: %1").arg(keys.join(QStringLiteral(", ")));
    const int first = static_cast<int>(m_parts.first().columns.size() - keys.size());
    for (const QStringList& row : std::as_const(m_parts.first().rows)) {
      qInfo().noquote() << QStringLiteral("Build parts list row: %1: %2")
                               .arg(row.value(1 + at).trimmed(), row.mid(first).join(QStringLiteral(" | ")));
    }
  }
  QTimer::singleShot(0, this, &BuildListsDialog::logLayout);
}

bool BuildListsDialog::projectScope() const {
  return m_project && m_scope != nullptr && !m_scope->isHidden() &&
         m_scope->currentData().toString() == QStringLiteral("project");
}

QJsonObject BuildListsDialog::projectParts(const QJsonObject& query) {
  QJsonArray rows;
  QStringList unread;
  QStringList readOnly;
  for (const QString& path : m_project->designs()) {
    const ProjectBomDesign design = m_project->read(path, query);
    if (!design.error.isEmpty()) {
      unread << design.name;
      qWarning().noquote() << QStringLiteral("Build BOM: %1 not read: %2").arg(path, design.error);
      continue;
    }
    if (!design.readOnly.isEmpty()) {
      readOnly << design.name;
      qInfo().noquote() << QStringLiteral("Build BOM: %1 read-only: %2").arg(path, design.readOnly);
    }
    for (const QJsonValue& value : design.answer.value(QStringLiteral("rows")).toArray()) {
      QJsonObject row = value.toObject();
      row.insert(QStringLiteral("design"), design.name);
      row.insert(QStringLiteral("design_path"), path);
      if (!design.readOnly.isEmpty()) {
        row.insert(QStringLiteral("read_only"), design.readOnly);
      }
      rows.append(row);
    }
  }
  QStringList problems;
  if (!unread.isEmpty()) {
    problems << tr("Not read: %1.").arg(unread.join(QStringLiteral(", ")));
  }
  if (!readOnly.isEmpty()) {
    problems << tr("Read-only here: %1.").arg(readOnly.join(QStringLiteral(", ")));
  }
  m_partsProblem = problems.join(QLatin1Char(' '));
  QJsonObject answer{{QStringLiteral("rows"), rows}, {QStringLiteral("project"), true}};
  const QString view = query.value(QStringLiteral("view")).toString();
  if (view == QStringLiteral("structured") || view == QStringLiteral("parts")) {
    answer.insert(QStringLiteral("view"), view);
  }
  return answer;
}

void BuildListsDialog::readNumbering() {
  m_numbering = QJsonObject();
  if (m_project && !m_project->root.isEmpty() && m_project->partNumbers) {
    m_numbering = m_project->partNumbers();
  }
  const bool on = m_numbering.value(QStringLiteral("numbering")).isObject();
  m_assign->setVisible(m_host != nullptr && on);
}

QJsonObject BuildListsDialog::targetOf(int row, int column) const {
  if (m_host == nullptr || row < 0 || row >= m_partRows.size() || m_parts.isEmpty()) {
    return {};
  }
  const ListTable& list = m_parts.first();
  const QString heading = list.columns.value(column);
  const QJsonObject& listed = m_partRows[row];
  if (heading == QObject::tr("Part Number")) {
    return cellTarget(listed, BomCell::PartNumber);
  }
  if (heading == QObject::tr("Supplier")) {
    return cellTarget(listed, BomCell::Supplier);
  }
  const int first = static_cast<int>(list.columns.size() - m_partKeys.size());
  if (!m_partKeys.isEmpty() && column >= first) {
    return cellTarget(listed, BomCell::Property, m_partKeys.value(column - first));
  }
  return {};
}

void BuildListsDialog::markEditableCells() {
  const QString current = m_project ? m_project->currentPath : QString();
  m_uses = numberUses(m_numbering.value(QStringLiteral("numbers")).toArray(), m_partRows, current);
  const bool numbering = m_numbering.value(QStringLiteral("numbering")).isObject();
  const ListTable& list = m_parts.first();
  const int partColumn = static_cast<int>(list.columns.indexOf(QObject::tr("Part Number")));
  const int supplierColumn = static_cast<int>(list.columns.indexOf(QObject::tr("Supplier")));
  const int firstKey = static_cast<int>(list.columns.size() - m_partKeys.size());
  const bool blocked = m_partsTable->blockSignals(true);
  m_filling = true;
  for (int r = 0; r < m_partsTable->rowCount(); ++r) {
    const QJsonObject row = m_partRows.value(r);
    for (int c = 0; c < m_partsTable->columnCount(); ++c) {
      QTableWidgetItem* item = m_partsTable->item(r, c);
      if (item == nullptr) {
        continue;
      }
      const bool settable = c == partColumn || c == supplierColumn || (!m_partKeys.isEmpty() && c >= firstKey);
      const QJsonObject target = targetOf(r, c);
      if (target.isEmpty()) {
        item->setFlags(item->flags() & ~Qt::ItemIsEditable);
        if (m_host == nullptr || !settable) {
          continue;
        }
        // Why not, in its tooltip.
        QString why;
        if (row.value(QStringLiteral("owners")).toInt() > 1) {
          why = tr("This row combines %n part(s): turn off Group identical parts to set them one by one", nullptr,
                   row.value(QStringLiteral("owners")).toInt());
        } else if (!text(row, "read_only").isEmpty()) {
          why = text(row, "read_only");
          if (why.endsWith(QLatin1Char('.'))) {
            why.chop(1); // a tooltip has no period
          }
        } else if (!text(row, "owner").isEmpty()) {
          why = tr("Worked out from the design or given by a library: it cannot be set here");
        }
        if (!why.isEmpty()) {
          item->setToolTip(item->toolTip().isEmpty() ? why : item->toolTip() + QLatin1Char('\n') + why);
        }
        continue;
      }
      item->setFlags(item->flags() | Qt::ItemIsEditable);
      item->setData(Qt::UserRole, item->text());
      // A number another part has too (mitcad#3538), while the project
      // numbers its parts.
      if (numbering && c == partColumn) {
        const QString design = text(row, "design_path").isEmpty() ? current : text(row, "design_path");
        if (otherUse(m_uses, item->text(), design, text(row, "owner")) != nullptr) {
          const QString why = tr("Another part of the project has this number too");
          item->setToolTip(item->toolTip().isEmpty() ? why : item->toolTip() + QLatin1Char('\n') + why);
          QFont font = item->font();
          font.setBold(true);
          item->setFont(font);
        }
      }
    }
  }
  m_filling = false;
  m_partsTable->blockSignals(blocked);
  // What is wrong with the list as a whole: designs not read or read-only,
  // numbers given to several parts.
  QStringList note;
  if (projectScope() && !m_partsProblem.isEmpty()) {
    note << m_partsProblem;
  }
  if (numbering) {
    const QStringList shared = sharedNumbers(m_uses);
    if (!shared.isEmpty()) {
      note << tr("Given to more than one part: %1.").arg(shared.join(QStringLiteral(", ")));
      qInfo().noquote() << QStringLiteral("Build BOM shared part numbers: %1").arg(shared.join(QStringLiteral(", ")));
    }
  }
  if (!note.isEmpty()) {
    m_partsNote->setText(note.join(QLatin1Char(' ')));
    m_partsNote->setVisible(true);
  }
}

void BuildListsDialog::cellChanged(QTableWidgetItem* item) {
  if (m_filling || item == nullptr || m_host == nullptr) {
    return;
  }
  const int r = item->row();
  const int c = item->column();
  const QJsonObject target = targetOf(r, c);
  if (target.isEmpty()) {
    return;
  }
  const QString typed = item->text().trimmed();
  if (typed == item->data(Qt::UserRole).toString().trimmed()) {
    return;
  }
  const QJsonObject row = m_partRows.value(r);
  const QString heading = m_parts.first().columns.value(c);
  const QString current = m_project ? m_project->currentPath : QString();
  const QString design = text(row, "design_path").isEmpty() ? current : text(row, "design_path");
  const QString name = text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation");
  // A number another part of the project has, refused while the project
  // numbers its parts (mitcad#3538).
  if (heading == QObject::tr("Part Number") && m_numbering.value(QStringLiteral("numbering")).isObject() &&
      otherUse(m_uses, typed, design, text(row, "owner")) != nullptr) {
    m_partsNote->setText(tr("Another part of the project has the number %1: give this part another one.").arg(typed));
    m_partsNote->setVisible(true);
    qInfo().noquote() << QStringLiteral("Build BOM cell refused: %1 %2: %3 is taken").arg(name, heading, typed);
    QTimer::singleShot(0, this, &BuildListsDialog::load);
    return;
  }
  const QJsonObject command = cellCommand(row, target, typed);
  const bool project = projectScope();
  // The model command refreshes the window: not while the table is still
  // handling its edit.
  afterEventWhenIdle(*m_host, this, [this, command, project, design, name, heading, typed] {
    QString error;
    bool done = false;
    if (project && m_project->run) {
      QJsonArray commands;
      commands.append(command);
      done = m_project->run(design, commands, tr("Set %1 of %2").arg(heading, name), error);
    } else {
      done = m_host->runModelCommand(command);
      if (!done) {
        error = m_host->lastCancelled() ? tr("Canceled.") : mitcad::modelMessage(m_host->lastError());
      }
    }
    if (done) {
      m_partsNote->clear();
      m_partsNote->setVisible(false);
      qInfo().noquote() << QStringLiteral("Build BOM cell set: %1%2 %3: %4")
                               .arg(project ? design + QLatin1Char('/') : QString(), name, heading, typed);
      if (heading == QObject::tr("Part Number")) {
        readNumbering();
      }
    } else {
      m_partsNote->setText(QStringLiteral("%1: %2").arg(heading, error));
      m_partsNote->setVisible(true);
      qInfo().noquote() << QStringLiteral("Build BOM cell refused: %1 %2: %3: %4").arg(name, heading, typed, error);
    }
    load();
  });
}

void BuildListsDialog::assignMissingNumbers() {
  if (m_host == nullptr || !m_project || !m_project->reserve) {
    return;
  }
  readNumbering();
  if (!m_numbering.value(QStringLiteral("numbering")).isObject()) {
    m_partsNote->setText(tr("The project does not number its parts: turn Part Numbering on in Project Settings."));
    m_partsNote->setVisible(true);
    return;
  }
  const QString current = m_project->currentPath;
  // Every row of the scope shown, whatever its filters: the list as it is
  // shown may leave rows out.
  const QVector<MissingNumber> missing = missingNumbers(m_partRows, current);
  if (missing.isEmpty()) {
    m_partsNote->setText(tr("Every part listed has a part number."));
    m_partsNote->setVisible(true);
    qInfo().noquote() << QStringLiteral("Build BOM assign: nothing to number");
    return;
  }
  QStringList used;
  for (const NumberUse& use : std::as_const(m_uses)) {
    if (!use.number.isEmpty()) {
      used << use.number;
    }
  }
  const bool project = projectScope();
  afterEventWhenIdle(*m_host, this, [this, missing, used, project, current] {
    QString error;
    const QStringList numbers = m_project->reserve(static_cast<int>(missing.size()), used, error);
    if (numbers.size() != missing.size()) {
      m_partsNote->setText(tr("No part numbers were assigned: %1").arg(error));
      m_partsNote->setVisible(true);
      qInfo().noquote() << QStringLiteral("Build BOM assign refused: %1").arg(error);
      return;
    }
    QStringList failed;
    int assigned = 0;
    for (const auto& [design, commands] : assignCommands(missing, numbers)) {
      QString why;
      bool done = false;
      if (project && m_project->run) {
        done = m_project->run(design, commands, tr("Assign Part Numbers"), why);
      } else if (design == current || current.isEmpty()) {
        done = m_host->runNamedModelCommands(commands, tr("Assign Part Numbers"));
        if (!done) {
          why = mitcad::modelMessage(m_host->lastError());
        }
      }
      if (done) {
        assigned += static_cast<int>(commands.size());
      } else {
        failed << why;
      }
      qInfo().noquote() << QStringLiteral("Build BOM assign: %1: %2 number(s)%3")
                               .arg(design.isEmpty() ? QStringLiteral("this design") : design)
                               .arg(commands.size())
                               .arg(done ? QString() : QStringLiteral(" refused: ") + why);
    }
    QStringList note;
    note << tr("%n part number(s) assigned.", nullptr, assigned);
    note << failed;
    m_partsNote->setText(note.join(QLatin1Char(' ')));
    m_partsNote->setVisible(true);
    readNumbering();
    load();
  });
}

void BuildListsDialog::showEvent(QShowEvent* event) {
  QDialog::showEvent(event);
  QTimer::singleShot(0, this, &BuildListsDialog::logLayout);
}

void BuildListsDialog::logLayout() {
  if (!isVisible() || parentWidget() == nullptr || !m_columns->isVisible()) {
    return;
  }
  // In the main window's coordinates, as the other logged places.
  const QPoint origin = parentWidget()->window()->mapToGlobal(QPoint(0, 0));
  const QPoint at = m_columns->mapToGlobal(m_columns->rect().center()) - origin;
  QStringList lines{QStringLiteral("Parts list columns at %1,%2").arg(at.x()).arg(at.y())};
  // The cells that can be set (mitcad#3538), each by its row's name (its
  // design's first in the Project scope) and its column, where a double
  // click edits it; those in sight only.
  if (m_host != nullptr && !m_parts.isEmpty()) {
    const QRect viewport = m_partsTable->viewport()->rect();
    const ListTable& list = m_parts.first();
    for (int r = 0; r < m_partsTable->rowCount() && r < m_partRows.size(); ++r) {
      const QJsonObject& row = m_partRows.at(r);
      const QString name = text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation");
      const QString design = text(row, "design").isEmpty() ? QString() : text(row, "design") + QLatin1Char('/');
      for (int c = 0; c < m_partsTable->columnCount(); ++c) {
        const QTableWidgetItem* item = m_partsTable->item(r, c);
        if (item == nullptr || !item->flags().testFlag(Qt::ItemIsEditable)) {
          continue;
        }
        const QRect cell = m_partsTable->visualItemRect(item);
        if (!viewport.contains(cell.center())) {
          continue;
        }
        const QPoint place = m_partsTable->viewport()->mapToGlobal(cell.center()) - origin;
        lines << QStringLiteral("Build BOM cell %1%2 %3 at %4,%5")
                     .arg(design, name, list.columns.value(c))
                     .arg(place.x())
                     .arg(place.y());
      }
    }
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_logged) {
    m_logged = logged;
    for (const QString& line : std::as_const(lines)) {
      qInfo().noquote() << line;
    }
  }
}

QVector<ListTable> BuildListsDialog::shownTables() const {
  // The cut list and the Bill of Materials carry the welds' table after
  // their own when the design has welds (mitcad#2644).
  switch (m_tabs->currentIndex()) {
  case 0:
    return m_cut + m_welds;
  case 2:
    return m_sheets;
  case 3: {
    if (!m_welds.isEmpty()) {
      return m_welds;
    }
    // No welds: the table's heading alone.
    ListTable none;
    none.heading = tr("Welds");
    none.columns.append(tr("Weld"));
    QVector<ListTable> tables;
    tables.append(none);
    return tables;
  }
  default:
    return m_parts + m_welds;
  }
}

QString BuildListsDialog::shownTitle() const {
  switch (m_tabs->currentIndex()) {
  case 0:
    return tr("Cut List");
  case 2:
    return tr("Sheet Parts");
  case 3:
    return tr("Welds");
  default:
    return tr("Bill of Materials");
  }
}

void BuildListsDialog::loadCutSheets() {
  const QString chosen = m_cutSheet->currentData().toString();
  m_cutSheet->clear();
  m_cutSheet->addItem(tr("New Cut Sheet"), QString());
  QJsonArray drawings;
  try {
    drawings = m_model.queryArray(QStringLiteral("drawings"));
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Cut sheets not read: %1").arg(errorText(error));
  }
  for (const QJsonValue& value : drawings) {
    const QJsonObject drawing = value.toObject();
    if (text(drawing, "kind") == QStringLiteral("cut_sheet")) {
      m_cutSheet->addItem(text(drawing, "name"), drawing.value(QStringLiteral("drawing")).toVariant().toString());
    }
  }
  const int at = m_cutSheet->findData(chosen);
  m_cutSheet->setCurrentIndex(at < 0 ? 0 : at);
}

void BuildListsDialog::addShopDrawings() {
  auto* host = dynamic_cast<DocumentHost*>(parentWidget());
  if (host == nullptr) {
    return;
  }
  QJsonObject result;
  if (!host->runModelCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("add_shop_drawings")}}, &result)) {
    m_shopNote->setText(host->lastError());
    qWarning().noquote() << QStringLiteral("Shop drawings not made: %1").arg(host->lastError());
    return;
  }
  const int sheets = result.value(QStringLiteral("sheets")).toArray().size();
  m_shopNote->setText(tr("%1: %n sheet(s), one for each part", nullptr, sheets)
                          .arg(result.value(QStringLiteral("name")).toString()));
  qInfo().noquote() << QStringLiteral("Shop drawings %1: %2 sheet(s)")
                           .arg(result.value(QStringLiteral("name")).toString())
                           .arg(sheets);
}

void BuildListsDialog::addToCutSheet() {
  // Each part that can be developed, as many times as the design has it.
  QJsonArray bodies;
  int count = 0;
  for (const QJsonValue& value : std::as_const(m_sheetRows)) {
    const QJsonObject row = value.toObject();
    const int quantity = row.value(QStringLiteral("quantity")).toInt();
    if (!text(row, "problem").isEmpty() || quantity <= 0) {
      continue;
    }
    QJsonObject body;
    body.insert(QStringLiteral("body"), text(row, "body"));
    body.insert(QStringLiteral("count"), quantity);
    bodies.append(body);
    count += quantity;
  }
  if (bodies.isEmpty()) {
    m_sheetNote->setText(tr("No sheet part's Flat Pattern can be developed"));
    qInfo().noquote() << QStringLiteral("Sheet metal parts not added: none can be developed");
    return;
  }
  auto* host = dynamic_cast<DocumentHost*>(parentWidget());
  if (host == nullptr) {
    return;
  }
  const QString drawing = m_cutSheet->currentData().toString();
  QJsonObject command{{QStringLiteral("flat"), true}, {QStringLiteral("bodies"), bodies}};
  if (drawing.isEmpty()) {
    command.insert(QStringLiteral("cmd"), QStringLiteral("add_cut_sheet"));
  } else {
    command.insert(QStringLiteral("cmd"), QStringLiteral("add_cut_sheet_parts"));
    command.insert(QStringLiteral("drawing"), drawing);
  }
  QJsonObject result;
  if (!host->runModelCommand(command, &result)) {
    m_sheetNote->setText(host->lastError());
    qWarning().noquote() << QStringLiteral("Sheet metal parts not added: %1").arg(host->lastError());
    return;
  }
  const QString uid = result.value(QStringLiteral("drawing")).toVariant().toString();
  loadCutSheets();
  const int at = m_cutSheet->findData(uid);
  if (at >= 0) {
    m_cutSheet->setCurrentIndex(at);
  }
  const QString name = m_cutSheet->currentText();
  const int warnings = static_cast<int>(result.value(QStringLiteral("warnings")).toArray().size());
  m_sheetNote->setText(warnings == 0 ? tr("%n Flat Pattern(s) added to %1", nullptr, count).arg(name)
                                     : tr("%n Flat Pattern(s) added to %1, with warnings", nullptr, count).arg(name));
  qInfo().noquote() << QStringLiteral("Sheet metal parts added to %1: %2 part(s), %3 warning(s)")
                           .arg(name)
                           .arg(count)
                           .arg(warnings);
}

void BuildListsDialog::copyCsv() {
  const QString csv = csvOf(shownTables());
  QApplication::clipboard()->setText(csv);
  const QStringList lines = logLines(csv);
  for (const QString& line : lines) {
    qInfo().noquote() << QStringLiteral("Build list CSV: %1").arg(line);
  }
  qInfo().noquote() << QStringLiteral("Build list copied as CSV: %1 line(s)").arg(lines.size());
}

void BuildListsDialog::copyText() {
  const QString text = textTableOf(shownTables());
  QApplication::clipboard()->setText(text);
  const QStringList lines = logLines(text);
  for (const QString& line : lines) {
    qInfo().noquote() << QStringLiteral("Build list text: %1").arg(line);
  }
  qInfo().noquote() << QStringLiteral("Build list copied as text: %1 line(s)").arg(lines.size());
}

void BuildListsDialog::print() {
  const QString name = m_design.isEmpty() ? tr("Untitled") : m_design;
  const QString title = shownTitle();
  const QString subtitle = tr("%1, %2").arg(name, QDate::currentDate().toString(Qt::ISODate));
  // The PDF's paper and margins to start with; the dialog may change them.
  // Found without freezing the window (mitcad#1591).
  const std::unique_ptr<QPrinter> made = printing::newPrinter(this);
  QPrinter& printer = *made;
  printer.setDocName(QStringLiteral("%1 %2").arg(name, title));
  printer.setCreator(QStringLiteral("MitCad"));
  printer.setPageLayout(listPageLayout());
  if (!printing::askPrinter(printer, this, 0)) {
    return;
  }
  const int pages = paintListPages(printer, title, subtitle, shownTables());
  if (pages < 0) {
    const QString error = tr("Could not print to %1.").arg(printing::printerTarget(printer));
    qWarning().noquote() << QStringLiteral("Build list not printed: %1").arg(error);
    sheetWarning(this, tr("Print"), error);
    return;
  }
  qInfo().noquote() << QStringLiteral("Printed %1: %2 page(s) to %3").arg(title).arg(pages).arg(printing::printerTarget(printer));
}

void BuildListsDialog::saveCsv() {
  saveList(tr("Save List as CSV"), QStringLiteral(".csv"), tr("CSV files (*.csv)"), tr("Save as CSV"),
           QStringLiteral("CSV"), csvOf(shownTables()));
}

void BuildListsDialog::saveText() {
  saveList(tr("Save List as Text"), QStringLiteral(".txt"), tr("Text files (*.txt)"), tr("Save as Text"),
           QStringLiteral("text"), textTableOf(shownTables()));
}

bool BuildListsDialog::saveList(const QString& caption, const QString& extension, const QString& filter,
                                const QString& errorTitle, const QString& what, const QString& contents) {
  const QString name = m_design.isEmpty() ? tr("Untitled") : QFileInfo(m_design).completeBaseName();
  const auto* host = dynamic_cast<const DocumentHost*>(parentWidget());
  QString fallback = host != nullptr ? host->documentFolder() : QString();
  if (fallback.isEmpty()) {
    fallback = QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation);
  }
  const QString folder = dialogStartFolder(DialogGroup::Export, fallback);
  const QString path = dialogSaveFileName(this, caption, QDir(folder).filePath(name + extension), filter);
  if (path.isEmpty()) {
    return false;
  }
  QSaveFile file(path);
  const QByteArray bytes = contents.toUtf8();
  if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size() || !file.commit()) {
    qWarning().noquote() << QStringLiteral("Build list %1 not written: %2").arg(what, file.errorString());
    sheetCritical(this, errorTitle, file.errorString());
    return false;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  qInfo().noquote() << QStringLiteral("Build list saved as %1: %2").arg(what, QDir::toNativeSeparators(path));
  return true;
}

void BuildListsDialog::savePdf() {
  const int tab = m_tabs->currentIndex();
  const QString what = tab == 0   ? tr("cut list")
                       : tab == 2 ? tr("sheet parts")
                       : tab == 3 ? tr("welds")
                                  : tr("bill of materials");
  const QString name = m_design.isEmpty() ? tr("Untitled") : m_design;
  // The Export group's folder (mitcad#498), else the design's, else Documents.
  const auto* host = dynamic_cast<const DocumentHost*>(parentWidget());
  QString folder = host != nullptr ? host->documentFolder() : QString();
  if (folder.isEmpty()) {
    folder = QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation);
  }
  const QString suggested = QDir(dialogStartFolder(DialogGroup::Export, folder))
                                .filePath(QStringLiteral("%1 %2.pdf").arg(QFileInfo(name).completeBaseName(), what));
  const QString caption = tab == 0   ? tr("Save Cut List as PDF")
                          : tab == 2 ? tr("Save Sheet Parts as PDF")
                          : tab == 3 ? tr("Save Welds as PDF")
                                     : tr("Save Bill of Materials as PDF");
  const QString path = dialogSaveFileName(this, caption, suggested, tr("PDF documents (*.pdf)"));
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  const QString title = shownTitle();
  const QString subtitle = tr("%1, %2").arg(name, QDate::currentDate().toString(Qt::ISODate));
  QString error;
  if (!writeListPdf(path, title, subtitle, shownTables(), error)) {
    qWarning().noquote() << QStringLiteral("Build list PDF not written: %1").arg(error);
    sheetWarning(this, tr("Save as PDF"), error);
    return;
  }
  qInfo().noquote() << QStringLiteral("Build list PDF written: %1 (%2 bytes; %3 of %4, %5)")
                           .arg(path)
                           .arg(QFileInfo(path).size())
                           .arg(title, name, QDate::currentDate().toString(Qt::ISODate));
}

} // namespace mitcad::build
