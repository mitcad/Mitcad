// SPDX-License-Identifier: MIT
// The tabs of a command's panel (CommandDef::tabs) down its side, from the
// top, standing out of its card over the 3D view: the panel keeps its whole
// width for the fields. On the card's left, or its right where the card is
// at the window's left edge; inside the page where the card is a window of
// its own (a floated dock) or has room on neither side. Where they do not
// fit under one another, the one shown stands for all and opens their list.
// PanelTabsButton: the title row's button that puts the tabs away.
// PanelTabStrip: the few values shown under every tab (CommandDef::tabStrip).
#pragma once

#include <functional>
#include <vector>

#include <QPointer>
#include <QString>
#include <QStringList>
#include <QToolButton>
#include <QVector>
#include <QWidget>

namespace mitcad {

class CommandPanel;
class RailTab;

class PanelTabRail : public QWidget {
  Q_OBJECT

public:
  // The tabs of `panel`, whose page (with OK and Cancel) is `page`: shown
  // while the page is, gone with it. `chosen`: a tab was clicked, before
  // the panel shows it. Logs "Panel <command> tabs: <id> at x,y, …" for UI
  // tests, "Panel <command> tabs: list, <id> at x,y" as one with a list.
  PanelTabRail(CommandPanel& panel, QWidget& page, std::function<void()> chosen);

  // The width the rail takes of the view beside the card; 0 while hidden
  // or inside the page. `viewCovered` is called when it changes.
  std::function<void(int)> viewCovered;
  // Where the rail lies on the screen when that changes, empty while it is
  // hidden: what is drawn in the view keeps clear of it.
  std::function<void(const QRect&)> moved;

  // The keyboard's way along the tabs: so many on or back, not past the
  // ends; the first and the last.
  static constexpr int kFirst = -1000;
  static constexpr int kLast = 1000;
  void step(int by);

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  RailTab* current() const;
  void choose(const QString& id);
  void openChooser(RailTab& from);
  void refresh();
  void showTabs();
  void place();
  void cover(int width);
  void tellPlace(const QRect& global);

  QPointer<CommandPanel> m_panel;
  QPointer<QWidget> m_page;
  QPointer<QWidget> m_card; // the card or dock the page is in
  std::function<void()> m_chosen;
  std::vector<RailTab*> m_tabs;
  QStringList m_shown;
  bool m_chooser = false; // one tab with a list of them
  int m_margin = 0;       // what the page's left margin gave them (inside)
  int m_covered = 0;
  QRect m_told;
  QString m_logged;
};

class PanelTabsButton : public QToolButton {
  Q_OBJECT

public:
  explicit PanelTabsButton(CommandPanel& panel);

protected:
  bool event(QEvent* event) override;
  void focusInEvent(QFocusEvent* event) override;
  void focusOutEvent(QFocusEvent* event) override;
  void changeEvent(QEvent* event) override;
  void initStyleOption(QStyleOptionToolButton* option) const override;
  void paintEvent(QPaintEvent* event) override;

private:
  QPointer<CommandPanel> m_panel;
};

class PanelTabStrip : public QWidget {
public:
  explicit PanelTabStrip(CommandPanel& panel);
  QSize sizeHint() const override;

protected:
  void paintEvent(QPaintEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;

private:
  // The values' boxes at a width, as many as two lines hold.
  std::vector<QRect> boxes(int width) const;
  void refresh();
  int m_height = 0;
  QPointer<CommandPanel> m_panel;
  QStringList m_values;
};

} // namespace mitcad
