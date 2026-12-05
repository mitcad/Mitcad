// SPDX-License-Identifier: MIT
#pragma once

// The mouse gestures' guide (mitcad#3225, MouseGestures.hpp): while the
// right button is held past the drag distance, the view shows about the
// press the eight directions (an assigned one by its command's name, an
// unassigned one as a dot, a command not available now dimmed), the
// direction the drag points at in the selection's blue, and under the
// pointer the name of the command the release will run. It takes no input
// and covers its parent, the 3D view.

#include <array>
#include <optional>

#include <QCoreApplication>
#include <QPointF>
#include <QRectF>
#include <QString>
#include <QWidget>

#include "MouseGestures.hpp"

class QPainter;

namespace mitcad {

class MouseGestureGuide : public QWidget {
  Q_DECLARE_TR_FUNCTIONS(mitcad::MouseGestureGuide)

public:
  // A direction's command: its name (empty: unassigned) and whether it
  // runs now.
  struct Entry {
    QString name;
    bool available = false;
  };
  using Entries = std::array<Entry, kMouseGestureDirections>;

  explicit MouseGestureGuide(QWidget* parent);

  // Shows the guide over the whole parent, about the press at `origin`,
  // the pointer at `pointer`, pointing at `pointed` (none while nearer than
  // `reach` to the press).
  void showAt(const QPointF& origin, const QPointF& pointer, const Entries& entries, std::optional<int> pointed,
              double reach);
  void dismiss();

  // What the label under the pointer says: the name of the command the
  // release will run, or that the one pointed at is not available now;
  // empty when it points at no assigned direction.
  QString pointerText() const;
  // That label in the guide's coordinates (empty when none): below the
  // pointer, kept inside the view.
  QRectF pointerLabelRect() const;
  // The label of a direction about the press, in the guide's coordinates
  // (an unassigned one: its dot).
  QRectF entryRect(int direction) const;
  QPointF origin() const { return m_origin; }
  std::optional<int> pointed() const { return m_pointed; }

  // How far from the press the directions' labels are.
  static constexpr double kRing = 64.0;

protected:
  void paintEvent(QPaintEvent* event) override;

private:
  QRectF pillFor(const QString& text, const QPointF& anchor, int direction) const;
  void paintPill(QPainter& painter, const QRectF& box, const QString& text, bool lit, bool dim) const;

  QPointF m_origin;
  QPointF m_pointer;
  Entries m_entries;
  std::optional<int> m_pointed;
  double m_reach = 16.0;
};

} // namespace mitcad
