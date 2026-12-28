// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <vector>

#include <QIcon>
#include <QString>
#include <QWidget>

class QGraphicsOpacityEffect;
class QHBoxLayout;
class QLabel;
class QListWidget;
class QPropertyAnimation;
class QStackedLayout;
class QTimer;
class QVBoxLayout;

namespace mitcad {

class PaneButton;
class PreferencesPageScroll;
class SettingsFullScreen;

// The macOS Settings window: a row of buttons with an icon and a name at the
// top, one for each pane, and below it the chosen pane. The window is as
// large as the pane needs and has no OK and Cancel; whoever builds the panes
// applies their changes as they are made, and calls noteSaved() after each.
//
// PageList: the same window and behaviour with the shared Preferences
// dialog's page list on the left instead of the row of icons (the shared Qt
// UI on macOS, docs/macos-shared-qt.md).
class SettingsWindow : public QWidget {
  Q_OBJECT

public:
  enum class Selector { IconRow, PageList };
  explicit SettingsWindow(QWidget* parent, Selector selector = Selector::IconRow);
  ~SettingsWindow() override;

  // Asked for again while it is open: called before it is shown and raised,
  // so that it comes to its design in full screen (mitcad#7289,
  // SettingsFullScreen).
  void beforeShowAgain();
  void setVisible(bool visible) override;

  // Adds a pane under a button; the window owns the page. With the page
  // list, the icon is the pane's row's (mitcad#5812).
  void addPane(const QString& title, const QIcon& icon, QWidget* page);
  // A group's heading in the page list before the panes added next
  // (mitcad#5812); the row of buttons has none.
  void addGroupHeading(const QString& title);
  void showPane(int index);
  // The pane shown (from 0).
  int currentPane() const;
  // A button at the left of the footer, across from the saved note
  // (Restore Defaults, mitcad#1887); the window owns it.
  void addFooterButton(QWidget* button);
  // Called when the window is closed (to take what is still being typed).
  void setClosedHandler(std::function<void()> handler) { m_closed = std::move(handler); }
  // The page list (Selector::PageList), else nullptr.
  QListWidget* pageList() const { return m_list; }
  // The search field above the page list (mitcad#2074); the window owns
  // it. Only with the page list.
  void setSearchField(QWidget* field);
  QWidget* searchField() const { return m_search; }
  // A change was saved (mitcad#1479): the footer's quiet note says so,
  // fades out after a few seconds and comes back on the next change. The
  // note's text is empty while it is not shown.
  void noteSaved();
  static QString savedNoteText();
  // The most height the window opens at (mitcad#4770): the panes added in
  // a PreferencesPageScroll each scroll up and down beyond what that leaves
  // them. Applied once the window is shown, in its final fonts.
  void setMostHeight(int height) { m_mostHeight = height; }

protected:
  void closeEvent(QCloseEvent* event) override;
  void showEvent(QShowEvent* event) override;

private:
  void fadeSavedNote();
  // The page list's size for its rows (addPane, addGroupHeading).
  void fitList();
  // The panes' scroll areas limited to what setMostHeight leaves them.
  void fitPanes();

  SettingsFullScreen* m_fullScreen;
  QWidget* m_header = nullptr;
  QListWidget* m_list = nullptr;
  QVBoxLayout* m_listColumn = nullptr;
  QWidget* m_search = nullptr;
  QStackedLayout* m_pages = nullptr;
  QLabel* m_savedNote = nullptr;
  QHBoxLayout* m_footer = nullptr;
  QGraphicsOpacityEffect* m_savedOpacity = nullptr;
  QPropertyAnimation* m_savedFade = nullptr;
  QTimer* m_savedHold = nullptr;
  std::vector<PaneButton*> m_buttons;
  std::function<void()> m_closed;
  int m_mostHeight = 0;
  // Each pane's scroll area (PreferencesPageScroll), or nullptr, by index.
  std::vector<PreferencesPageScroll*> m_paneScrolls;
};

} // namespace mitcad
