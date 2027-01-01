// SPDX-License-Identifier: MIT
#include "UpdateNotice.hpp"

#include <QCoreApplication>
#include <QEvent>
#include <QHBoxLayout>
#include <QLabel>
#include <QProgressBar>
#include <QPushButton>
#include <QStringList>
#include <QTextDocumentFragment>
#include <QVBoxLayout>
#include <QtLogging>

#include "framework/Icons.hpp"
#include "framework/TestSync.hpp"
#include "../framework/PreferencesRowLayout.hpp"
#include "../framework/UiSizes.hpp"

namespace mitcad {

UpdateNotice::UpdateNotice(QWidget* parent, Placement placement) : QWidget(parent) {
  const bool page = placement == Placement::Page;
  setObjectName(page ? QStringLiteral("updatePreferencesNotice") : QStringLiteral("updateNotice"));
  m_logName = page ? QStringLiteral("Update notice in Preferences") : QStringLiteral("Update notice");
  // A bar: the icon, the text, the progress and the buttons in one row. The
  // page: the icon and the text in a row over the progress and the buttons,
  // which keeps the page as narrow as it was (mitcad#3838).
  QHBoxLayout* layout = nullptr;
  QHBoxLayout* textRow = nullptr;
  if (page) {
    auto* rows = new QVBoxLayout(this);
    rows->setContentsMargins(0, 4, 0, 0);
    textRow = new QHBoxLayout;
    // Wraps by itself in a narrow Preferences dialog, whose reflow would
    // replace a plain row (m_buttonRow stays this one).
    layout = new SettingRowLayout;
    rows->addLayout(textRow);
    rows->addLayout(layout);
  } else {
    layout = new QHBoxLayout(this);
    layout->setContentsMargins(8, 2, 8, 2);
    textRow = layout;
  }
  m_icon = new QLabel;
  m_icon->setPixmap(themeIcon(QStringLiteral("update")).pixmap(uiIconSize(20, 20)));
  textRow->addWidget(m_icon, 0, page ? Qt::AlignTop : Qt::Alignment());
  m_text = new QLabel;
  m_text->setTextFormat(Qt::RichText);
  m_text->setWordWrap(true);
  m_text->setTextInteractionFlags(Qt::NoTextInteraction);
  textRow->addWidget(m_text, 1);
  m_progress = new QProgressBar;
  m_progress->setMaximumWidth(240);
  layout->addWidget(m_progress);
  if (page) {
    layout->addStretch(1); // the buttons at the right end
  }
  m_buttonRow = layout;
  // Each button has a name of its own (updateNoticeInstall, ...), which the
  // tests find it by in any window (mitcad#1890).
  const auto button = [this, layout](const char* name, const QString& text, const QString& tip,
                                     void (UpdateNotice::*signal)()) {
    auto* b = new QPushButton(text);
    b->setObjectName(QLatin1String(name));
    b->setToolTip(tip);
    b->setAutoDefault(false);
    connect(b, &QPushButton::clicked, this, signal);
    layout->addWidget(b);
    return b;
  };
  // The notes of every release since this version, or the release's page
  // when it is the next one (mitcad#4362, UpdateController).
  m_notes = button("updateNoticeReleaseNotes", tr("&Release Notes"),
                   tr("Shows what changed in the releases since this version"), &UpdateNotice::releaseNotesClicked);
  m_install = button("updateNoticeInstall", tr("&Install"),
                     tr("Downloads, verifies and installs the update, then starts MitCad again"),
                     &UpdateNotice::installClicked);
  m_skip = button("updateNoticeSkip", tr("S&kip This Version"), tr("No more notices of this version"),
                  &UpdateNotice::skipClicked);
  m_later = button("updateNoticeLater", tr("&Later"), tr("Hides the notice until the next check"),
                   &UpdateNotice::laterClicked);
  m_cancel = button("updateNoticeCancel", tr("&Cancel"), QString(), &UpdateNotice::cancelClicked);
  m_retry = button("updateNoticeRetry", tr("&Try Again"),
                   tr("Checks for the update again and offers to install it"), &UpdateNotice::retryClicked);
  m_close = button("updateNoticeClose", tr("Cl&ose"), QString(), &UpdateNotice::closed);
  connect(m_later, &QPushButton::clicked, this, &UpdateNotice::closed);
}

QList<QPushButton*> UpdateNotice::buttons() const {
  QList<QPushButton*> all = m_actionButtons;
  all << m_notes << m_install << m_skip << m_later << m_cancel << m_retry << m_close;
  return all;
}

void UpdateNotice::setActions(const QList<UpdateAction>& actions) {
  if (actions == m_actions) {
    return;
  }
  m_actions = actions;
  // The one clicked may be among them: deleted once its click is over.
  for (QPushButton* b : m_actionButtons) {
    b->hide();
    b->setObjectName(QString());
    b->deleteLater();
  }
  m_actionButtons.clear();
  int place = m_buttonRow->indexOf(m_notes);
  for (const UpdateAction& action : actions) {
    auto* b = new QPushButton(action.label);
    // "updateNoticeAction-sign-in": the tests find it by it.
    b->setObjectName(QStringLiteral("updateNoticeAction-") + action.id);
    b->setToolTip(action.tip);
    b->setAutoDefault(false);
    connect(b, &QPushButton::clicked, this, [this, id = action.id] { emit actionClicked(id); });
    m_buttonRow->insertWidget(place++, b);
    b->show();
    m_actionButtons << b;
  }
}

void UpdateNotice::present(const QString& state, const QString& html) {
  if (state == QStringLiteral("offer") || state == QStringLiteral("progress")) {
    m_icon->setPixmap(themeIcon(QStringLiteral("update")).pixmap(uiIconSize(20, 20)));
  }
  m_text->setText(html);
  QStringList names;
  for (const QPushButton* b : buttons()) {
    if (!b->isHidden()) {
      names << b->text().remove(QLatin1Char('&'));
    }
  }
  qInfo().noquote() << QStringLiteral("%1 (%2): %3 [%4]")
                           .arg(m_logName, state, this->text(), names.join(QStringLiteral(", ")));
  // Where the buttons are, once laid out: the Windows tests click them, as
  // their keys (Alt+I) do not reach the bar's buttons there in session 0.
  TestSync::singleShot(50, this, [this] {
    QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
    for (const QPushButton* b : buttons()) {
      if (!b->isHidden()) {
        const QPoint center = b->mapTo(window(), b->rect().center());
        qDebug().noquote() << QStringLiteral("%1 %2 at %3,%4")
                                  .arg(m_logName, b->text().remove(QLatin1Char('&')))
                                  .arg(center.x())
                                  .arg(center.y());
      }
    }
  });
}

QString UpdateNotice::text() const { return QTextDocumentFragment::fromHtml(m_text->text()).toPlainText(); }

void UpdateNotice::showOffer(const QString& html, bool installable, bool skippable, const QList<UpdateAction>& actions,
                             bool notes) {
  m_progress->hide();
  setActions(actions);
  m_notes->setVisible(notes);
  m_install->setVisible(installable);
  m_skip->setVisible(skippable);
  m_later->show();
  m_cancel->hide();
  m_retry->hide();
  m_close->hide();
  present(QStringLiteral("offer"), html);
}

void UpdateNotice::showProgress(const QString& plain, qint64 received, qint64 total) {
  // Plain text: a message can carry what a server sent (mitcad#938).
  const QString html = plain.toHtmlEscaped();
  m_progress->show();
  if (total > 0) {
    m_progress->setRange(0, 1000);
    m_progress->setValue(static_cast<int>(received * 1000 / total));
  } else {
    m_progress->setRange(0, 0);
  }
  // Its own state, not whether it is on screen: a window in the background
  // (another design's tab) logs a new text only (mitcad#1890).
  const bool changed = m_cancel->isHidden() || m_text->text() != html;
  setActions({});
  for (QPushButton* b : {m_notes, m_install, m_skip, m_later, m_retry, m_close}) {
    b->hide();
  }
  m_cancel->show();
  if (changed) {
    present(QStringLiteral("progress"), html);
  }
}

void UpdateNotice::showMessage(const QString& plain, NoticeLevel level, bool retry, const QList<UpdateAction>& actions) {
  m_progress->hide();
  setActions(actions);
  for (QPushButton* b : {m_notes, m_install, m_skip, m_later, m_cancel}) {
    b->hide();
  }
  m_retry->setVisible(retry);
  m_close->show();
  // An error does not look like a success (mitcad#1040): the level's icon
  // and colour; information keeps the update icon.
  const QIcon icon = level == NoticeLevel::Information ? QIcon() : noticeIcon(level);
  m_icon->setPixmap((icon.isNull() ? themeIcon(QStringLiteral("update")) : icon).pixmap(uiIconSize(20, 20)));
  // Plain text: an error carries what a server sent, which must not be
  // read as markup (mitcad#938).
  QString html = plain.toHtmlEscaped();
  if (isProblem(level)) {
    html = QStringLiteral("<span style=\"color:%1\">%2</span>").arg(noticeColor(level, palette()).name(), html);
  }
  const QString state = level == NoticeLevel::Error     ? QStringLiteral("error")
                        : level == NoticeLevel::Warning ? QStringLiteral("warning")
                                                        : QStringLiteral("message");
  present(state, html);
}

} // namespace mitcad
