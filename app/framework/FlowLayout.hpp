// SPDX-License-Identifier: MIT
#pragma once

#include <QLayout>
#include <QList>
#include <QRect>
#include <QSize>

class QWidget;

namespace mitcad {

// Items in lines that wrap at the width they get, left to right, each at
// its size hint, a new line only where the next item does not fit in the
// current one; the room after the last item of a line stays empty. Its
// height follows its width (heightForWidth), so that a panel or card
// holding it, a scroll area's page too, gives it the lines it needs. Its
// least width is its widest item, never all of them in one line, so that it
// never makes its panel wider nor gives the panel a sideways scroll bar.
// Hidden items take no room. The Render workspace's library filter chips
// and the drawing panel's layer tools (mitcad#5543: "wrap only when they do
// not fit"), and a note row's buttons (NoteRow, mitcad#7196). A command panel's choice of icons has its own
// (IconFlowLayout, CommandPanel.cpp), which keeps the row beside its label
// while it fits in one line.
class FlowLayout : public QLayout {
public:
  // `spacing` between items of a line and between lines.
  explicit FlowLayout(QWidget* parent, int spacing);
  ~FlowLayout() override;

  void addItem(QLayoutItem* item) override;
  int count() const override;
  QLayoutItem* itemAt(int index) const override;
  QLayoutItem* takeAt(int index) override;
  Qt::Orientations expandingDirections() const override;
  bool hasHeightForWidth() const override;
  int heightForWidth(int width) const override;
  void setGeometry(const QRect& rect) override;
  // The widest item: lines follow the width given, from there up.
  QSize sizeHint() const override;
  QSize minimumSize() const override;

private:
  // The items placed (when `apply`) in `rect`; the height they take.
  int arrange(const QRect& rect, bool apply) const;

  QList<QLayoutItem*> m_items;
  int m_spacing;
};

} // namespace mitcad
