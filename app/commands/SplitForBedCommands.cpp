// SPDX-License-Identifier: MIT
// Split for Print Bed (mitcad#2691; commands.md "Split for the print bed"):
// a body larger than the printer's bed cut into pieces that each fit it,
// joined by pins or dovetails. The bed's fields left empty are the
// printer's (the build_volume query, shown as their Auto values); the
// connectors' count and size left empty are worked out from the cut face.
// The preview shows the pieces in two alternating tones and the pins in a
// third (CommandDef::previewTone); the bed's fields are under a Print bed
// heading, folded while the printer's bed is used, its line the bed in
// use.
#include <algorithm>
#include <cmath>
#include <exception>
#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {
namespace {

const QString kBody = QStringLiteral("body");
const QString kConnector = QStringLiteral("connector");
const QString kPins = QStringLiteral("pins");
const QString kDovetail = QStringLiteral("dovetail");
const QString kNone = QStringLiteral("none");

const Choices kConnectors = {{kPins, QStringLiteral("Pins")},
                             {kDovetail, QStringLiteral("Dovetail")},
                             {kNone, QStringLiteral("None")}};

// The model's first connector part's body index (`CONNECTOR_BASE` of
// features/split_for_bed.rs): the pieces are `<F>.b0`, …, the pins
// `<F>.b1000`, ….
constexpr int kConnectorBase = 1000;

// The value fields, in the definition's names.
const char* const kValueKeys[] = {"count", "size", "length", "clearance", "bed_x", "bed_y", "bed_z", "margin"};

bool joined(const CommandState& state) { return state.choice(kConnector) != kNone; }

bool pinned(const CommandState& state) { return state.choice(kConnector) == kPins; }

// Whether a field is left empty: the model's value then.
bool leftEmpty(const CommandState& state, const QString& key) {
  return state.expression(key).trimmed().isEmpty();
}

// The design's printer's bed (the build_volume query): its size along X
// and Y, the default plate's 256 mm without a printer, and its height
// where it gives one; mm.
struct PrinterBed {
  bool printer = false;
  double x = 256.0;
  double y = 256.0;
  std::optional<double> height;
};

std::optional<PrinterBed> printerBed(const CommandContext& context) {
  try {
    const QJsonObject volume = context.queryObject({{QStringLiteral("query"), QStringLiteral("build_volume")}});
    PrinterBed bed;
    bed.printer = volume.value(QStringLiteral("printer")).isObject();
    const QJsonValue height = volume.value(QStringLiteral("height"));
    if (height.isDouble() && height.toDouble() > 0.0) {
      bed.height = height.toDouble();
    }
    for (int axis = 0; axis < 2; ++axis) {
      bool any = false;
      double low = 0.0;
      double high = 0.0;
      for (const QJsonValue& point : volume.value(QStringLiteral("bed")).toArray()) {
        const double at = point.toArray().at(axis).toDouble();
        low = any ? std::min(low, at) : at;
        high = any ? std::max(high, at) : at;
        any = true;
      }
      if (any && high > low) {
        (axis == 0 ? bed.x : bed.y) = high - low;
      }
    }
    return bed;
  } catch (const std::exception&) {
    return std::nullopt;
  }
}

// A field's Auto text: the printer's bed along X (0) or Y (1), or its
// height (2), "no limit" without one (mitcad#2691: Height said a bare Auto
// beside Bed X's Auto (256 mm)).
QString printerBedText(const CommandContext& context, int axis) {
  const std::optional<PrinterBed> bed = printerBed(context);
  if (!bed) {
    return QString();
  }
  if (axis == 2) {
    return bed->height ? lengthText(*bed->height, context) : QObject::tr("no limit");
  }
  return lengthText(axis == 0 ? bed->x : bed->y, context);
}

// A length in the design's unit without the unit ("256").
QString numberText(double millimetres, const CommandContext& context) {
  QString text = lengthText(millimetres, context);
  const QString unit = QLatin1Char(' ') + context.lengthUnit();
  if (text.endsWith(unit)) {
    text.chop(unit.size());
  }
  return text;
}

// The Print bed section folded while the printer's bed is used: none of its
// sizes given (mitcad#2691).
bool printerBedUsed(const CommandState& state) {
  return leftEmpty(state, QStringLiteral("bed_x")) && leftEmpty(state, QStringLiteral("bed_y")) &&
         leftEmpty(state, QStringLiteral("bed_z"));
}

// The folded Print bed's line: the bed in use and the margin, "256 × 256 mm,
// margin 5 mm" (with the height where there is one), and that no printer
// is chosen where the default plate is used.
QString bedSummary(const CommandState& state, const CommandContext& context) {
  const std::optional<PrinterBed> bed = printerBed(context);
  const auto size = [&](const QString& key, std::optional<double> printer) -> QString {
    if (!leftEmpty(state, key)) {
      const double value = state.value(key);
      return std::isfinite(value) ? numberText(value, context) : state.expression(key);
    }
    return printer ? numberText(*printer, context) : QString();
  };
  QStringList sizes;
  sizes << size(QStringLiteral("bed_x"), bed ? std::optional<double>(bed->x) : std::nullopt)
        << size(QStringLiteral("bed_y"), bed ? std::optional<double>(bed->y) : std::nullopt);
  if (const QString height = size(QStringLiteral("bed_z"), bed ? bed->height : std::nullopt); !height.isEmpty()) {
    sizes << height;
  }
  if (sizes.contains(QString())) {
    return QString();
  }
  const QString text = QStringLiteral("%1 %2").arg(sizes.join(QStringLiteral(" × ")), context.lengthUnit());
  const bool plate = bed && !bed->printer && leftEmpty(state, QStringLiteral("bed_x"));
  const double margin = state.value(QStringLiteral("margin"));
  const QString marginText =
      std::isfinite(margin) ? lengthText(margin, context) : state.expression(QStringLiteral("margin"));
  if (marginText.isEmpty()) {
    return plate ? QObject::tr("%1 (no printer chosen)").arg(text) : text;
  }
  return plate ? QObject::tr("%1 (no printer chosen), margin %2").arg(text, marginText)
               : QObject::tr("%1, margin %2").arg(text, marginText);
}

} // namespace

