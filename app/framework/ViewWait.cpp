// SPDX-License-Identifier: MIT
#include "ViewWait.hpp"

#include <algorithm>
#include <utility>

#include <QApplication>
#include <QDebug>
#include <QEvent>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QMouseEvent>

#include "BusyMark.hpp"
#include "PointerNotice.hpp"

namespace mitcad {
namespace {

// The room between the card and the row it stands beside, or the view's edge.
constexpr int kGap = 12;

// "0:07", "1:23".
QString clockText(qint64 ms) {
  const qint64 seconds = ms / 1000;
  return QStringLiteral("%1:%2").arg(seconds / 60).arg(seconds % 60, 2, 10, QLatin1Char('0'));
}

} // namespace

ViewWait::ViewWait(QWidget* window, QWidget* view, Navigates navigates, RowOf rowOf)
    : GlassCard(window), m_window(window), m_view(view), m_navigates(std::move(navigates)), m_rowOf(std::move(rowOf)) {
  setObjectName(QStringLiteral("viewWait"));
  auto* row = new QWidget(this);
  auto* layout = new QHBoxLayout(row);
  layout->setContentsMargins(0, 0, 0, 0);
  m_mark = new BusyMark(row);
  m_name = new QLabel(row);
  m_name->setTextFormat(Qt::PlainText);
  m_time = new QLabel(row);
  // As wide with the longest time as with the first: the card stays put.
  m_time->setMinimumWidth(m_time->fontMetrics().horizontalAdvance(QStringLiteral("00:00")));
  m_time->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
  m_cancel = new CapsuleButton(tr("Cancel"), false, row);
  m_cancel->setFocusPolicy(Qt::NoFocus);
  connect(m_cancel, &QToolButton::clicked, this, &ViewWait::requestCancel);
  layout->addWidget(m_mark);
  layout->addWidget(m_name);
  layout->addWidget(m_time);
  layout->addWidget(m_cancel);
  setContent(row, QMargins(12, 6, 8, 6));
  qApp->installEventFilter(this);
}

ViewWait::~ViewWait() { qApp->removeEventFilter(this); }

void ViewWait::showProgress(const QString& stage, const JobProgress& progress, qint64 elapsedMs) {
  QString name = QString::fromUtf8(progress.feature.data(), static_cast<qsizetype>(progress.feature.size()));
  if (name.isEmpty()) {
    name = stage;
  } else if (progress.total > 1) {
    name = tr("%1 (%2 of %3)")
               .arg(name)
               .arg(static_cast<qulonglong>(std::min(progress.position + 1, progress.total)))
               .arg(static_cast<qulonglong>(progress.total));
  }
  m_mark->setBusy(stage);
  m_name->setText(m_cancelling ? tr("Canceling…") : name);
  m_time->setText(clockText(elapsedMs));
  place(m_rowOf ? m_rowOf(progress) : QRect());
}

void ViewWait::place(const QRect& row) {
  if (!m_window || !m_view) {
    return;
  }
  const QRect view(m_view->mapTo(m_window.data(), QPoint(0, 0)), m_view->size());
  const QSize size = sizeHint();
  // Beside its row, at the same height; without one at the view's lower left.
  QPoint at(view.left() + kGap, view.bottom() - size.height() - 4 * kGap);
  if (!row.isEmpty()) {
    at = m_window->mapFromGlobal(QPoint(row.right() + 1 + kGap, row.center().y() - size.height() / 2));
  }
  at.setX(std::clamp(at.x(), view.left(), std::max(view.left(), view.right() - size.width())));
  at.setY(std::clamp(at.y(), view.top(), std::max(view.top(), view.bottom() - size.height())));
  const QRect slot(at, size);
  const bool moved = slot != this->slot();
  if (moved) {
    setSlot(slot);
  }
  if (!isShown()) {
    show();
  }
  raise();
  if (moved) {
    // (For the UI tests.)
    const QPoint cancel = mapToHost(m_cancel, m_cancel->rect().center());
    qDebug().noquote() << QStringLiteral("Progress card at %1,%2 %3x%4, its Cancel at %5,%6")
                              .arg(slot.x())
                              .arg(slot.y())
                              .arg(slot.width())
                              .arg(slot.height())
                              .arg(cancel.x())
                              .arg(cancel.y());
  }
}

bool ViewWait::eventFilter(QObject* watched, QEvent* event) {
  // Widgets only: a window's event goes on to the widget it is for, which
  // comes here again.
  auto* widget = qobject_cast<QWidget*>(watched);
  return (widget != nullptr && dropped(widget, event)) || GlassCard::eventFilter(watched, event);
}

bool ViewWait::dropped(QWidget* widget, QEvent* event) {
  if (!m_window || !m_view || widget == this || isAncestorOf(widget)) {
    return false;
  }
  // A design's other windows (Parameters, a floated panel, the Timeline in
  // its own window) wait with it, as a modal dialog would have them. Another
  // document window goes on as it is.
  if (!belongsToWindow(widget, m_window->window())) {
    return false;
  }
  const bool inView = widget == m_view || m_view->isAncestorOf(widget);
  switch (event->type()) {
  case QEvent::MouseButtonPress:
  case QEvent::MouseButtonDblClick: {
    const auto* press = static_cast<QMouseEvent*>(event);
    if (widget == m_view && (m_dragging || m_navigates(press->position().toPoint(), press->button(), press->modifiers()))) {
      m_dragging = true;
      return false;
    }
    return true;
  }
  case QEvent::MouseMove:
    return static_cast<QMouseEvent*>(event)->buttons() != Qt::NoButton && !m_dragging;
  case QEvent::MouseButtonRelease: {
    // (A press from before the card goes to its end.)
    if (static_cast<QMouseEvent*>(event)->buttons() == Qt::NoButton) {
      m_dragging = false;
    }
    return false;
  }
  case QEvent::Wheel:
  case QEvent::NativeGesture:
  case QEvent::Gesture:
    return !inView;
  case QEvent::ShortcutOverride:
  case QEvent::KeyPress: {
    const auto* key = static_cast<QKeyEvent*>(event);
    if (key->key() == Qt::Key_Escape) {
      requestCancel();
    }
    // The keys that go with a button (Shift turns a pan into an orbit).
    const bool held = key->key() == Qt::Key_Shift || key->key() == Qt::Key_Control || key->key() == Qt::Key_Alt ||
                      key->key() == Qt::Key_Meta;
    if (held) {
      return false;
    }
    event->accept();
    return true;
  }
  case QEvent::Shortcut:
  case QEvent::ContextMenu:
  case QEvent::DragEnter:
  case QEvent::Drop:
  case QEvent::InputMethod:
    return true;
  default:
    // A close too: the window's own cancels the job and closes when it is
    // back (Exit in another window, the end of the user's session).
    return false;
  }
}

void ViewWait::requestCancel() {
  if (m_cancelling) {
    return;
  }
  m_cancelling = true;
  m_cancel->setEnabled(false);
  m_name->setText(tr("Canceling…"));
  emit cancelRequested();
}

} // namespace mitcad
