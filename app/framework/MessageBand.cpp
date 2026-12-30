// SPDX-License-Identifier: MIT
#include "MessageBand.hpp"

#include <algorithm>
#include <limits>
#include <utility>

#include <QApplication>
#include <QContextMenuEvent>
#include <QDateTime>
#include <QEvent>
#include <QFont>
#include <QFontMetrics>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QIcon>
#include <QKeyEvent>
#include <QLabel>
#include <QLayout>
#include <QMargins>
#include <QMouseEvent>
#include <QPainter>
#include <QPointer>
#include <QScreen>
#include <QLocale>
#include <QPixmap>
#include <QRegion>
#include <QScrollArea>
#include <QScrollBar>
#include <QStyle>
#include <QStyleOptionSlider>
#include <QStyleOptionToolButton>
#include <QStylePainter>
#include <QStringList>
#include <QTextLayout>
#include <QTextOption>
#include <QToolButton>
#include <QVBoxLayout>
#include <QWindow>
#include <QtLogging>

#include "../mcp/LogNames.hpp"
#include "Diagnostics.hpp"
#include "GlassCard.hpp"
#include "Icons.hpp"
#include "KeyPosition.hpp"
#include "MessageMenu.hpp"
#include "MessageText.hpp"
#include "PlaceWatcher.hpp"
#include "TestSync.hpp"
#include "Theme.hpp"
#include "UiSizes.hpp"
#include "WindowStyle.hpp"

namespace mitcad {
namespace {

// The text on one line: line breaks and runs of spaces as one space.
QString oneLine(const QString& text) { return text.simplified(); }

// `text` broken into at most `lines` lines of `width` pixels in `font`,
// between words where it can and anywhere inside a word longer than a
// line; the last line elided at its end when the rest does not fit.
QString fitLines(const QString& text, const QFont& font, int width, int lines) {
  const QFontMetrics metrics(font);
  width = std::max(width, metrics.averageCharWidth() * 8);
  QTextLayout layout(text, font);
  QTextOption option;
  option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);
  layout.setTextOption(option);
  QStringList out;
  layout.beginLayout();
  for (int n = 1; n <= lines; ++n) {
    QTextLine line = layout.createLine();
    if (!line.isValid()) {
      break;
    }
    line.setLineWidth(width);
    if (n == lines) {
      out << metrics.elidedText(text.mid(line.textStart()).trimmed(), Qt::ElideRight, width);
      break;
    }
    out << text.mid(line.textStart(), line.textLength()).trimmed();
  }
  layout.endLayout();
  return out.join(QLatin1Char('\n'));
}

// The level's colour role on a widget's text: the error's and the
// warning's own; the plain text colour for the others.
// A row of the message history. Only a row that does something when
// clicked (a message about a feature selects it) looks like it can be
// clicked: the others take no hover or pressed look and keep the arrow
// pointer.
class HistoryRow : public QToolButton {
public:
  explicit HistoryRow(NoticeLevel level) : m_level(level) {}

  void setClickable(bool clickable) { m_clickable = clickable; }
  // The lines of the whole message (mitcad#7827); empty for the row on one
  // line. The button's own text has them too, for its size: the style would
  // elide several lines.
  void setWholeText(const QString& lines) {
    m_whole = lines;
    update();
  }
  // Takes a key before the button does; what the keyboard's arrival does.
  std::function<bool(const QKeyEvent&)> onKey;
  std::function<void()> onFocus;

  // No width of its own at the least (mitcad#5787): a row never makes the
  // list wider than its scroll area, whose bar stays within the panel; its
  // text is elided to the room (MessageHistory::fill).
  QSize minimumSizeHint() const override { return QSize(0, QToolButton::minimumSizeHint().height()); }

protected:
  void keyPressEvent(QKeyEvent* event) override {
    if (onKey && onKey(*event)) {
      event->accept();
      return;
    }
    QToolButton::keyPressEvent(event);
  }

  void focusInEvent(QFocusEvent* event) override {
    QToolButton::focusInEvent(event);
    if (onFocus) {
      onFocus();
    }
  }

  void paintEvent(QPaintEvent*) override {
    QStylePainter painter(this);
    QStyleOptionToolButton option;
    initStyleOption(&option);
    // The current row shows as its band (HistoryRows), without a frame.
    option.state &= ~QStyle::State_HasFocus;
    if (!m_clickable) {
      option.state &= ~(QStyle::State_MouseOver | QStyle::State_Sunken | QStyle::State_On | QStyle::State_Raised);
      option.activeSubControls = QStyle::SC_None;
    }
    if (m_whole.isEmpty()) {
      painter.drawComplexControl(QStyle::CC_ToolButton, option);
      return;
    }
    const QIcon icon = option.icon;
    option.icon = QIcon();
    option.text.clear();
    painter.drawComplexControl(QStyle::CC_ToolButton, option);
    // Where the style has a one-line row's icon and text, the icon beside
    // the first line.
    const int frame = style()->pixelMetric(QStyle::PM_DefaultFrameWidth, &option, this);
    const int side = iconSize().height();
    const QRect lines = rect().adjusted(frame + iconSize().width() + 4, 0, 0, 0);
    const int tall = fontMetrics().size(0, m_whole).height();
    const int top = (height() - tall) / 2 + (fontMetrics().height() - side) / 2;
    icon.paint(&painter, QRect(QPoint(frame + 2, top), iconSize()));
    const QPalette surface = surfacePalette(this);
    painter.setPen(isProblem(m_level) ? noticeColor(m_level, surface) : palette().color(QPalette::ButtonText));
    painter.drawText(lines, Qt::AlignLeft | Qt::AlignVCenter, m_whole);
  }

private:
  NoticeLevel m_level;
  bool m_clickable = false;
  QString m_whole;
};

// The history's rows, the current one's band behind it across their whole
// width (mitcad#7827; docs/ui-reference/states.md, Selected row).
class HistoryRows : public QWidget {
public:
  void setCurrent(const QWidget* row) {
    m_current = row;
    update();
  }

protected:
  void paintEvent(QPaintEvent*) override {
    if (m_current == nullptr) {
      return;
    }
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    const QRect row = m_current->geometry();
    paintRowBand(&painter,
                 QRectF(panel::kRowInset, row.top() + 1, std::max(0, width() - 2 * panel::kRowInset), row.height() - 2),
                 isActiveWindow());
  }

private:
  QPointer<const QWidget> m_current;
};

void styleForLevel(QWidget* widget, NoticeLevel level) {
  if (level == NoticeLevel::Error) {
    setErrorStyleSheet(widget);
  } else if (level == NoticeLevel::Warning) {
    setWarningStyleSheet(widget);
  } else {
    setErrorStyleSheet(widget, QString());
  }
}

// The level's icon as a pixmap of `side` pixels; a transparent one of the
// same size for a level without an icon (`keepRoom`) or a null one.
QPixmap levelPixmap(NoticeLevel level, int side, qreal ratio, bool keepRoom) {
  const QIcon icon = noticeIcon(level);
  if (!icon.isNull()) {
    return icon.pixmap(QSize(side, side), ratio);
  }
  if (!keepRoom) {
    return QPixmap();
  }
  QPixmap blank(QSize(side, side) * ratio);
  blank.setDevicePixelRatio(ratio);
  blank.fill(Qt::transparent);
  return blank;
}

QString placeText(const QWidget* widget) {
  const QPoint at = GlassCard::mapToHost(widget, widget->rect().center());
  return QStringLiteral("%1,%2").arg(at.x()).arg(at.y());
}

// The close button (mitcad#2182): the shared close mark of app/icons at the
// rows' icon size on a small card button (docs/ui-conventions.md, "Icons").
constexpr const char* kCloseIcon = "dismiss";
constexpr int kCloseIconSize = 16;
constexpr int kCloseButtonSize = 24;

constexpr int kHistoryRowsLogged = 50;
constexpr int kHistoryMargin = 12; // from the window's edges
// How long after the warning history's window lost the activation it
// closes when no window of MitCad's has it (mitcad#4510).
constexpr int kHistoryDeactivateMs = 150;

} // namespace

// ---------------------------------------------------------------------------
// MessageCenter

