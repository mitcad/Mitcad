// SPDX-License-Identifier: MIT
#pragma once

#include <QPointF>
#include <QRectF>
#include <QString>
#include <QStringList>
#include <QWidget>

class QPainter;

namespace mitcad {

// The marks of the Notebook in the 3D view beside the to-dos' round pins
// (view/CommentPinOverlay): a page's pin, a small sheet with a folded corner
// over its point, and a Named Place's label, its name in a frame over a dot.
// Told apart by their shape, not by a colour; one whose place is gone has an
// exclamation mark too.

// The sheet of a page's pin whose tip is at `tip`.
QRectF pagePinSheet(const QPointF& tip);
// Where the words of a pin go beside its sheet; empty without words.
QRectF pagePinWords(const QPointF& tip, const QStringList& lines);
// Whether a click at `at` takes the pin: its sheet, its stem or its words.
bool pagePinHit(const QPointF& tip, const QStringList& lines, const QPointF& at);
void paintPagePin(QPainter& painter, const QPointF& tip, bool lost, bool darkBackground);

// A Named Place's label, over the dot at its place.
QRectF placeLabelArea(const QPointF& tip, const QString& name);
void paintPlaceLabel(QPainter& painter, const QPointF& tip, const QString& name, bool lost, bool darkBackground);

// The words beside a page's pin: a widget of its own over the view, so that
// a page's lines can be kept from agents' pictures. It lets the mouse
// through; the overlay takes the clicks.
class PinWords : public QWidget {
public:
  explicit PinWords(QWidget* view);
  // The words at the pin's tip; `ofPage`: a page's lines, not its name.
  void showAt(const QPointF& tip, const QStringList& lines, bool ofPage, bool darkBackground);

protected:
  void paintEvent(QPaintEvent* event) override;

private:
  QStringList m_lines;
  bool m_dark = false;
};

} // namespace mitcad