CommandDef splitForBedCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("make.split_for_bed");
  def.name = QObject::tr("Split for Print Bed");
  def.icon = QStringLiteral("split");
  def.tooltip = QObject::tr("Cuts a body too large for the printer's bed into pieces joined by connectors");
  def.keywords = {QStringLiteral("print"),     QStringLiteral("bed"),   QStringLiteral("split"),
                  QStringLiteral("pieces"),    QStringLiteral("pins"),  QStringLiteral("dovetail"),
                  QStringLiteral("connector"), QStringLiteral("large"), QStringLiteral("3d print")};
  def.featureType = QStringLiteral("split_for_bed");
  const auto bed = [](int axis) {
    return [axis](const CommandState&, const CommandContext& model) { return printerBedText(model, axis); };
  };
  def.inputs = {
      selectionInput(kBody, QObject::tr("Body"), SelectKind::Body, 1, 1)
          .withTooltip(QObject::tr("The body to split; its pieces and pins become bodies"))
          .withoutMeshes(),
      choiceInput(kConnector, QObject::tr("Connector"), kConnectors, kPins)
          .withTooltip(QObject::tr("What joins the pieces at each cut")),
      valueInput(QStringLiteral("count"), QObject::tr("Pins per Cut"), ValueKind::Unitless, QString())
          .withLabel([](const CommandState& state) {
            return pinned(state) ? QObject::tr("Pins per Cut") : QObject::tr("Dovetails per Cut");
          })
          .withStepMinimum(1)
          .withTooltip(QObject::tr("How many connectors join two pieces at a cut; empty: by the cut's length"))
          .withAuto([](const CommandState&, const CommandContext&) { return QString(); })
          .withVisible(joined),
      valueInput(QStringLiteral("size"), QObject::tr("Pin Diameter"), ValueKind::Length, QString())
          .withLabel([](const CommandState& state) {
            return pinned(state) ? QObject::tr("Pin Diameter") : QObject::tr("Dovetail Depth");
          })
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("A pin's diameter or a dovetail's depth; empty: from the cut face"))
          .withAuto([](const CommandState&, const CommandContext&) { return QString(); })
          .withVisible(joined),
      valueInput(QStringLiteral("length"), QObject::tr("Pin Length"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Half in each piece; empty: three times the pin's diameter"))
          .withAuto([](const CommandState&, const CommandContext&) { return QString(); })
          .withVisible(pinned),
      valueInput(QStringLiteral("clearance"), QObject::tr("Clearance"), ValueKind::Length, QStringLiteral("0.15 mm"))
          .withStepMinimum(0.0)
          .withPrintedFit(QStringLiteral("split_for_bed"))
          .withTooltip(QObject::tr("How much wider a hole or socket is on each side"))
          .withVisible(joined),
      valueInput(QStringLiteral("bed_x"), QObject::tr("Bed X"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The bed's size along X; empty: the printer's"))
          .withAuto(bed(0))
          .withHeading(QObject::tr("Print bed"), printerBedUsed, bedSummary)
          // The model's information on the default bed (features/
          // split_for_bed.rs) says what the folded line says.
          .withHeadingSays([](const QString& line) { return line.startsWith(QStringLiteral("No printer chosen:")); }),
      valueInput(QStringLiteral("bed_y"), QObject::tr("Bed Y"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The bed's size along Y; empty: the printer's"))
          .withAuto(bed(1)),
      valueInput(QStringLiteral("bed_z"), QObject::tr("Height"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The highest print; empty: the printer's, else no limit"))
          .withAuto(bed(2)),
      valueInput(QStringLiteral("margin"), QObject::tr("Margin"), ValueKind::Length, QStringLiteral("5 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Kept free on every side of the bed")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  // The pieces in two alternating tones, the pins in a third (mitcad#2691).
  def.previewTone = [](const QString& uid) {
    const int at = static_cast<int>(uid.lastIndexOf(QStringLiteral(".b")));
    bool ok = false;
    const int index = at < 0 ? -1 : uid.mid(at + 2).toInt(&ok);
    if (!ok) {
      return CommandDef::PreviewTone::Plain;
    }
    return index >= kConnectorBase ? CommandDef::PreviewTone::Part : CommandDef::PreviewTone::Piece;
  };

  def.build = [](const CommandState& state, const CommandContext&) {
    const QJsonArray body = bodyUids(state.items(kBody));
    if (body.isEmpty()) {
      return Built::failure(QObject::tr("Select the body to split."), kBody);
    }
    const bool emptyX = leftEmpty(state, QStringLiteral("bed_x"));
    if (emptyX != leftEmpty(state, QStringLiteral("bed_y"))) {
      return Built::failure(QObject::tr("Give the bed's X and Y, or leave both empty for the printer's."),
                            emptyX ? QStringLiteral("bed_x") : QStringLiteral("bed_y"));
    }
    const QString connector = state.choice(kConnector);
    QJsonObject d{{QStringLiteral("type"), QStringLiteral("split_for_bed")}, {kBody, body.first()}};
    if (connector != kPins) {
      d.insert(kConnector, connector);
    }
    for (const char* key : kValueKeys) {
      const QString name = QString::fromLatin1(key);
      const bool connectorField = name == QStringLiteral("count") || name == QStringLiteral("size") ||
                                  name == QStringLiteral("clearance");
      if ((connectorField && connector == kNone) || (name == QStringLiteral("length") && connector != kPins)) {
        continue;
      }
      if (!leftEmpty(state, name)) {
        d.insert(name, state.expression(name));
      }
    }
    return Built::of(d);
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    state.setItems(kBody, bodiesOf(QJsonArray{feature.value(kBody)}));
    state.setChoice(kConnector, feature.value(kConnector).toString(kPins));
    for (const char* key : kValueKeys) {
      const QString name = QString::fromLatin1(key);
      if (name == QStringLiteral("count")) {
        loadCount(state, name, feature.value(name), feature, context);
      } else {
        loadValue(state, name, feature.value(name), feature, context);
      }
    }
  };

  // Cuts given by position (the model's `cuts`, commands.md) are not
  // fields of the panel, which would drop them.
  def.canEdit = [](const QJsonObject& feature) { return !feature.contains(QStringLiteral("cuts")); };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added split for the print bed, connector %1")
        .arg(label(kConnectors, state.choice(kConnector)).toLower());
  };
  return def;
}

} // namespace mitcad::cmd
