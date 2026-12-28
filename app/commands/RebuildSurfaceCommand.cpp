// SPDX-License-Identifier: MIT
// Rebuild Surface (mitcad#6976; reference/sweeps-surfaces.md
// "rebuild_surface", app/command-notes/rebuild-surface.md): Surface ›
// Modify, after Fair Surface. Fits B-spline faces again with fewer control
// points within a tolerance, or with a chosen degree and spans, their edges'
// continuity kept. The panel tells the control points before and after and
// the largest deviation of the previewed faces, or why nothing changed.
#include <algorithm>
#include <cmath>

#include <QJsonArray>
#include <QStringList>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {
namespace {

const QString kFaces = QStringLiteral("faces");
const QString kTolerance = QStringLiteral("tolerance");
const QString kMode = QStringLiteral("mode");
const QString kAutomatic = QStringLiteral("automatic");
const QString kChosen = QStringLiteral("chosen");
const QString kDegree = QStringLiteral("degree");
const QString kSpansU = QStringLiteral("spans_u");
const QString kSpansV = QStringLiteral("spans_v");
const QString kContinuity = QStringLiteral("continuity");
const QString kTangent = QStringLiteral("g1");
// What the last preview did to each face (the report's `rebuilt_faces`).
const QString kRebuilt = QStringLiteral("rebuilt");

const Choices kModes = {{kAutomatic, QStringLiteral("Automatic")}, {kChosen, QStringLiteral("Degree and Spans")}};
// The labels the other surface commands have (SurfaceCommands.cpp).
const Choices kContinuities = {{QStringLiteral("g0"), QStringLiteral("G0 (through the edges)")},
                               {kTangent, QStringLiteral("G1 (tangent)")},
                               {QStringLiteral("g2"), QStringLiteral("G2 (curvature)")}};
[[maybe_unused]] constexpr const char* kLabels[] = {QT_TRANSLATE_NOOP("Choice", "Automatic"),
                                                    QT_TRANSLATE_NOOP("Choice", "Degree and Spans")};

bool chosenNet(const CommandState& state) { return state.choice(kMode) == kChosen; }

// A whole number of the input within its limits.
bool wholeWithin(double value, double least, double most) {
  return value >= least && value <= most && value == std::floor(value);
}

// The faces of the body a definition names.
Selection facesNamed(const QString& body, const QJsonValue& names, const CommandContext& context) {
  Selection items;
  for (const QJsonValue& name : names.toArray()) {
    const SelectionItem item =
        itemOf(QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("face"), name}}, context);
    if (item.isValid()) {
      items.append(item);
    }
  }
  return items;
}

// The result line of a preview: the control points before and after, the
// largest deviation beside the tolerance, and why faces stayed as they are.
QString readout(const CommandState& state, const CommandContext& context) {
  const QJsonArray faces = state.object(kRebuilt).value(kFaces).toArray();
  if (faces.isEmpty()) {
    return QString();
  }
  const auto count = [](const QJsonObject& face, const char* when, int way) {
    return face.value(QLatin1String(when)).toArray().at(way).toInt();
  };
  int rebuilt = 0;
  int fewest = 0;
  int none = 0;
  int others = 0;
  int before = 0;
  int after = 0;
  double deviation = 0.0;
  QJsonObject shown; // the one face with control points, when it is one
  for (const QJsonValue& value : faces) {
    const QJsonObject face = value.toObject();
    const QString outcome = face.value(QStringLiteral("outcome")).toString();
    if (outcome == QStringLiteral("other_surface")) {
      ++others;
      continue;
    }
    rebuilt += outcome == QStringLiteral("rebuilt") ? 1 : 0;
    fewest += outcome == QStringLiteral("fewest") ? 1 : 0;
    none += outcome == QStringLiteral("none_within") ? 1 : 0;
    before += count(face, "before", 0) * count(face, "before", 1);
    after += count(face, "after", 0) * count(face, "after", 1);
    deviation = std::max(deviation, face.value(QStringLiteral("deviation")).toDouble());
    shown = face;
  }
  const int splines = rebuilt + fewest + none;
  if (splines == 0) {
    return QObject::tr("Nothing to rebuild: %n face(s) picked, none of them a B-spline face with control points.",
                       nullptr, others);
  }
  QStringList lines;
  if (splines == 1) {
    lines << QObject::tr("Control points: %1 × %2 before, %3 × %4 after")
                 .arg(count(shown, "before", 0))
                 .arg(count(shown, "before", 1))
                 .arg(count(shown, "after", 0))
                 .arg(count(shown, "after", 1));
  } else {
    lines << QObject::tr("Control points of %n face(s): %1 before, %2 after", nullptr, splines).arg(before).arg(after);
  }
  if (rebuilt > 0) {
    lines << QObject::tr("Deviation %1 of tolerance %2")
                 .arg(lengthText(deviation, context), lengthText(state.value(kTolerance), context));
  }
  if (fewest > 0) {
    lines << QObject::tr("Nothing to reduce on %n face(s): no face has fewer control points.", nullptr, fewest);
  }
  if (none > 0) {
    lines << QObject::tr("Kept as before: %n face(s) that fewer control points do not fit within the tolerance.",
                         nullptr, none);
  }
  if (others > 0) {
    lines << QObject::tr("Kept as before: %n face(s) that are not B-spline faces.", nullptr, others);
  }
  return lines.join(QLatin1Char('\n'));
}

} // namespace