MessageCenter::MessageCenter(QObject* parent) : QObject(parent) {
  m_timer.setSingleShot(true);
  connect(&m_timer, &QTimer::timeout, this, [this] {
    if (m_log.expire()) {
      toStub("faded");
      emit changed();
    }
  });
  // Preferences › Display › Keep messages in the band (mitcad#6253): the
  // same in every window and frontend, so followed here.
  m_log.setBandTime(savedMessageBandTime());
  logBandTime();
  connect(&MessageBandTimeNotifier::instance(), &MessageBandTimeNotifier::messageBandTimeChanged, this,
          &MessageCenter::setBandTime);
}

void MessageCenter::post(const QString& text, NoticeLevel level, const QString& feature, const QString& source,
                         const QString& subject, const QJsonArray& places, const MessageDetails& details,
                         bool notice, bool refusal, const QStringList& files) {
  if (text.isEmpty()) {
    const bool full = m_log.shown() == MessageLog::Shown::Full;
    m_log.add(text, level, feature, QDateTime::currentDateTime());
    if (full && m_log.shown() != MessageLog::Shown::Full) {
      m_timer.stop();
      toStub("cleared");
      emit changed();
    }
    return;
  }
  // A running solve posts its progress several times a second, which keeps it
  // in the band; the session log has it once until its text changes
  // (mitcad#6954: a long solve filled one log after another).
  const MessageEntry* before = m_log.latest();
  const bool repeated = level == NoticeLevel::Progress && before != nullptr && before->level == level &&
                        before->text == text && before->feature == feature;
  if (!repeated) {
    qDebug().noquote() << QStringLiteral("Message band: %1 %2").arg(noticeLevelName(level), logname::text(text));
  }
  const bool wasFull = m_log.shown() == MessageLog::Shown::Full;
  const bool full = m_log.add(text, level, feature, QDateTime::currentDateTime(), QString(), source, subject,
                              places, details, notice, refusal, files);
  if (!repeated) {
    logEntryNumber();
  }
  if (full) {
    // Shown again after it went (closed, another design): that is told.
    if (!repeated || !wasFull) {
      qDebug().noquote() << QStringLiteral("Message band full: %1 %2").arg(noticeLevelName(level), logname::text(text));
    }
    restartTimer();
  } else if (!m_log.hintsShown() && level == NoticeLevel::Hint && !notice) {
    // Preferences › Display › Show hints in the message band off
    // (mitcad#4535): in the history only.
    qDebug().noquote() << QStringLiteral("Message band kept out: %1 %2")
                              .arg(noticeLevelName(level), logname::text(text));
  }
  emit changed();
}

void MessageCenter::setHintsShown(bool shown) {
  if (m_log.setHintsShown(shown)) {
    qDebug().noquote() << QStringLiteral("Message band hints %1")
                              .arg(shown ? QStringLiteral("shown") : QStringLiteral("kept out"));
  }
}

void MessageCenter::setBandTime(MessageBandTime time) {
  if (m_log.setBandTime(time)) {
    logBandTime();
    restartTimer(); // the message shown in full: the new time from now
  }
}

void MessageCenter::logBandTime() const {
  const int lifetime = MessageLog::lifetime(NoticeLevel::Hint, m_log.bandTime());
  qDebug().noquote() << QStringLiteral("Message band time: %1")
                            .arg(lifetime > 0 ? QStringLiteral("%1 ms").arg(lifetime)
                                              : QStringLiteral("until closed"));
}

void MessageCenter::setPointerOver(bool over) {
  if (m_pointerOver == over) {
    return;
  }
  m_pointerOver = over;
  restartTimer(); // stopped over it, its whole time once the pointer left
  const MessageEntry* full = m_log.full();
  if (full == nullptr || m_log.fullLifetime() == 0) {
    return; // nothing fades
  }
  if (over) {
    qDebug().noquote() << QStringLiteral("Message band held under the pointer: %1 %2")
                              .arg(noticeLevelName(full->level), logname::text(full->text));
  } else {
    qDebug().noquote() << QStringLiteral("Message band released: %1 %2 (%3 ms)")
                              .arg(noticeLevelName(full->level), logname::text(full->text))
                              .arg(m_log.fullLifetime());
  }
}

void MessageCenter::logEntryNumber() const {
  // The history entry's number (mitcad#4011): its row's tooltip names it,
  // and this line has it with the message as it was shown, in the log
  // among the lines of what led to it.
  if (const MessageEntry* latest = m_log.latest()) {
    qInfo().noquote() << QStringLiteral("Message log entry %1: %2 %3")
                             .arg(latest->number)
                             .arg(noticeLevelName(latest->level), logname::text(latest->text));
  }
}

void MessageCenter::postAction(const QString& text, NoticeLevel level, const QString& action,
                               std::function<void()> run, const QString& source, const QString& tooltip,
                               MessageButton lead) {
  if (text.isEmpty() || action.isEmpty()) {
    post(text, level, QString(), source);
    return;
  }
  if (!lead.run) {
    lead = MessageButton();
  }
  qDebug().noquote() << QStringLiteral("Message band: %1 %2").arg(noticeLevelName(level), logname::text(text));
  if (!lead.label.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Message band action: %1").arg(lead.label);
  }
  qDebug().noquote() << QStringLiteral("Message band action: %1").arg(action);
  const bool full = m_log.add(text, level, QString(), QDateTime::currentDateTime(), action, source);
  logEntryNumber();
  if (full) {
    // Only of the message shown: one that waits for its answer keeps its
    // own buttons while a solve's progress with Cancel goes to the history
    // (mitcad#6426).
    m_actionText = text;
    m_actionTooltip = tooltip;
    m_actionRun = std::move(run);
    m_lead = lead.label.isEmpty() ? MessageButton() : std::move(lead);
    qDebug().noquote() << QStringLiteral("Message band full: %1 %2").arg(noticeLevelName(level), logname::text(text));
    restartTimer();
  }
  emit changed();
}

void MessageCenter::runAction() {
  const MessageEntry* full = m_log.full();
  if (full == nullptr || full->action.isEmpty() || full->text != m_actionText || !m_actionRun) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Message band action %1 pressed: %2")
                            .arg(full->action, logname::text(full->text));
  // The message goes to the stub first: what the button does may post the
  // next one.
  const std::function<void()> run = std::move(m_actionRun);
  clearActions();
  if (m_log.close()) {
    m_timer.stop();
    toStub("action");
    emit changed();
  }
  run();
}

void MessageCenter::runLeadAction() {
  const MessageEntry* full = m_log.full();
  if (full == nullptr || full->action.isEmpty() || full->text != m_actionText || m_lead.label.isEmpty() ||
      !m_lead.run) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Message band action %1 pressed: %2")
                            .arg(m_lead.label, logname::text(full->text));
  // As the message's own button: the stub first, then what it does.
  const std::function<void()> run = std::move(m_lead.run);
  clearActions();
  if (m_log.close()) {
    m_timer.stop();
    toStub("action");
    emit changed();
  }
  run();
}

void MessageCenter::clearActions() {
  m_actionRun = nullptr;
  m_actionText.clear();
  m_actionTooltip.clear();
  m_lead = MessageButton();
}

void MessageCenter::close() {
  if (m_log.close()) {
    m_timer.stop();
    toStub("closed");
    emit changed();
  }
}

void MessageCenter::dismissStub() {
  const MessageEntry* stub = m_log.stub();
  if (stub == nullptr) {
    return;
  }
  const QString line = QStringLiteral("Message band stub dismissed: %1 %2")
                           .arg(noticeLevelName(stub->level), logname::text(stub->text));
  if (m_log.dismiss()) {
    qDebug().noquote() << line;
    emit changed();
  }
}

void MessageCenter::commandStarted() {
  if (m_log.commandStarted()) {
    m_timer.stop();
    toStub("next command");
    emit changed();
  }
}

void MessageCenter::clear(const char* reason) {
  m_timer.stop();
  const bool changedBand = m_log.clear();
  qDebug().noquote() << QStringLiteral("Message band cleared (%1)").arg(QString::fromLatin1(reason));
  if (changedBand) {
    emit changed();
  }
}

