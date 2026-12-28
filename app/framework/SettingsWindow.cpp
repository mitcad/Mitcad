// SPDX-License-Identifier: MIT
#include "SettingsWindow.hpp"

#include <algorithm>
#include <vector>

#include <QCloseEvent>
#include <QDebug>
#include <QFrame>
#include <QGraphicsOpacityEffect>
#include <QHBoxLayout>
#include <QLabel>
#include <QListWidget>
#include <QPainter>
#include <QPainterPath>
#include <QPropertyAnimation>
#include <QShortcut>
#include <QShowEvent>
#include <QSignalBlocker>
#include <QStackedLayout>
#include <QStyle>
#include <QTimer>
#include <QToolButton>
#include <QVBoxLayout>
#include <QVariant>

#include "PreferencesPageLayout.hpp"
#include "PreferencesPageList.hpp"
#include "SettingsFullScreen.hpp"
#include "Theme.hpp"
#include "UiSizes.hpp"

namespace mitcad {

// QStackedLayout can use a hidden page's wrapped text when the visible
// page asks for its height at a particular width. Size Settings for the
// visible pane so showing an update notice does not resize it to another pane.
class SettingsPages : public QStackedLayout {
public:
  using QStackedLayout::QStackedLayout;

  QSize sizeHint() const override {
    const auto* page = itemAt(currentIndex());
    return page ? page->sizeHint() : QSize(0, 0);
  }

  QSize minimumSize() const override {
    const auto* page = itemAt(currentIndex());
    return page ? page->minimumSize() : QSize(0, 0);
  }

  bool hasHeightForWidth() const override {
    const auto* page = itemAt(currentIndex());
    return page && page->hasHeightForWidth();
  }

  int heightForWidth(int width) const override {
    const auto* page = itemAt(currentIndex());
    return page ? page->heightForWidth(width) : -1;
  }
};

// A button of the row: the icon above the name, a rounded tint behind it when
// the pane is the chosen one (the accent colour) or the pointer is over it.
// It paints with the palette of the moment, so it follows dark mode.
class PaneButton : public QToolButton {
public:
  explicit PaneButton(const QString& title, const QIcon& icon, QWidget* parent = nullptr) : QToolButton(parent) {
    setText(title);
    setIcon(icon);
    setCheckable(true);
    setFocusPolicy(Qt::NoFocus);
    setCursor(Qt::ArrowCursor);
  }

  QSize sizeHint() const override {
    const QFontMetrics metrics(labelFont());
    return QSize(std::max(72, metrics.horizontalAdvance(text()) + 24), 58);
  }

protected:
  void enterEvent(QEnterEvent* event) override {
    QToolButton::enterEvent(event);
    update();
  }
  void leaveEvent(QEvent* event) override {
    QToolButton::leaveEvent(event);
    update();
  }

  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    const QColor accent = accentColor(palette());
    QColor tint = palette().color(QPalette::ButtonText);
    if (isChecked()) {
      tint = accent;
      tint.setAlphaF(0.16f);
    } else if (underMouse()) {
      tint.setAlphaF(0.07f);
    } else {
      tint = Qt::transparent;
    }
    painter.setPen(Qt::NoPen);
    painter.setBrush(tint);
    painter.drawRoundedRect(QRectF(rect()).adjusted(2, 2, -2, -2), 9, 9);

    const QSize iconSize(24, 24);
    const qreal ratio = devicePixelRatioF();
    QPixmap pixmap = icon().pixmap(iconSize, ratio, isEnabled() ? QIcon::Normal : QIcon::Disabled);
    if (isChecked() && !pixmap.isNull()) {
      QPainter tinter(&pixmap);
      tinter.setCompositionMode(QPainter::CompositionMode_SourceIn);
      tinter.fillRect(QRectF(QPointF(0, 0), QSizeF(pixmap.size()) / pixmap.devicePixelRatio()), accent);
    }
    painter.drawPixmap(QRect(QPoint((width() - iconSize.width()) / 2, 7), iconSize), pixmap);

