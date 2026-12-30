// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>
#include <vector>

#include <QFrame>
#include <QJsonArray>
#include <QObject>
#include <QPointer>
#include <QRect>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QWidget>

#include "MessageBandTime.hpp"
#include "MessageButton.hpp"
#include "MessageLog.hpp"
#include "NoticeLevel.hpp"
#include "NoticePlaces.hpp"

class QLabel;
class QScrollArea;
class QToolButton;
class QVBoxLayout;
class QContextMenuEvent;
class QKeyEvent;

namespace mitcad {

// The window's messages (mitcad#1042, docs/ui-conventions.md "The message
// band"): the status line's messages at their levels, what the band shows
// of them and how long (MessageLog), and the session's history. One per
// window, for both layouts: the Floating message band shows it, the Docked
// status bar's history button opens its history.
//
// Logged for the UI tests: `Message band: <level> <text>` for each message,
// `Message band full: <level> <text>` when the band shows it in full and
// `Message band stub: <level> <text> (faded|closed|next command|cleared|withdrawn|put right|at pointer)`
// when the band turns into the stub of the latest message (cleared: a
// cleared status line, or the source of the error closed, mitcad#1621),
// `Message band freed: <level> <text> (<the same reasons>)` instead when
// the latest message is a routine notice, which leaves no stub and frees
// the band's row (mitcad#3203, MessageLog::leavesStub), `Message band
// cleared (another design)` when another design empties it (mitcad#1174),
// `Message band stub dismissed: <level> <text>` when the stub's × takes it
// away (mitcad#5787).
class MessageCenter : public QObject {
  Q_OBJECT

public:
  explicit MessageCenter(QObject* parent = nullptr);

  const MessageLog& log() const { return m_log; }

