// SPDX-License-Identifier: MIT
#pragma once

#include <vector>

#include <QIcon>
#include <QListWidget>
#include <QPoint>
#include <QString>
#include <QStringList>

namespace mitcad {

// One icon grid of Recent Commands' popup (R, mitcad#3803): Pinned or
// Recent, five icons per row (search::kGridColumns), always the room of two
// rows (search::kGridRowsShown, mitcad#4104), the others reached by
// scrolling; empty, its placeholder line says how it fills. The current
// icon shows only as the focus frame around its cell while the grid has
// the keyboard, never as a selection bar under the icon. Each icon is a
// command: its tooltip and accessible description the command's name and
// place, a command that cannot run now drawn grayed with the reason. A
// click or Enter runs an icon that can run (run()); the right-click, the
// Menu key or Shift+F10 asks for its menu (menuRequested()). With
// `reorder` (Pinned) an icon is dragged to another place, or moved one
// place with Ctrl+Left and Ctrl+Right (moved()). Tab reaches the grid, the
// arrows move in it, Esc closes the popup (escaped()).
class CommandIconGrid : public QListWidget {
  Q_OBJECT

public:
  struct Entry {
    QString id;
    QIcon icon;
    QString name;   // the command's name: the icon's accessible name
    QString tip;    // its tooltip: the name and its place, and why it cannot run
    bool runnable = true;
  };

  CommandIconGrid(bool reorder, QWidget* parent = nullptr);

  // The icons, in order; the current one kept when it is still there.
  void setEntries(const std::vector<Entry>& entries);
  // The command ids shown, in order.
  QStringList ids() const;
  // Lays the icons out `width` wide, five to a row, as tall as
  // kGridRowsShown rows; a scroll bar only when there are more rows.
  void fitWidth(int width);
  // The line shown while the grid has no icons ("No … yet." and how to
  // fill it), in the placeholder text color at its top left.
  void setPlaceholder(const QString& text);
  QString placeholder() const { return m_placeholder; }

  // The row height of the grid (an icon and its padding).
  static int cellHeight();

signals:
  void run(const QString& id);
  void menuRequested(const QString& id, const QPoint& globalPos);
  void moved(const QString& id, int index);
  void escaped();

protected:
  void keyPressEvent(QKeyEvent* event) override;
  void contextMenuEvent(QContextMenuEvent* event) override;
  void mousePressEvent(QMouseEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;
  void paintEvent(QPaintEvent* event) override;

private:
  void runItem(const QListWidgetItem* item);
  void moveItem(QListWidgetItem* item, int index);

  bool m_reorder = false;
  QListWidgetItem* m_pressed = nullptr;
  QPoint m_pressAt;
  bool m_dragging = false;
  QString m_placeholder;
};

} // namespace mitcad
