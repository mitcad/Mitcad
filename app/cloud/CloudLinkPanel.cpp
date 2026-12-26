// SPDX-License-Identifier: MIT
#include "CloudLinkPanel.hpp"

#include <algorithm>
#include <initializer_list>
#include <utility>

#include <QAbstractButton>
#include <QDialogButtonBox>
#include <QFrame>
#include <QKeyEvent>
#include <QLabel>
#include <QPalette>
#include <QPushButton>
#include <QScrollBar>
#include <QSignalBlocker>
#include <QStringList>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/ChromeStyle.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Icons.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../framework/WindowStyle.hpp"
#include "CloudLinkData.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The most rows in sight before the list scrolls.
constexpr int kMostRows = 8;
// The design's path on its row (Qt::UserRole).
constexpr int kPathRole = Qt::UserRole + 1;

QLabel* dimLine(const QString& name) {
  auto* label = new QLabel;
  label->setObjectName(name);
  label->setTextFormat(Qt::PlainText);
  label->setWordWrap(true);
  setRoleStyleSheet(label, quietTextRole());
  return label;
}

} // namespace

CloudLinkPanel::CloudLinkPanel(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("cloudLinkPanel"));
  const bool floating = chromeStyle() == ChromeStyle::Floating;
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(floating ? QMargins() : QMargins(8, 6, 8, 8));
  layout->setSpacing(uiIconSize(4));

  // The designs, as the Projects panel's rows: one flat list, the design's
  // icon, the name elided in the middle.
  m_list = new QTreeWidget(this);
  m_list->setObjectName(QStringLiteral("cloudLinkDesigns"));
  m_list->setColumnCount(1);
  m_list->setHeaderHidden(true);
  m_list->setRootIsDecorated(false);
  panel::setCompactIndentation(m_list, panel::Indent::Flat);
  m_list->setSelectionMode(QAbstractItemView::SingleSelection);
  m_list->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_list->setUniformRowHeights(true);
  m_list->setIconSize(uiIconSize(16, 16));
  m_list->setTextElideMode(Qt::ElideMiddle);
  m_list->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  m_list->setFocusPolicy(Qt::StrongFocus);
  m_list->setAccessibleName(tr("Designs"));
  if (floating) {
    // Inside a card: the card's material shows through.
    m_list->setFrameShape(QFrame::NoFrame);
    m_list->setAttribute(Qt::WA_MacShowFocusRect, false);
    QPalette palette = m_list->palette();
    for (const QPalette::ColorRole role : {QPalette::Base, QPalette::AlternateBase}) {
      palette.setColor(role, Qt::transparent);
    }
    m_list->setPalette(palette);
    m_list->viewport()->setAutoFillBackground(false);
  } else {
    // On the Docked panel's surface, rows with the panels' height and band.
    m_list->setItemDelegate(new PanelRowDelegate(m_list));
    stylePanelTree(m_list);
  }
  layout->addWidget(m_list);

  // The publication: its title, author and license, dim under the designs.
  m_title = dimLine(QStringLiteral("cloudLinkTitle"));
  m_author = dimLine(QStringLiteral("cloudLinkAuthor"));
  m_licence = dimLine(QStringLiteral("cloudLinkLicence"));
  layout->addWidget(m_title);
  layout->addWidget(m_author);
  layout->addWidget(m_licence);
  layout->addSpacing(uiIconSize(4));

  // Cancel and Open as Copy, in the platform's order (docs/ui-conventions.md
  // "Buttons": the accept primary, the cancel secondary).
  auto* buttons = new QDialogButtonBox(this);
  buttons->setObjectName(QStringLiteral("cloudLinkButtons"));
  if (floating) {
    auto* open = new CapsuleButton(tr("Open as Copy"), true);
    open->setToolButtonStyle(Qt::ToolButtonTextOnly);
    auto* cancel = new CapsuleButton(tr("Cancel"));
    cancel->setToolButtonStyle(Qt::ToolButtonTextOnly);
    m_open = open;
    m_cancel = cancel;
  } else {
    auto* open = new QPushButton(tr("Open as Copy"));
    open->setDefault(true);
    auto* cancel = new QPushButton(tr("Cancel"));
    cancel->setAutoDefault(false);
    m_open = open;
    m_cancel = cancel;
  }
  m_open->setObjectName(QStringLiteral("cloudLinkOpenCopy"));
  m_open->setToolTip(tr("Opens the selected design as a copy in a new tab; its license and attribution stay "
                        "with it."));
  m_cancel->setObjectName(QStringLiteral("cloudLinkCancel"));
  buttons->addButton(m_open, QDialogButtonBox::AcceptRole);
  buttons->addButton(m_cancel, QDialogButtonBox::RejectRole);
  layout->addWidget(buttons);
  // In a dock, the room left below them.
  layout->addStretch(1);

  connect(buttons, &QDialogButtonBox::accepted, this, [this] {
    if (chosen() >= 0) {
      emit openRequested(chosen());
    }
  });
  connect(buttons, &QDialogButtonBox::rejected, this, &CloudLinkPanel::cancelRequested);
  connect(m_list, &QTreeWidget::itemDoubleClicked, this, [this](QTreeWidgetItem* item) {
    const int index = m_list->indexOfTopLevelItem(item);
    if (index >= 0) {
      emit openRequested(index);
    }
  });
  connect(m_list, &QTreeWidget::currentItemChanged, this, [this](QTreeWidgetItem* item) {
    m_open->setEnabled(item != nullptr);
    if (item != nullptr && !signalsBlocked()) {
      qInfo().noquote()
          << QStringLiteral("Cloud link panel: selected %1").arg(logname::file(item->data(0, kPathRole).toString()));
    }
  });
  // Where the buttons and the rows are, when anything moved them.
  for (QWidget* watched : {static_cast<QWidget*>(m_open), static_cast<QWidget*>(m_cancel), m_list->viewport()}) {
    new PlaceWatcher(watched, [this] { logPlaces(); });
  }
  connect(m_list->verticalScrollBar(), &QScrollBar::valueChanged, this, [this] { logPlaces(); });
}

