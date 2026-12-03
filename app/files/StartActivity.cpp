// SPDX-License-Identifier: MIT
#include "StartActivity.hpp"

#include <algorithm>
#include <utility>

#include <QAbstractButton>
#include <QEvent>
#include <QFont>
#include <QFontMetrics>
#include <QHBoxLayout>
#include <QLabel>
#include <QPainter>
#include <QRegion>
#include <QTimer>
#include <QVBoxLayout>
#include <QtLogging>

#include "../cloud/CloudActivity.hpp"
#include "../framework/Icons.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"

namespace mitcad {
namespace {

// Read again this often while the page shows.
constexpr int kRefreshMs = 3 * 60 * 1000;
// The unread entries shown are marked read after the page showed them this
// long (a page that only flashed by marks nothing).
constexpr int kReadDelayMs = 2000;

// A smaller font of the widget's, bold or not.
QFont smallFont(const QWidget* widget, double scale, bool bold) {
  QFont font = widget->font();
  if (font.pointSizeF() > 0) {
    font.setPointSizeF(font.pointSizeF() * scale);
  } else if (font.pixelSize() > 0) {
    font.setPixelSize(static_cast<int>(font.pixelSize() * scale + 0.5));
  }
  font.setBold(bold);
  return font;
}

// An entry: its kind's 16 px icon and one line, bold while unread; the
// hovered row tinted, as the page's other rows.
class ActivityRow : public QAbstractButton {
public:
  explicit ActivityRow(const activity::Entry& entry, QWidget* parent = nullptr) : QAbstractButton(parent), m_entry(entry) {
    setText(activity::entryText(entry));
    setToolTip(activity::entryTip(entry));
    setAccessibleName(text());
    setAttribute(Qt::WA_Hover);
    setCursor(Qt::PointingHandCursor);
    setFocusPolicy(Qt::StrongFocus);
    setFont(smallFont(this, 0.92, !entry.read));
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  }

  QSize sizeHint() const override {
    const QFontMetrics metrics(font());
    return QSize(200, std::max(uiIconSize(16), metrics.height()) + 6);
  }
  QSize minimumSizeHint() const override { return QSize(80, sizeHint().height()); }

protected:
  bool event(QEvent* event) override {
    switch (event->type()) {
    case QEvent::HoverEnter:
    case QEvent::HoverLeave:
    case QEvent::FocusIn:
    case QEvent::FocusOut:
      update();
      break;
    default:
      break;
    }
    return QAbstractButton::event(event);
  }

  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    if (underMouse() || hasFocus()) {
      painter.setPen(Qt::NoPen);
      painter.setBrush(themeColor(ColorRole::HoverFill, palette()));
      painter.drawRoundedRect(QRectF(rect()), kControlRadius, kControlRadius);
    }
    const int icon = uiIconSize(16);
    const QRect iconRect(4, (height() - icon) / 2, icon, icon);
    themeIcon(activity::iconName(m_entry.kind)).paint(&painter, iconRect, Qt::AlignCenter);
    const int left = iconRect.right() + 9;
    const QRect textRect(left, 0, std::max(0, width() - left - 4), height());
    painter.setPen(palette().color(QPalette::WindowText));
    painter.setFont(font());
    painter.drawText(textRect, Qt::AlignLeft | Qt::AlignVCenter,
                     QFontMetrics(font()).elidedText(text(), Qt::ElideRight, textRect.width()));
  }

private:
  activity::Entry m_entry;
};

// A link in the accent, underlined while the mouse is over it (Show All).
class ActivityLink : public QAbstractButton {
public:
  explicit ActivityLink(const QString& label, QWidget* parent = nullptr) : QAbstractButton(parent) {
    setText(label);
    setAttribute(Qt::WA_Hover);
    setCursor(Qt::PointingHandCursor);
    setFocusPolicy(Qt::StrongFocus);
    setFont(smallFont(this, 0.92, false));
  }

  QSize sizeHint() const override {
    const QFontMetrics metrics(font());
    return QSize(metrics.horizontalAdvance(text()) + 8, metrics.height() + 6);
  }

protected:
  bool event(QEvent* event) override {
    if (event->type() == QEvent::HoverEnter || event->type() == QEvent::HoverLeave ||
        event->type() == QEvent::FocusIn || event->type() == QEvent::FocusOut) {
      update();
    }
    return QAbstractButton::event(event);
  }

  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    QFont linkFont = font();
    linkFont.setUnderline(underMouse() || hasFocus());
    painter.setFont(linkFont);
    painter.setPen(accentColor(palette()));
    painter.drawText(rect(), Qt::AlignCenter, text());
  }
};

