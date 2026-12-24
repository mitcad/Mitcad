// SPDX-License-Identifier: MIT
#pragma once

#include <algorithm>

#include <QAbstractButton>
#include <QBoxLayout>
#include <QEvent>
#include <QLabel>
#include <QMouseEvent>
#include <QPointer>
#include <QString>

namespace mitcad {

// A check box's text that wraps at its place's width (InputDef::textWraps,
// mitcad#4700; the Sketch Palette's Project Body References as
// Construction, mitcad#5897): a click on it toggles the box beside it, as a
// click on a check box's own text does.
//
// The box is centred on the text's first line (mitcad#5437, GitHub
// mitcad/Mitcad#1735; docs/ui-conventions.md §18), not on the whole
// wrapped text and not at its top: the text is drawn from the top of the
// label, and whichever of the two is lower than the other is moved down by
// half the difference (the box through `boxColumn`'s top margin, the text
// through its own), again when the font or the style changes.
class WrappedCheckText : public QLabel {
public:
  WrappedCheckText(const QString& text, QAbstractButton* box, QBoxLayout* boxColumn)
      : QLabel(text), m_box(box), m_boxColumn(boxColumn) {
    setTextFormat(Qt::PlainText);
    setWordWrap(true);
    setAlignment(Qt::AlignLeft | Qt::AlignTop);
    alignWithBox();
  }

  // The top margins that put the box's centre on the first line's centre.
  void alignWithBox() {
    if (m_box == nullptr || m_boxColumn == nullptr) {
      return;
    }
    const int line = fontMetrics().height();
    const int box = m_box->sizeHint().height();
    const int boxTop = std::max(0, (line - box) / 2);
    const int textTop = std::max(0, (box - line) / 2);
    if (m_boxColumn->contentsMargins().top() != boxTop) {
      m_boxColumn->setContentsMargins(0, boxTop, 0, 0);
    }
    if (contentsMargins().top() != textTop) {
      setContentsMargins(0, textTop, 0, 0);
    }
  }

protected:
  bool event(QEvent* event) override {
    const bool done = QLabel::event(event);
    if (event->type() == QEvent::Polish || event->type() == QEvent::FontChange ||
        event->type() == QEvent::StyleChange) {
      alignWithBox();
    }
    return done;
  }

  void mouseReleaseEvent(QMouseEvent* event) override {
    if (event->button() == Qt::LeftButton && rect().contains(event->position().toPoint()) && m_box != nullptr &&
        m_box->isEnabled()) {
      m_box->click();
    }
    QLabel::mouseReleaseEvent(event);
  }

private:
  QPointer<QAbstractButton> m_box;
  QPointer<QBoxLayout> m_boxColumn;
};

} // namespace mitcad
