// SPDX-License-Identifier: MIT
#include "DraftType.hpp"

#include <algorithm>

#include <QObject>
#include <QStringList>

namespace mitcad::cmd {

const QString kDraftType = QStringLiteral("type");
const QString kFixedPlane = QStringLiteral("fixed_plane");
const QString kPartingLine = QStringLiteral("parting_line");
const QString kPartingFaces = QStringLiteral("parting_faces");

namespace {

// True when the edge's name holds the face as one of its two faces
// ("E{<a>|<b>}").
bool edgeOfFace(const QString& edge, const QString& face) {
  return edge.contains(QStringLiteral("{") + face + QStringLiteral("|")) ||
         edge.contains(QStringLiteral("|") + face + QStringLiteral("}"));
}

// The two faces an edge's name "E{<a>|<b>}" gives, split at its '|' outside
// brackets (a face's own name may hold edge names); none when the name does
// not tell them (an imported draft's names, say).
QStringList facesOfEdge(const QString& edge) {
  const qsizetype close = edge.lastIndexOf(QLatin1Char('}'));
  if (!edge.startsWith(QStringLiteral("E{")) || close < 2) {
    return {};
  }
  QStringList faces;
  int depth = 0;
  qsizetype from = 2;
  for (qsizetype i = 2; i < close; ++i) {
    const QChar c = edge.at(i);
    if (c == QLatin1Char('(') || c == QLatin1Char('[') || c == QLatin1Char('{')) {
      ++depth;
    } else if (c == QLatin1Char(')') || c == QLatin1Char(']') || c == QLatin1Char('}')) {
      --depth;
    } else if (c == QLatin1Char('|') && depth == 0) {
      faces << edge.mid(from, i - from);
      from = i + 1;
    }
  }
  faces << edge.mid(from, close - from);
  return faces.size() == 2 && !faces.at(0).isEmpty() && !faces.at(1).isEmpty() ? faces : QStringList();
}

bool picksFace(const Selection& faces, const QString& name) {
  return std::any_of(faces.begin(), faces.end(), [&name](const SelectionItem& face) { return face.name == name; });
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
  const bool oneSide = draftOnOneSide(state);
  // One Side: the faces picked in its own Faces (mitcad#5808), as they are;
  // partingFacesProblem has told what is wrong with them before.
  QJsonArray faces;
  if (oneSide) {
    for (const SelectionItem& face : state.items(kPartingFaces)) {
      faces.append(face.name);
    }
  } else {
    faces = partingFaces(state.items(QStringLiteral("faces")), state.items(QStringLiteral("parting_edges")), body);
  }
  if (!faces.isEmpty()) {
    def.insert(QStringLiteral("faces"), faces);
  }
  if (state.checked(QStringLiteral("flip"))) {
    def.insert(QStringLiteral("flip"), true);
  }
  writeDraftSides(state, def);
  // Both sides of the line drafted (mitcad#4819): no other side to choose.
  // Faces given name the faces themselves (mitcad#5808).
  if (oneSide && faces.isEmpty() && state.checked(QStringLiteral("other_side"))) {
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

InputDef partingFacesInput() {
  return selectionInput(kPartingFaces, QObject::tr("Faces"), SelectKind::Face, 0, 0)
      .withoutMeshes()
      .withTooltip(QObject::tr("Optional: the faces to draft, one beside each edge; none: the side the pull gives"))
      .withVisible(partingFacesShown);
}

bool partingFacesShown(const CommandState& state) { return draftFromPartingLine(state) && draftOnOneSide(state); }

bool otherSideEnabled(const CommandState& state) { return state.items(kPartingFaces).isEmpty(); }

QString partingFacesProblem(const CommandState& state, const QString& body) {
  if (!partingFacesShown(state)) {
    return {};
  }
  const Selection& faces = state.items(kPartingFaces);
  if (faces.isEmpty()) {
    return {};
  }
  if (std::any_of(faces.begin(), faces.end(), [&body](const SelectionItem& face) {
        return face.kind != SelectKind::Face || face.owner != body;
      })) {
    return QObject::tr("Faces: pick faces of the body the parting line is on.");
  }
  const Selection& edges = state.items(QStringLiteral("parting_edges"));
  QStringList beside;
  bool allTell = true;
  for (const SelectionItem& edge : edges) {
    const QStringList sides = facesOfEdge(edge.name);
    if (sides.isEmpty()) {
      allTell = false;
      continue;
    }
    beside << sides;
    const bool first = picksFace(faces, sides.at(0));
    const bool second = picksFace(faces, sides.at(1));
    if (first && second) {
      return QObject::tr("Faces: pick one face beside each edge of the parting line, not both.");
    }
    if (!first && !second) {
      return QObject::tr("Faces: pick a face beside each edge of the parting line.");
    }
  }
  // With Tangent Chain a face may lie beside an edge the line is carried on
  // to, which the model finds.
  if (allTell && !state.checked(QStringLiteral("tangent_chain")) &&
      std::any_of(faces.begin(), faces.end(),
                  [&beside](const SelectionItem& face) { return !beside.contains(face.name); })) {
    return QObject::tr("Faces: a face does not border the parting line.");
  }
  return {};
}

void loadPartingFaces(const QJsonObject& feature, const Selection& faces, CommandState& state) {
  state.setItems(kPartingFaces, draftTypeOf(feature) == kPartingLine ? faces : Selection{});
}

const QString kMovePartingLine = QStringLiteral("move_parting_line");

InputDef movePartingLineInput() {
  return checkInput(kMovePartingLine, QObject::tr("Move Parting Line"), false)
      .withTooltip(QObject::tr("Keep the faces' size at their far ends and lean them out towards the plane"))
      .withVisible(movePartingLineShown);
}

bool movePartingLineShown(const CommandState& state) {
  return draftAboutPlane(state) && state.items(QStringLiteral("fixed_edges")).isEmpty();
}

void writeMovePartingLine(const CommandState& state, QJsonObject& def) {
  if (movePartingLineShown(state) && state.checked(kMovePartingLine)) {
    def.insert(kMovePartingLine, true);
  }
}

void loadMovePartingLine(const QJsonObject& feature, CommandState& state) {
  state.setChecked(kMovePartingLine, feature.value(kMovePartingLine).toBool());
}

} // namespace mitcad::cmd