// The control's centre in its window, while some of it is in sight.
bool placeOf(const QWidget* widget, QPoint* at) {
  if (widget == nullptr || !widget->isVisible()) {
    return false;
  }
  const QRegion visible = widget->visibleRegion();
  if (visible.isEmpty()) {
    return false;
  }
  *at = widget->mapTo(widget->window(), visible.boundingRect().center());
  return true;
}

} // namespace

StartActivity::StartActivity(Host host, QWidget* parent) : QWidget(parent), m_host(std::move(host)) {
  setObjectName(QStringLiteral("startCloudActivity"));
  auto* column = new QVBoxLayout(this);
  column->setContentsMargins(0, 2, 0, 0);
  column->setSpacing(2);
  // The heading, the unread count beside it, Show All at its right.
  auto* header = new QHBoxLayout;
  header->setContentsMargins(0, 0, 0, 0);
  header->setSpacing(6);
  auto* title = new QLabel(tr("Activity"));
  title->setObjectName(QStringLiteral("startCloudActivityTitle"));
  title->setFont(smallFont(title, 0.92, false));
  QFont titleFont = title->font();
  titleFont.setWeight(QFont::DemiBold);
  title->setFont(titleFont);
  setRoleStyleSheet(title, ColorRole::TextSecondary);
  header->addWidget(title, 0, Qt::AlignVCenter);
  m_count = new QLabel;
  m_count->setObjectName(QStringLiteral("startCloudActivityCount"));
  m_count->setFont(smallFont(m_count, 0.78, true));
  m_count->setAlignment(Qt::AlignCenter);
  m_count->hide();
  header->addWidget(m_count, 0, Qt::AlignVCenter);
  header->addStretch(1);
  auto* all = new ActivityLink(tr("Show All"));
  all->setObjectName(QStringLiteral("startCloudActivityAll"));
  all->setToolTip(tr("Opens all your activity in MitCad Cloud in your browser, signed in"));
  connect(all, &QAbstractButton::clicked, this, [this] {
    if (!m_host.choose) {
      return;
    }
    m_host.choose(QStringLiteral("Activity Show All"), [this] {
      if (CloudActivity* feed = activity()) {
        feed->markAllRead();
      }
      if (m_host.openInCloud) {
        m_host.openInCloud(QStringLiteral("/activity"));
      }
    });
  });
  m_all = all;
  header->addWidget(m_all, 0, Qt::AlignVCenter);
  column->addLayout(header);
  m_rows = new QVBoxLayout;
  m_rows->setContentsMargins(0, 0, 0, 0);
  m_rows->setSpacing(0);
  column->addLayout(m_rows);
  m_empty = new QLabel(tr("Nothing yet: votes, comments, remixes and replies on your things show here."));
  m_empty->setObjectName(QStringLiteral("startCloudActivityEmpty"));
  m_empty->setWordWrap(true);
  m_empty->setFont(smallFont(m_empty, 0.85, false));
  setRoleStyleSheet(m_empty, ColorRole::TextSecondary);
  m_empty->hide();
  column->addWidget(m_empty);

  m_refresh = new QTimer(this);
  m_refresh->setInterval(kRefreshMs);
  connect(m_refresh, &QTimer::timeout, this, [this] {
    if (pageVisible()) {
      if (CloudActivity* feed = activity()) {
        feed->fetch();
      }
    }
  });
  m_read = new QTimer(this);
  m_read->setSingleShot(true);
  m_read->setInterval(kReadDelayMs);
  connect(m_read, &QTimer::timeout, this, [this] { markShown(); });
  hide();
}

CloudActivity* StartActivity::activity() const { return m_host.activity ? m_host.activity() : nullptr; }

bool StartActivity::pageVisible() const { return m_shown && window() != nullptr && window()->isVisible(); }

void StartActivity::watch() {
  CloudActivity* feed = activity();
  if (feed == nullptr || feed == m_watched) {
    return;
  }
  m_watched = feed;
  connect(feed, &CloudActivity::changed, this, [this] { rebuild(); });
}

void StartActivity::pageShown() {
  m_shown = true;
  watch();
  CloudActivity* feed = activity();
  if (feed == nullptr) {
    rebuild();
    return;
  }
  // Nothing sent while off or without an account (fetch() forgets then).
  feed->fetch();
  if (feed->available()) {
    m_refresh->start();
  } else {
    m_refresh->stop();
  }
  rebuild();
}

void StartActivity::pageHidden() {
  m_shown = false;
  m_refresh->stop();
  m_read->stop();
}

void StartActivity::notificationArrived() {
  if (CloudActivity* feed = activity(); feed != nullptr && m_shown) {
    feed->fetch();
  }
}

void StartActivity::accountChanged() {
  watch();
  CloudActivity* feed = activity();
  if (feed == nullptr) {
    return;
  }
  feed->clear();
  if (m_shown) {
    pageShown();
  }
}