  // A message of the status line; `feature`: the uid of the feature it is
  // about (its history row selects it), or empty; `source`: what raised it
  // (MessageEntry::source, mitcad#1621), or empty; `subject`: what an error
  // is about (MessageEntry::subject, mitcad#2181), or empty; `places`: what a
  // message about no feature is about (MessageEntry::places, mitcad#3273), or
  // none; `details`: what its row in the history opens (MessageEntry::details,
  // mitcad#4397), or none. An empty text clears a message shown in full that
  // is no problem. `notice`: a hint that tells what an action did (a
  // sketch's notice, mitcad#1051), shown also while hints are kept out of
  // the band (MessageLog::add, mitcad#4535). A hint kept out is logged
  // `Message band kept out: hint <text>` instead of `Message band full: …`.
  // `refusal`: an action refused (MessageEntry::refusal, mitcad#4510).
  // `files`: the files it is about (MessageEntry::files, mitcad#7827).
  void post(const QString& text, NoticeLevel level, const QString& feature = QString(),
            const QString& source = QString(), const QString& subject = QString(),
            const QJsonArray& places = QJsonArray(), const MessageDetails& details = MessageDetails(),
            bool notice = false, bool refusal = false, const QStringList& files = QStringList());
  // Whether the band shows hints (mitcad#4535, MessageLog::setHintsShown;
  // Preferences › Display › Show hints in the message band, which every
  // window follows through MessageBandHintsNotifier). Logged `Message band
  // hints shown` or `Message band hints kept out` when it changes.
  void setHintsShown(bool shown);
  // How long the band shows a message in full (mitcad#6253,
  // MessageLog::setBandTime; Preferences › Display › Keep messages in the
  // band): the saved choice from the start, then every change of it at once
  // (MessageBandTimeNotifier), in every window and frontend: the message
  // shown in full gets the new time from now, or no timer until closed.
  // Logged `Message band time: <n> ms|until closed` (a hint's time) when it
  // takes one.
  void setBandTime(MessageBandTime time);
  // The pointer came over the text of the message shown in full, or left it
  // (mitcad#6253; the Qt and the AppKit band both call it): meanwhile the
  // message does not fade, a newer one shown in its place neither; when the
  // pointer leaves, its whole time starts again. Logged `Message band held
  // under the pointer: <level> <text>` and `Message band released: <level>
  // <text> (<n> ms)`, only for a message that fades.
  void setPointerOver(bool over);
  // The milliseconds until the message shown in full fades; -1 when nothing
  // runs out (no such message, an error, a button, until closed, or the
  // pointer over it).
  int remainingTime() const { return m_timer.isActive() ? m_timer.remainingTime() : -1; }
  // A message with a button (mitcad#1416: "<file> changed" with Update, a
  // linked component with Open Linked Design): `action` its label, `run`
  // what it does. Shown in full, it stays until it is closed, its button is
  // pressed or another message takes its place (it does not fade); the
  // button turns it into the stub and runs `run`. Logged `Message band
  // action: <label>` with the message, and `Message band action <label>
  // pressed: <text>`. `source`: what raised it (mitcad#2090: a sketch
  // tool's refusal with Replace), which closing takes the message and its
  // button away as it does a source's error (closeSource); `tooltip`: the
  // button's, one line.
  // `lead`: a second button before it, for the one notice that has two
  // (mitcad#3617: the linked-source notice's Edit in Place before Open
  // Linked Design; docs/ui-conventions.md "The message band"), logged
  // `Message band action: <label>` before the message's own and pressed as
  // it is (`Message band action <label> pressed: <text>`).
  void postAction(const QString& text, NoticeLevel level, const QString& action, std::function<void()> run,
                  const QString& source = QString(), const QString& tooltip = QString(),
                  MessageButton lead = MessageButton());
  // The tooltip of the button of the message with this text, posted by
  // postAction; empty for none.
  QString actionTooltip(const QString& text) const { return text == m_actionText ? m_actionTooltip : QString(); }
  // The label and the tooltip of the second button of the message with this
  // text (postAction's `lead`); empty for none.
  QString leadAction(const QString& text) const { return text == m_actionText ? m_lead.label : QString(); }
  QString leadTooltip(const QString& text) const { return text == m_actionText ? m_lead.tooltip : QString(); }
  // The button of the message shown in full was pressed.
  void runAction();
  // Its second button was pressed (mitcad#3617).
  void runLeadAction();
  // The user closed the message shown in full (the band's ×).
  void close();
  // The user dismissed the stub (mitcad#5787, its ×; MessageLog::dismiss):
  // the band shows nothing and frees its row until the next message it
  // shows; the history keeps the entry and its details. Logged `Message
  // band stub dismissed: <level> <text>`; nothing changes without a stub.
  void dismissStub();
  // The next command started: an error shown in full gives way.
  void commandStarted();
  // Another design in the window (New, Open, recovery; mitcad#1174): the
  // band shows nothing, neither a message in full nor the stub, until the
  // next message; the history keeps them. Logged `Message band cleared
  // (<reason>)`.
  void clear(const char* reason);
  // What the message with this text was about is over (mitcad#1230): shown
  // in full, it becomes the stub at once, a warning too (logged `Message
  // band stub: <level> <text> (withdrawn)`); otherwise nothing changes.
  void withdraw(const QString& text);
  // The warning with this text, just posted, shows beside the pointer
  // instead (mitcad#4510, PointerNotice): shown in full, it becomes the stub
  // at once (logged `Message band stub: <level> <text> (at pointer)`);
  // otherwise nothing changes.
  void shownAtPointer(const QString& text);
  // A source closed (mitcad#1621, MessageLog::sourceClosed): its message
  // shown in full, an error too, becomes the stub (logged `Message band
  // source closed: <level> <text> (<source>)`, then `Message band stub:
  // <level> <latest text> (cleared)`); otherwise nothing changes.
  void closeSource(const QString& source);
  // What errors were about was put right (mitcad#2181,
  // MessageLog::resolve): an error about `subject`, or a subject within
  // it, goes from the band, shown in full or as the stub (logged `Message
  // band put right: <level> <text> (<subject>)`, then `Message band
  // cleared (put right)` when the band shows nothing now); otherwise
  // nothing changes.
  void resolve(const QString& subject);

signals:
  // What the band shows changed (another message, or the stub).
  void changed();

private:
  void toStub(const char* reason);
  void restartTimer();
  void logBandTime() const;
  // Logs the latest history entry's number with its message (mitcad#4011).
  void logEntryNumber() const;

