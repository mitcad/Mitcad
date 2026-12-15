// SPDX-License-Identifier: MIT
#include "DraftType.hpp"

#include <algorithm>

#include <QObject>

namespace mitcad::cmd {

const QString kDraftType = QStringLiteral("type");
const QString kFixedPlane = QStringLiteral("fixed_plane");
const QString kPartingLine = QStringLiteral("parting_line");

namespace {

// True when the edge's name holds the face as one of its two faces
// ("E{<a>|<b>}").
bool edgeOfFace(const QString& edge, const QString& face) {
  return edge.contains(QStringLiteral("{") + face + QStringLiteral("|")) ||
         edge.contains(QStringLiteral("|") + face + QStringLiteral("}"));
}

} // namespace

InputDef draftTypeInput() {
  return choiceInput(kDraftType, QObject::tr("Type"),
                     {{kFixedPlane, QStringLiteral("Fixed Plane")}, {kPartingLine, QStringLiteral("Parting Line")}},
                     kFixedPlane)
      .withTooltip(QObject::tr("Fixed Plane tilts faces about a plane; Parting Line drafts them from edges of the body"));
}

bool draftFromPartingLine(const CommandState& state) { return state.choice(kDraftType) == kPartingLine; }

bool draftAboutPlane(const CommandState& state) { return !draftFromPartingLine(state); }

QString draftTypeOf(const QJsonObject& feature) {
  return feature.contains(QStringLiteral("parting_edges")) ? kPartingLine : kFixedPlane;
}

QString partingPullKey(const QJsonObject& feature) {
  const QJsonValue pull = feature.value(QStringLiteral("pull"));
  return pull.isObject() || pull.isString() ? QStringLiteral("pull") : QStringLiteral("plane");
}

QJsonArray partingFaces(const Selection& faces, const Selection& edges, const QString& body) {
  if (faces.isEmpty() || edges.isEmpty() ||
      std::any_of(faces.begin(), faces.end(), [&body](const SelectionItem& face) {
        return face.kind != SelectKind::Face || face.owner != body;
      })) {
    return {};
  }
  const bool bordered = std::all_of(edges.begin(), edges.end(), [&faces](const SelectionItem& edge) {
    return std::any_of(faces.begin(), faces.end(),
                       [&edge](const SelectionItem& face) { return edgeOfFace(edge.name, face.name); });
  });
  if (!bordered) {
    return {};
  }
  QJsonArray names;
  for (const SelectionItem& face : faces) {
    names.append(face.name);
  }
  return names;
}

void writePartingOptions(const CommandState& state, const QString& body, QJsonObject& def) {
  const QJsonArray faces =
      partingFaces(state.items(QStringLiteral("faces")), state.items(QStringLiteral("parting_edges")), body);
  if (!faces.isEmpty()) {
    def.insert(QStringLiteral("faces"), faces);
  }
  if (state.checked(QStringLiteral("flip"))) {
    def.insert(QStringLiteral("flip"), true);
  }
  writeDraftSides(state, def);
  // Both sides of the line drafted (mitcad#4819): no other side to choose.
  if (draftOnOneSide(state) && state.checked(QStringLiteral("other_side"))) {
    def.insert(QStringLiteral("other_side"), true);
  }
  if (!state.checked(QStringLiteral("tangent_chain"))) {
    def.insert(QStringLiteral("tangent_chain"), false);
  }
}

bool draftOnOneSide(const CommandState& state) {
  const QString sides = state.choice(QStringLiteral("draft_type"));
  return sides != QStringLiteral("two") && sides != QStringLiteral("symmetric");
}

void writeDraftSides(const CommandState& state, QJsonObject& def) {
  const QString sides = state.choice(QStringLiteral("draft_type"));
  if (sides == QStringLiteral("symmetric")) {
    def.insert(QStringLiteral("symmetric"), true);
  } else if (sides == QStringLiteral("two")) {
    def.insert(QStringLiteral("angle2"), state.expression(QStringLiteral("angle2")));
  }
}

QString pullDirectionTooltip(const CommandState& state) {
  return draftFromPartingLine(state)
             ? QObject::tr("The direction to draft along: a plane's normal, an edge's direction or a round face's axis")
             : QObject::tr("A plane's normal, an edge's direction or a round face's axis; none: the plane's normal");
}

} // namespace mitcad::cmd