void StartActivity::refill() {
  watch();
  CloudActivity* feed = activity();
  if (feed != nullptr && !feed->available()) {
    // Off, signed out or the app's own identity: nothing kept, nothing
    // sent, no part.
    feed->clear();
    m_refresh->stop();
  } else if (feed != nullptr && m_shown && !feed->loaded()) {
    // Turned on, or signed in, while the page shows.
    pageShown();
    return;
  }
  rebuild();
}

void StartActivity::forgetLogged() { m_logged.clear(); }

void StartActivity::rebuild() {
  CloudActivity* feed = activity();
  const bool shown = feed != nullptr && feed->available() && feed->loaded();
  setVisible(shown);
  if (!shown) {
    if (!m_logged.isEmpty() && m_logged != QLatin1String("hidden") && m_shown) {
      m_logged = QStringLiteral("hidden");
      qInfo().noquote() << QStringLiteral("Start page activity: hidden");
    }
    m_read->stop();
    return;
  }
  // The rows again (at most five; a handful of widgets).
  for (const QPointer<QAbstractButton>& row : std::as_const(m_entries)) {
    if (row != nullptr) {
      row->hide();
      row->deleteLater();
    }
  }
  m_entries.clear();
  int number = 0;
  for (const activity::Entry& entry : feed->entries()) {
    auto* row = new ActivityRow(entry);
    row->setObjectName(QStringLiteral("startCloudActivity_%1").arg(++number));
    const QString what = QStringLiteral("Activity ") + entry.kind + QLatin1Char(' ') + entry.title;
    const QString id = entry.id;
    const QString path = activity::clickPath(entry);
    connect(row, &QAbstractButton::clicked, this, [this, what, id, path] {
      if (!m_host.choose) {
        return;
      }
      m_host.choose(what, [this, id, path] {
        if (CloudActivity* again = activity()) {
          again->markRead({id});
        }
        if (path.isEmpty()) {
          return;
        }
        qInfo().noquote() << QStringLiteral("Start page activity: open %1").arg(path);
        if (m_host.openInCloud) {
          m_host.openInCloud(path);
        }
      });
    });
    m_rows->addWidget(row);
    m_entries << row;
  }
  m_empty->setVisible(feed->entries().isEmpty());
  m_all->setVisible(true);
  // The count beside the heading: a pill in the information badge's colors,
  // with its words for the screen reader and the tooltip.
  const int unread = feed->unread();
  m_count->setVisible(unread > 0);
  if (unread > 0) {
    m_count->setText(unread > 99 ? QStringLiteral("99+") : QString::number(unread));
    m_count->setToolTip(tr("%n unread", nullptr, unread));
    m_count->setAccessibleName(tr("%n unread", nullptr, unread));
    const int height = QFontMetrics(m_count->font()).height() + 2;
    m_count->setMinimumWidth(height);
    m_count->setFixedHeight(height);
    m_count->setStyleSheet(QStringLiteral("QLabel { background: %1; color: %2; border-radius: %3px; padding: 0 5px; }")
                               .arg(themeColor(ColorRole::InfoBadge, palette()).name(),
                                    themeColor(ColorRole::BadgeMark, palette()).name())
                               .arg(height / 2));
  }
  if (m_host.changed) {
    m_host.changed();
  }
  if (m_shown) {
    const QString line = QStringLiteral("%1 unread: %2").arg(unread).arg(activity::logLine(feed->entries()));
    if (line != m_logged) {
      m_logged = line;
      qInfo().noquote() << QStringLiteral("Start page activity: %1").arg(line);
    }
  }
  markSoon();
}

void StartActivity::markSoon() {
  CloudActivity* feed = activity();
  if (feed == nullptr || !m_shown || m_read->isActive()) {
    return;
  }
  for (const activity::Entry& entry : feed->entries()) {
    if (!entry.read) {
      m_read->start();
      return;
    }
  }
}

void StartActivity::markShown() {
  CloudActivity* feed = activity();
  if (feed == nullptr || !pageVisible() || !isVisible()) {
    return;
  }
  QStringList ids;
  for (const activity::Entry& entry : feed->entries()) {
    if (!entry.read) {
      ids << entry.id;
    }
  }
  feed->markRead(ids);
}

void StartActivity::addPlaces(QStringList* lines) const {
  QPoint at;
  int number = 0;
  for (const QPointer<QAbstractButton>& row : m_entries) {
    ++number;
    if (row != nullptr && placeOf(row, &at)) {
      *lines << QStringLiteral("Start page cloud activity %1 at %2,%3").arg(number).arg(at.x()).arg(at.y());
    }
  }
  if (placeOf(m_all, &at)) {
    *lines << QStringLiteral("Start page cloud activity all at %1,%2").arg(at.x()).arg(at.y());
  }
}

} // namespace mitcad