    painter.setFont(labelFont());
    painter.setPen(isChecked() ? accent : palette().color(QPalette::ButtonText));
    painter.drawText(QRect(0, 34, width(), 18), Qt::AlignHCenter | Qt::AlignVCenter, text());
  }

private:
  QFont labelFont() const {
    QFont f = font();
    f.setPointSizeF(std::max(9.0 * uiTextScale(), f.pointSizeF() - 1.0));
    return f;
  }
};

SettingsWindow::SettingsWindow(QWidget* parent, Selector selector)
    : QWidget(parent, Qt::Window), m_fullScreen(new SettingsFullScreen(this)) {
  setAttribute(Qt::WA_DeleteOnClose);
  auto* pages = new QWidget;
  m_pages = new SettingsPages(pages);
  auto* layout = new QVBoxLayout(this);
  // The window takes the size of the chosen pane, and cannot be resized.
  layout->setSizeConstraint(QLayout::SetFixedSize);
  if (selector == Selector::PageList) {
    layout->setContentsMargins(12, 12, 12, 12);
    auto* row = new QHBoxLayout;
    m_list = new QListWidget;
    m_list->setObjectName(QStringLiteral("preferencesPages"));
    m_list->setSpacing(2);
    m_list->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    // The list at the top of its column, under the search field (mitcad#2074).
    m_listColumn = new QVBoxLayout;
    m_listColumn->addWidget(m_list);
    m_listColumn->addStretch(1);
    row->addLayout(m_listColumn);
    row->addWidget(pages, 1);
    layout->addLayout(row);
    // A row is a pane's, or a group's heading (mitcad#5812), which cannot be
    // chosen.
    connect(m_list, &QListWidget::currentRowChanged, this, [this](int row) {
      const int pane = preferencesPageOfRow(m_list, row);
      if (pane >= 0) showPane(pane);
    });
  } else {
    layout->setContentsMargins(0, 0, 0, 0);
    layout->setSpacing(0);

    m_header = new QWidget;
    auto* row = new QHBoxLayout(m_header);
    row->setContentsMargins(12, 8, 12, 8);
    row->setSpacing(4);
    row->addStretch(1);
    row->addStretch(1);
    layout->addWidget(m_header);
    auto* line = new QFrame;
    line->setFrameShape(QFrame::HLine);
    line->setFrameShadow(QFrame::Sunken);
    layout->addWidget(line);
    layout->addWidget(pages);
  }

  // The footer under the pane (mitcad#1479): a quiet note that a change was
  // saved, at the right, where it covers nothing. Its row keeps its height
  // while the note is empty, so the window does not change size.
  m_savedNote = new QLabel;
  m_savedNote->setObjectName(QStringLiteral("settingsSavedNote"));
  m_savedNote->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
  setRoleStyleSheet(m_savedNote, ColorRole::TextSecondary); // quiet, not greyed (mitcad#6413)
  m_savedNote->setProperty("noteShown", false);
  m_savedOpacity = new QGraphicsOpacityEffect(m_savedNote);
  m_savedOpacity->setOpacity(0.0);
  m_savedNote->setGraphicsEffect(m_savedOpacity);
  m_footer = new QHBoxLayout;
  // The pane's own margins at the sides (addPane), so that the note ends
  // where the pane's controls do; below it the window's margin.
  m_footer->setContentsMargins(24, 0, 24, selector == Selector::IconRow ? 12 : 0);
  m_footer->addWidget(m_savedNote, 1);
  layout->addLayout(m_footer);
  m_savedFade = new QPropertyAnimation(m_savedOpacity, "opacity", this);
  connect(m_savedFade, &QPropertyAnimation::finished, this, [this] {
    if (m_savedOpacity->opacity() <= 0.0) {
      m_savedNote->clear();
      m_savedNote->setProperty("noteShown", false);
      qDebug().noquote() << QStringLiteral("Settings: saved note faded");
    }
  });
  m_savedHold = new QTimer(this);
  m_savedHold->setSingleShot(true);
  m_savedHold->setInterval(3000);
  connect(m_savedHold, &QTimer::timeout, this, &SettingsWindow::fadeSavedNote);

  // Cmd+W (Ctrl+W elsewhere) closes the window, not the document.
  auto* close = new QShortcut(QKeySequence::Close, this);
  close->setContext(Qt::WindowShortcut);
  connect(close, &QShortcut::activated, this, &QWidget::close);
}

