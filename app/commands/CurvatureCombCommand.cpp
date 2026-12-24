// SPDX-License-Identifier: MIT
#include "CurvatureCombCommand.hpp"

#include <array>
#include <cmath>
#include <exception>
#include <optional>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QStringList>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRep_Builder.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../framework/Command.hpp"
#include "../framework/LengthUnits.hpp"
#include "CommandSupport.hpp"
#include "CurvatureComb.hpp"
#include "CurvatureCombAnalysis.hpp"

namespace mitcad {

namespace {

gp_Pnt toPnt(const CombPoint& p) { return gp_Pnt(p[0], p[1], p[2]); }

QJsonArray pointJson(const CombPoint& p) { return QJsonArray{p[0], p[1], p[2]}; }

// A pick as the query takes it, with the occurrence that places it, so that
// the comb is drawn where the view shows the curve.
QJsonValue combItem(const SelectionItem& item) {
  const QJsonValue reference = item.reference();
  if (!reference.isObject()) {
    return reference;
  }
  QJsonObject ref = reference.toObject();
  if (!item.occurrence.isEmpty()) {
    ref.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  return ref;
}

QJsonArray combItems(const CommandState& state) {
  QJsonArray items;
  for (const SelectionItem& item : state.items(QStringLiteral("curves"))) {
    items.append(combItem(item));
  }
  return items;
}

// The panel's Teeth and Size, when they are within their ranges.
bool settingsOf(const CommandState& state, CurvatureCombSettings& settings) {
  const double teeth = state.value(QStringLiteral("teeth"));
  const double size = state.value(QStringLiteral("size"));
  if (!std::isfinite(teeth) || std::abs(teeth - std::round(teeth)) > 1e-9) {
    return false;
  }
  settings.teeth = static_cast<int>(std::lround(teeth));
  settings.size = size;
  return settings.valid();
}

// The panel's Radius Limit (mm, mitcad#3636): none when left empty; false
// for a value that is not a length above 0.
bool limitOf(const CommandState& state, std::optional<double>& limit) {
  limit.reset();
  if (state.text(QStringLiteral("limit")).trimmed().isEmpty()) {
    return true;
  }
  const double value = state.value(QStringLiteral("limit"));
  if (!std::isfinite(value) || value <= 0.0) {
    return false;
  }
  limit = value;
  return true;
}

// Where Read Radius reads (mitcad#3636): the combed curve clicked and the
// point the click hit, in its component's coordinates; none while it is
// off or nothing was clicked.
std::optional<CombRead> readOf(const CommandState& state) {
  if (!state.checked(QStringLiteral("read"))) {
    return std::nullopt;
  }
  const Selection& picked = state.items(QStringLiteral("read_at"));
  if (picked.isEmpty()) {
    return std::nullopt;
  }
  const Selection& curves = state.items(QStringLiteral("curves"));
  const int item = static_cast<int>(curves.indexOf(picked.first()));
  if (item < 0) {
    return std::nullopt;
  }
  CombRead read;
  read.item = item;
  const QJsonArray at = state.object(QStringLiteral("read_at")).value(QStringLiteral("at")).toArray();
  if (at.size() == 3) {
    read.at = {at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble()};
  } else if (picked.first().at) {
    read.at = *picked.first().at;
  } else {
    return std::nullopt;
  }
  return read;
}

Inspection::Value row(const QString& name, const QString& value) {
  Inspection::Value v;
  v.name = name;
  v.value = value;
  return v;
}

// The definition OK keeps (mitcad#3636), or what is missing.
Built combDefinition(const CommandState& state) {
  Built built;
  CurvatureCombSettings settings;
  std::optional<double> limit;
  if (!settingsOf(state, settings)) {
    built.error = QObject::tr("Density: a whole number from 2 to 1000; Scale: more than 0.");
    return built;
  }
  if (!limitOf(state, limit)) {
    built.error = QObject::tr("Radius Limit: a length more than 0, or empty for none.");
    built.input = QStringLiteral("limit");
    return built;
  }
  const QJsonArray items = combItems(state);
  if (items.isEmpty()) {
    built.error = QObject::tr("Select sketch curves or edges.");
    built.input = QStringLiteral("curves");
    return built;
  }
  built.def = curvatureCombAnalysisDef(items, settings, limit.value_or(0.0));
  return built;
}

// What a reading says beside its place: the radius, "Infinite radius" or
// "Undefined".
QString readingText(const CurvatureCombDrawing::Reading& reading, const QString& unit) {
  using State = CurvatureCombDrawing::Reading::State;
  switch (reading.state) {
  case State::Bent:
    return curvatureCombRadiusLabel(reading.radius, unit);
  case State::Straight:
    return QObject::tr("Infinite radius");
  case State::Undefined:
    return QObject::tr("Undefined");
  case State::None:
    break;
  }
  return QString();
}

} // namespace

CommandDef curvatureCombCommand() {
  CommandDef def;
  def.id = QStringLiteral("inspect.curvature_comb");
  def.name = QObject::tr("Curvature Comb");
  def.icon = QStringLiteral("curvature-comb");
  def.tooltip = QObject::tr("How sharply sketch curves and edges bend, as a comb, with inflection points");
  def.keywords = {QStringLiteral("curvature"), QStringLiteral("comb"),       QStringLiteral("inflection"),
                  QStringLiteral("porcupine"), QStringLiteral("smoothness"), QStringLiteral("radius"),
                  QStringLiteral("bend"),      QStringLiteral("minimum radius")};
  // OK keeps it in the document as an analysis, shown (mitcad#3636, as
  // Minimum Radius); Cancel keeps nothing.
  def.keepsSection = true;
  def.changesNoDesign = true;
  // Also over an open 2D or 3D sketch, which stays open (mitcad#5804: the
  // sketch palettes' own Curvature Comb box went): its Curves take the
  // sketch's curves, OK's analysis is a step inside the sketch's range
  // (Cancel Sketch takes it back) and, while shown, the sketch draws the
  // combs of its own curves so that they follow a drag
  // (MainWindow::followSketchCurvatureComb).
  def.inSketch = true;
  def.inSketch3d = true;
  InputDef readAt = selectionInput(QStringLiteral("read_at"), QObject::tr("Point"),
                                   SelectKind::Edge | SelectKind::SketchCurve, 0, 1)
                        .withSketchesBehind()
                        .withVisible([](const CommandState& state) { return state.checked(QStringLiteral("read")); })
                        // Only a combed curve: the Curves stay as they are.
                        .withPickRule([](const CommandState&) { return SelectKind::Edge | SelectKind::SketchCurve; },
                                      [](const SelectionItem& item, const CommandState& state) {
                                        return state.items(QStringLiteral("curves")).contains(item);
                                      })
                        // Another click on the same curve moves the reading.
                        .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext&) {
                          if (item.at) {
                            const std::array<double, 3>& at = *item.at;
                            state.setObject(QStringLiteral("read_at"),
                                            QJsonObject{{QStringLiteral("at"), QJsonArray{at[0], at[1], at[2]}}});
                          }
                        })
                        .withTooltip(QObject::tr("Click a combed curve to read its radius there"));
  readAt.activeWhenShown = true;
  def.inputs = {
      selectionInput(QStringLiteral("curves"), QObject::tr("Curves"), SelectKind::Edge | SelectKind::SketchCurve, 1,
                     0)
          .withSketchesBehind()
          .withTooltip(QObject::tr("Sketch curves and edges to comb: a click adds or removes one")),
      valueInput(QStringLiteral("teeth"), QObject::tr("Density"), ValueKind::Unitless,
                 QString::number(CurvatureCombSettings::kDefaultTeeth))
          .withTooltip(QObject::tr("Teeth along each curve, 2 to 1000")),
      valueInput(QStringLiteral("size"), QObject::tr("Scale"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The longest tooth's length: 1 is a quarter of the curves' size")),
      // mitcad#3636: empty by default, no portion marked.
      valueInput(QStringLiteral("limit"), QObject::tr("Radius Limit"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("None"); })
          .withTooltip(QObject::tr("Mark where a curve's radius is under this, bending either way; empty: none")),
      checkInput(QStringLiteral("read"), QObject::tr("Read Radius"), false)
          .withOnChange([](CommandState& state, const CommandContext&) {
            // Off: the reading goes.
            if (!state.checked(QStringLiteral("read"))) {
              state.setItems(QStringLiteral("read_at"), Selection());
              state.setObject(QStringLiteral("read_at"), QJsonObject());
            }
          })
          .withTooltip(QObject::tr("A click on a combed curve shows its radius there instead of picking it")),
      readAt,
  };
  // The Density and Scale used last, here and in sketch mode.
  def.init = [](CommandState& state, const CommandContext&) {
    const CurvatureCombSettings kept = CurvatureCombSettings::load();
    state.setText(QStringLiteral("teeth"), QString::number(kept.teeth));
    state.setText(QStringLiteral("size"), QString::number(kept.size, 'g', 6));
  };
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    Inspection result;
    CurvatureCombSettings settings;
    if (!settingsOf(state, settings)) {
      result.error = QObject::tr("Density: a whole number from 2 to 1000; Scale: more than 0.");
      return result;
    }
    std::optional<double> limit;
    if (!limitOf(state, limit)) {
      result.error = QObject::tr("Radius Limit: a length more than 0, or empty for none.");
      return result;
    }
    settings.save();
    const QJsonArray items = combItems(state);
    if (items.isEmpty()) {
      result.error = QObject::tr("Select sketch curves or edges.");
      return result;
    }
    QJsonObject answer;
    try {
      answer = context.queryObject(curvatureCombQuery(items, settings, std::nullopt, false, limit, readOf(state)));
    } catch (const std::exception& e) {
      result.error = QString::fromUtf8(e.what());
      return result;
    }
    const CurvatureCombDrawing drawing = curvatureCombDrawing(answer);
    const QString unit = context.lengthUnit();
    // The teeth and the envelope over the view.
    TopoDS_Compound drawn;
    BRep_Builder builder;
    builder.MakeCompound(drawn);
    bool any = false;
    const auto add = [&builder](TopoDS_Compound& into, const CombPoint& a, const CombPoint& b) {
      const gp_Pnt p = toPnt(a);
      const gp_Pnt q = toPnt(b);
      if (p.Distance(q) <= 1e-9) {
        return false;
      }
      builder.Add(into, BRepBuilderAPI_MakeEdge(p, q).Edge());
      return true;
    };
    for (const auto& [a, b] : drawing.teethLines()) {
      any = add(drawn, a, b) || any;
    }
    for (const auto& [a, b] : drawing.envelopeLines()) {
      any = add(drawn, a, b) || any;
    }
    if (any) {
      result.shape = drawn;
    }
    // The teeth and portions under the limit (mitcad#3636) in the
    // under-limit color of Minimum Radius.
    TopoDS_Compound under;
    builder.MakeCompound(under);
    bool anyUnder = false;
    for (const auto& [a, b] : drawing.underTeethLines()) {
      anyUnder = add(under, a, b) || anyUnder;
    }
    for (const auto& [a, b] : drawing.portionLines()) {
      anyUnder = add(under, a, b) || anyUnder;
    }
    if (anyUnder) {
      result.coloredEdges.emplace_back(under, ColorRole::PrintThin);
    }
    // Read Radius' osculating circle (mitcad#3636): in the plane of the
    // tangent and the curvature vector, through the place read.
    using State = CurvatureCombDrawing::Reading::State;
    const CurvatureCombDrawing::Reading& reading = drawing.reading;
    if (reading.state == State::Bent && reading.radius > 0.0) {
      const gp_Vec out(toPnt(reading.center), toPnt(reading.point));
      const gp_Vec axis(reading.axis[0], reading.axis[1], reading.axis[2]);
      if (out.Magnitude() > 1e-12 && axis.Magnitude() > 1e-12 && !out.IsParallel(axis, 1e-9)) {
        const gp_Circ circle(gp_Ax2(toPnt(reading.center), gp_Dir(axis), gp_Dir(out)), reading.radius);
        result.guide = BRepBuilderAPI_MakeEdge(circle).Edge();
      }
    }
    // The markers' places and words (previewMarkers): the inflections,
    // each curve's tightest bend with its radius, and the reading.
    QJsonArray inflections;
    for (const CombPoint& p : drawing.inflections) {
      inflections.append(pointJson(p));
    }
    QJsonArray tightest;
    for (const CurvatureCombDrawing::Marker& marker : drawing.markers) {
      tightest.append(QJsonObject{{QStringLiteral("at"), pointJson(marker.point)},
                                  {QStringLiteral("label"), curvatureCombRadiusLabel(marker.radius, unit)}});
    }
    result.report = QJsonObject{{QStringLiteral("inflections"), inflections}, {QStringLiteral("tightest"), tightest}};
    if (reading.state != State::None) {
      result.report.insert(QStringLiteral("reading"),
                           QJsonObject{{QStringLiteral("at"), pointJson(reading.point)},
                                       {QStringLiteral("label"), readingText(reading, unit)}});
    }
    result.values.push_back(row(QObject::tr("Curves"), QString::number(drawing.answered)));
    Inspection::Value turns = row(QObject::tr("Inflections"), QString::number(drawing.inflections.size()));
    turns.main = true;
    result.values.push_back(turns);
    if (drawing.minRadius > 0.0) {
      Inspection::Value radius = row(QObject::tr("Smallest radius"), lengthInUnit(drawing.minRadius, unit));
      radius.tip = QObject::tr("The tightest bend of the picked curves: hover to show where it is");
      // Hover shows the markers that have it, ties too (mitcad#3636).
      for (const CombPoint& p : drawing.smallestPoints()) {
        radius.places.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("point")},
                                         {QStringLiteral("at"), pointJson(p)}});
      }
      result.values.push_back(radius);
    }
    if (limit) {
      Inspection::Value portions =
          row(QObject::tr("Under the limit"), QObject::tr("%n portion(s)", nullptr, static_cast<int>(drawing.portions.size())));
      portions.swatch = themeColor(ColorRole::PrintThin);
      result.values.push_back(portions);
    }
    if (reading.state != State::None) {
      Inspection::Value read = row(QObject::tr("Radius at the point"),
                                   reading.state == State::Bent ? lengthInUnit(reading.radius, unit)
                                                                : readingText(reading, unit));
      read.places.append(
          QJsonObject{{QStringLiteral("kind"), QStringLiteral("point")}, {QStringLiteral("at"), pointJson(reading.point)}});
      result.values.push_back(read);
    }
    QStringList lines;
    lines << QObject::tr("<b>Inflections: %1</b>").arg(drawing.inflections.size());
    lines << QObject::tr("Curves: %1 (%2 straight)").arg(drawing.answered).arg(drawing.straight);
    if (drawing.minRadius > 0.0) {
      lines << QObject::tr("Smallest radius: %1").arg(lengthInUnit(drawing.minRadius, unit));
    }
    if (limit) {
      lines << QObject::tr("Under the limit: %n portion(s)", nullptr, static_cast<int>(drawing.portions.size()));
    }
    if (reading.state != State::None) {
      lines << QObject::tr("At the point: %1").arg(readingText(reading, unit));
    }
    for (const QString& error : drawing.errors) {
      lines << error;
    }
    result.text = lines.join(QStringLiteral("<br>"));
    result.log = curvatureCombLog(drawing);
    if (drawing.answered == 0 && !drawing.errors.isEmpty()) {
      result.error = drawing.errors.join(QStringLiteral("; "));
    }
    return result;
  };
  def.previewMarkers = [](const QJsonObject& report) {
    std::vector<PreviewMarker> markers;
    const auto pointOf = [](const QJsonValue& value) {
      const QJsonArray p = value.toArray();
      return gp_Pnt(p.at(0).toDouble(), p.at(1).toDouble(), p.at(2).toDouble());
    };
    for (const QJsonValue& value : report.value(QStringLiteral("inflections")).toArray()) {
      PreviewMarker marker;
      marker.label = QObject::tr("Inflection");
      marker.point = pointOf(value);
      markers.push_back(marker);
    }
    // Each curve's tightest bend with its radius (mitcad#3636).
    for (const QJsonValue& value : report.value(QStringLiteral("tightest")).toArray()) {
      PreviewMarker marker;
      marker.label = value.toObject().value(QStringLiteral("label")).toString();
      marker.point = pointOf(value.toObject().value(QStringLiteral("at")));
      markers.push_back(marker);
    }
    // Read Radius' callout (mitcad#3636), one at a time.
    const QJsonObject reading = report.value(QStringLiteral("reading")).toObject();
    if (!reading.isEmpty()) {
      PreviewMarker marker;
      marker.label = reading.value(QStringLiteral("label")).toString();
      marker.point = pointOf(reading.value(QStringLiteral("at")));
      markers.push_back(marker);
    }
    return markers;
  };
  // OK keeps it (add_analysis, or edit_analysis of the one edited;
  // CommandSession::keepAnalysis) with its own Density, Scale and Radius
  // Limit; Read Radius' place is not kept.
  def.build = [](const CommandState& state, const CommandContext&) { return combDefinition(state); };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    Selection curves;
    for (const QJsonValue& value : analysis.value(QStringLiteral("curves")).toArray()) {
      SelectionItem item = cmd::itemOf(value, context);
      if (!item.isValid()) {
        continue;
      }
      item.occurrence = value.toObject().value(QStringLiteral("occurrence")).toString();
      curves.append(item);
    }
    state.setItems(QStringLiteral("curves"), curves);
    const CurvatureCombSettings settings = curvatureCombSettingsOf(analysis);
    state.setText(QStringLiteral("teeth"), QString::number(settings.teeth));
    state.setText(QStringLiteral("size"), QString::number(settings.size, 'g', 6));
    const double limit = curvatureCombLimitOf(analysis);
    state.setText(QStringLiteral("limit"),
                  limit > 0.0 ? QStringLiteral("%1 mm").arg(QString::number(limit, 'g', 12)) : QString());
  };
  return def;
}

} // namespace mitcad
