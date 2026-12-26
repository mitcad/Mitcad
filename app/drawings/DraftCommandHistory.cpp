// SPDX-License-Identifier: MIT
#include "drawings/DraftCommandHistory.hpp"

#include <QApplication>
#include <QCoreApplication>
#include <QDebug>
#include <QEvent>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QPlainTextEdit>
#include <QScrollBar>
#include <QTextCursor>
#include <QToolButton>
#include <QVBoxLayout>

#include <algorithm>

#include "drawings/DraftCommandLine.hpp"
#include "drawings/DraftTypedKey.hpp"
#include "framework/GlassCard.hpp"
#include "framework/Icons.hpp"
#include "framework/UiSizes.hpp"

namespace mitcad {

namespace {

// Its size where the drawing area has the room, and the close button's, as
// the message history's and the message band's.
constexpr int kWidth = 560;
constexpr int kHeight = 240;
constexpr int kCloseIconSize = 16;
constexpr int kCloseButtonSize = 24;

} // namespace

DraftCommandHistory::DraftCommandHistory(DraftCommandLine* line, const QList<QWidget*>& areas, int edge,
                                         QWidget* parent)
    : QFrame(parent), line_(line), edge_(edge) {
  setObjectName(QStringLiteral("draft_command_history"));
  setAccessibleName(tr("Command History"));
  // The message history's look: a panel that lies over the window in both
  // layouts.
  setFrameShape(QFrame::StyledPanel);
  setAutoFillBackground(true);
  setBackgroundRole(QPalette::Base);
  // Its clicks and wheel turns are not the drawing's.
  setAttribute(Qt::WA_NoMousePropagation);
  auto* column = new QVBoxLayout(this);
  column->setContentsMargins(8, 8, 8, 8);
  column->setSpacing(6);
  auto* header = new QHBoxLayout;
  header->setContentsMargins(0, 0, 0, 0);
  auto* title = new QLabel(tr("Command History"), this);
  QFont bold = title->font();
  bold.setBold(true);
  title->setFont(bold);
  header->addWidget(title, 1);
  close_ = new QToolButton(this);
  close_->setObjectName(QStringLiteral("draft_command_history_close"));
  setFlatCardButton(close_);
  close_->setToolButtonStyle(Qt::ToolButtonIconOnly);
  close_->setIcon(themeIcon(QStringLiteral("dismiss")));
  close_->setIconSize(uiIconSize(kCloseIconSize, kCloseIconSize));
  close_->setFixedSize(uiRoomSize(kCloseButtonSize), uiRoomSize(kCloseButtonSize));
  close_->setAccessibleName(tr("Close"));
  close_->setToolTip(
      tr("Closes the command history (%1)").arg(QKeySequence(Qt::Key_Escape).toString(QKeySequence::NativeText)));
  close_->setFocusPolicy(Qt::NoFocus);
  connect(close_, &QToolButton::clicked, this, [this] { setOpen(false, QStringLiteral("close button")); });
  header->addWidget(close_);
  column->addLayout(header);

  text_ = new QPlainTextEdit(this);
  text_->setObjectName(QStringLiteral("draft_command_history_text"));
  text_->setAccessibleName(tr("Command History"));
  text_->setFrameShape(QFrame::NoFrame);
  text_->setReadOnly(true);
  // Selected with the mouse and with the keys.
  text_->setTextInteractionFlags(Qt::TextSelectableByMouse | Qt::TextSelectableByKeyboard);
  text_->setPlaceholderText(tr("No commands yet in this session."));
  text_->setMaximumBlockCount(DraftCommandLine::kHistoryLines);
  // What the user typed, whatever it looks like (VisibleTextGuard).
  text_->setProperty("mitcadLogText", true);
  text_->installEventFilter(this);
  column->addWidget(text_, 1);
  hide();

  append(line_->historyLines());
  connect(line_, &DraftCommandLine::historyAdded, this, &DraftCommandHistory::append);
  connect(line_->historyButton(), &QToolButton::clicked, this,
          [this] { setOpen(!isOpen(), QStringLiteral("button")); });
  line_->installEventFilter(this);
  line_->field()->installEventFilter(this);
  for (QWidget* area : areas) {
    if (area != nullptr) {
      areas_.append(area);
      area->installEventFilter(this);
    }
  }
}

QString DraftCommandHistory::shownText() const {
  return text_->toPlainText();
}

void DraftCommandHistory::append(const QStringList& lines) {
  // A text scrolled to its end stays there, a selection stays as it is.
  for (const QString& line : lines) {
    text_->appendPlainText(line);
  }
}

void DraftCommandHistory::setOpen(bool open, const QString& by) {
  if (open != isOpen()) {
    if (open) {
      returnTo_ = QApplication::focusWidget();
      if (returnTo_ == nullptr) {
        returnTo_ = window()->focusWidget(); // the window is not active
      }
      place();
      show();
      raise();
      // The newest lines, the caret after them.
      text_->moveCursor(QTextCursor::End);
      text_->verticalScrollBar()->setValue(text_->verticalScrollBar()->maximum());
      text_->setFocus(Qt::OtherFocusReason);
    } else {
      // The keys back to where they were, before Qt gives them to the next
      // widget of the window.
      const QWidget* focus = window()->focusWidget();
      if (focus != nullptr && isAncestorOf(focus)) {
        QWidget* back = returnTo_ != nullptr && returnTo_->isVisible() && !isAncestorOf(returnTo_)
                            ? returnTo_.data()
                            : line_->field();
        if (back->isVisible()) {
          back->setFocus(Qt::OtherFocusReason);
        }
      }
      returnTo_.clear();
      hide();
    }
    // For the UI tests.
    qDebug().noquote() << (open ? QStringLiteral("Drafting command history opened by %1: %2 lines")
                                      .arg(by)
                                      .arg(line_->historyLines().size())
                                : QStringLiteral("Drafting command history closed by %1").arg(by));
  }
  // The button checks itself as it is clicked: as the panel is now.
  line_->historyButton()->setChecked(isOpen());
}

void DraftCommandHistory::place() {
  const QWidget* area = nullptr;
  for (const QPointer<QWidget>& candidate : areas_) {
    if (candidate != nullptr && !candidate->isHidden()) {
      area = candidate;
      break;
    }
  }
  if (area == nullptr || parentWidget() == nullptr) {
    return;
  }
  const QRect room = QRect(area->mapTo(parentWidget(), QPoint(0, 0)), area->size())
                         .adjusted(edge_, edge_, -edge_, -edge_);
  if (!room.isValid()) {
    return;
  }
  const int wide = std::min(room.width(), uiRoomSize(kWidth));
  const int tall = std::min(room.height(), uiRoomSize(kHeight));
  setGeometry(room.left(), room.bottom() + 1 - tall, wide, tall);
}

bool DraftCommandHistory::takeKey(QObject* watched, QEvent* event) {
  auto* key = static_cast<QKeyEvent*>(event);
  const bool pressed = event->type() == QEvent::KeyPress;
  Qt::KeyboardModifiers modifiers = key->modifiers();
  modifiers.setFlag(Qt::KeypadModifier, false);
  const bool plain = modifiers == Qt::NoModifier;
  const bool inText = watched == text_;

  if (plain && key->key() == Qt::Key_F2) {
    // Taken: no shortcut of the window's runs with it.
    event->accept();
    if (pressed && !key->isAutoRepeat()) {
      setOpen(!isOpen(), QStringLiteral("F2"));
    }
    return true;
  }
  if (plain && key->key() == Qt::Key_Escape && isOpen()) {
    // In the text, and in the command line's field while it has nothing
    // else to end or empty; in the drawing area Esc is the drawing's.
    const bool idleField = watched == line_->field() && line_->runningCommand().isEmpty() &&
                           line_->field()->text().isEmpty();
    if (inText || idleField) {
      event->accept();
      if (pressed) {
        setOpen(false, QStringLiteral("Esc"));
      }
      return true;
    }
  }
  if (!inText) {
    return false;
  }
  // Undo and Redo are the window's (mitcad#6791): the text is read-only and
  // has nothing of its own to take back.
  if (line_->isHistoryStep(key)) {
    event->ignore();
    return true;
  }
  // The text's own keys, before a shortcut of the window's on the same keys
  // (Copy is the drawing's too).
  if (key->matches(QKeySequence::Copy) || key->matches(QKeySequence::SelectAll)) {
    event->accept();
    if (pressed) {
      if (key->matches(QKeySequence::Copy)) {
        text_->copy();
      } else {
        text_->selectAll();
      }
    }
    return true;
  }
  // A character typed is the command line's, as in the drawing area (not
  // Space, which would run the last command again where a text scrolls).
  if (drawings::isDraftTypedKey(key->modifiers(), key->text()) && key->key() != Qt::Key_Space) {
    event->accept();
    if (pressed) {
      QLineEdit* field = line_->field();
      field->setFocus(Qt::OtherFocusReason);
      QCoreApplication::sendEvent(field, event);
    }
    return true;
  }
  return false;
}

bool DraftCommandHistory::eventFilter(QObject* watched, QEvent* event) {
  switch (event->type()) {
  case QEvent::ShortcutOverride:
  case QEvent::KeyPress:
    if (watched != line_ && takeKey(watched, event)) {
      return true;
    }
    break;
  case QEvent::Hide:
    // The drawing closed: the panel does not wait for the next one. A
    // design's tab left keeps it as it is. (Not a line being destroyed,
    // which is a plain widget by then.)
    if (qobject_cast<DraftCommandLine*>(watched) != nullptr && isOpen() &&
        (line_->isHidden() || (parentWidget() != nullptr && parentWidget()->isHidden()))) {
      setOpen(false, QStringLiteral("the drawing"));
    }
    break;
  case QEvent::Move:
  case QEvent::Resize:
  case QEvent::Show:
    if (watched != line_ && watched != line_->field() && watched != text_ && isOpen()) {
      place();
    }
    break;
  default:
    break;
  }
  return QFrame::eventFilter(watched, event);
}

} // namespace mitcad