  MessageLog m_log;
  QTimer m_timer; // the message shown in full: until it fades (not watched: it is long)
  bool m_pointerOver = false; // the message's text: it does not fade (setPointerOver)
  // The button of the latest message shown with one: its text and what the
  // button does (mitcad#1416). A message kept out of the band by the one
  // shown leaves them (mitcad#6426).
  QString m_actionText;
  QString m_actionTooltip;
  std::function<void()> m_actionRun;
  MessageButton m_lead; // its second button (mitcad#3617)
  void clearActions();
};

// The message band's content (Floating, mitcad#1042): a message in full,
// with its level's icon, word and colour role, the text wrapping to two
// lines before it is elided (the whole text in its tooltip) and a close
// button (×); or, once the message faded or was closed, the dimmed
// one-line stub of the latest message, which opens the history, with a
// close button of its own at the row's end (mitcad#5787, object name
// `messageStubClose`) that dismisses the stub (MessageCenter::dismissStub),
// or nothing when that is a routine notice (mitcad#3203). A right click on
// either offers Copy Message, and Copy File Path for one about a file
// (mitcad#7827, MessageMenu.hpp). Its object
// name is `messageBand`, its property `message` the text shown (in full or
// in the stub), its property `state` full, stub or none. Logged for the UI
// tests: `Message band close at x,y, …` (the full message's ×), `Message
// stub at x,y` and `Message stub close at x,y` (the stub's ×), in the
// window's coordinates, when they change.
class MessageBand : public QWidget {
  Q_OBJECT

public:
  explicit MessageBand(MessageCenter& center, QWidget* parent = nullptr);