SettingsWindow::~SettingsWindow() { m_fullScreen->beforeHidden(); }

void SettingsWindow::beforeShowAgain() { m_fullScreen->beforeShowAgain(); }

void SettingsWindow::setVisible(bool visible) {
  if (!visible) {
    m_fullScreen->beforeHidden();
  }
  QWidget::setVisible(visible);
  if (visible) {
    m_fullScreen->afterShown();
  }
}

void SettingsWindow::addPane(const QString& title, const QIcon& icon, QWidget* page) {
  page->setProperty("nativePaneTitle", title);
  // A pane in a scroll area of its own, limited by setMostHeight (fitPanes);
  // by its pane's index. dynamic_cast: the class has no Q_OBJECT.
  m_paneScrolls.push_back(dynamic_cast<PreferencesPageScroll*>(page));
  if (m_list != nullptr) {
    // The pane's row with its icon and its index (mitcad#5812).
    addPreferencesPageRow(m_list, title, icon, m_pages->count());
    fitList();
  } else {
    const int index = int(m_buttons.size());
    auto* button = new PaneButton(title, icon);
    m_buttons.push_back(button);
    // Before the stretch at the end.
    auto* row = static_cast<QHBoxLayout*>(m_header->layout());
    row->insertWidget(row->count() - 1, button);
    connect(button, &QToolButton::clicked, this, [this, index] { showPane(index); });
  }

  // Margins of the pane; the stack is as large as its current page only.
  auto* frame = new QWidget;
  frame->setProperty("nativePaneTitle", title);
  // The native selector shows the same icon above the name (mitcad#971).
  frame->setProperty("nativePaneIcon", QVariant::fromValue(icon));
  auto* inner = new QVBoxLayout(frame);
  inner->setContentsMargins(24, 20, 24, 20);
  inner->addWidget(page);
  m_pages->addWidget(frame);
}

void SettingsWindow::addGroupHeading(const QString& title) {
  if (m_list == nullptr) {
    return; // the row of buttons has no headings
  }
  addPreferencesHeading(m_list, title);
  fitList();
}

void SettingsWindow::fitList() {
  // As wide as its entries with a search's count ("Display (12)",
  // mitcad#2074), with room for a scroll bar; as high as its rows, up to
  // what leaves the window within kPreferencesFitHeight with the search
  // field and the footer (mitcad#5812: the groups' headings made the list
  // longer), then it scrolls.
  ensurePolished();
  const int count = m_list->fontMetrics().horizontalAdvance(QStringLiteral(" (99)"));
  m_list->setFixedWidth(m_list->sizeHintForColumn(0) + count + 2 * m_list->spacing() + 2 * m_list->frameWidth() +
                        m_list->style()->pixelMetric(QStyle::PM_ScrollBarExtent, nullptr, m_list) +
                        m_list->fontMetrics().averageCharWidth());
  int rows = 0;
  for (int row = 0; row < m_list->count(); ++row) {
    rows += m_list->sizeHintForRow(row) + 2 * m_list->spacing();
  }
  const int most = kPreferencesFitHeight - 140;
  m_list->setFixedHeight(std::min(most, rows + 2 * m_list->frameWidth() + 2 * m_list->spacing()));
}