void MessageCenter::withdraw(const QString& text) {
  if (m_log.withdraw(text)) {
    m_timer.stop();
    toStub("withdrawn");
    emit changed();
  }
}

void MessageCenter::shownAtPointer(const QString& text) {
  // Shown beside the pointer for its own time (mitcad#4510): the band keeps
  // its stub, the history its entry.
  if (m_log.withdraw(text)) {
    m_timer.stop();
    toStub("at pointer");
    emit changed();
  }
}

void MessageCenter::closeSource(const QString& source) {
  const MessageEntry* full = m_log.full();
  const QString text = full != nullptr ? full->text : QString();
  const NoticeLevel level = full != nullptr ? full->level : NoticeLevel::Hint;
  if (m_log.sourceClosed(source)) {
    qDebug().noquote() << QStringLiteral("Message band source closed: %1 %2 (%3)")
                              .arg(noticeLevelName(level), logname::text(text), source);
    if (text == m_actionText) {
      // Its button goes with it (mitcad#2090), its second one too
      // (mitcad#3617).
      clearActions();
    }
    m_timer.stop();
    toStub("cleared");
    emit changed();
  }
}

void MessageCenter::resolve(const QString& subject) {
  const MessageLog::Shown before = m_log.shown();
  const MessageEntry* shownEntry = before == MessageLog::Shown::Full ? m_log.full() : m_log.stub();
  const QString text = shownEntry != nullptr ? shownEntry->text : QString();
  const NoticeLevel level = shownEntry != nullptr ? shownEntry->level : NoticeLevel::Hint;
  if (!m_log.resolve(subject)) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Message band put right: %1 %2 (%3)")
                            .arg(noticeLevelName(level), logname::text(text), subject);
  if (before == MessageLog::Shown::Full) {
    m_timer.stop();
  }
  if (m_log.shown() == MessageLog::Shown::Stub) {
    toStub("put right");
  } else if (m_log.shown() == MessageLog::Shown::None) {
    // Nothing to show: the latest was the error, or a routine notice that
    // leaves no stub (mitcad#3203).
    qDebug().noquote() << QStringLiteral("Message band cleared (put right)");
  }
  emit changed();
}

void MessageCenter::toStub(const char* reason) {
  // The band's latest message: a hint kept out of it is not (mitcad#4535).
  const MessageEntry* latest = m_log.banded();
  if (latest == nullptr) {
    return;
  }
  // A routine notice leaves no stub: the band frees its row (mitcad#3203).
  const QString what = m_log.shown() == MessageLog::Shown::Stub ? QStringLiteral("Message band stub")
                                                                 : QStringLiteral("Message band freed");
  qDebug().noquote() << QStringLiteral("%1: %2 %3 (%4)")
                            .arg(what, noticeLevelName(latest->level), logname::text(latest->text),
                                 QString::fromLatin1(reason));
}

void MessageCenter::restartTimer() {
  const int lifetime = m_log.fullLifetime();
  if (lifetime > 0 && !m_pointerOver) {
    m_timer.start(lifetime);
  } else {
    // An error: until it is closed or the next command starts; a message
    // with a button, one kept until closed, or one under the pointer
    // (mitcad#6253).
    m_timer.stop();
  }
}

// ---------------------------------------------------------------------------
// MessageBand

MessageBand::MessageBand(MessageCenter& center, QWidget* parent) : QWidget(parent), m_center(center) {
  setObjectName(QStringLiteral("messageBand"));
  auto* column = new QVBoxLayout(this);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(0);

  m_fullRow = new QWidget;
  auto* row = new QHBoxLayout(m_fullRow);
  row->setContentsMargins(0, 0, 0, 0);
  row->setSpacing(8);
  m_icon = new QLabel;
  m_icon->setObjectName(QStringLiteral("messageBandIcon"));
  m_text = new QLabel;
  m_text->setObjectName(QStringLiteral("messageBandText"));
  m_text->setTextFormat(Qt::PlainText);
  m_text->setAlignment(Qt::AlignLeft | Qt::AlignVCenter);
  m_text->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
  // The shared close mark (mitcad#2182) on the cards' flat small button:
  // its hover and pressed tints, the same in both layouts and themes.
  m_close = new QToolButton;
  m_close->setObjectName(QStringLiteral("messageBandClose"));
  setFlatCardButton(m_close);
  m_close->setToolButtonStyle(Qt::ToolButtonIconOnly);
  m_close->setIcon(themeIcon(QLatin1String(kCloseIcon)));
  m_close->setIconSize(uiIconSize(kCloseIconSize, kCloseIconSize));
  m_close->setFixedSize(uiRoomSize(kCloseButtonSize), uiRoomSize(kCloseButtonSize));
  m_close->setAccessibleName(tr("Close message"));
  m_close->setToolTip(tr("Close the message"));
  m_close->setFocusPolicy(Qt::NoFocus);
  // The message's button (mitcad#1416), shown only with a message that has
  // one.
  m_action = new QToolButton;
  m_action->setObjectName(QStringLiteral("messageBandAction"));
  m_action->setToolButtonStyle(Qt::ToolButtonTextOnly);
  m_action->setFocusPolicy(Qt::NoFocus);
  m_action->hide();
  // Its second button, before it (mitcad#3617: the linked-source notice's
  // Edit in Place), the same kind of button.
  m_lead = new QToolButton;
  m_lead->setObjectName(QStringLiteral("messageBandLeadAction"));
  m_lead->setToolButtonStyle(Qt::ToolButtonTextOnly);
  m_lead->setFocusPolicy(Qt::NoFocus);
  m_lead->hide();
  row->addWidget(m_icon, 0, Qt::AlignVCenter);
  row->addWidget(m_text, 1);
  row->addWidget(m_lead, 0, Qt::AlignVCenter);
  row->addWidget(m_action, 0, Qt::AlignVCenter);
  // In the middle of the row, as its icon, its text and its button are: a
  // message on one line or on two (mitcad#2182).
  row->addWidget(m_close, 0, Qt::AlignVCenter);
  connect(m_close, &QToolButton::clicked, this, [this] { m_center.close(); });
  connect(m_action, &QToolButton::clicked, this, [this] { m_center.runAction(); });
  connect(m_lead, &QToolButton::clicked, this, [this] { m_center.runLeadAction(); });

  m_stub = new QToolButton;
  m_stub->setObjectName(QStringLiteral("messageStub"));
  m_stub->setAutoRaise(true);
  m_stub->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  m_stub->setAccessibleName(tr("Message history"));
  m_stub->setCursor(Qt::PointingHandCursor);
  m_stub->setFocusPolicy(Qt::NoFocus);
  connect(m_stub, &QToolButton::clicked, this, &MessageBand::historyRequested);
  // The stub's own × (mitcad#5787): the same close mark and button as the
  // full message's, at the row's end; it takes the stub away, the history
  // keeps the message.
  m_stubClose = new QToolButton;
  m_stubClose->setObjectName(QStringLiteral("messageStubClose"));
  setFlatCardButton(m_stubClose);
  m_stubClose->setToolButtonStyle(Qt::ToolButtonIconOnly);
  m_stubClose->setIcon(themeIcon(QLatin1String(kCloseIcon)));
  m_stubClose->setIconSize(uiIconSize(kCloseIconSize, kCloseIconSize));
  m_stubClose->setFixedSize(uiRoomSize(kCloseButtonSize), uiRoomSize(kCloseButtonSize));
  m_stubClose->setAccessibleName(tr("Dismiss message"));
  m_stubClose->setToolTip(tr("Removes this message from the band; View › Message History keeps it"));
  m_stubClose->setFocusPolicy(Qt::NoFocus);
  connect(m_stubClose, &QToolButton::clicked, this, [this] { m_center.dismissStub(); });
  m_stubRow = new QWidget;
  auto* stubRow = new QHBoxLayout(m_stubRow);
  stubRow->setContentsMargins(0, 0, 0, 0);
  stubRow->setSpacing(8);
  stubRow->addWidget(m_stub, 0, Qt::AlignVCenter);
  stubRow->addStretch(1);
  stubRow->addWidget(m_stubClose, 0, Qt::AlignVCenter);

  column->addWidget(m_fullRow);
  column->addWidget(m_stubRow);
  connect(&m_center, &MessageCenter::changed, this, &MessageBand::refresh);
  // Where to click, logged again when the band moves (the UI tests).
  new PlaceWatcher(m_close, [this] { logPlaces(); });
  new PlaceWatcher(m_action, [this] { logPlaces(); });
  new PlaceWatcher(m_lead, [this] { logPlaces(); });
  new PlaceWatcher(m_stub, [this] { logPlaces(); });
  new PlaceWatcher(m_stubClose, [this] { logPlaces(); });
  new PlaceWatcher(m_text, [this] { logPlaces(); });
  // The pointer over the message paints its feature's notice places
  // (mitcad#1327).
  for (QWidget* shown : {static_cast<QWidget*>(m_text), static_cast<QWidget*>(m_stub)}) {
    shown->setMouseTracking(true);
    shown->installEventFilter(this);
  }
  refresh();
}

