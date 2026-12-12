// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QFrame>
#include <QJsonArray>
#include <QObject>
#include <QPointer>
#include <QRect>
#include <QString>
#include <QTimer>
#include <QWidget>

#include "MessageButton.hpp"
#include "MessageLog.hpp"
#include "NoticeLevel.hpp"
#include "NoticePlaces.hpp"

class QLabel;
class QScrollArea;
class QToolButton;
class QVBoxLayout;

namespace mitcad {

// The window's messages (mitcad#1042, docs/ui-conventions.md "The message
// band"): the status line's messages at their levels, what the band shows
// of them and how long (MessageLog), and the session's history. One per
// window, for both layouts: the Floating message band shows it, the Docked
// status bar's history button opens its history.
//
// Logged for the UI tests: `Message band: <level> <text>` for each message,
// `Message band full: <level> <text>` when the band shows it in full and
// `Message band stub: <level> <text> (faded|closed|next command|cleared|withdrawn|put right)`
// when the band turns into the stub of the latest message (cleared: a
// cleared status line, or the source of the error closed, mitcad#1621),
// `Message band freed: <level> <text> (<the same reasons>)` instead when
// the latest message is a routine notice, which leaves no stub and frees
// the band's row (mitcad#3203, MessageLog::leavesStub), `Message band
// cleared (another design)` when another design empties it (mitcad#1174).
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
  // is no problem.
  void post(const QString& text, NoticeLevel level, const QString& feature = QString(),
            const QString& source = QString(), const QString& subject = QString(),
            const QJsonArray& places = QJsonArray(), const MessageDetails& details = MessageDetails());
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
  // Logs the latest history entry's number with its message (mitcad#4011).
  void logEntryNumber() const;

  MessageLog m_log;
  QTimer m_timer; // the message shown in full: until it fades (not watched: it is long)
  // The button of the latest message posted with one: its text and what
  // the button does (mitcad#1416).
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
// one-line stub of the latest message, which opens the history, or
// nothing when that is a routine notice (mitcad#3203). Its object
// name is `messageBand`, its property `message` the text shown (in full or
// in the stub), its property `state` full, stub or none.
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
  QToolButton* m_stub = nullptr;
  int m_width = 0;
  bool m_refreshing = false;
  QString m_loggedPlaces;
  QString m_loggedTextPlace;
  QString m_loggedActionPlace; // the button's (mitcad#1416)
  QString m_loggedLeadPlace;   // the second button's (mitcad#3617)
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
// Logged: `Message history: <n> entries` when it opens, then each row's
// place `Message history row <i>: <level> <text> at x,y` (the newest is
// row 1; the first 50 rows; a row with details ends with ` (details)`
// before ` at`), `Message history: selected <uid>` for a row of a feature,
// `Message history: details of entry <n>` for a row with details,
// `Message history: closed`.
class MessageHistory : public QFrame {
  Q_OBJECT

public:
  MessageHistory(const MessageCenter& center, QWidget* window);

  // Opens it above `anchor` (in the window's coordinates); `opener` is the
  // control that opened it (a click on it is not a click outside).
  void open(const QRect& anchor, QWidget* opener);
  void dismiss();

signals:
  void featureChosen(const QString& uid);
  // A row with details was clicked (mitcad#4397): the window shows them.
  void detailsChosen(const mitcad::MessageDetails& details);

protected:
  bool event(QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  void fill();
  void logRows();

  const MessageCenter& m_center;
  QLabel* m_title = nullptr;
  QScrollArea* m_scroll = nullptr;
  QWidget* m_rows = nullptr;
  QVBoxLayout* m_rowsLayout = nullptr;
  QPointer<QWidget> m_opener;
};

} // namespace mitcad
