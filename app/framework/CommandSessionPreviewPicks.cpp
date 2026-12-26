// SPDX-License-Identifier: MIT
// CommandSession: what a pick on a feature's preview names (mitcad#1458).
// While a feature command's panel is open the view draws its preview, so a
// click names a face, edge or vertex of the feature's result; the feature's
// definition names those of the bodies before it. An item the preview
// changed (a rib's foot edge that two side fillets split) is taken as the
// item it comes from (geometry/item_origin.hpp); one the preview made (a
// fillet's rounding) is not, and the status line says why and that Ctrl
// (Cmd on macOS) held shows the part's own items (mitcad#1421).
// A sketch command's preview is applied to the sketch, so the view shows
// the curves, points and dimensions it made beside the sketch's own
// (mitcad#6690). The next preview takes them back: no input takes them,
// and the status line says why. The rest of the session is in
// CommandSession.cpp.
#include <memory>
#include <optional>
#include <string>
#include <utility>

#include <QString>

#include "CommandSession.hpp"
#include "OpeningEdges.hpp"
#include "mitcad/geometry/item_origin.hpp"

namespace mitcad {
namespace {

// The key held to hide the preview, as the platform names it (Qt's Ctrl is
// the Command key on macOS).
QString holdKey() {
#ifdef Q_OS_MACOS
  return QStringLiteral("Cmd");
#else
  return QStringLiteral("Ctrl");
#endif
}

// The item_origin kind letter of a face, edge or vertex; 0 for another.
char originKind(SelectKind kind) {
  switch (kind) {
  case SelectKind::Face:
    return 'F';
  case SelectKind::Edge:
    return 'E';
  case SelectKind::Vertex:
    return 'V';
  default:
    return 0;
  }
}

} // namespace

std::shared_ptr<geometry::Shape> CommandSession::previewedShape(const SelectionItem& item) const {
  if (!m_drawnPreview || m_previewHidden) {
    return nullptr;
  }
  const Preview& preview = m_drawnPreview->preview;
  for (const BodyDisplay& body : preview.bodies) {
    if (body.shape && QString::fromStdString(body.uid) == item.owner &&
        QString::fromStdString(body.occurrence) == item.occurrence &&
        preview.previewed.contains(previewBodyKey(body.uid, body.occurrence))) {
      return body.shape;
    }
  }
  return nullptr;
}

geometry::ItemOrigin CommandSession::previewOrigin(const SelectionItem& item, char kind,
                                                  const std::shared_ptr<geometry::Shape>& before,
                                                  const std::shared_ptr<geometry::Shape>& after) const {
  PreviewOrigins& body = m_previewOrigins[std::make_pair(item.owner, item.occurrence)];
  if (body.before.lock() != before || body.after.lock() != after) {
    body.before = before;
    body.after = after;
    body.items.clear();
  }
  const std::string name = item.name.toStdString();
  const auto key = std::make_pair(kind, name);
  const auto known = body.items.find(key);
  if (known != body.items.end()) {
    return known->second;
  }
  const geometry::ItemOrigin origin = geometry::item_origin(*before, after.get(), kind, name);
  body.items.emplace(key, origin);
  return origin;
}

void CommandSession::noteSketchBeforePreview() {
  m_previewSketch = m_host.editedSketch();
  m_previewSketchHad = m_previewSketch.isEmpty() ? QSet<QString>() : m_host.editedSketchItems();
}

bool CommandSession::previewMade(const QString& sketch, const QString& id) const {
  return m_appliedDepth >= 0 && !m_previewSketch.isEmpty() && sketch == m_previewSketch &&
         !m_previewSketchHad.contains(id);
}

bool CommandSession::ofSketchPreview(const SelectionItem& item) const {
  switch (item.kind) {
  case SelectKind::SketchCurve:
  case SelectKind::SketchPoint:
  case SelectKind::SketchDimension:
    // A pick that is no item of the sketch (an axis, the origin, a place
    // snapped to) is never the preview's: the sketch does not have its id.
    return previewMade(item.owner, item.name) && m_host.editedSketchHas(item.name);
  default:
    return false;
  }
}

std::optional<SelectionItem> CommandSession::referable(const SelectionItem& item) const {
  const char kind = originKind(item.kind);
  if (kind == 0) {
    if (ofSketchPreview(item)) {
      return std::nullopt;
    }
    if (item.kind == SelectKind::Body) {
      return m_host.bodyShape(item.owner) != nullptr ? std::optional<SelectionItem>(item) : std::nullopt;
    }
    return item;
  }
  // A drafted line of a model space view (mitcad#6831) is of no body: no
  // preview changes it, and the model finds it in the drafting by its name.
  if (isDraftedCurve(item)) {
    return item;
  }
  const std::shared_ptr<geometry::Shape> before = m_host.bodyShape(item.owner);
  if (!before) {
    return std::nullopt;
  }
  // An opening picked by a free edge (mitcad#1927) is the body's own, named
  // by its faces: the body has it where the loop is there.
  if (isOpeningEdge(item)) {
    return openingEdges(*before, openingOf(item)).empty() ? std::nullopt : std::optional<SelectionItem>(item);
  }
  // The preview's shape only for a body it changes: elsewhere the name is
  // the body's own, and whether the body has it is enough, with no
  // geometry to look at (mitcad#1464: item_origin measured the 63 pieces
  // of a modelled thread's face for every item the pick filter was
  // offered, and the view stopped answering). Edges and vertices too are
  // only counted, through the faces their names name (mitcad#5736: each of
  // a large body's thousands of vertices was looked for through every
  // vertex, and each edge measured for its order, while the UI tests'
  // pick places asked about every item of a large assembly).
  const std::shared_ptr<geometry::Shape> after = previewedShape(item);
  if (!after) {
    const std::string name = item.name.toStdString();
    const bool has = kind == 'F'   ? !before->matching_faces(name).empty()
                     : kind == 'E' ? before->resolves_edge(name)
                                   : before->resolves_vertex(name);
    return has ? std::optional<SelectionItem>(item) : std::nullopt;
  }
  const geometry::ItemOrigin origin = previewOrigin(item, kind, before, after);
  if (origin.kind != geometry::ItemOrigin::Kind::Same && origin.kind != geometry::ItemOrigin::Kind::Modified) {
    return std::nullopt;
  }
  SelectionItem named = item;
  named.name = QString::fromStdString(origin.name);
  return named;
}

QString CommandSession::sketchPreviewRefusal(SelectKind kind) const {
  return tr("%1: this %2 is part of the preview. It can be picked once OK has made it.")
      .arg(m_def.name, SelectionItem::kindText(kind));
}

void CommandSession::refuseSketchPreviewItem(const SelectionItem& item) {
  const QString why = sketchPreviewRefusal(item.kind);
  // For UI tests: "Offset: dimension k9 of F1 not taken: Offset: this ...".
  qDebug().noquote() << QStringLiteral("%1: %2 not taken: %3").arg(m_def.name, item.logDescription(), why);
  m_host.showHint(why);
}

QString CommandSession::previewRefusal(const SelectionItem& item) const {
  if (ofSketchPreview(item)) {
    return sketchPreviewRefusal(item.kind);
  }
  const char kind = originKind(item.kind);
  if (kind == 0 || !m_drawnPreview || m_previewHidden || referable(item)) {
    return QString();
  }
  const QString one = SelectionItem::kindText(item.kind);
  const QString own = SelectionItem::kindText(item.kind, 2);
  bool made = true;
  if (const std::shared_ptr<geometry::Shape> before = m_host.bodyShape(item.owner)) {
    const std::shared_ptr<geometry::Shape> after = previewedShape(item);
    const geometry::ItemOrigin origin = after ? previewOrigin(item, kind, before, after)
                                              : geometry::item_origin(*before, nullptr, kind, item.name.toStdString());
    made = origin.kind == geometry::ItemOrigin::Kind::Made;
  }
  if (made) {
    return tr("%1: this %2 is part of the preview, made by the %1 itself. Hold %3 to hide the preview and "
              "pick the part's own %4.")
        .arg(m_def.name, one, holdKey(), own);
  }
  return tr("%1: the preview changed this %2, and which %2 of the part it comes from cannot be told. Hold %3 "
            "to hide the preview and pick the part's own %4.")
      .arg(m_def.name, one, holdKey(), own);
}

} // namespace mitcad