bool MessageBand::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_text || watched == m_stub) {
    switch (event->type()) {
    case QEvent::Enter:
    case QEvent::MouseMove:
    case QEvent::HoverMove:
      m_pointerOver = static_cast<QWidget*>(watched);
      updateNoticeHover();
      break;
    case QEvent::Leave:
    case QEvent::Hide:
      if (m_pointerOver == watched) {
        m_pointerOver = nullptr;
      }
      updateNoticeHover();
      break;
    default:
      break;
    }
  }
  return QWidget::eventFilter(watched, event);
}

void MessageBand::contextMenuEvent(QContextMenuEvent* event) {
  const MessageLog& log = m_center.log();
  const MessageEntry* shown = log.full() != nullptr ? log.full() : log.stub();
  if (shown == nullptr) {
    QWidget::contextMenuEvent(event);
    return;
  }
  event->accept();
  MessageMenu menu;
  menu.message = *shown;
  execMessageMenu(this, event->globalPos(), menu);
}

void MessageBand::updateNoticeHover() {
  // The feature of the message under the pointer: the one shown now, also
  // when it took the hovered one's place (mitcad#1609); none when it is
  // about no feature or the pointer is not over it.
  const MessageLog& log = m_center.log();
  const MessageEntry* entry = nullptr;
  if (m_pointerOver != nullptr && m_pointerOver->isVisible()) {
    entry = m_pointerOver == m_text ? log.full() : log.stub();
  }
  // The message read under the pointer does not fade (mitcad#6253).
  m_center.setPointerOver(entry != nullptr && m_pointerOver == m_text);
  // A message about no feature may name its places itself (mitcad#3273).
  if (m_noticeHover.update(entry != nullptr, entry != nullptr ? entry->feature : QString(),
                           entry != nullptr ? entry->places : QJsonArray())) {
    emit noticeHovered(m_noticeHover.feature(), m_noticeHover.places());
  }
}

int MessageBand::fullHeight() const {
  return std::max(2 * m_text->fontMetrics().lineSpacing(), m_close->minimumHeight());
}

void MessageBand::setAvailableWidth(int width) {
  if (width == m_width) {
    return;
  }
  m_width = width;
  fitText();
}

QRect MessageBand::stubRect() const {
  const QWidget* shown = isStub() ? static_cast<const QWidget*>(m_stub) : this;
  return QRect(GlassCard::mapToHost(shown, QPoint(0, 0)), shown->size());
}

void MessageBand::changeEvent(QEvent* event) {
  QWidget::changeEvent(event);
  if (event->type() == QEvent::PaletteChange || event->type() == QEvent::FontChange) {
    refresh(); // the level's colours and the lines of the new font
  }
}

void MessageBand::refresh() {
  if (m_refreshing) {
    return;
  }
  m_refreshing = true;
  const MessageLog& log = m_center.log();
  const qreal ratio = devicePixelRatioF();
  const int side = m_text->fontMetrics().height();
  switch (log.shown()) {
  case MessageLog::Shown::None:
    m_fullRow->hide();
    m_stubRow->hide();
    setProperty("state", QStringLiteral("none"));
    setProperty("message", QString());
    break;
  case MessageLog::Shown::Full: {
    const MessageEntry& entry = *log.full();
    const QPixmap pixmap = levelPixmap(entry.level, side, ratio, false);
    m_icon->setPixmap(pixmap);
    m_icon->setVisible(!pixmap.isNull());
    m_icon->setToolTip(noticeLevelWord(entry.level));
    m_icon->setProperty("noticeLevel", noticeLevelName(entry.level));
    styleForLevel(m_text, entry.level);
    m_text->setToolTip(noticeLevelText(entry.level, entry.text));
    m_text->setProperty("noticeLevel", noticeLevelName(entry.level));
    m_action->setText(entry.action);
    m_action->setAccessibleName(entry.action);
    m_action->setToolTip(m_center.actionTooltip(entry.text));
    m_action->setVisible(!entry.action.isEmpty());
    {
      const QString lead = entry.action.isEmpty() ? QString() : m_center.leadAction(entry.text);
      m_lead->setText(lead);
      m_lead->setAccessibleName(lead);
      m_lead->setToolTip(m_center.leadTooltip(entry.text));
      m_lead->setVisible(!lead.isEmpty());
    }
    m_stubRow->hide();
    m_fullRow->show();
    setProperty("state", QStringLiteral("full"));
    setProperty("message", entry.text);
    break;
  }
  case MessageLog::Shown::Stub: {
    const MessageEntry& entry = *log.stub();
    const QPixmap pixmap = levelPixmap(entry.level, side, ratio, false);
    m_stub->setIcon(pixmap.isNull() ? QIcon() : QIcon(pixmap));
    m_stub->setIconSize(QSize(side, side));
    // Dimmed: the quiet text's colour, whatever the level (its icon says
    // it); the card itself does not fade, which would leave the text under
    // 4.5:1 over a light view (mitcad#6416).
    setRoleStyleSheet(m_stub, quietTextRole());
    m_stub->setToolTip(tr("%1\nClick for this session's messages.").arg(noticeLevelText(entry.level, entry.text)));
    m_fullRow->hide();
    m_stubRow->show();
    setProperty("state", QStringLiteral("stub"));
    setProperty("message", entry.text);
    break;
  }
  }
  fitText();
  updateGeometry();
  m_refreshing = false;
  // Another message in place of the one under the pointer: its places, or
  // none (mitcad#1609).
  updateNoticeHover();
  emit layoutChanged();
  // A message's button shown or gone where it was (mitcad#1416): its place
  // logged once the band is laid out.
  TestSync::singleShot(0, this, [this] { logPlaces(); });
}

void MessageBand::fitText() {
  const MessageLog& log = m_center.log();
  const int width = m_width > 0 ? m_width : 600;
  if (const MessageEntry* full = log.full()) {
    int room = width - m_close->minimumWidth() - 8;
    if (m_icon->isVisibleTo(this)) {
      room -= m_icon->sizeHint().width() + 8;
    }
    if (!full->action.isEmpty()) {
      room -= m_action->sizeHint().width() + 8;
    }
    if (!m_lead->text().isEmpty() && !m_lead->isHidden()) {
      room -= m_lead->sizeHint().width() + 8; // mitcad#3617
    }
    m_text->setText(fitLines(oneLine(noticeLevelText(full->level, full->text)), m_text->font(), room, 2));
  } else if (const MessageEntry* latest = log.stub()) {
    // One line: the icon, the word and as much of the text as fits.
    // Less its × at the row's end (mitcad#5787).
    const int room = width - m_stub->iconSize().width() - 24 - m_stubClose->minimumWidth() - 8;
    QString text = oneLine(noticeLevelText(latest->level, latest->text));
    if (latest->count > 1) {
      text += QStringLiteral(" (%1%2)").arg(QChar(0x00D7)).arg(latest->count);
    }
    m_stub->setText(m_stub->fontMetrics().elidedText(text, Qt::ElideRight, std::max(60, room)));
    m_stub->updateGeometry();
  }
}