CommandDef rebuildSurfaceCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("surface.rebuild");
  def.name = QObject::tr("Rebuild Surface");
  def.icon = QStringLiteral("rebuild-surface");
  def.tooltip = QObject::tr("Fits B-spline faces again with fewer control points within a tolerance");
  def.keywords = {QStringLiteral("surface"),  QStringLiteral("sheet"),         QStringLiteral("rebuild"),
                  QStringLiteral("refit"),    QStringLiteral("simplify"),      QStringLiteral("reduce"),
                  QStringLiteral("b-spline"), QStringLiteral("control points")};
  def.featureType = QStringLiteral("rebuild_surface");
  def.surfaceBodiesOnly = true; // the view's context menu (mitcad#494)
  def.inputs = {
      selectionInput(kFaces, QObject::tr("Faces/Body"), SelectKind::Face | SelectKind::Body, 1, 0)
          .withTooltip(QObject::tr("Faces of one surface body, or a body for all of its faces"))
          .withoutMeshes(),
      valueInput(kTolerance, QObject::tr("Tolerance"), ValueKind::Length, QStringLiteral("0.02 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The farthest a rebuilt face may lie from the original")),
      choiceInput(kMode, QObject::tr("Mode"), kModes, kAutomatic)
          .withTooltip(QObject::tr("Automatic: the fewest control points within the tolerance; Degree and Spans: as chosen")),
      valueInput(kDegree, QObject::tr("Degree"), ValueKind::Unitless, QStringLiteral("3"))
          .withTooltip(QObject::tr("The degree in both directions, from 2 to 7"))
          .withVisible(chosenNet),
      valueInput(kSpansU, QObject::tr("Spans U"), ValueKind::Unitless, QStringLiteral("4"))
          .withTooltip(QObject::tr("The number of spans in the face's U direction, from 1 to 200"))
          .withVisible(chosenNet),
      valueInput(kSpansV, QObject::tr("Spans V"), ValueKind::Unitless, QStringLiteral("4"))
          .withTooltip(QObject::tr("The number of spans in the face's V direction, from 1 to 200"))
          .withVisible(chosenNet),
      choiceInput(kContinuity, QObject::tr("Edge Continuity"), kContinuities, kTangent)
          .withTooltip(QObject::tr("What the face keeps at its edges, so that it meets the faces beside it as before")),
  };
  def.enabled = [&context] { return hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& items = state.items(kFaces);
    const QString body = oneBody(items, result, kFaces);
    if (body.isEmpty()) {
      return result.error.isEmpty() ? Built::failure(QObject::tr("Select faces or a body."), kFaces) : result;
    }
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("rebuild_surface")},
                           {QStringLiteral("body"), body},
                           {kTolerance, state.expression(kTolerance)}};
    const QJsonArray faces = names(items, SelectKind::Face);
    if (!faces.isEmpty()) {
      definition.insert(kFaces, faces);
    }
    if (chosenNet(state)) {
      const double degree = state.value(kDegree);
      if (!wholeWithin(degree, 2.0, 7.0)) {
        return Built::failure(QObject::tr("The degree is a whole number from 2 to 7."), kDegree);
      }
      definition.insert(kDegree, static_cast<int>(degree));
      for (const QString& input : {kSpansU, kSpansV}) {
        const double spans = state.value(input);
        if (!wholeWithin(spans, 1.0, 200.0)) {
          return Built::failure(QObject::tr("The spans are a whole number from 1 to 200."), input);
        }
        definition.insert(input, static_cast<int>(spans));
      }
    }
    if (state.choice(kContinuity) != kTangent) {
      definition.insert(kContinuity, state.choice(kContinuity));
    }
    return Built::of(definition);
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QString body = str(feature, "body");
    state.setItems(kFaces, feature.contains(kFaces) ? facesNamed(body, feature.value(kFaces), model)
                                                    : bodiesOf(QJsonArray{body}));
    loadValue(state, kTolerance, feature.value(kTolerance), feature, model);
    const bool chosen = feature.contains(kDegree);
    state.setChoice(kMode, chosen ? kChosen : kAutomatic);
    if (chosen) {
      for (const QString& input : {kDegree, kSpansU, kSpansV}) {
        state.setText(input, number(feature.value(input).toDouble()));
      }
    }
    state.setChoice(kContinuity, feature.value(kContinuity).toString(kTangent));
  };

  // What the preview did, for the result line: the inputs' state holds it,
  // so a changed one asks for the preview again, which is computed already.
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    const QJsonArray faces = report.value(QStringLiteral("rebuilt_faces")).toArray();
    const QJsonObject rebuilt = faces.isEmpty() ? QJsonObject() : QJsonObject{{kFaces, faces}};
    if (rebuilt == state.object(kRebuilt)) {
      return false;
    }
    state.setObject(kRebuilt, rebuilt);
    return true;
  };
  def.note = readout;

  def.describe = [](const CommandState& state, const CommandContext&) {
    const qsizetype faces = names(state.items(kFaces), SelectKind::Face).size();
    return faces > 0 ? QStringLiteral("Added rebuild surface of %1 faces").arg(faces)
                     : QStringLiteral("Added rebuild surface of a body");
  };
  return def;
}

} // namespace mitcad::cmd
