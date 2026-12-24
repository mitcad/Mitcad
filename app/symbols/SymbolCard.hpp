// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QPointer>
#include <QRect>

#include "../framework/GlassCard.hpp"

class QEvent;
class QKeyEvent;

namespace mitcad::symbols {

// A tool card of the Symbol Library over the sketch's view or the drawing
// area (mitcad#6225): at the upper right of the part of it that is free, a
// command panel's width, as high as its content or as there is room for.
// It keeps its place as the window is sized; Esc in it closes it, as its
// button does. In both layouts, Floating and Docked.
class SymbolCard : public GlassCard {
  Q_OBJECT

public:
  // `window`: the design window. `area`: the free part of the area it is
  // over, in global coordinates.
  SymbolCard(QWidget* window, std::function<QRect()> area);

  // Shows it, or puts it where the area is now.
  void open();
  // Hides it and tells `closed`.
  void dismiss();
  bool isOpen() const { return m_open; }

signals:
  void closed();

protected:
  // The height the card would take, and the least it can do with.
  void setHeights(int wanted, int least);
  // Esc in `widget` closes the card; Enter there is the card's (entered),
  // or a button's click, not the window's Enter, which would confirm or end
  // the sketch's tool.
  void takeKeysOf(QWidget* widget);
  bool eventFilter(QObject* watched, QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  virtual void opened() {}
  virtual void entered() {}

private:
  void place();

  QPointer<QWidget> m_window;
  std::function<QRect()> m_area;
  int m_wanted = 0;
  int m_least = 0;
  bool m_open = false;
};

} // namespace mitcad::symbols
