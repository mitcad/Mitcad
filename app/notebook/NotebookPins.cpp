// SPDX-License-Identifier: MIT
#include "NotebookPins.hpp"

#include <algorithm>
#include <cmath>

#include <QApplication>
#include <QFont>
#include <QFontMetricsF>
#include <QPaintEvent>
#include <QPainter>
#include <QPainterPath>

#include "../agent/PrivateMark.hpp"
#include "../framework/Theme.hpp"
#include "../view/Comments.hpp"

namespace mitcad {
namespace {

constexpr double kSheetWidth = 18.0;
constexpr double kSheetHeight = 22.0;
constexpr double kSheetFold = 6.0;
constexpr double kSheetStem = 8.0;   // from the sheet to the tip
constexpr double kWordsWide = 200.0; // longer lines end in an ellipsis
constexpr double kWordsMargin = 5.0;
constexpr double kPlaceLift = 8.0; // from a Named Place's dot to its label
constexpr double kPlaceDot = 3.0;

QFont wordsFont() {
  QFont font = QApplication::font();
  font.setPixelSize(12);
  return font;
}

QRectF framed(const QStringList& lines) {
  const QFontMetricsF metrics(wordsFont());
  double width = 0.0;
  for (const QString& line : lines) {
    width = std::max(width, metrics.horizontalAdvance(line));
  }
  return QRectF(0.0, 0.0, std::ceil(std::min(width, kWordsWide) + 2.0 * kWordsMargin),
                std::ceil(metrics.lineSpacing() * static_cast<double>(lines.size()) + kWordsMargin));
}

// A frame in the panels' tone with the words in it, as the measurements'.
void paintWords(QPainter& painter, const QRectF& frame, const QStringList& lines, bool dark) {
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setPen(QPen(viewColor(ColorRole::TextSecondary, dark), 1.0));
  painter.setBrush(viewColor(ColorRole::Raised, dark));
  painter.drawRoundedRect(frame.adjusted(0.5, 0.5, -0.5, -0.5), 3.0, 3.0);
  painter.setPen(viewColor(ColorRole::Text, dark));
  painter.setFont(wordsFont());
  const QFontMetricsF metrics(wordsFont());
  double y = frame.top() + kWordsMargin / 2.0;
  for (const QString& line : lines) {
    painter.drawText(QRectF(frame.left() + kWordsMargin, y, frame.width() - 2.0 * kWordsMargin, metrics.lineSpacing()),
                     Qt::AlignVCenter | Qt::AlignLeft | Qt::TextSingleLine,
                     metrics.elidedText(line, Qt::ElideRight, frame.width() - 2.0 * kWordsMargin + 0.5));
    y += metrics.lineSpacing();
  }
}

} // namespace

QRectF pagePinSheet(const QPointF& tip) {
  return QRectF(tip.x() - kSheetWidth / 2.0, tip.y() - kSheetStem - kSheetHeight, kSheetWidth, kSheetHeight);
}

QRectF pagePinWords(const QPointF& tip, const QStringList& lines) {
  if (lines.isEmpty()) {
    return QRectF();
  }
  const QRectF sheet = pagePinSheet(tip);
  return framed(lines).translated(sheet.right() + 4.0, sheet.top());
}

bool pagePinHit(const QPointF& tip, const QStringList& lines, const QPointF& at) {
  const QRectF sheet = pagePinSheet(tip).adjusted(-2.0, -2.0, 2.0, 2.0);
  return sheet.contains(at) || pagePinWords(tip, lines).contains(at) ||
         (std::abs(at.x() - tip.x()) <= 4.0 && at.y() <= tip.y() + 1.0 && at.y() >= sheet.top());
}

void paintPagePin(QPainter& painter, const QPointF& tip, bool lost, bool darkBackground) {
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing);
  const CommentPinLook look = lost ? CommentPinLook::Orphaned : CommentPinLook::Open;
  const QRectF sheet = pagePinSheet(tip);
  // The sheet, its upper right corner folded, and the stem to its place.
  QPainterPath outline;
  outline.moveTo(sheet.topLeft());
  outline.lineTo(sheet.right() - kSheetFold, sheet.top());
  outline.lineTo(sheet.right(), sheet.top() + kSheetFold);
  outline.lineTo(sheet.bottomRight());
  outline.lineTo(tip.x() + 4.0, sheet.bottom());
  outline.lineTo(tip);
  outline.lineTo(tip.x() - 4.0, sheet.bottom());
  outline.lineTo(sheet.bottomLeft());
  outline.closeSubpath();
  QPen halo(commentPinHaloColor(darkBackground), 2.0 * kCommentPinHalo);
  halo.setJoinStyle(Qt::RoundJoin);
  painter.setPen(halo);
  painter.setBrush(Qt::NoBrush);
  painter.drawPath(outline);
  const QColor fill = commentPinFill(look, darkBackground);
  painter.setPen(QPen(fill.darker(130), 1.0));
  painter.setBrush(fill);
  painter.drawPath(outline);
  const QColor ink = commentPinInk(look, darkBackground);
  if (lost) {
    QFont font = wordsFont();
    font.setBold(true);
    font.setPixelSize(14);
    painter.setFont(font);
    painter.setPen(ink);
    painter.drawText(sheet, Qt::AlignCenter, QStringLiteral("!"));
  } else {
    painter.setPen(QPen(ink, 1.5));
    painter.drawPolyline(QPolygonF{QPointF(sheet.right() - kSheetFold, sheet.top()),
                                   QPointF(sheet.right() - kSheetFold, sheet.top() + kSheetFold),
                                   QPointF(sheet.right(), sheet.top() + kSheetFold)});
    for (int line = 0; line < 3; ++line) {
      const double y = sheet.top() + 9.5 + 4.0 * line;
      painter.drawLine(QPointF(sheet.left() + 4.0, y), QPointF(sheet.right() - (line == 2 ? 7.0 : 4.0), y));
    }
  }
  painter.restore();
}