void MessageBand::logPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  QString places;
  if (m_close->isVisible()) {
    // With the row's middle and the button's icon and size, which the UI
    // tests check it against (mitcad#2182).
    const int middle = GlassCard::mapToHost(m_fullRow, m_fullRow->rect().center()).y();
    places = QStringLiteral("Message band close at %1, row middle %2, icon %3 %4 px in %5x%6")
                 .arg(placeText(m_close))
                 .arg(middle)
                 .arg(QLatin1String(kCloseIcon))
                 .arg(m_close->iconSize().width())
                 .arg(m_close->width())
                 .arg(m_close->height());
  } else if (m_stub->isVisible()) {
    places = QStringLiteral("Message stub at %1").arg(placeText(m_stub));
  }
  if (!places.isEmpty() && places != m_loggedPlaces) {
    m_loggedPlaces = places;
    qDebug().noquote() << places;
  }
  // Where the stub's × is (mitcad#5787).
  const QString stubClose =
      m_stubClose->isVisible() ? QStringLiteral("Message stub close at %1").arg(placeText(m_stubClose)) : QString();
  if (stubClose != m_loggedStubClosePlace) {
    m_loggedStubClosePlace = stubClose;
    if (!stubClose.isEmpty()) {
      qDebug().noquote() << stubClose;
    }
  }
  // Where its message is, for a hover (mitcad#1327).
  const QString text = m_text->isVisible() ? QStringLiteral("Message band text at %1").arg(placeText(m_text)) : QString();
  if (!text.isEmpty() && text != m_loggedTextPlace) {
    m_loggedTextPlace = text;
    qDebug().noquote() << text;
  }
  // Where the message's button is (mitcad#1416), with its label.
  const QString action = m_action->isVisible()
                             ? QStringLiteral("Message band action %1 at %2").arg(m_action->text(), placeText(m_action))
                             : QString();
  if (action != m_loggedActionPlace) {
    m_loggedActionPlace = action;
    if (!action.isEmpty()) {
      qDebug().noquote() << action;
    }
  }
  // And its second button's (mitcad#3617), logged the same way.
  const QString lead =
      m_lead->isVisible() ? QStringLiteral("Message band action %1 at %2").arg(m_lead->text(), placeText(m_lead))
                          : QString();
  if (lead != m_loggedLeadPlace) {
    m_loggedLeadPlace = lead;
    if (!lead.isEmpty()) {
      qDebug().noquote() << lead;
    }
  }
}

// ---------------------------------------------------------------------------
// MessageHistory

MessageHistory::MessageHistory(const MessageCenter& center, QWidget* window, Scope scope)
    : QFrame(window), m_center(center), m_scope(scope) {
  setObjectName(scope == Scope::Warnings ? QStringLiteral("warningHistory") : QStringLiteral("messageHistory"));
  setFrameShape(QFrame::StyledPanel);
  setAutoFillBackground(true);
  setBackgroundRole(QPalette::Base);
  setFocusPolicy(Qt::StrongFocus);
  auto* column = new QVBoxLayout(this);
  column->setContentsMargins(8, 8, 8, 8);
  column->setSpacing(6);
  if (scope == Scope::Warnings) {
    // A small window of its own over the window (mitcad#4510), so that it
    // opens at the click on any display, a detached Timeline's too, and is
    // not cut by a low window; not a popup, which would grab the mouse.
    setWindowFlags(Qt::Tool | Qt::FramelessWindowHint);
  }
  m_title = new QLabel(scope == Scope::Warnings ? tr("Warnings") : tr("Messages"));
  QFont bold = m_title->font();
  bold.setBold(true);
  m_title->setFont(bold);
  if (scope == Scope::Warnings) {
    // Its header moves it (mitcad#4510).
    m_title->setCursor(Qt::SizeAllCursor);
    m_title->setToolTip(tr("Drag to move the list"));
  }
  column->addWidget(m_title);
  m_scroll = new QScrollArea;
  m_scroll->setObjectName(QStringLiteral("messageHistoryRows"));
  m_scroll->setFrameShape(QFrame::NoFrame);
  m_scroll->setWidgetResizable(true);
  m_scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  m_rows = new HistoryRows;
  m_rowsLayout = new QVBoxLayout(m_rows);
  m_rowsLayout->setContentsMargins(0, 0, 0, 0);
  m_rowsLayout->setSpacing(0);
  m_scroll->setWidget(m_rows);
  column->addWidget(m_scroll, 1);
  // Where the list is scrolled to, for the UI tests (mitcad#5787): once the
  // events of a drag or a wheel turn are handled.
  connect(m_scroll->verticalScrollBar(), &QScrollBar::valueChanged, this, [this] {
    if (m_scrollLogPending) {
      return;
    }
    m_scrollLogPending = true;
    TestSync::singleShot(0, this, [this] {
      m_scrollLogPending = false;
      if (isVisible()) {
        const QScrollBar* bar = m_scroll->verticalScrollBar();
        const QString end = bar->value() <= bar->minimum()   ? QStringLiteral(" (the top)")
                            : bar->value() >= bar->maximum() ? QStringLiteral(" (the end)")
                                                             : QString();
        qDebug().noquote() << QStringLiteral("%1 scrolled to %2 of %3%4")
                                  .arg(logName())
                                  .arg(bar->value())
                                  .arg(bar->maximum())
                                  .arg(end);
      }
    });
  });
  hide();
}

int MessageHistory::fittedHeight(int most) const {
  // What is not the list: the frame, the margins, the title and the gap
  // under it, as the panel's layout has them.
  const QMargins margins = layout()->contentsMargins();
  const int chrome = 2 * frameWidth() + margins.top() + margins.bottom() + m_title->sizeHint().height() +
                     std::max(0, layout()->spacing());
  const int rows = m_rows->sizeHint().height() + 2 * m_scroll->frameWidth();
  // Never lower than the list can be (mitcad#5787): a panel lower than its
  // layout's least height lays the list out past its bottom edge, where
  // the scroll bar's end is cut off.
  const int least = chrome + m_scroll->minimumSizeHint().height();
  return std::max(least, std::min(most, chrome + rows));
}

void MessageHistory::open(const QRect& anchor, QWidget* opener) {
  m_opener = opener;
  if (QWidget* now = QApplication::focusWidget(); now != this && !isAncestorOf(now)) {
    m_keyboardBefore = now;
  }
  // Within the window's part of its display (mitcad#5787): a window taller
  // than its display, or lower than the list, cuts no part of it off.
  const QRect area = usableArea();
  const int wide = std::max(200, std::min(560, area.width() - 2 * kHistoryMargin));
  resize(wide, height());
  fill();
  // As high as its rows, at most 60 % of its room and never more than the
  // room itself, above the anchor.
  const int room = std::max(1, area.height() - 2 * kHistoryMargin);
  const int tall = std::min(room, fittedHeight(std::max(120, area.height() * 3 / 5)));
  const int x = std::clamp(anchor.center().x() - wide / 2, area.left() + kHistoryMargin,
                           std::max(area.left() + kHistoryMargin, area.right() + 1 - wide - kHistoryMargin));
  const int y = std::clamp(anchor.top() - 6 - tall, area.top() + kHistoryMargin,
                           std::max(area.top() + kHistoryMargin, area.bottom() + 1 - tall - kHistoryMargin));
  setGeometry(x, y, wide, tall);
  show();
  raise();
  takeKeyboard();
  qApp->installEventFilter(this);
  qDebug().noquote() << QStringLiteral("%1: %2 entries").arg(logName()).arg(static_cast<int>(listed().size()));
  // The rows' places once they are laid out.
  TestSync::singleShot(0, this, [this] { logRows(); });
}

void MessageHistory::openNear(const QPoint& global, QWidget* host) {
  dismiss();
  m_opener = nullptr;
  m_dragOffset.reset();
  // On the display of the click (a detached Timeline's on another one too).
  QScreen* screen = QGuiApplication::screenAt(global);
  if (screen == nullptr && host != nullptr) {
    screen = host->screen();
  }
  if (screen == nullptr) {
    screen = parentWidget()->screen();
  }
  m_screenArea = screen != nullptr ? screen->availableGeometry() : QRect();
  if (isWindow()) {
    create();
    if (QWindow* handle = windowHandle(); handle != nullptr && screen != nullptr) {
      handle->setScreen(screen);
    }
  }
  const QRect area = usableArea();
  // As wide as Command Search, within the room it has.
  const int wide = std::max(200, std::min(520, area.width() - 2 * kHistoryMargin));
  const QPoint at = isWindow() ? global : parentWidget()->mapFromGlobal(global);
  // Its header just below and right of the pointer, which then rests on it.
  present(at.x() - 16, at.y() + 4, wide);
}

