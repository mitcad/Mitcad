// SPDX-License-Identifier: MIT
#pragma once

#include <QString>
#include <QTimer>
#include <QToolButton>

class QAction;

namespace mitcad::sketch {

// A tool family's button in the Sketch Palette (mitcad#3202, GitHub
// mitcad/Mitcad#750): the chosen variant's action (its icon, tooltip,
// enabled and checked states; a click starts it) and, in its lower right
// corner, a small triangle: the affordance of the menu of the family's
// variants (setMenu). The menu opens
// - on a click on the triangle's corner,
// - when the pointer rests on that corner (about a third of a second; once
//   until the pointer leaves the corner again),
// - on a press held on the button (the style's delayed popup),
// - from the keyboard while the button has focus (Tab reaches it): Down,
//   Alt+Down, F4 or the Menu key; Space and Enter start the variant.
// Esc or a click elsewhere closes the menu without a choice.
class PaletteFamilyButton : public QToolButton {
public:
  explicit PaletteFamilyButton(QWidget* parent = nullptr);

  // The variant the button shows and starts: its action as the button's
  // only one.
  void setVariant(QAction* action);
  // The corner that opens the menu, in the button's coordinates.
  QRect cornerRect() const;
  // How the menu was opened last ("click", "hover", "key", "press"), read
  // by the palette as the menu shows, for the log.
  const QString& openedBy() const { return m_openedBy; }

protected:
  void paintEvent(QPaintEvent* event) override;
  void mousePressEvent(QMouseEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  void leaveEvent(QEvent* event) override;
  void focusInEvent(QFocusEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;

private:
  void openMenu(const QString& how);
  void setCornerHot(bool hot);

  QTimer m_rest;            // the pointer resting on the corner
  bool m_restArmed = true;  // a rest may open the menu (again after leaving the corner)
  bool m_cornerHot = false; // the pointer is over the corner
  QString m_openedBy = QStringLiteral("press");
};

// The "…" button at the end of the Sketch Palette's Create, Modify and
// Constraints sections (mitcad#5482, GitHub mitcad/Mitcad#1756): the
// glyph "…" with a family button's corner triangle, in the accent color
// while the pointer is on the button. A click opens its menu (setMenu: the
// group's commands the section shows no button for), as do Down,
// Alt+Down, F4, the Menu key, Space and Enter while it has focus (Tab
// reaches it); Esc or a click elsewhere closes the menu without a start.
class PaletteMoreButton : public QToolButton {
public:
  explicit PaletteMoreButton(QWidget* parent = nullptr);

  // How the menu was opened last ("click", or "key " and the key as
  // "Down", "Alt+Down", "F4", "Menu"), read by the palette as the menu
  // shows, for the log.
  const QString& openedBy() const { return m_openedBy; }
  // As large as an icon's button at the Icon size: the dots are drawn at
  // it, not as text.
  QSize sizeHint() const override;
  QSize minimumSizeHint() const override;

protected:
  void paintEvent(QPaintEvent* event) override;
  void mousePressEvent(QMouseEvent* event) override;
  void focusInEvent(QFocusEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;

private:
  void openMenu(const QString& how);

  QString m_openedBy = QStringLiteral("click");
};

} // namespace mitcad::sketch
