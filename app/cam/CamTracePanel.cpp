// SPDX-License-Identifier: MIT
#include "CamTracePanel.hpp"

#include "CamToolFit.hpp"

#include <algorithm>
#include <cmath>
#include <tuple>

#include <QCoreApplication>

namespace mitcad::cam {
namespace {

QString tr(const char* text) { return QCoreApplication::translate("mitcad::cam", text); }

const QString kOff = QStringLiteral("off");
const QString kLinear = QStringLiteral("linear");

QString sideways(const CommandState& state) {
  const QString chosen = state.choice(QStringLiteral("trace_sideways"));
  return chosen.isEmpty() ? kOff : chosen;
}

bool onTheLine(const CommandState& state) { return sideways(state) == kOff; }

bool fades(const CommandState& state) {
  return !state.text(QStringLiteral("trace_fade_in")).trimmed().isEmpty() ||
         !state.text(QStringLiteral("trace_fade_out")).trimmed().isEmpty();
}

} // namespace

void appendTraceRows(QVector<InputDef>& inputs, const TraceAuto& worked, const TraceAuto& source) {
  inputs.append(choiceInput(QStringLiteral("trace_sideways"), tr("Sideways Compensation"),
                            {{QStringLiteral("off"), QStringLiteral("Off (Center)")},
                             {QStringLiteral("left"), QStringLiteral("Left (Climb)")},
                             {QStringLiteral("right"), QStringLiteral("Right (Conventional)")}},
                            kOff)
                    .withTooltip(tr("Where the tool runs: its center on the lines, or beside them, seen the way "
                                    "they are drawn")));
  inputs.append(valueInput(QStringLiteral("trace_line_width"), tr("Line Width"), ValueKind::Length, QString())
                    .withAutoFromModel(worked("trace_line_width"))
                    .withAutoSource(source("trace_line_width"))
                    .withVisible(onTheLine)
                    .withTooltip(tr("How wide a V-bit cuts the line, which sets how deep its tip goes")));
  inputs.append(valueInput(QStringLiteral("trace_axial_offset"), tr("Axial Offset"), ValueKind::Length, QString())
                    .withAutoFromModel(worked("trace_axial_offset"))
                    .withAutoSource(source("trace_axial_offset"))
                    .withTooltip(tr("How far the tip runs from each line's own height: below it when less than 0")));
  inputs.append(checkInput(QStringLiteral("trace_both_ways"), tr("Both Ways"), true)
                    .withVisible(onTheLine)
                    .withTooltip(tr("Cuts an open line back and forth; off: every pass the way it is drawn")));
  inputs.append(valueInput(QStringLiteral("trace_repeat"), tr("Repeat Passes"), ValueKind::Unitless, QString())
                    .withAuto([](const CommandState&, const CommandContext&) { return tr("None"); })
                    .withTooltip(tr("How many times more each line is cut at its full depth")));
  inputs.append(checkInput(QStringLiteral("order_by_depth"), tr("Order by Depth"))
                    .withTooltip(tr("Cuts every line at one depth before the next depth")));
  inputs.append(checkInput(QStringLiteral("trace_preserve_order"), tr("Preserve Order"))
                    .withTooltip(tr("Cuts the lines in the order picked and a text as it reads; off: the nearest "
                                    "line next")));
  inputs.append(choiceInput(QStringLiteral("entry"), tr("Entry"),
                            {{QStringLiteral("plunge"), QStringLiteral("Plunge")},
                             {QStringLiteral("ramp"), QStringLiteral("Ramp")}},
                            QStringLiteral("plunge"))
                    .withTooltip(tr("How the tool goes down into the material: straight, or sloping along the line")));
  inputs.append(valueInput(QStringLiteral("ramp_angle"), tr("Ramp Angle"), ValueKind::Angle, QStringLiteral("3 deg"))
                    .withVisible([](const CommandState& state) {
                      return state.choice(QStringLiteral("entry")) == QStringLiteral("ramp");
                    })
                    .withTooltip(tr("How steeply the tool goes down along the ramp")));
  inputs.append(valueInput(QStringLiteral("tangential_extension"), tr("Pass Extension"), ValueKind::Length, QString())
                    .withAuto([](const CommandState&, const CommandContext&) { return tr("None"); })
                    .withTooltip(tr("How far the tool runs on past each end of an open line")));
  inputs.append(valueInput(QStringLiteral("trace_fade_in"), tr("Fade In"), ValueKind::Length, QString())
                    .withAuto([](const CommandState&, const CommandContext&) { return tr("None"); })
                    .withTooltip(tr("Over which length an open line slopes down from Top at the start it is drawn from")));
  inputs.append(valueInput(QStringLiteral("trace_fade_out"), tr("Fade Out"), ValueKind::Length, QString())
                    .withAuto([](const CommandState&, const CommandContext&) { return tr("None"); })
                    .withTooltip(tr("Over which length an open line slopes up to Top at its end")));
  inputs.append(choiceInput(QStringLiteral("trace_fade_shape"), tr("Fade Shape"),
                            {{QStringLiteral("linear"), QStringLiteral("Linear")},
                             {QStringLiteral("smooth"), QStringLiteral("Smooth")}},
                            kLinear)
                    .withVisible(fades)
                    .withTooltip(tr("Linear: one slope; Smooth: an arc that runs out level at the full depth")));
}

void traceFields(const CommandState& state, const QJsonObject& tool, const TraceLength& length, QJsonObject& kind,
                 QJsonObject& op, QString* why, QString* input) {
  const auto refuse = [why, input](const QString& text, const char* id) {
    if (why->isEmpty()) {
      *why = text;
      *input = QString::fromLatin1(id);
    }
  };
  const QString side = sideways(state);
  if (side != kOff) {
    kind.insert(QStringLiteral("sideways"), side);
    if (!tool.isEmpty() && !toolFits(tool, Cutters::EndMill)) {
      refuse(tr("Beside the lines a trace cuts with a flat or bull nose end mill: choose one as the Tool, or set "
                "Sideways Compensation to Off."),
             "trace_sideways");
    }
  }
  if (onTheLine(state)) {
    const QJsonValue width = length("trace_line_width", tr("Line Width"));
    if (!width.isNull()) {
      kind.insert(QStringLiteral("line_width"), width);
      if (!tool.isEmpty() && !isVBit(tool)) {
        refuse(tr("Line Width is for an engraving cutter or a chamfer mill: another tool cuts as wide as it is. "
                  "Leave it empty and set the Axial Offset or Bottom."),
               "trace_line_width");
      }
      if (!state.text(QStringLiteral("bottom")).trimmed().isEmpty()) {
        refuse(tr("Line Width sets how deep the trace goes: leave Bottom empty, or the Line Width."),
               "trace_line_width");
      }
    }
    if (!state.checked(QStringLiteral("trace_both_ways"))) {
      kind.insert(QStringLiteral("one_way"), true);
    }
  }
  const QJsonValue offset = length("trace_axial_offset", tr("Axial Offset"));
  if (!offset.isNull()) {
    kind.insert(QStringLiteral("axial_offset"), offset);
  }
  for (const auto& [id, key, label] : {std::tuple{"trace_fade_in", "fade_in", tr("Fade In")},
                                       std::tuple{"trace_fade_out", "fade_out", tr("Fade Out")}}) {
    const QJsonValue fade = length(id, label);
    if (fade.isNull()) {
      continue;
    }
    kind.insert(QLatin1String(key), fade);
    if (state.value(QLatin1String(id)) < 0.0) {
      refuse(tr("%1 must be 0 or more.").arg(label), id);
    }
  }
  if (const QString shape = state.choice(QStringLiteral("trace_fade_shape"));
      fades(state) && !shape.isEmpty() && shape != kLinear) {
    kind.insert(QStringLiteral("fade_shape"), shape);
  }
  if (!state.text(QStringLiteral("trace_repeat")).trimmed().isEmpty()) {
    const double times = state.value(QStringLiteral("trace_repeat"));
    if (!std::isfinite(times) || times < 0.0 || times > 20.0) {
      refuse(tr("Repeat Passes is a number from 0 to 20."), "trace_repeat");
    } else if (const int whole = static_cast<int>(std::lround(times)); whole > 0) {
      kind.insert(QStringLiteral("repeat"), whole);
    }
  }
  if (state.checked(QStringLiteral("trace_preserve_order"))) {
    kind.insert(QStringLiteral("preserve_order"), true);
  }
  op.insert(QStringLiteral("order_by_depth"), state.checked(QStringLiteral("order_by_depth")));
}

void loadTrace(CommandState& state, const QJsonObject& kind,
               const std::function<void(const char* id, const QJsonValue& value)>& load) {
  const QString side = kind.value(QStringLiteral("sideways")).toString();
  state.setChoice(QStringLiteral("trace_sideways"), side.isEmpty() ? kOff : side);
  load("trace_line_width", kind.value(QStringLiteral("line_width")));
  load("trace_axial_offset", kind.value(QStringLiteral("axial_offset")));
  load("trace_fade_in", kind.value(QStringLiteral("fade_in")));
  load("trace_fade_out", kind.value(QStringLiteral("fade_out")));
  const QString shape = kind.value(QStringLiteral("fade_shape")).toString();
  state.setChoice(QStringLiteral("trace_fade_shape"), shape.isEmpty() ? kLinear : shape);
  state.setChecked(QStringLiteral("trace_both_ways"), !kind.value(QStringLiteral("one_way")).toBool());
  const int repeat = kind.value(QStringLiteral("repeat")).toInt();
  state.setText(QStringLiteral("trace_repeat"), repeat > 0 ? QString::number(repeat) : QString());
  state.setChecked(QStringLiteral("trace_preserve_order"), kind.value(QStringLiteral("preserve_order")).toBool());
}

} // namespace mitcad::cam
