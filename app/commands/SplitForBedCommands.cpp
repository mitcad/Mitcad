// SPDX-License-Identifier: MIT
// Split for Print Bed (mitcad#2691; reference/solid-features.md "Split for the print bed"):
// a body larger than the printer's bed cut into pieces that each fit it,
// joined by pins or dovetails. The bed's fields left empty are the
// printer's (the build_volume query, shown as their Auto values); the
// connectors' count and size left empty are worked out from the cut face.
// The preview shows the pieces in two alternating tones and the pins in a
// third (CommandDef::previewTone); the bed's fields are under a Print bed
// heading, folded while the printer's bed is used, its line the bed in
// use.
//
// By Plane (mitcad#3779, GitHub mitcad/Mitcad#1182): the body cut once at
// a plane the user picks, also when it fits the bed, with a connector at
// each picked point and Flip for their direction; the bed's fields and
// the count are hidden then. The points are marked and numbered in the
// points input's colour, the direction drawn as a captioned arrow; a point
// the model leaves out for want of material is marked by its warning.
#include <algorithm>
#include <cmath>
#include <exception>
#include <optional>

#include <QCoreApplication>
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

// By Plane (mitcad#3779): the inputs and the type's values.
const QString kType = QStringLiteral("split_type");
const QString kFit = QStringLiteral("fit");
const QString kByPlane = QStringLiteral("plane");
const QString kPlane = QStringLiteral("plane");
const QString kPoints = QStringLiteral("points");
const QString kFlip = QStringLiteral("flip");

const Choices kTypes = {{kFit, QStringLiteral("Fit to Bed")}, {kByPlane, QStringLiteral("By Plane")}};

// The labels the list above adds, in the panel's context (lupdate reads
// them here; the panel translates every choice label in "Choice").
[[maybe_unused]] const char* const kChoiceLabels[] = {QT_TRANSLATE_NOOP("Choice", "Fit to Bed"),
                                                      QT_TRANSLATE_NOOP("Choice", "By Plane")};

// The model's sizes at a point when none is given (`PLANE_PIN`,
// `PLANE_DOVETAIL` of features/split_for_bed/plane.rs), mm.
constexpr double kPlanePin = 5.0;
constexpr double kPlaneDovetail = 6.0;

bool joined(const CommandState& state) { return state.choice(kConnector) != kNone; }

bool pinned(const CommandState& state) { return state.choice(kConnector) == kPins; }

bool byPlane(const CommandState& state) { return state.choice(kType) == kByPlane; }

bool fitsBed(const CommandState& state) { return !byPlane(state); }

