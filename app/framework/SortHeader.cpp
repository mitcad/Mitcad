// SPDX-License-Identifier: MIT
#include "SortHeader.hpp"

#include <QAbstractItemModel>
#include <QAccessible>
#include <QAccessibleWidget>
#include <QFocusEvent>
#include <QKeyEvent>
#include <QPaintEvent>
#include <QPainter>
#include <QPen>
#include <QToolTip>

#include "Theme.hpp"
#include "UiSizes.hpp"

namespace mitcad {
namespace {

// A button that sorts: Qt has no interface of its own for a header with the
// keyboard, only a nameless pane.
class SortHeaderInterface : public QAccessibleWidget {
public:
  explicit SortHeaderInterface(SortHeader* header)
      : QAccessibleWidget(header, QAccessible::Button), m_header(header) {}

  // The columns are the list's own children.
  int childCount() const override { return 0; }
  QAccessibleInterface* child(int /*index*/) const override { return nullptr; }

  QString text(QAccessible::Text what) const override {
    return what == QAccessible::Description ? m_header->orderText() : QAccessibleWidget::text(what);
  }

  QStringList actionNames() const override {
    return QStringList{QAccessibleActionInterface::pressAction()} + QAccessibleWidget::actionNames();
  }
  void doAction(const QString& name) override {
    if (name == QAccessibleActionInterface::pressAction()) {
      m_header->sortNext();
    } else {
      QAccessibleWidget::doAction(name);
    }
  }

private:
  SortHeader* m_header;
};

QAccessibleInterface* sortHeaderFactory(const QString& className, QObject* object) {
  auto* header = className == QLatin1String("mitcad::SortHeader") ? qobject_cast<SortHeader*>(object) : nullptr;
  return header != nullptr ? new SortHeaderInterface(header) : nullptr;
}

void installSortHeaderFactory() {
  static bool installed = false;
  if (installed) return;
  installed = true;
  QAccessible::installFactory(&sortHeaderFactory);
}

} // namespace

SortHeader::SortHeader(int column, QWidget* parent) : QHeaderView(Qt::Horizontal, parent), m_column(column) {
  installSortHeaderFactory();
  setSectionsClickable(true);
  // As a tree's own header.
  setSectionsMovable(true);
  setDefaultAlignment(Qt::AlignLeft | Qt::AlignVCenter);
  setFocusPolicy(Qt::TabFocus);
  connect(this, &QHeaderView::sortIndicatorChanged, this, [this] {
    if (!QAccessible::isActive()) return;
    QAccessibleEvent changed(this, QAccessible::DescriptionChanged);
    QAccessible::updateAccessibility(&changed);
  });
}

void SortHeader::sortNext() {
  // As QHeaderView's click: the first order, the other one, then none when
  // the indicator can be cleared.
  if (sortIndicatorSection() != m_column) {
    setSortIndicator(m_column, Qt::AscendingOrder);
  } else if (sortIndicatorOrder() == Qt::AscendingOrder) {
    setSortIndicator(m_column, Qt::DescendingOrder);
  } else {
    setSortIndicator(isSortIndicatorClearable() ? -1 : m_column, Qt::AscendingOrder);
  }
}

QString SortHeader::orderText() const {
  if (sortIndicatorSection() != m_column) return tr("Not sorted");
  return sortIndicatorOrder() == Qt::AscendingOrder ? tr("Sorted A to Z") : tr("Sorted Z to A");
}

QRect SortHeader::columnRect() const {
  return QRect(sectionViewportPosition(m_column), 0, sectionSize(m_column), viewport()->height());
}

void SortHeader::keyPressEvent(QKeyEvent* event) {
  const int key = event->key();
  const bool plain = (event->modifiers() & ~Qt::KeypadModifier) == Qt::NoModifier;
  if (plain && (key == Qt::Key_Space || key == Qt::Key_Return || key == Qt::Key_Enter)) {
    event->accept();
    if (event->isAutoRepeat()) return;
    QToolTip::hideText();
    sortNext();
    return;
  }
  if (key == Qt::Key_Escape ||
      event->modifiers().testAnyFlags(Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier)) {
    event->ignore();
    return;
  }
  // Not on to the list, which would move its current row or, on Enter and
  // F2, act on it; nor to QAbstractItemView, which would search its rows.
  event->accept();
}

void SortHeader::focusInEvent(QFocusEvent* event) {
  // Not QAbstractItemView's, which looks for a current item to show.
  QWidget::focusInEvent(event);
  viewport()->update();
  if ((event->reason() != Qt::TabFocusReason && event->reason() != Qt::BacktabFocusReason) || model() == nullptr) {
    return;
  }
  const QRect column = columnRect();
  QToolTip::showText(viewport()->mapToGlobal(column.bottomLeft()),
                     model()->headerData(m_column, orientation(), Qt::ToolTipRole).toString(), viewport(), column);
}

void SortHeader::focusOutEvent(QFocusEvent* event) {
  QWidget::focusOutEvent(event);
  viewport()->update();
}

void SortHeader::paintEvent(QPaintEvent* event) {
  QHeaderView::paintEvent(event);
  if (!hasFocus() || isSectionHidden(m_column)) return;
  // The value fields' focus ring, as a card's settings button draws it: a
  // style's own frame for a header differs or is missing.
  constexpr double kRing = 1.5;
  constexpr double kInset = kRing / 2.0;
  QPainter painter(viewport());
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setPen(QPen(accentColor(surfacePalette(this)), kRing));
  painter.setBrush(Qt::NoBrush);
  painter.drawRoundedRect(QRectF(columnRect()).adjusted(kInset, kInset, -kInset, -kInset), kControlRadius,
                          kControlRadius);
}

} // namespace mitcad
