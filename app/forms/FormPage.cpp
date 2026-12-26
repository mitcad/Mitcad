// SPDX-License-Identifier: MIT
#include "FormPage.hpp"

#include <algorithm>

#include <QResizeEvent>
#include <QScrollBar>
#include <QVBoxLayout>
#include <QWidget>

namespace mitcad {
namespace {

constexpr int kMargin = 12;
// Little under the last row: a low window would otherwise scroll for the
// margin alone (mitcad#2691); the bottom row's spacing follows anyway.
constexpr int kMarginUnder = 4;

} // namespace

FormPage::FormPage(QWidget* form, QWidget* parent) : QScrollArea(parent) {
  setWidgetResizable(true);
  setFrameShape(QFrame::NoFrame);
  setVerticalScrollBarPolicy(Qt::ScrollBarAsNeeded);
  auto* holder = new QWidget;
  holder->setObjectName(QStringLiteral("parametersFormHolder"));
  m_layout = new QVBoxLayout(holder);
  m_layout->setContentsMargins(kMargin, kMargin, kMargin, kMarginUnder);
  m_layout->addWidget(form, 0, Qt::AlignTop);
  m_layout->addStretch(1);
  setWidget(holder);
}

int FormPage::neededHeight() const {
  return m_layout->hasHeightForWidth() ? m_layout->totalHeightForWidth(viewport()->width())
                                       : m_layout->totalMinimumSize().height();
}

QString FormPage::scrollBarText() const {
  return QStringLiteral("%1: needs %2 px of %3 px")
      .arg(verticalScrollBar()->isVisible() ? QStringLiteral("shown") : QStringLiteral("hidden"))
      .arg(neededHeight())
      .arg(viewport()->height());
}

// The view's resizes come here, also as the bar comes or goes. The margin
// first: the scroll area then lays the form out once, at its lasting width.
void FormPage::resizeEvent(QResizeEvent* event) {
  keepBarRoom();
  QScrollArea::resizeEvent(event);
}

void FormPage::keepBarRoom() {
  // What the bar takes of the view now: nothing while it is hidden, or
  // where the style draws it over the view.
  const int taken = std::max(0, maximumViewportSize().width() - viewport()->width());
  const int room = std::max(0, verticalScrollBar()->sizeHint().width() - taken);
  m_layout->setContentsMargins(kMargin, kMargin, kMargin + room, kMarginUnder);
}

} // namespace mitcad
