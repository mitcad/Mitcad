// SPDX-License-Identifier: MIT
#include "SurroundingReveals.hpp"

#include <algorithm>

#include <QJsonArray>
#include <QJsonValue>

namespace mitcad {

QVector<NearBody> nearBodiesOf(const QJsonObject& answer) {
  QVector<NearBody> found;
  for (const QJsonValue& value : answer.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject body = value.toObject();
    NearBody listed;
    listed.placed.body = body.value(QStringLiteral("body")).toString();
    listed.placed.occurrence = body.value(QStringLiteral("occurrence")).toString();
    listed.visible = body.value(QStringLiteral("visible")).toBool(true);
    listed.distance = body.value(QStringLiteral("distance")).toDouble();
    if (!listed.placed.body.isEmpty()) {
      found.append(listed);
    }
  }
  return found;
}

bool SurroundingReveals::isActive(const PlacedBody& anchor) const {
  return std::any_of(m_reveals.begin(), m_reveals.end(),
                     [&anchor](const Reveal& reveal) { return reveal.anchor == anchor; });
}

QVector<PlacedBody> SurroundingReveals::shownBy(const PlacedBody& anchor) const {
  for (const Reveal& reveal : m_reveals) {
    if (reveal.anchor == anchor) {
      return reveal.shown;
    }
  }
  return {};
}

bool SurroundingReveals::isShown(const QString& body, const QString& occurrence) const {
  const PlacedBody placed{body, occurrence};
  return std::any_of(m_reveals.begin(), m_reveals.end(),
                     [&placed](const Reveal& reveal) { return reveal.shown.contains(placed); });
}

bool SurroundingReveals::turnOn(const PlacedBody& anchor, const QVector<PlacedBody>& hidden) {
  Reveal reveal{anchor, {}};
  for (const PlacedBody& placed : hidden) {
    if (placed != anchor && !reveal.shown.contains(placed)) {
      reveal.shown.append(placed);
    }
  }
  if (reveal.shown.isEmpty()) {
    return false;
  }
  // On again with what is near it now (the toggle was on: as turned on
  // anew).
  turnOff(anchor);
  m_reveals.append(reveal);
  return true;
}

QVector<PlacedBody> SurroundingReveals::turnOff(const PlacedBody& anchor) {
  const auto found = std::find_if(m_reveals.begin(), m_reveals.end(),
                                  [&anchor](const Reveal& reveal) { return reveal.anchor == anchor; });
  if (found == m_reveals.end()) {
    return {};
  }
  const QVector<PlacedBody> shown = found->shown;
  m_reveals.erase(found);
  QVector<PlacedBody> hiddenAgain;
  for (const PlacedBody& placed : shown) {
    if (!isShown(placed.body, placed.occurrence)) {
      hiddenAgain.append(placed);
    }
  }
  return hiddenAgain;
}

} // namespace mitcad
