// SPDX-License-Identifier: MIT
#include "CamTexturePanel.hpp"

#include <cmath>

#include <QCoreApplication>

namespace mitcad::cam {
namespace {

QString tr(const char* text) { return QCoreApplication::translate("mitcad::cam", text); }

// The choices' names, translated where the panel shows them.
[[maybe_unused]] const char* const kTextureChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Rows"),
    QT_TRANSLATE_NOOP("Choice", "Picked Curves"),
};

// The value rows: their field in the model's `texture` kind, and whether only
// rows have them.
struct ValueRow {
  const char* id;
  const char* key;
  const char* label;
  const char* tooltip;
  ValueKind kind;
  bool rowsOnly;
};

constexpr ValueRow kValueRows[] = {
    {"texture_boundary_offset", "boundary_offset", QT_TRANSLATE_NOOP("mitcad::cam", "Boundary Offset"),
     QT_TRANSLATE_NOOP("mitcad::cam", "How far inside the areas' edges the cut stays; empty: up to them"),
     ValueKind::Length, true},
    {"texture_min_depth", "min_depth", QT_TRANSLATE_NOOP("mitcad::cam", "Min Cut Depth"),
     QT_TRANSLATE_NOOP("mitcad::cam", "The least a stroke goes down in its middle"), ValueKind::Length, false},
    {"texture_max_depth", "max_depth", QT_TRANSLATE_NOOP("mitcad::cam", "Max Cut Depth"),
     QT_TRANSLATE_NOOP("mitcad::cam", "The most a stroke goes down in its middle, in one pass: at most the Step Down"),
     ValueKind::Length, false},
    {"texture_min_length", "min_length", QT_TRANSLATE_NOOP("mitcad::cam", "Min Cut Length"),
     QT_TRANSLATE_NOOP("mitcad::cam", "The shortest way down and out again; at least twice the Max Cut Depth"),
     ValueKind::Length, false},
    {"texture_max_length", "max_length", QT_TRANSLATE_NOOP("mitcad::cam", "Max Cut Length"),
     QT_TRANSLATE_NOOP("mitcad::cam", "The longest way down and out again"), ValueKind::Length, false},
    {"texture_max_overlap", "max_overlap", QT_TRANSLATE_NOOP("mitcad::cam", "Max Overlap (%)"),
     QT_TRANSLATE_NOOP("mitcad::cam",
                       "How much of the shorter one a stroke runs over the stroke before it in its row, at most"),
     ValueKind::Unitless, true},
    {"texture_variation", "variation", QT_TRANSLATE_NOOP("mitcad::cam", "Variation (%)"),
     QT_TRANSLATE_NOOP("mitcad::cam", "How much less than the Max Overlap the overlaps may be; 0: all alike"),
     ValueKind::Unitless, true},
};

} // namespace

bool texturesRows(const CommandState& state) {
  return state.choice(QStringLiteral("texture_strokes")) != QStringLiteral("curves");
}

bool texturesSurface(const CommandState& state) { return state.checked(QStringLiteral("texture_follow_surface")); }

void appendTextureRows(QVector<InputDef>& inputs, const TextureAuto& worked, const TextureSource& source) {
  inputs.append(choiceInput(QStringLiteral("texture_strokes"), tr("Strokes"),
                            {{QStringLiteral("rows"), QStringLiteral("Rows")},
                             {QStringLiteral("curves"), QStringLiteral("Picked Curves")}},
                            QStringLiteral("rows"))
                    .withTooltip(tr("Rows of short strokes, or one stroke along each picked curve, down at its start "
                                    "and out at its end")));
  inputs.append(checkInput(QStringLiteral("texture_follow_surface"), tr("Follow Surface"))
                    .withTooltip(tr("Measures the depths from the bodies' surfaces, curved ones too; off: from Top")));
  for (const ValueRow& row : kValueRows) {
    InputDef input = valueInput(QString::fromLatin1(row.id), tr(row.label), row.kind, QString())
                         .withAutoFromModel(worked(row.id, row.kind))
                         .withAutoSource(source(row.id))
                         .withTooltip(tr(row.tooltip));
    if (row.rowsOnly) {
      input.withVisible(texturesRows);
    }
    inputs.append(input);
  }
  inputs.append(valueInput(QStringLiteral("texture_angle"), tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
                    .withVisible(texturesRows)
                    .withTooltip(tr("The rows' direction from the work's X axis")));
  inputs.append(valueInput(QStringLiteral("texture_seed"), tr("Seed"), ValueKind::Unitless, QStringLiteral("1"))
                    .withTooltip(tr("A whole number the pattern is made from: the same one gives the same strokes, "
                                    "another one others")));
  inputs.append(checkInput(QStringLiteral("texture_skip_air"), tr("Skip Strokes in Air"))
                    .withTooltip(tr("Leaves out strokes where earlier operations left no material; the others stay "
                                    "where they are")));
}

void textureFields(const CommandState& state, const TextureValue& value, QJsonObject& kind, QString* why,
                   QString* input) {
  const bool rows = texturesRows(state);
  if (!rows) {
    kind.insert(QStringLiteral("picked_curves"), true);
  }
  if (texturesSurface(state)) {
    kind.insert(QStringLiteral("follow_surface"), true);
  }
  if (state.checked(QStringLiteral("texture_skip_air"))) {
    kind.insert(QStringLiteral("skip_air"), true);
  }
  const auto put = [&value, &kind](const char* id, const char* key, ValueKind valueKind, const QString& label) {
    const QJsonValue v = value(id, valueKind, label);
    if (!v.isNull()) {
      kind.insert(QLatin1String(key), v);
    }
  };
  for (const ValueRow& row : kValueRows) {
    if (rows || !row.rowsOnly) {
      put(row.id, row.key, row.kind, tr(row.label));
    }
  }
  if (rows) {
    put("texture_angle", "angle", ValueKind::Angle, tr("Angle"));
  }
  if (!state.text(QStringLiteral("texture_seed")).trimmed().isEmpty()) {
    const double seed = state.value(QStringLiteral("texture_seed"));
    constexpr double most = 4294967295.0;
    if (std::isfinite(seed) && seed >= 0.0 && seed <= most && std::floor(seed) == seed) {
      kind.insert(QStringLiteral("seed"), static_cast<qint64>(seed));
    } else if (why->isEmpty()) {
      *why = tr("The Seed is a whole number from 0 to 4294967295.");
      *input = QStringLiteral("texture_seed");
    }
  }
}

void loadTexture(CommandState& state, const QJsonObject& kind,
                 const std::function<void(const char* id, const QJsonValue& value, ValueKind kind)>& load) {
  const auto ticked = [&kind](const char* key) { return kind.value(QLatin1String(key)).toBool(); };
  state.setChoice(QStringLiteral("texture_strokes"),
                  ticked("picked_curves") ? QStringLiteral("curves") : QStringLiteral("rows"));
  state.setChecked(QStringLiteral("texture_follow_surface"), ticked("follow_surface"));
  state.setChecked(QStringLiteral("texture_skip_air"), ticked("skip_air"));
  for (const ValueRow& row : kValueRows) {
    load(row.id, kind.value(QLatin1String(row.key)), row.kind);
  }
  const QJsonValue angle = kind.value(QStringLiteral("angle"));
  load("texture_angle", angle.isUndefined() || angle.isNull() ? QJsonValue(QStringLiteral("0 deg")) : angle,
       ValueKind::Angle);
  load("texture_seed", kind.value(QStringLiteral("seed")), ValueKind::Unitless);
}

} // namespace mitcad::cam