QRect MessageHistory::usableArea() const {
  if (isWindow()) {
    // A window of its own (the warning history): its display's usable area.
    return m_screenArea.isValid() ? m_screenArea : QRect(QPoint(0, 0), parentWidget()->size());
  }
  QWidget* window = parentWidget();
  QRect area = window->rect();
  if (QScreen* screen = window->screen()) {
    const QRect usable = screen->availableGeometry();
    area &= QRect(window->mapFromGlobal(usable.topLeft()), usable.size());
  }
  return area.isValid() ? area : window->rect();
}

void MessageHistory::present(int x, int y, int wide) {
  resize(wide, height());
  fill();
  const QRect area = usableArea();
  // As high as its rows, at most 60 % of its room and never more than the
  // room itself (mitcad#5787).
  const int room = std::max(1, area.height() - 2 * kHistoryMargin);
  const int tall = std::min(room, fittedHeight(std::max(120, area.height() * 3 / 5)));
  const int left = std::clamp(x, area.left() + kHistoryMargin,
                              std::max(area.left() + kHistoryMargin, area.right() + 1 - wide - kHistoryMargin));
  const int top = std::clamp(y, area.top() + kHistoryMargin,
                             std::max(area.top() + kHistoryMargin, area.bottom() + 1 - tall - kHistoryMargin));
  setGeometry(left, top, wide, tall);
  show();
  raise();
  if (isWindow()) {
    activateWindow(); // for Esc
  }
  takeKeyboard();
  qApp->installEventFilter(this);
  qDebug().noquote() << QStringLiteral("%1: %2 entries at %3,%4 %5x%6")
                            .arg(logName())
                            .arg(static_cast<int>(listed().size()))
                            .arg(left)
                            .arg(top)
                            .arg(wide)
                            .arg(tall);
  TestSync::singleShot(0, this, [this] { logRows(); });
}

QString MessageHistory::logName() const {
  return m_scope == Scope::Warnings ? QStringLiteral("Warning history") : QStringLiteral("Message history");
}

std::vector<const MessageEntry*> MessageHistory::listed() const {
  if (m_scope == Scope::Warnings) {
    return m_center.log().warningHistory();
  }
  std::vector<const MessageEntry*> all;
  for (const MessageEntry& entry : m_center.log().entries()) {
    all.push_back(&entry);
  }
  return all;
}

void MessageHistory::mousePressEvent(QMouseEvent* event) {
  // The header of the warning history moves it (mitcad#4510).
  if (m_scope == Scope::Warnings && event->button() == Qt::LeftButton &&
      m_title->geometry().adjusted(-8, -8, 8, 4).contains(event->position().toPoint())) {
    m_dragOffset = event->position().toPoint();
    event->accept();
    return;
  }
  QFrame::mousePressEvent(event);
}

void MessageHistory::mouseMoveEvent(QMouseEvent* event) {
  if (m_dragOffset && (event->buttons() & Qt::LeftButton)) {
    const QRect area = usableArea();
    const QPoint wanted = mapToParent(event->position().toPoint()) - *m_dragOffset;
    move(std::clamp(wanted.x(), area.left(), std::max(area.left(), area.right() + 1 - width())),
         std::clamp(wanted.y(), area.top(), std::max(area.top(), area.bottom() + 1 - height())));
    event->accept();
    return;
  }
  QFrame::mouseMoveEvent(event);
}

void MessageHistory::mouseReleaseEvent(QMouseEvent* event) {
  if (m_dragOffset) {
    m_dragOffset.reset();
    qDebug().noquote() << QStringLiteral("%1 moved to %2,%3").arg(logName()).arg(x()).arg(y());
    event->accept();
    return;
  }
  QFrame::mouseReleaseEvent(event);
}

void MessageHistory::dismiss() {
  if (isHidden()) {
    return;
  }
  qApp->removeEventFilter(this);
  returnKeyboard();
  hide();
  qDebug().noquote() << QStringLiteral("%1: closed").arg(logName());
}

void MessageHistory::takeKeyboard() {
  if (m_shown.empty()) {
    setFocus(Qt::PopupFocusReason);
  } else {
    setCurrent(0, false); // the newest message, at the top
  }
}

void MessageHistory::returnKeyboard() {
  // The warning history's window gives it back to the window by itself.
  const QWidget* now = QApplication::focusWidget();
  if (!isWindow() && m_keyboardBefore != nullptr && now != nullptr && (now == this || isAncestorOf(now)) &&
      m_keyboardBefore->isVisible() && m_keyboardBefore->isEnabled()) {
    m_keyboardBefore->setFocus(Qt::PopupFocusReason);
  }
  m_keyboardBefore = nullptr;
}

void MessageHistory::setCurrent(int index, bool intoView) {
  if (index < 0 || index >= static_cast<int>(m_shown.size())) {
    return;
  }
  m_current = index;
  QToolButton* row = m_shown[static_cast<std::size_t>(index)].button;
  static_cast<HistoryRows*>(m_rows)->setCurrent(row);
  if (!row->hasFocus()) {
    row->setFocus(Qt::PopupFocusReason);
  }
  if (intoView) {
    reveal(row);
  }
}

void MessageHistory::reveal(const QWidget* row) {
  QScrollBar* bar = m_scroll->verticalScrollBar();
  const int room = m_scroll->viewport()->height();
  const int top = row->y();
  const int bottom = top + row->height();
  if (top < bar->value() || row->height() >= room) {
    bar->setValue(top);
  } else if (bottom > bar->value() + room) {
    bar->setValue(bottom - room);
  }
}

void MessageHistory::activateRow(int index) {
  if (index < 0 || index >= static_cast<int>(m_shown.size())) {
    return;
  }
  setCurrent(index, false);
  // A copy: what it opens may open the history again.
  const MessageEntry entry = m_shown[static_cast<std::size_t>(index)].entry;
  if (!entry.details.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Message history: details of entry %1").arg(entry.number);
    dismiss();
    emit detailsChosen(entry.details);
  } else if (!entry.feature.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Message history: selected %1").arg(entry.feature);
    dismiss();
    emit featureChosen(entry.feature);
  } else {
    toggleWhole(index);
  }
}

void MessageHistory::toggleWhole(int index) {
  if (index < 0 || index >= static_cast<int>(m_shown.size()) || !m_shown[static_cast<std::size_t>(index)].foldable) {
    return;
  }
  Row& row = m_shown[static_cast<std::size_t>(index)];
  row.whole = !row.whole;
  showRowText(row);
  refit();
  if (row.whole) {
    qDebug().noquote() << QStringLiteral("%1 row %2 unfolded: %3 lines")
                              .arg(logName())
                              .arg(index + 1)
                              .arg(row.button->text().count(QLatin1Char('\n')) + 1);
  } else {
    qDebug().noquote() << QStringLiteral("%1 row %2 folded").arg(logName()).arg(index + 1);
  }
  // Once the rows are laid out.
  const QPointer<QToolButton> button = row.button;
  TestSync::singleShot(0, this, [this, button] {
    if (button != nullptr && isVisible()) {
      reveal(button);
      m_rows->update(); // the current row's band at its new place
      logRows();
    }
  });
}

void MessageHistory::refit() {
  const QRect area = usableArea();
  const int room = std::max(1, area.height() - 2 * kHistoryMargin);
  const int tall = std::min(room, fittedHeight(std::max(120, area.height() * 3 / 5)));
  const int wanted = isWindow() ? y() : y() + height() - tall;
  const int top = std::clamp(wanted, area.top() + kHistoryMargin,
                             std::max(area.top() + kHistoryMargin, area.bottom() + 1 - tall - kHistoryMargin));
  setGeometry(x(), top, width(), tall);
}

