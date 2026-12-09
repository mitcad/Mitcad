// SPDX-License-Identifier: MIT
#include "BlendSides.hpp"

#include <QObject>

namespace mitcad::cmd {

QStringList blendBodiesOf(const Selection& items) {
  QStringList owners;
  for (const SelectionItem& item : items) {
    if (!owners.contains(item.owner)) {
      owners.append(item.owner);
    }
  }
  return owners;
}

bool blendSideOfOneBody(const CommandState& state, const QString& prefix, Built& result) {
  const bool first = prefix == QStringLiteral("from");
  const QString edges = prefix + QStringLiteral("_edges");
  const QString faces = prefix + QStringLiteral("_open_faces");
  if (blendBodiesOf(state.items(edges)).size() > 1) {
    result = Built::failure(first ? QObject::tr("First Edges has edges of more than one body: keep one body's "
                                                "edges there and pick the other body's in Second Edges.")
                                  : QObject::tr("Second Edges has edges of more than one body: keep one body's "
                                                "edges there and pick the other body's in First Edges."),
                            edges);
    return false;
  }
  if (blendBodiesOf(state.items(faces)).size() > 1) {
    result = Built::failure(first ? QObject::tr("First Open Edges Of has faces of more than one body: keep one "
                                                "body's faces there and pick the other body's in Second Open "
                                                "Edges Of.")
                                  : QObject::tr("Second Open Edges Of has faces of more than one body: keep one "
                                                "body's faces there and pick the other body's in First Open "
                                                "Edges Of."),
                            faces);
    return false;
  }
  Selection all = state.items(edges);
  all += state.items(faces);
  if (blendBodiesOf(all).size() > 1) {
    result = Built::failure(first ? QObject::tr("First Open Edges Of is of another body than First Edges: each "
                                                "side of the blend takes one body.")
                                  : QObject::tr("Second Open Edges Of is of another body than Second Edges: each "
                                                "side of the blend takes one body."),
                            faces);
    return false;
  }
  return true;
}

void splitBlendPreselection(CommandState& state) {
  const QString first = QStringLiteral("from_edges");
  const QString second = QStringLiteral("to_edges");
  const Selection picked = state.items(first);
  const QStringList owners = blendBodiesOf(picked);
  if (owners.size() != 2 || !state.items(second).isEmpty()) {
    return;
  }
  Selection kept;
  Selection moved;
  for (const SelectionItem& item : picked) {
    (item.owner == owners.first() ? kept : moved).append(item);
  }
  state.setItems(first, kept);
  state.setItems(second, moved);
}

} // namespace mitcad::cmd
