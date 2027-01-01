// SPDX-License-Identifier: MIT
// The Simulate workspace's labels in the 3D view: see ViewLabels.hpp.
#include "ViewLabels.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QFont>
#include <QFontMetrics>
#include <QImage>
#include <QPainter>
#include <QPalette>
#include <QPoint>
#include <QPointF>
#include <QStringList>
#include <QtLogging>

#include <Graphic3d_DisplayPriority.hxx>
#include <Graphic3d_TransformPers.hxx>
#include <Graphic3d_ZLayerId.hxx>

#include "../OcctViewer.hpp"
#include "../simulate/FlowScene.hpp"

namespace mitcad {
namespace {

constexpr qreal kPaddingX = 5.0; // from the card's border to its text
constexpr qreal kPaddingY = 2.0;
constexpr qreal kMarkRadius = 5.0; // with its edge within kLabelGap

} // namespace

ViewLabels::ViewLabels(OcctViewer* viewer, occ::handle<AIS_InteractiveContext> context, std::function<void()> changed)
    : QObject(viewer), m_viewer(viewer), m_context(std::move(context)), m_changed(std::move(changed)) {
  // The labels go with their points as the camera moves (their transform
  // persistence); their sides are looked at again where it rests.
  connect(viewer, &OcctViewer::viewChanged, this, [this] {
    if (!m_viewer->isNavigating()) {
      follow();
    }
  });
  connect(viewer, &OcctViewer::navigationFinished, this, [this] { follow(); });
  connect(viewer, &OcctViewer::coveredChanged, this, [this] { follow(); });
}

void ViewLabels::setLabels(Group group, std::vector<ViewLabel> labels) {
  std::vector<Entry>& entries = m_entries[static_cast<std::size_t>(group)];
  labels.erase(std::remove_if(labels.begin(), labels.end(), [](const ViewLabel& label) { return label.text.isEmpty(); }),
               labels.end());
  // A shape that moves gives the same labels elsewhere for each picture: their
  // cards are kept.
  for (std::size_t i = labels.size(); i < entries.size(); ++i) {
    if (!entries[i].card.IsNull()) {
      m_context->Remove(entries[i].card, false);
    }
    if (!entries[i].mark.IsNull()) {
      m_context->Remove(entries[i].mark, false);
    }
  }
  entries.resize(labels.size());
  for (std::size_t i = 0; i < labels.size(); ++i) {
    entries[i].label = std::move(labels[i]);
    entries[i].placed = false;
  }
  lay();
}

void ViewLabels::setShown(Group group, bool shown) {
  const std::size_t index = static_cast<std::size_t>(group);
  if (m_shown[index] == shown) {
    return;
  }
  m_shown[index] = shown;
  lay();
}

void ViewLabels::setLegend(const QRectF& legend) {
  if (legend != m_legend) {
    m_legend = legend;
    lay();
  }
}

std::vector<ViewLabel> ViewLabels::shownBesideResults() const {
  std::vector<ViewLabel> labels;
  for (std::size_t group = 0; group < kGroups; ++group) {
    if (!m_shown[group] || group == static_cast<std::size_t>(Group::Results) ||
        group == static_cast<std::size_t>(Group::Reading)) {
      continue;
    }
    for (const Entry& entry : m_entries[group]) {
      labels.push_back(entry.label);
    }
  }
  return labels;
}

void ViewLabels::takeOut() {
  for (std::vector<Entry>& entries : m_entries) {
    for (Entry& entry : entries) {
      for (const occ::handle<ViewCard>& card : {entry.card, entry.mark}) {
        if (!card.IsNull() && m_context->IsDisplayed(card)) {
          m_context->Erase(card, false);
        }
      }
    }
  }
}

// lay() shows every card that should be shown and is not.
void ViewLabels::putBack() { lay(); }

void ViewLabels::follow() {
  if (lay()) {
    m_changed();
  }
}

void ViewLabels::paint(Entry& entry) {
  const QFont font = m_viewer->font();
  const QFontMetrics metrics(font);
  const QStringList lines = entry.label.text.split(QLatin1Char('\n'));
  int widest = 0;
  for (const QString& line : lines) {
    widest = std::max(widest, metrics.horizontalAdvance(line));
  }
  const auto rows = static_cast<int>(lines.size());
  entry.size = QSizeF(std::ceil(widest + 2.0 * kPaddingX) + 2.0,
                      std::ceil(metrics.height() + (rows - 1) * metrics.lineSpacing() + 2.0 * kPaddingY) + 2.0);
  QImage image = viewCardImage(entry.size, m_ratio);
  QPainter painter(&image);
  painter.setRenderHint(QPainter::Antialiasing);
  // A pixel around the card for its border.
  const QRectF card = QRectF(QPointF(0.0, 0.0), entry.size).adjusted(1.0, 1.0, -1.0, -1.0);
  drawViewCard(painter, card, m_viewer->palette());
  painter.setFont(font);
  painter.setPen(m_viewer->palette().color(QPalette::WindowText));
  // Lines under each other begin at one place.
  painter.drawText(rows > 1 ? card.adjusted(kPaddingX, 0.0, 0.0, 0.0) : card,
                   rows > 1 ? Qt::AlignLeft | Qt::AlignVCenter : Qt::AlignCenter, entry.label.text);
  painter.end();
  if (entry.card.IsNull()) {
    entry.card = new ViewCard();
  }
  entry.card->setImage(image, QPoint(0, 0)); // its origin: lay()
  entry.painted = entry.label.text;
  entry.placed = false;
}

void ViewLabels::paintMark(Entry& entry) {
  entry.paintedMark = entry.label.mark;
  entry.paintedColor = entry.label.markColor;
  entry.placed = false;
  if (entry.label.mark == ViewMark::None) {
    if (!entry.mark.IsNull()) {
      m_context->Remove(entry.mark, false);
      entry.mark.Nullify();
    }
    return;
  }
  const QImage image = viewMarkImage(entry.label.mark, entry.label.markColor,
                                     m_viewer->palette().color(QPalette::Window), kMarkRadius, m_ratio);
  if (entry.mark.IsNull()) {
    entry.mark = new ViewCard();
  }
  entry.mark->setImage(image, QPoint(image.width() / 2, image.height() / 2));
}

void ViewLabels::show(const occ::handle<ViewCard>& card, const gp_Pnt& at) {
  const bool displayed = m_context->IsDisplayed(card);
  card->SetTransformPersistence(new Graphic3d_TransformPers(Graphic3d_TMF_ZoomRotatePers, at));
  showViewCard(m_context, card, true, Graphic3d_ZLayerId_TopOSD);
  if (!displayed) {
    m_context->SetDisplayPriority(card, Graphic3d_DisplayPriority_Below);
  }
}

bool ViewLabels::lay() {
  const qreal ratio = m_viewer->devicePixelRatioF();
  const qint64 paletteKey = m_viewer->palette().cacheKey();
  const QString font = m_viewer->font().toString();
  const bool repaint = ratio != m_ratio || paletteKey != m_paletteKey || font != m_font;
  m_ratio = ratio;
  m_paletteKey = paletteKey;
  m_font = font;
  bool changed = false;
  std::vector<Entry*> shown;
  std::vector<LabelSpot> spots;
  for (std::size_t group = 0; group < kGroups; ++group) {
    for (Entry& entry : m_entries[group]) {
      if (repaint || entry.card.IsNull() || entry.painted != entry.label.text) {
        paint(entry);
      }
      if (repaint || entry.paintedMark != entry.label.mark || entry.paintedColor != entry.label.markColor) {
        paintMark(entry);
      }
      if (!m_shown[group]) {
        if (m_context->IsDisplayed(entry.card)) {
          m_context->Erase(entry.card, false);
          changed = true;
        }
        if (!entry.mark.IsNull() && m_context->IsDisplayed(entry.mark)) {
          m_context->Erase(entry.mark, false);
          changed = true;
        }
        continue;
      }
      LabelSpot spot;
      spot.at = m_viewer->toWidgetF(entry.label.at);
      if (entry.label.arrow) {
        spot.along = spot.at - m_viewer->toWidgetF(entry.label.from);
      }
      spot.size = entry.size;
      shown.push_back(&entry);
      spots.push_back(spot);
    }
  }
  std::vector<QRectF> keepOff;
  if (!m_legend.isEmpty()) {
    keepOff.push_back(m_legend);
  }
  const std::vector<LabelSide> sides = placeLabels(spots, m_viewer->uncoveredArea(), keepOff);
  QStringList said;
  for (std::size_t i = 0; i < shown.size(); ++i) {
    Entry& entry = *shown[i];
    said << QStringLiteral("%1 %2").arg(QString(entry.label.text).replace(QLatin1Char('\n'), QStringLiteral(", ")),
                                        labelSideName(sides[i]));
    if (entry.placed && entry.side == sides[i] && m_context->IsDisplayed(entry.card)) {
      continue;
    }
    if (!entry.mark.IsNull()) {
      show(entry.mark, entry.label.at);
    }
    // The image's pixel that lies on the point, from its top left corner.
    const QPointF corner = labelBox(QPointF(0.0, 0.0), entry.size, sides[i]).topLeft();
    entry.card->setOrigin(QPoint(-qRound(corner.x() * m_ratio), -qRound(corner.y() * m_ratio)));
    entry.side = sides[i];
    entry.placed = true;
    show(entry.card, entry.label.at);
    changed = true;
  }
  const QString logged = simulate::loggedText(
      said.isEmpty() ? QStringLiteral("Simulation labels: none")
                     : QStringLiteral("Simulation labels: %1").arg(said.join(QStringLiteral("; "))));
  if (logged != m_logged && !(m_logged.isEmpty() && said.isEmpty())) {
    m_logged = logged;
    qDebug().noquote() << logged;
  }
  return changed;
}

} // namespace mitcad