bool MessageHistory::takesKey(const QKeyEvent& key) const {
  // Esc closes it rather than cancelling what the window would cancel; Copy
  // is the current message's, never the design's components (mitcad#7827).
  if (key.key() == Qt::Key_Escape || matchesByPosition(key, QKeySequence::Copy)) {
    return true;
  }
  if ((key.modifiers() & ~Qt::KeypadModifier) != Qt::NoModifier || m_shown.empty()) {
    return false;
  }
  switch (key.key()) {
  case Qt::Key_Up:
  case Qt::Key_Down:
  case Qt::Key_Left:
  case Qt::Key_Right:
  case Qt::Key_Home:
  case Qt::Key_End:
  case Qt::Key_PageUp:
  case Qt::Key_PageDown:
  case Qt::Key_Return:
  case Qt::Key_Enter:
  case Qt::Key_Space:
    return true;
  default:
    return false;
  }
}

bool MessageHistory::handleKey(const QKeyEvent& key) {
  if (!takesKey(key) || key.key() == Qt::Key_Space) {
    return false; // Space presses the row as any button
  }
  if (key.key() == Qt::Key_Escape) {
    dismiss();
    return true;
  }
  const int last = static_cast<int>(m_shown.size()) - 1;
  if (matchesByPosition(key, QKeySequence::Copy)) {
    if (m_current >= 0 && m_current <= last && !key.isAutoRepeat()) {
      copyMessage(m_shown[static_cast<std::size_t>(m_current)].entry);
    }
    return true;
  }
  int to = std::max(0, m_current);
  // Rows of one line in the list's height, one of them kept in sight.
  const int page = std::max(1, m_scroll->viewport()->height() / std::max(1, m_shown.front().button->height()) - 1);
  switch (key.key()) {
  case Qt::Key_Up:
    --to;
    break;
  case Qt::Key_Down:
    ++to;
    break;
  case Qt::Key_Home:
    to = 0;
    break;
  case Qt::Key_End:
    to = last;
    break;
  case Qt::Key_PageUp:
    to -= page;
    break;
  case Qt::Key_PageDown:
    to += page;
    break;
  case Qt::Key_Return:
  case Qt::Key_Enter:
    if (!key.isAutoRepeat()) {
      activateRow(m_current);
    }
    return true;
  default:
    return true; // Left and Right would leave the list
  }
  to = std::clamp(to, 0, last);
  if (to != m_current) {
    setCurrent(to, true);
    qDebug().noquote() << QStringLiteral("%1 current row: %2").arg(logName()).arg(to + 1);
  }
  return true;
}

void MessageHistory::contextMenuEvent(QContextMenuEvent* event) {
  event->accept();
  int index = -1;
  QPoint at = event->globalPos();
  if (event->reason() == QContextMenuEvent::Keyboard) {
    index = m_current;
    if (index >= 0) {
      const QToolButton* row = m_shown[static_cast<std::size_t>(index)].button;
      at = row->mapToGlobal(QPoint(row->iconSize().width(), row->height()));
    }
  } else if (m_scroll->viewport()->rect().contains(m_scroll->viewport()->mapFromGlobal(at))) {
    // The row at that height, also right of its text.
    const int y = m_rows->mapFromGlobal(at).y();
    for (std::size_t i = 0; i < m_shown.size(); ++i) {
      const QRect row = m_shown[i].button->geometry();
      if (y >= row.top() && y <= row.bottom()) {
        index = static_cast<int>(i);
        break;
      }
    }
  }
  MessageMenu menu;
  if (index >= 0) {
    setCurrent(index, false);
    const Row& row = m_shown[static_cast<std::size_t>(index)];
    menu.message = row.entry;
    menu.foldable = row.foldable;
    menu.whole = row.whole;
    menu.copyKey = true;
  }
  for (const Row& row : m_shown) {
    menu.all.push_back(row.entry);
  }
  const QPointer<MessageHistory> self(this);
  const bool toggled = execMessageMenu(this, at, menu);
  if (self != nullptr && toggled && isVisible()) {
    toggleWhole(index);
  }
}

void MessageHistory::showRowText(const Row& row) {
  const MessageEntry& entry = row.entry;
  const bool details = !entry.details.isEmpty();
  const QFontMetrics metrics = row.button->fontMetrics();
  const QString more = details ? tr("Details…") : QString();
  const QString start = messageTimeText(entry) + QStringLiteral("   ");
  QString whole;
  QString text;
  if (row.whole) {
    QStringList lines;
    for (const QString& paragraph : (start + messageWholeText(entry)).split(QLatin1Char('\n'))) {
      lines << fitLines(paragraph, row.button->font(), row.room, std::numeric_limits<int>::max());
    }
    if (details) {
      lines << more;
    }
    whole = lines.join(QLatin1Char('\n'));
    text = whole;
  } else {
    // Details… stays whole after the text, which gives way to it.
    const QString end = details ? QStringLiteral("   ") + more : QString();
    text = metrics.elidedText(start + oneLine(messageWholeText(entry)), Qt::ElideRight,
                              std::max(40, row.room - metrics.horizontalAdvance(end))) +
           end;
  }
  // An & of the message is no underlined letter.
  row.button->setText(text.replace(QLatin1Char('&'), QStringLiteral("&&")));
  static_cast<HistoryRow*>(row.button)->setWholeText(whole);
  QString tip = noticeLevelText(entry.level, entry.text);
  if (details) {
    tip += QLatin1Char('\n') + tr("Click to see the details");
  } else if (!entry.feature.isEmpty()) {
    tip += QLatin1Char('\n') + tr("Click to select the feature");
  } else if (row.foldable) {
    tip += QLatin1Char('\n') + (row.whole ? tr("Click to show it on one line") : tr("Click to show the whole message"));
  }
  // Where the log has it (mitcad#4011): its line "Message log entry <n>".
  if (entry.number > 0) {
    tip += QLatin1Char('\n') + tr("Log entry %1").arg(entry.number);
  }
  row.button->setToolTip(tip);
}