QRectF placeLabelArea(const QPointF& tip, const QString& name) {
  const QRectF frame = framed({name});
  return frame.translated(tip.x() - frame.width() / 2.0, tip.y() - kPlaceLift - frame.height());
}

void paintPlaceLabel(QPainter& painter, const QPointF& tip, const QString& name, bool lost, bool darkBackground) {
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing);
  const QRectF frame = placeLabelArea(tip, name);
  painter.setPen(QPen(viewColor(ColorRole::TextSecondary, darkBackground), 1.0));
  painter.drawLine(QPointF(tip.x(), frame.bottom()), tip);
  painter.setPen(QPen(commentPinHaloColor(darkBackground), 1.0));
  painter.setBrush(viewColor(ColorRole::TextSecondary, darkBackground));
  painter.drawEllipse(tip, kPlaceDot, kPlaceDot);
  paintWords(painter, frame, {name}, darkBackground);
  if (lost) {
    const QPointF badge(frame.left() - 4.0, frame.center().y());
    painter.setPen(Qt::NoPen);
    painter.setBrush(commentPinFill(CommentPinLook::Orphaned, darkBackground));
    painter.drawEllipse(badge, 7.0, 7.0);
    QFont font = wordsFont();
    font.setBold(true);
    font.setPixelSize(11);
    painter.setFont(font);
    painter.setPen(commentPinInk(CommentPinLook::Orphaned, darkBackground));
    painter.drawText(QRectF(badge.x() - 7.0, badge.y() - 7.0, 14.0, 14.0), Qt::AlignCenter, QStringLiteral("!"));
  }
  painter.restore();
}

PinWords::PinWords(QWidget* view) : QWidget(view) {
  setObjectName(QStringLiteral("pinWords"));
  setAttribute(Qt::WA_TransparentForMouseEvents);
  setAttribute(Qt::WA_NoSystemBackground);
  setAttribute(Qt::WA_TranslucentBackground);
  setFocusPolicy(Qt::NoFocus);
}

void PinWords::showAt(const QPointF& tip, const QStringList& lines, bool ofPage, bool darkBackground) {
  setProperty(agent::kPrivateFromAgents, ofPage);
  const QRect place = pagePinWords(tip, lines).toAlignedRect();
  if (place != geometry()) {
    setGeometry(place);
  }
  if (lines != m_lines || darkBackground != m_dark) {
    m_lines = lines;
    m_dark = darkBackground;
    update();
  }
  if (isHidden()) {
    show();
  }
  lower(); // under the view's own buttons and cards
}

void PinWords::paintEvent(QPaintEvent* /*event*/) {
  QPainter painter(this);
  paintWords(painter, QRectF(QPointF(0.0, 0.0), framed(m_lines).size()), m_lines, m_dark);
}

} // namespace mitcad