  bool isStub() const { return m_center.log().shown() == MessageLog::Shown::Stub; }
  bool hasMessage() const { return m_center.log().shown() != MessageLog::Shown::None; }
  // The content height of the band showing a message in full: two lines
  // of text (the band keeps that room for the stub too, so that the cards
  // above it do not move).
  int fullHeight() const;
  // The width the band has (the layout's), less the card's margins: the
  // text wraps and the stub elides to it.
  void setAvailableWidth(int width);
  // The stub's place in the window's coordinates, for the history to open
  // above it.
  QRect stubRect() const;

signals:
  // The stub was clicked: the history opens.
  void historyRequested();
  // Its size or what it shows changed: placed again.
  void layoutChanged();
  // The pointer came over the message shown (in full or in the stub) about
  // `feature`, or left it (an empty uid; mitcad#1327: the view paints the
  // places of the feature's notices meanwhile); again when another message
  // takes the hovered one's place, with its feature or an empty uid
  // (mitcad#1609). `places`: the places a message about no feature names
  // itself (MessageEntry::places, mitcad#3273), painted instead; none
  // otherwise.
  void noticeHovered(const QString& feature, const QJsonArray& places);

protected:
  void changeEvent(QEvent* event) override;
  void contextMenuEvent(QContextMenuEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  void refresh();
  void fitText();
  void logPlaces();

  MessageCenter& m_center;
  QWidget* m_fullRow = nullptr;
  QLabel* m_icon = nullptr;
  QLabel* m_text = nullptr;
  QToolButton* m_action = nullptr; // the message's button (mitcad#1416)
  QToolButton* m_lead = nullptr;   // its second button, before it (mitcad#3617)
  QToolButton* m_close = nullptr;
  QWidget* m_stubRow = nullptr;          // the stub and its × (mitcad#5787)
  QToolButton* m_stub = nullptr;
  QToolButton* m_stubClose = nullptr;     // dismisses the stub (mitcad#5787)
  int m_width = 0;
  bool m_refreshing = false;
  QString m_loggedPlaces;
  QString m_loggedTextPlace;
  QString m_loggedActionPlace; // the button's (mitcad#1416)
  QString m_loggedLeadPlace;   // the second button's (mitcad#3617)
  QString m_loggedStubClosePlace; // the stub's × (mitcad#5787)
  // The text or the stub under the pointer, and the feature noticeHovered
  // gave last (mitcad#1609: a message shown in its place gives its own).
  QWidget* m_pointerOver = nullptr;
  NoticeHover m_noticeHover;
  void updateNoticeHover();
};

// The session's message history (mitcad#1042): a panel over the window,
// above what opened it (the band's stub, the Docked status bar's button),
// listing the messages newest first, each with its time, level icon and
// text. A message about a feature selects it when clicked; a message with
// details (mitcad#4397: a send's warnings) ends with Details… and opens
// them when clicked. It closes on Esc, on a click outside it and when a
// feature or details are chosen. A child widget
// of the window, not a popup: popups cannot grab the mouse in every test
// session (tools/ui-windows-lib.ps1).
//
// One row is the current one, the newest as it opens, and has the keyboard
// (mitcad#7827): the arrow keys, Home, End and the page keys move it, Enter
// does what a click does and the Copy key copies the row's whole message,
// ahead of the window's own Copy. A row whose text does not fit unfolds to
// the whole of it, wrapped, when clicked and folds the same way; one with a
// feature or details keeps its click and unfolds by its menu's Show Whole
// Message. A right click offers Copy Message, Copy All Messages (the rows
// listed) and Copy File Path (MessageMenu.hpp). Closed, it gives the
// keyboard back to what had it. Logged `Message history current row: <i>`
// when a key moves it, `Message history row <i> unfolded: <n> lines` and
// `Message history row <i> folded`, the places logged again after both.
//
// Logged: `Message history: <n> entries` when it opens, then each row's
// place `Message history row <i>: <level> <text> at x,y` (the newest is
// row 1; the first 50 rows; a row with details ends with ` (details)`
// before ` at`), `Message history: selected <uid>` for a row of a feature,
// `Message history: details of entry <n>` for a row with details,
// `Message history: closed`.
//
// Its list scrolls inside the panel (mitcad#5787, the clipped scroll bar on
// macOS): the panel stays within the room it has (the window, within its
// display's usable area), at least as high as its title and the list's
// smallest height, and the rows never make the list wider than the panel:
// each row's text gives way to the vertical scroll bar's room, measured
// with the row's own padding in the style in use (a transient bar that
// shows over the list covers no text). Logged once its rows are laid out:
// `Message history scroll bar: inside the panel|outside the panel, bar
// x,y wxh, panel x,y wxh, range 0-<max>` (the bar's rectangle, whole and
// not clipped, within the panel's frame) with `Message history scroll
// handle at x,y` and `Message history scroll track end at x,y` (the
// handle's middle and the far end of its track), or `Message history
// scroll bar: none` when the rows fit; `Message history scrolled to <value>
// of <max>` when the list scrolls (each change, once the events are
// handled), ending ` (the end)` or ` (the top)` there. It opens at its top,
// the newest message. Window coordinates throughout.
//
// The warning history (mitcad#4510, Show Warning History in the context
// menus while Preferences › Display › Warnings at cursor is on) is one of
// Scope::Warnings: titled Warnings, it lists only the warnings and the
// actions refused (MessageLog::warningHistory), newest first. It is a small
// frameless tool window of its own over the main window (not a popup, which
// would grab the mouse), so that it opens at the point of the right click
// (openNear) on that display, a detached Timeline's on another one too, at
// most 520 px wide, and moves when its header is dragged, always within
// that display's usable area; a click in another application closes it
// too. Logged as above with `Warning history` for `Message history` (its
// opening also with its frame: `Warning history: <n> entries at x,y wxh`),
// and `Warning history moved to x,y` after a drag.
class MessageHistory : public QFrame {
  Q_OBJECT

public:
  enum class Scope { All, Warnings };