void MessageHistory::fill() {
  m_shown.clear();
  m_current = -1;
  static_cast<HistoryRows*>(m_rows)->setCurrent(nullptr);
  while (QLayoutItem* item = m_rowsLayout->takeAt(0)) {
    delete item->widget();
    delete item;
  }
  // It opens at its top, the newest message (mitcad#5787: not where an
  // earlier opening was scrolled to).
  m_scroll->verticalScrollBar()->setValue(0);
  const std::vector<const MessageEntry*> entries = listed();
  if (entries.empty()) {
    auto* none = new QLabel(m_scope == Scope::Warnings ? tr("No warnings yet in this session.")
                                                       : tr("No messages yet in this session."));
    setRoleStyleSheet(none, ColorRole::TextSecondary); // quiet, not greyed (mitcad#6415)
    m_rowsLayout->addWidget(none);
    m_rowsLayout->addStretch(1);
    return;
  }
  const qreal ratio = devicePixelRatioF();
  const int side = fontMetrics().height();
  // The rows' room (mitcad#5787): the panel's width less its frame, its
  // margins, the list's frame and the vertical scroll bar's room, kept
  // also for a transient bar that shows over the list. Each row's text is
  // elided to it less the row's own icon and padding, measured in the
  // style in use (macOS's tool buttons pad more than Qt's portable style).
  const QMargins margins = layout()->contentsMargins();
  const int rowRoom = std::max(1, width() - 2 * frameWidth() - margins.left() - margins.right() -
                                      2 * m_scroll->frameWidth() -
                                      m_scroll->verticalScrollBar()->sizeHint().width());
  int index = 0;
  for (const MessageEntry* listedEntry : entries) {
    const MessageEntry& entry = *listedEntry;
    ++index;
    // A message with details (mitcad#4397: a send's warnings) opens them.
    const bool details = !entry.details.isEmpty();
    auto* row = new HistoryRow(entry.level);
    row->setObjectName(QStringLiteral("messageHistoryRow"));
    row->setAutoRaise(true);
    // By a click, the arrow keys and as the history opens; Tab does not stop
    // at each of them (mitcad#7827).
    row->setFocusPolicy(Qt::ClickFocus);
    row->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
    row->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Fixed);
    row->setIcon(QIcon(levelPixmap(entry.level, side, ratio, true)));
    row->setIconSize(QSize(side, side));
    if (isProblem(entry.level)) {
      styleForLevel(row, entry.level); // before its padding is measured
    }
    // Its icon and padding: its width with one letter, less the letter's.
    const QString probe = QStringLiteral("M");
    row->setText(probe);
    const int padding = std::max(0, row->sizeHint().width() - row->fontMetrics().horizontalAdvance(probe));
    Row shown;
    shown.button = row;
    shown.entry = entry;
    shown.room = rowRoom - padding - 2;
    const QString line = messageTimeText(entry) + QStringLiteral("   ") + oneLine(messageWholeText(entry)) +
                         (details ? QStringLiteral("   ") + tr("Details…") : QString());
    shown.foldable = row->fontMetrics().horizontalAdvance(line) > shown.room;
    const bool clickable = details || !entry.feature.isEmpty() || shown.foldable;
    row->setClickable(clickable);
    if (clickable) {
      row->setCursor(Qt::PointingHandCursor);
    }
    // Whole for a screen reader, also while the row elides it.
    row->setAccessibleName(line);
    showRowText(shown);
    row->setProperty("historyLine", QStringLiteral("%1 row %2: %3 %4%5%6")
                                        .arg(logName())
                                        .arg(index)
                                        .arg(noticeLevelName(entry.level), logname::text(oneLine(entry.text)),
                                             entry.resolved ? QStringLiteral(" (put right)") : QString(),
                                             details ? QStringLiteral(" (details)") : QString()));
    const int at = index - 1; // in m_shown
    row->onKey = [this](const QKeyEvent& key) { return handleKey(key); };
    row->onFocus = [this, at] {
      if (at < static_cast<int>(m_shown.size())) {
        m_current = at;
        static_cast<HistoryRows*>(m_rows)->setCurrent(m_shown[static_cast<std::size_t>(at)].button);
      }
    };
    connect(row, &QToolButton::clicked, this, [this, at] { activateRow(at); });
    m_shown.push_back(std::move(shown));
    // At the left edge as a list reads: a wide tool button centres its
    // icon and text.
    m_rowsLayout->addWidget(row, 0, Qt::AlignLeft);
  }
  m_rowsLayout->addStretch(1);
}

void MessageHistory::logRows() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (isHidden()) {
    return;
  }
  const QRect viewport(m_scroll->viewport()->mapTo(this, QPoint(0, 0)), m_scroll->viewport()->size());
  int logged = 0;
  for (int i = 0; i < m_rowsLayout->count() && logged < kHistoryRowsLogged; ++i) {
    QWidget* row = m_rowsLayout->itemAt(i)->widget();
    if (row == nullptr || !qobject_cast<QToolButton*>(row)) {
      continue;
    }
    const QPoint middle = row->mapTo(this, row->rect().center());
    if (!viewport.contains(middle)) {
      continue; // scrolled out of sight
    }
    qDebug().noquote() << QStringLiteral("%1 at %2").arg(row->property("historyLine").toString(), placeText(row));
    ++logged;
  }
  logScrollBar();
}

void MessageHistory::logScrollBar(int tries) {
  if (!uiPlacesLogged()) {
    return;
  }
  if (isHidden()) {
    return;
  }
  QScrollBar* bar = m_scroll->verticalScrollBar();
  // The scroll area shows its bar a turn of the events after its range is
  // set (a queued connection in Qt): the bar is waited for a moment.
  if (!bar->isVisible() && bar->maximum() > bar->minimum() && tries < 10) {
    TestSync::singleShot(20, this, [this, tries] { logScrollBar(tries + 1); });
    return;
  }
  if (!bar->isVisible() || bar->maximum() <= bar->minimum()) {
    qDebug().noquote() << QStringLiteral("%1 scroll bar: none").arg(logName());
    return;
  }
  // Whole within the panel (mitcad#5787): the bar's rectangle within the
  // panel's frame, and none of it clipped by the list or the panel.
  const QRect barRect(bar->mapTo(this, QPoint(0, 0)), bar->size());
  const bool inside = contentsRect().contains(barRect) && bar->visibleRegion() == QRegion(bar->rect());
  const auto rectText = [](const QWidget* widget) {
    const QPoint at = GlassCard::mapToHost(widget, QPoint(0, 0));
    return QStringLiteral("%1,%2 %3x%4").arg(at.x()).arg(at.y()).arg(widget->width()).arg(widget->height());
  };
  qDebug().noquote() << QStringLiteral("%1 scroll bar: %2, bar %3, panel %4, range %5-%6")
                            .arg(logName(), inside ? QStringLiteral("inside the panel") : QStringLiteral("outside the panel"),
                                 rectText(bar), rectText(this))
                            .arg(bar->minimum())
                            .arg(bar->maximum());
  // Its handle and the far end of its track, for a drag through the list.
  QStyleOptionSlider option;
  option.initFrom(bar);
  option.subControls = QStyle::SC_All;
  option.orientation = bar->orientation();
  option.minimum = bar->minimum();
  option.maximum = bar->maximum();
  option.sliderPosition = bar->sliderPosition();
  option.sliderValue = bar->value();
  option.singleStep = bar->singleStep();
  option.pageStep = bar->pageStep();
  option.upsideDown = bar->invertedAppearance();
  const QRect handle = bar->style()->subControlRect(QStyle::CC_ScrollBar, &option, QStyle::SC_ScrollBarSlider, bar);
  const QRect groove = bar->style()->subControlRect(QStyle::CC_ScrollBar, &option, QStyle::SC_ScrollBarGroove, bar);
  if (handle.isEmpty() || groove.isEmpty()) {
    return;
  }
  const QPoint handleAt = GlassCard::mapToHost(bar, handle.center());
  const QPoint endAt = GlassCard::mapToHost(bar, QPoint(handle.center().x(), groove.bottom()));
  qDebug().noquote() << QStringLiteral("%1 scroll handle at %2,%3").arg(logName()).arg(handleAt.x()).arg(handleAt.y());
  qDebug().noquote() << QStringLiteral("%1 scroll track end at %2,%3").arg(logName()).arg(endAt.x()).arg(endAt.y());
}

bool MessageHistory::event(QEvent* event) {
  // Its own keys, before a shortcut of the window has them.
  if (event->type() == QEvent::ShortcutOverride && takesKey(*static_cast<QKeyEvent*>(event))) {
    event->accept();
    return true;
  }
  // The warning history in a window of its own (mitcad#4510): a click in
  // another application is a click outside it too. Only when no window of
  // MitCad's is active a moment later: on Windows the menu that opened it
  // hands the activation back to the design's window as it closes, through
  // none for a moment, which closed the list as it opened (0.89.0-rc1); a
  // click in MitCad's own windows closes it through eventFilter.
  if (event->type() == QEvent::WindowDeactivate && isWindow() && isVisible() && m_dragOffset == std::nullopt) {
    TestSync::singleShot(kHistoryDeactivateMs, this, [this] {
      if (isVisible() && !m_dragOffset && QApplication::activeWindow() == nullptr &&
          QApplication::activePopupWidget() == nullptr) {
        dismiss();
      }
    });
  }
  return QFrame::event(event);
}

void MessageHistory::keyPressEvent(QKeyEvent* event) {
  if (handleKey(*event)) {
    event->accept();
    return;
  }
  QFrame::keyPressEvent(event);
}

bool MessageHistory::eventFilter(QObject* watched, QEvent* event) {
  if (event->type() == QEvent::MouseButtonPress && isVisible()) {
    auto* widget = qobject_cast<QWidget*>(watched);
    // Its own menu too (mitcad#7827), a window whose parent it is.
    bool inside = false;
    for (const QWidget* up = widget; up != nullptr && !inside; up = up->parentWidget()) {
      inside = up == this;
    }
    const bool opener =
        widget != nullptr && m_opener != nullptr && (widget == m_opener || m_opener->isAncestorOf(widget));
    if (widget != nullptr && !inside && !opener) {
      dismiss(); // a click elsewhere; the click goes on to where it was
    }
  }
  return QFrame::eventFilter(watched, event);
}

} // namespace mitcad