void CloudLinkPanel::showPublication(const QString& title, const QString& author, const QString& licence,
                                     const QVector<Design>& designs, int selected) {
  m_designs = designs;
  m_list->clear();
  const QIcon icon = themeIcon(QStringLiteral("design"));
  for (const Design& design : designs) {
    auto* item = new QTreeWidgetItem(m_list);
    item->setText(0, links::designRowText(design.path));
    item->setIcon(0, icon);
    item->setToolTip(0, design.path);
    item->setData(0, kPathRole, design.path);
  }
  if (!designs.isEmpty()) {
    const int row = selected >= 0 && selected < designs.size() ? selected : 0;
    {
      // The linked design is selected as the panel opens: not a choice.
      const QSignalBlocker quiet(this);
      m_list->setCurrentItem(m_list->topLevelItem(row));
    }
    m_list->scrollToItem(m_list->topLevelItem(row));
  }
  m_open->setEnabled(chosen() >= 0);
  m_title->setText(title);
  m_title->setVisible(!title.isEmpty());
  const QString by = links::copyAuthorLine(author);
  m_author->setText(by);
  m_author->setVisible(!by.isEmpty());
  m_licence->setText(links::copyLicenceLine(licence));
  fitList();
  m_loggedPlaces.clear();
  m_list->setFocus(Qt::OtherFocusReason);
  emit contentChanged();
}

int CloudLinkPanel::chosen() const {
  QTreeWidgetItem* item = m_list->currentItem();
  return item == nullptr ? -1 : m_list->indexOfTopLevelItem(item);
}

int CloudLinkPanel::contentHeight() const { return sizeHint().height(); }

void CloudLinkPanel::fitList() {
  const int rows = std::clamp(static_cast<int>(m_designs.size()), 1, kMostRows);
  const int row = m_list->topLevelItemCount() > 0 ? m_list->sizeHintForRow(0) : m_list->fontMetrics().height() + 6;
  m_list->setFixedHeight(rows * std::max(row, 1) + 2 * m_list->frameWidth());
}

void CloudLinkPanel::logPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible()) {
    return;
  }
  QStringList lines;
  const auto place = [&lines](const QString& what, const QWidget* widget, const QPoint& at) {
    const QPoint host = GlassCard::mapToHost(widget, at);
    lines << QStringLiteral("%1 at %2,%3").arg(what).arg(host.x()).arg(host.y());
  };
  place(QStringLiteral("Cloud link panel open"), m_open, m_open->rect().center());
  place(QStringLiteral("Cloud link panel cancel"), m_cancel, m_cancel->rect().center());
  const QRect inSight = m_list->viewport()->rect();
  for (int i = 0; i < m_list->topLevelItemCount(); ++i) {
    QTreeWidgetItem* item = m_list->topLevelItem(i);
    const QRect rect = m_list->visualItemRect(item);
    if (rect.isValid() && inSight.contains(rect.center())) {
      place(QStringLiteral("Cloud link panel design %1").arg(item->data(0, kPathRole).toString()),
            m_list->viewport(), rect.center());
    }
  }
  const QString all = lines.join(QLatin1Char('\n'));
  if (all == m_loggedPlaces) {
    return;
  }
  m_loggedPlaces = all;
  for (const QString& line : std::as_const(lines)) {
    qDebug().noquote() << line;
  }
}

void CloudLinkPanel::keyPressEvent(QKeyEvent* event) {
  switch (event->key()) {
  case Qt::Key_Return:
  case Qt::Key_Enter:
    // The list lets Return through to here (QAbstractItemView ignores it).
    if (chosen() >= 0) {
      emit openRequested(chosen());
    }
    event->accept();
    return;
  case Qt::Key_Escape:
    emit cancelRequested();
    event->accept();
    return;
  default:
    break;
  }
  QWidget::keyPressEvent(event);
}

} // namespace mitcad