  MessageHistory(const MessageCenter& center, QWidget* window, Scope scope = Scope::All);

  // Opens it above `anchor` (in the window's coordinates); `opener` is the
  // control that opened it (a click on it is not a click outside).
  void open(const QRect& anchor, QWidget* opener);
  // Opens it with its header at `global` (Scope::Warnings), on the display
  // there (else `host`'s).
  void openNear(const QPoint& global, QWidget* host);
  void dismiss();

signals:
  void featureChosen(const QString& uid);
  // A row with details was clicked (mitcad#4397): the window shows them.
  void detailsChosen(const mitcad::MessageDetails& details);

protected:
  bool event(QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void contextMenuEvent(QContextMenuEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;
  void mousePressEvent(QMouseEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;

private:
  // A row and its message as it was when the history opened.
  struct Row {
    QToolButton* button = nullptr;
    MessageEntry entry;
    int room = 0;          // the width its text has
    bool foldable = false; // its text does not fit on one line
    bool whole = false;    // unfolded (mitcad#7827)
  };
  void fill();
  // The row's text, folded or whole, with its tooltip.
  void showRowText(const Row& row);
  // The row that has the keyboard; `intoView`: scrolled to.
  void setCurrent(int index, bool intoView);
  // What a click on the row or Enter does.
  void activateRow(int index);
  void toggleWhole(int index);
  // Whether the history takes the key, and what the key does.
  bool takesKey(const QKeyEvent& key) const;
  bool handleKey(const QKeyEvent& key);
  // The keyboard to the current row, and back to what had it before.
  void takeKeyboard();
  void returnKeyboard();
  void reveal(const QWidget* row);
  // Its height for the rows as they are now, its bottom edge kept (the top
  // edge of the warning history's window).
  void refit();
  void logRows();
  // The entries it lists: all, or the warning history's.
  std::vector<const MessageEntry*> listed() const;
  // The part of its window it stays in (the window's, within its display's
  // usable area), in the window's coordinates.
  QRect usableArea() const;
  // Fills it, sizes it to its rows at `wide` px and shows it at x,y (the
  // window's coordinates) within usableArea().
  void present(int x, int y, int wide);
  // Its height for its rows at the present width, at most `most` and at
  // least its title with the list's smallest height (mitcad#5787).
  int fittedHeight(int most) const;
  // The scroll bar's place and whether it is whole within the panel
  // (mitcad#5787), logged with the rows; `tries`: the turns it waited for
  // the bar to show.
  void logScrollBar(int tries = 0);
  QString logName() const;

  const MessageCenter& m_center;
  Scope m_scope = Scope::All;
  // A drag of the header (Scope::Warnings): the press's offset in it.
  std::optional<QPoint> m_dragOffset;
  // The usable area of the display it opened on (Scope::Warnings, a window
  // of its own), in global coordinates.
  QRect m_screenArea;
  QLabel* m_title = nullptr;
  QScrollArea* m_scroll = nullptr;
  QWidget* m_rows = nullptr;
  QVBoxLayout* m_rowsLayout = nullptr;
  std::vector<Row> m_shown;
  int m_current = -1; // in m_shown
  QPointer<QWidget> m_keyboardBefore; // what had the keyboard as it opened
  QPointer<QWidget> m_opener;
  bool m_scrollLogPending = false; // `Message history scrolled to …` (mitcad#5787)
};

} // namespace mitcad