// The connectors' direction: the plane's normal, turned round by Flip.
std::optional<gp_Dir> connectorDirection(const CommandState& state, const CommandContext& context) {
  const Selection& plane = state.items(kPlane);
  if (plane.isEmpty()) {
    return std::nullopt;
  }
  const std::optional<PlaneFrame> frame = frameOf(plane.first(), context);
  if (!frame) {
    return std::nullopt;
  }
  return state.checked(kFlip) ? frame->normal.Reversed() : frame->normal;
}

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
      choiceInput(kType, QObject::tr("Type"), kTypes, kFit)
          .withTooltip(QObject::tr("Cut into pieces that fit the bed, or once at a plane you pick")),
      selectionInput(kPlane, QObject::tr("Plane"), kPlaneKinds, 1, 1)
          .withAccepts(isPlanar)
          .withTooltip(QObject::tr("The plane the body is cut at; both pieces stay, also when it fits the bed"))
          .withVisible(byPlane),
      choiceInput(kConnector, QObject::tr("Connector"), kConnectors, kPins)
          .withTooltip(QObject::tr("What joins the pieces at each cut")),
      selectionInput(kPoints, QObject::tr("Connector Points"), kPointKinds, 0, 0)
          .withAccepts(isPointLike)
          .withTooltip(QObject::tr("A connector at each point, laid onto the plane; one without room is marked"))
          .withVisible([](const CommandState& state) { return byPlane(state) && joined(state); }),
      flipInput(kFlip, QObject::tr("Flip"))
          .withTooltip(QObject::tr("Turn the connectors' direction round: the other piece gets a dovetail's tenon"))
          .withVisible([](const CommandState& state) { return byPlane(state) && joined(state); }),
      valueInput(QStringLiteral("count"), QObject::tr("Pins per Cut"), ValueKind::Unitless, QString())
          .withLabel([](const CommandState& state) {
            return pinned(state) ? QObject::tr("Pins per Cut") : QObject::tr("Dovetails per Cut");
          })
          .withStepMinimum(1)
          .withTooltip(QObject::tr("How many connectors join two pieces at a cut; empty: by the cut's length"))
          .withAuto([](const CommandState&, const CommandContext&) { return QString(); })
          .withVisible([](const CommandState& state) { return fitsBed(state) && joined(state); }),
      valueInput(QStringLiteral("size"), QObject::tr("Pin Diameter"), ValueKind::Length, QString())
          .withLabel([](const CommandState& state) {
            return pinned(state) ? QObject::tr("Pin Diameter") : QObject::tr("Dovetail Depth");
          })
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("A pin's diameter or a dovetail's depth; empty: from the cut face"))
          .withAuto([](const CommandState& state, const CommandContext& model) {
            // At points the model's fixed sizes (mitcad#3779).
            return byPlane(state) ? lengthText(pinned(state) ? kPlanePin : kPlaneDovetail, model) : QString();
          })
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
          .withHeadingSays([](const QString& line) { return line.startsWith(QStringLiteral("No printer chosen:")); })
          .withVisible(fitsBed),
      valueInput(QStringLiteral("bed_y"), QObject::tr("Bed Y"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The bed's size along Y; empty: the printer's"))
          .withAuto(bed(1))
          .withVisible(fitsBed),
      valueInput(QStringLiteral("bed_z"), QObject::tr("Height"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The highest print; empty: the printer's, else no limit"))
          .withAuto(bed(2))
          .withVisible(fitsBed),
      valueInput(QStringLiteral("margin"), QObject::tr("Margin"), ValueKind::Length, QStringLiteral("5 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Kept free on every side of the bed"))
          .withVisible(fitsBed),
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
    if (byPlane(state)) {
      // By Plane (mitcad#3779): the plane, the points, Flip and the
      // connectors' sizes; the bed and the count are not used.
      const Selection& plane = state.items(kPlane);
      if (plane.isEmpty()) {
        return Built::asking(QObject::tr("Select the plane to cut the body at."), kPlane);
      }
      const QString connector = state.choice(kConnector);
      QJsonObject d{{QStringLiteral("type"), QStringLiteral("split_for_bed")},
                    {kBody, body.first()},
                    {kPlane, plane.first().reference()}};
      if (connector != kPins) {
        d.insert(kConnector, connector);
      }
      if (connector != kNone) {
        const QJsonArray points = refsOf(state.items(kPoints));
        if (!points.isEmpty()) {
          d.insert(kPoints, points);
        }
        if (state.checked(kFlip)) {
          d.insert(kFlip, true);
        }
        for (const QString& name : {QStringLiteral("size"), QStringLiteral("clearance")}) {
          if (!leftEmpty(state, name)) {
            d.insert(name, state.expression(name));
          }
        }
        if (connector == kPins && !leftEmpty(state, QStringLiteral("length"))) {
          d.insert(QStringLiteral("length"), state.expression(QStringLiteral("length")));
        }
      }
      return Built::of(d);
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
    // By Plane (mitcad#3779).
    const bool plane = feature.contains(kPlane);
    state.setChoice(kType, plane ? kByPlane : kFit);
    if (plane) {
      state.setItems(kPlane, {itemOf(feature.value(kPlane), context)});
      state.setItems(kPoints, itemsOf(feature.value(kPoints).toArray(), context).value_or(Selection()));
      state.setChecked(kFlip, feature.value(kFlip).toBool());
    }
    for (const char* key : kValueKeys) {
      const QString name = QString::fromLatin1(key);
      if (name == QStringLiteral("count")) {
        loadCount(state, name, feature.value(name), feature, context);
      } else {
        loadValue(state, name, feature.value(name), feature, context);
      }
    }
  };

  // Cuts given by position (the model's `cuts`, reference/printing.md) are not
  // fields of the panel, which would drop them; nor are a plane or points
  // the panel cannot show (fixed geometry, mitcad#3779).
  def.canEdit = [&context](const QJsonObject& feature) {
    if (feature.contains(QStringLiteral("cuts"))) {
      return false;
    }
    if (feature.contains(kPlane) && !isShowable(feature.value(kPlane), context)) {
      return false;
    }
    const QJsonArray points = feature.value(kPoints).toArray();
    return std::all_of(points.begin(), points.end(),
                       [&context](const QJsonValue& point) { return isShowable(point, context); });
  };

  // By Plane (mitcad#3779): each connector point marked and numbered in the
  // points input's colour from its pick on, and the connectors' direction
  // as a captioned arrow at the first point (else at the body's middle),
  // whatever the preview does.
  def.pickMarkers = [](const CommandState& state, const CommandContext& model) {
    std::vector<PreviewMarker> markers;
    if (!byPlane(state) || !joined(state)) {
      return markers;
    }
    const Selection& points = state.items(kPoints);
    std::optional<gp_Pnt> first;
    for (int i = 0; i < points.size(); ++i) {
      const std::optional<gp_Pnt> at = centerOf({points.at(i)}, model);
      if (!at) {
        continue;
      }
      if (!first) {
        first = at;
      }
      PreviewMarker marker;
      marker.label = QObject::tr("Connector %1").arg(i + 1);
      marker.point = *at;
      marker.input = kPoints;
      markers.push_back(marker);
    }
    const std::optional<gp_Dir> direction = connectorDirection(state, model);
    const std::optional<gp_Pnt> from = first ? first : centerOf(state.items(kBody), model);
    if (direction && from) {
      PreviewMarker arrow;
      arrow.label = QObject::tr("Connector direction");
      arrow.point = *from;
      arrow.direction = *direction;
      arrow.captioned = true;
      markers.push_back(arrow);
    }
    return markers;
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    if (byPlane(state)) {
      return QStringLiteral("Added split for the print bed at a plane, %1 connector point(s), connector %2")
          .arg(state.items(kPoints).size())
          .arg(label(kConnectors, state.choice(kConnector)).toLower());
    }
    return QStringLiteral("Added split for the print bed, connector %1")
        .arg(label(kConnectors, state.choice(kConnector)).toLower());
  };
  return def;
}

} // namespace mitcad::cmd