void SettingsWindow::showPane(int index) {
  if (m_list != nullptr && preferencesCurrentPage(m_list) != index) {
    const QSignalBlocker quiet(m_list);
    m_list->setCurrentRow(preferencesRowOfPage(m_list, index));
  }
  for (int i = 0; i < m_pages->count(); ++i) {
    if (std::size_t(i) < m_buttons.size()) m_buttons[std::size_t(i)]->setChecked(i == index);
  }
  m_pages->setCurrentIndex(index);
  m_pages->invalidate();
  layout()->invalidate();
  layout()->activate();
}

void SettingsWindow::setSearchField(QWidget* field) {
  if (m_listColumn == nullptr || field == nullptr) {
    return;
  }
  m_search = field;
  m_listColumn->insertWidget(0, field);
}

int SettingsWindow::currentPane() const { return m_pages->currentIndex(); }

void SettingsWindow::addFooterButton(QWidget* button) {
  // Before the note, which takes the rest of the row.
  m_footer->insertWidget(m_footer->indexOf(m_savedNote), button);
}

void SettingsWindow::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  // The note's row is as tall as a line of its text, empty or not.
  m_savedNote->setMinimumHeight(m_savedNote->fontMetrics().height());
  // The sizes the layout took before the widgets were polished (the
  // platform's font) were not the final ones.
  layout()->invalidate();
  layout()->activate();
  fitPanes();
  // Not when the system shows it again (out of the Dock).
  if (!event->spontaneous()) {
    m_fullScreen->beforeShown();
  }
}

void SettingsWindow::fitPanes() {
  if (m_mostHeight <= 0) {
    return;
  }
  // The panes in a scroll area of their own (PreferencesPageScroll), at
  // their own heights first; the tallest shown to measure what the window
  // needs besides its pane (the margins, the footer, a page list taller
  // than a short pane).
  std::vector<PreferencesPageScroll*> scrolls;
  int tallest = -1;
  int tallestHeight = -1;
  for (int i = 0; i < int(m_paneScrolls.size()); ++i) {
    PreferencesPageScroll* scroll = m_paneScrolls[std::size_t(i)];
    if (scroll == nullptr) {
      continue;
    }
    scroll->setMostHeight(QWIDGETSIZE_MAX);
    scrolls.push_back(scroll);
    const int height = scroll->sizeHint().height();
    if (height > tallestHeight) {
      tallestHeight = height;
      tallest = i;
    }
  }
  if (scrolls.empty()) {
    return;
  }
  const int shown = currentPane();
  showPane(tallest);
  const PreferencesPageScroll* measured = m_paneScrolls[std::size_t(tallest)];
  const int around = std::max(0, sizeHint().height() - measured->sizeHint().height());
  for (PreferencesPageScroll* scroll : scrolls) {
    scroll->setMostHeight(m_mostHeight - around);
  }
  showPane(shown);
}

QString SettingsWindow::savedNoteText() {
  return tr("Changes are saved automatically");
}

void SettingsWindow::noteSaved() {
  m_savedNote->setText(savedNoteText());
  // A property change also tells the native frontend's mirror to refresh.
  m_savedNote->setProperty("noteShown", true);
  m_savedFade->stop();
  m_savedFade->setDuration(150);
  m_savedFade->setStartValue(m_savedOpacity->opacity());
  m_savedFade->setEndValue(1.0);
  m_savedFade->start();
  m_savedHold->start();
  qDebug().noquote() << QStringLiteral("Settings: saved note shown");
}

void SettingsWindow::fadeSavedNote() {
  m_savedFade->stop();
  m_savedFade->setDuration(600);
  m_savedFade->setStartValue(m_savedOpacity->opacity());
  m_savedFade->setEndValue(0.0);
  m_savedFade->start();
}

void SettingsWindow::closeEvent(QCloseEvent* event) {
  if (m_closed) {
    m_closed();
  }
  m_fullScreen->beforeClosed();
  QWidget::closeEvent(event);
}

} // namespace mitcad
