// SPDX-License-Identifier: MIT
#include "MyReportsDialog.hpp"

#include <utility>

#include <QDateTime>
#include <QDialogButtonBox>
#include <QFileInfo>
#include <QFont>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonValue>
#include <QLabel>
#include <QLocale>
#include <QPlainTextEdit>
#include <QPointer>
#include <QProgressBar>
#include <QPushButton>
#include <QSplitter>
#include <QTextBrowser>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include "cloud/CloudClient.hpp"
#include "files/RemoteTask.hpp"
#include "framework/Dialogs.hpp"
#include "framework/Icons.hpp"
#include "framework/ModelMessages.hpp"
#include "framework/PanelTree.hpp"
#include "framework/TestSync.hpp"
#include "framework/UiSizes.hpp"
#include "report/ReportDialogs.hpp"
#include "report/ReportText.hpp"

namespace mitcad::report {
namespace {

QString str(const QJsonObject& object, const char* name) {
  return object.value(QLatin1String(name)).toString();
}

// "18 Nov 2026 14:02" in the user's locale; "" for none.
QString when(const QString& text) {
  const QDateTime time = QDateTime::fromString(text, Qt::ISODate);
  return time.isValid() ? QLocale().toString(time.toLocalTime(), QLocale::ShortFormat) : QString();
}

QString statusOf(const QJsonObject& report) {
  return cloudStatusText(str(report, "status"), str(report, "fixed_in"));
}

QString visibilityOf(const QJsonObject& report) {
  return cloudVisibilityText(str(report, "visibility"), str(report, "organisation_name"));
}

// Why added files were not sent, in words (mitcad#7096).
QString filesFailure(const QJsonObject& answer) {
  const QJsonObject error = answer.value(QStringLiteral("error")).toObject();
  const QString cls = str(error, "class");
  if (cls == QLatin1String("cancelled")) {
    return MyReportsDialog::tr("The files were not sent. Send them again to go on from where it stopped.");
  }
  if (cls == QLatin1String("network") || cls == QLatin1String("too_many_requests") ||
      cls == QLatin1String("timed_out")) {
    return MyReportsDialog::tr("MitCad Cloud is not reachable just now; your files and text are kept here. Send them "
                               "again in a moment to go on from where it stopped.");
  }
  if (cls == QLatin1String("signed_out") || cls == QLatin1String("sign_in_ended")) {
    return MyReportsDialog::tr("Your MitCad Cloud sign-in has ended. Sign in again to send the files.");
  }
  if (cls == QLatin1String("too_large") && !error.value(QStringLiteral("detail")).toObject().contains(
                                               QStringLiteral("status"))) {
    // The core's words name the file and the limit.
    return modelMessage(str(error, "message"));
  }
  return MyReportsDialog::tr("Could not send the files: %1").arg(cloudErrorText(answer));
}

} // namespace

MyReportsDialog::MyReportsDialog(Host host, QWidget* parent) : QDialog(parent), m_host(std::move(host)) {
  setObjectName(QStringLiteral("myReports"));
  setWindowTitle(tr("My Reports"));
  auto* layout = new QVBoxLayout(this);
  m_state = new QLabel(this);
  m_state->setObjectName(QStringLiteral("myReportsState"));
  m_state->setWordWrap(true);
  layout->addWidget(m_state);
  // The app's own identity and the service's address (mitcad-cloud#36).
  m_identity = new QLabel(this);
  m_identity->setObjectName(QStringLiteral("myReportsIdentity"));
  m_identity->setWordWrap(true);
  m_identity->setVisible(false);
  layout->addWidget(m_identity);
  // New notices since the last look.
  m_notices = new QLabel(this);
  m_notices->setObjectName(QStringLiteral("myReportsNotices"));
  m_notices->setWordWrap(true);
  m_notices->setTextFormat(Qt::PlainText);
  m_notices->setVisible(false);
  layout->addWidget(m_notices);

  auto* waitingRow = new QHBoxLayout;
  m_waiting = new QLabel(this);
  m_waiting->setWordWrap(true);
  waitingRow->addWidget(m_waiting, 1);
  m_sendNow = new QPushButton(tr("Send &Now"), this);
  m_sendNow->setObjectName(QStringLiteral("myReportsSendNow"));
  m_sendNow->setAutoDefault(false);
  m_sendNow->setToolTip(tr("Sends the reports that wait on this computer"));
  waitingRow->addWidget(m_sendNow);
  layout->addLayout(waitingRow);
  connect(m_sendNow, &QPushButton::clicked, this, [this] {
    if (!m_host.sendWaiting) {
      return;
    }
    m_sendNow->setEnabled(false);
    qInfo().noquote() << QStringLiteral("My reports: Send Now");
    QPointer<MyReportsDialog> self(this);
    m_host.sendWaiting([self] {
      if (!self.isNull()) {
        self->load();
      }
    });
  });

  auto* splitter = new QSplitter(Qt::Vertical, this);
  m_list = new QTreeWidget(splitter);
  m_list->setObjectName(QStringLiteral("myReportsList"));
  m_list->setRootIsDecorated(false);
  panel::setCompactIndentation(m_list, panel::Indent::Flat);
  m_list->setUniformRowHeights(true);
  m_list->setHeaderLabels({tr("Report"), tr("Status"), tr("Who sees it"), tr("Replies"), tr("Changed")});
  m_list->header()->setStretchLastSection(false);
  m_list->header()->setSectionResizeMode(0, QHeaderView::Stretch);
  for (int column = 1; column < 5; ++column) {
    m_list->header()->setSectionResizeMode(column, QHeaderView::ResizeToContents);
  }
  m_detail = new QTextBrowser(splitter);
  m_detail->setObjectName(QStringLiteral("myReportsDetail"));
  m_detail->setOpenLinks(false);
  splitter->setStretchFactor(0, 1);
  splitter->setStretchFactor(1, 1);
  layout->addWidget(splitter, 1);
  // Answer the team: shown for a report they replied to or asked about, and
  // where the service takes files for every report that takes answers
  // (mitcad#7096).
  m_answerRow = new QWidget(this);
  auto* answerColumn = new QVBoxLayout(m_answerRow);
  answerColumn->setContentsMargins(0, 0, 0, 0);
  answerColumn->setSpacing(8);
  auto* answerLayout = new QHBoxLayout;
  answerColumn->addLayout(answerLayout);
  m_answer = new QPlainTextEdit(m_answerRow);
  m_answer->setObjectName(QStringLiteral("myReportsAnswer"));
  m_answer->setTabChangesFocus(true);
  m_answer->setPlaceholderText(tr("Answer MitCad's team"));
  m_answer->setFixedHeight(m_answer->fontMetrics().lineSpacing() * 4 + 12);
  answerLayout->addWidget(m_answer, 1);
  m_sendAnswer = new QPushButton(tr("Send &Answer"), m_answerRow);
  m_sendAnswer->setObjectName(QStringLiteral("myReportsSendAnswer"));
  m_sendAnswer->setAutoDefault(false);
  m_sendAnswer->setEnabled(false);
  m_sendAnswer->setToolTip(tr("Sends your answer to MitCad's team; it is seen as the report is"));
  auto* answerButtons = new QVBoxLayout;
  answerButtons->setSpacing(8);
  answerButtons->addWidget(m_sendAnswer);
  m_addFiles = new QPushButton(themeIcon(QStringLiteral("attach-add")), tr("Add &Files…"), m_answerRow);
  m_addFiles->setObjectName(QStringLiteral("myReportsAddFiles"));
  m_addFiles->setIconSize(uiIconSize(16, 16));
  m_addFiles->setAutoDefault(false);
  m_addFiles->setToolTip(tr("Add files to this report: the design or assembly that shows the problem, a picture"));
  m_addFiles->setVisible(false);
  answerButtons->addWidget(m_addFiles);
  answerButtons->addStretch(1);
  answerLayout->addLayout(answerButtons);
  // The files added, as in Send Feedback, and who sees them.
  m_filesBox = new QWidget(m_answerRow);
  m_filesBox->setObjectName(QStringLiteral("myReportsFiles"));
  auto* chips = new QGridLayout(m_filesBox);
  chips->setContentsMargins(0, 0, 0, 0);
  chips->setSpacing(4);
  m_filesBox->setVisible(false);
  answerColumn->addWidget(m_filesBox);
  m_filesNote = new QLabel(m_answerRow);
  m_filesNote->setObjectName(QStringLiteral("myReportsFilesNote"));
  m_filesNote->setTextFormat(Qt::PlainText);
  m_filesNote->setWordWrap(true);
  m_filesNote->setVisible(false);
  answerColumn->addWidget(m_filesNote);
  // Their upload.
  m_sendingRow = new QWidget(m_answerRow);
  auto* sendingLayout = new QHBoxLayout(m_sendingRow);
  sendingLayout->setContentsMargins(0, 0, 0, 0);
  m_sendingText = new QLabel(m_sendingRow);
  m_sendingText->setObjectName(QStringLiteral("myReportsSending"));
  m_sendingText->setTextFormat(Qt::PlainText);
  sendingLayout->addWidget(m_sendingText);
  m_sendingBar = new QProgressBar(m_sendingRow);
  m_sendingBar->setObjectName(QStringLiteral("myReportsProgress"));
  m_sendingBar->setRange(0, 100);
  sendingLayout->addWidget(m_sendingBar, 1);
  m_cancelSending = new QPushButton(tr("Cancel"), m_sendingRow);
  m_cancelSending->setObjectName(QStringLiteral("myReportsCancelSending"));
  m_cancelSending->setAutoDefault(false);
  m_cancelSending->setToolTip(tr("Stop sending; the files and the text stay here"));
  sendingLayout->addWidget(m_cancelSending);
  m_sendingRow->setVisible(false);
  answerColumn->addWidget(m_sendingRow);
  m_answerRow->setVisible(false);
  layout->addWidget(m_answerRow);
  connect(m_answer, &QPlainTextEdit::textChanged, this, &MyReportsDialog::updateSend);
  connect(m_addFiles, &QPushButton::clicked, this, &MyReportsDialog::pickFiles);
  connect(m_sendAnswer, &QPushButton::clicked, this, &MyReportsDialog::sendAnswer);
  connect(m_list, &QTreeWidget::currentItemChanged, this, [this] { selected(); });

  auto* buttons = new QDialogButtonBox(this);
  m_openPage = buttons->addButton(tr("&Open in Browser"), QDialogButtonBox::ActionRole);
  m_openPage->setObjectName(QStringLiteral("myReportsOpen"));
  m_openPage->setToolTip(tr("The report's page in MitCad Cloud"));
  m_openPage->setEnabled(false);
  m_refresh = buttons->addButton(tr("&Refresh"), QDialogButtonBox::ActionRole);
  QPushButton* close = buttons->addButton(QDialogButtonBox::Close);
  close->setDefault(true);
  connect(close, &QPushButton::clicked, this, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  connect(m_refresh, &QPushButton::clicked, this, [this] { load(); });
  connect(m_openPage, &QPushButton::clicked, this, &MyReportsDialog::openPage);
  if (m_host.openInCloud) {
    // The app's own identity: the page opens signed in (the account's page
    // with no report selected).
    m_openPage->setText(tr("&Open in MitCad Cloud"));
    m_openPage->setToolTip(tr("Opens the report, or your account, in MitCad Cloud in your browser, signed in"));
    m_openPage->setEnabled(true);
  }
  layout->addWidget(buttons);

  if (m_host.account.isEmpty()) {
    // Not signed in: the reports are in MitCad Cloud.
    m_state->setText(tr("Sign in to MitCad Cloud, or send a report without an account (Help › Send Feedback…), to "
                        "see the reports you sent, their status and MitCad's replies here."));
    m_list->setVisible(false);
    m_detail->setVisible(false);
    m_refresh->setVisible(false);
    m_openPage->setVisible(false);
    if (m_host.signIn) {
      QPushButton* signIn = buttons->addButton(tr("Sign &In…"), QDialogButtonBox::ActionRole);
      signIn->setObjectName(QStringLiteral("myReportsSignIn"));
      connect(signIn, &QPushButton::clicked, this, [this] {
        qInfo().noquote() << QStringLiteral("My reports: Sign In");
        accept();
        m_host.signIn();
      });
    }
    qInfo().noquote() << QStringLiteral("My reports: shown, not signed in");
  } else if (m_host.installation) {
    qInfo().noquote() << QStringLiteral("My reports: shown, without an account as %1 (%2)")
                             .arg(m_host.account, m_host.kind.isEmpty() ? QStringLiteral("installation") : m_host.kind);
  } else {
    qInfo().noquote() << QStringLiteral("My reports: shown, signed in as %1").arg(m_host.account);
  }
  QStringList identity;
  if (m_host.installation && m_host.kind == QLatin1String("ordinary")) {
    identity << tr("This computer's identity has an e-mail address or GitHub now: notices come by e-mail too. "
                   "Sign in to MitCad Cloud for projects.");
  } else if (m_host.installation) {
    identity << tr("Sent from this computer without an account: replies come here, not by e-mail. Open in MitCad "
                   "Cloud to add an e-mail address or link GitHub, so that notices also come by e-mail and other "
                   "computers can use the account.");
  }
  if (!m_host.serviceNote.isEmpty()) {
    identity << m_host.serviceNote;
  }
  m_identity->setText(identity.join(QLatin1Char(' ')));
  m_identity->setVisible(!identity.isEmpty());
  showWaiting();
  resize(820, 560);
  if (!m_host.account.isEmpty()) {
    load();
    loadNotices();
    loadPolicy();
  }
}

void MyReportsDialog::loadPolicy() {
  if (!m_host.run || !m_host.start) {
    return;
  }
  QPointer<MyReportsDialog> self(this);
  m_host.run({{QStringLiteral("cmd"), QStringLiteral("feedback_policy")}}, [self](const QJsonObject& answer) {
    if (self.isNull()) {
      return;
    }
    self->m_policy = answer.value(QStringLiteral("policy")).toObject();
    const bool takes = self->m_policy.value(QStringLiteral("issue_files")).toBool();
    qInfo().noquote() << (takes ? QStringLiteral("My reports: the service takes files")
                                : QStringLiteral("My reports: the service takes no files"));
    if (!self->m_shownIssue.isEmpty()) {
      self->showAnswerRow();
    }
  });
}

void MyReportsDialog::openPage() {
  QTreeWidgetItem* item = m_list->currentItem();
  const QString url = item != nullptr ? item->data(0, Qt::UserRole + 1).toString() : QString();
  if (m_host.openInCloud) {
    qInfo().noquote() << QStringLiteral("My reports: Open in MitCad Cloud");
    const QString next = url.isEmpty() || !m_host.pathOf ? QString() : m_host.pathOf(url);
    m_openPage->setEnabled(false);
    QPointer<MyReportsDialog> self(this);
    m_host.openInCloud(next, [self](bool opened, const QString& error) {
      if (self.isNull()) {
        return;
      }
      self->m_openPage->setEnabled(true);
      if (!opened) {
        self->m_state->setText(tr("Could not open MitCad Cloud: %1").arg(error));
      }
    });
    return;
  }
  if (!url.isEmpty() && m_host.open) {
    qInfo().noquote() << QStringLiteral("My reports: Open in Browser");
    m_host.open(QUrl(url));
  }
}

void MyReportsDialog::loadNotices() {
  if (!m_host.run) {
    return;
  }
  QPointer<MyReportsDialog> self(this);
  m_host.run({{QStringLiteral("cmd"), QStringLiteral("notices")}}, [self](const QJsonObject& answer) {
    if (!self.isNull()) {
      self->showNotices(answer);
    }
  });
}

void MyReportsDialog::showNotices(const QJsonObject& answer) {
  if (answer.value(QStringLiteral("error")).isObject()) {
    qInfo().noquote() << QStringLiteral("My reports notices: not read (%1)")
                             .arg(answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("class")).toString());
    return;
  }
  const QJsonArray items = answer.value(QStringLiteral("items")).toArray();
  if (items.isEmpty()) {
    qInfo().noquote() << QStringLiteral("My reports notices: none new");
    return;
  }
  QStringList lines;
  QJsonArray ids;
  for (const QJsonValue& value : items) {
    const QJsonObject notice = value.toObject();
    lines << cloudNoticeText(str(notice, "kind"), str(notice, "title"), str(notice, "detail"));
    ids.append(str(notice, "id"));
    const QString page = str(notice, "url");
    if (!page.isEmpty() && !m_newPages.contains(page)) {
      m_newPages << page;
    }
  }
  QStringList shown = lines.mid(0, 4);
  if (lines.size() > shown.size()) {
    shown << tr("and %n more.", nullptr, static_cast<int>(lines.size() - shown.size()));
  }
  m_notices->setText(tr("New since you last looked:") + QLatin1Char('\n') + shown.join(QLatin1Char('\n')));
  m_notices->setVisible(true);
  markNewRows();
  qInfo().noquote() << QStringLiteral("My reports notices: %1 new: %2").arg(lines.size()).arg(lines.join(QStringLiteral(" | ")));
  // Seen now: read at the service (the next start tells only newer ones).
  m_host.run({{QStringLiteral("cmd"), QStringLiteral("notices_read")}, {QStringLiteral("ids"), ids}},
             [](const QJsonObject& read) {
               qInfo().noquote() << QStringLiteral("My reports notices: read, %1 unread")
                                        .arg(read.value(QStringLiteral("unread")).toInt());
             });
}

void MyReportsDialog::markNewRows() {
  for (int row = 0; row < m_list->topLevelItemCount(); ++row) {
    QTreeWidgetItem* item = m_list->topLevelItem(row);
    if (m_newPages.contains(item->data(0, Qt::UserRole + 1).toString())) {
      QFont font = item->font(0);
      font.setBold(true);
      item->setFont(0, font);
      item->setToolTip(0, tr("New replies or a new status"));
    }
  }
}

void MyReportsDialog::showWaiting() {
  const int waiting = m_host.waiting ? m_host.waiting() : 0;
  m_waiting->setText(tr("%n report(s) wait on this computer and are sent when MitCad Cloud is reachable.", nullptr,
                        waiting));
  m_waiting->setVisible(waiting > 0);
  m_sendNow->setVisible(waiting > 0 && !m_host.account.isEmpty());
  m_sendNow->setEnabled(true);
  if (waiting > 0) {
    qInfo().noquote() << QStringLiteral("My reports: %1 waiting").arg(waiting);
  }
}

void MyReportsDialog::load() {
  if (!m_host.run) {
    return;
  }
  m_state->setText(tr("Reading your reports from MitCad Cloud…"));
  m_refresh->setEnabled(false);
  QPointer<MyReportsDialog> self(this);
  m_host.run({{QStringLiteral("cmd"), QStringLiteral("feedback_reports")}}, [self](const QJsonObject& answer) {
    if (!self.isNull()) {
      self->showReports(answer);
    }
  });
}

void MyReportsDialog::showReports(const QJsonObject& answer) {
  m_refresh->setEnabled(true);
  showWaiting();
  const QJsonObject error = answer.value(QStringLiteral("error")).toObject();
  if (!error.isEmpty()) {
    const QString cls = str(error, "class");
    m_state->setText(cls == QLatin1String("network")
                         ? tr("MitCad Cloud is not reachable just now. Try Refresh in a moment.")
                     : cls == QLatin1String("signed_out") || cls == QLatin1String("sign_in_ended")
                         ? tr("Your MitCad Cloud sign-in has ended. Sign in again to see your reports.")
                         : tr("Could not read your reports: %1").arg(str(error, "message")));
    qInfo().noquote() << QStringLiteral("My reports: not read (%1)").arg(cls);
    return;
  }
  const QString current = m_shown;
  m_reports = answer.value(QStringLiteral("items")).toArray();
  m_list->clear();
  m_detail->clear();
  m_openPage->setEnabled(static_cast<bool>(m_host.openInCloud));
  if (m_reports.isEmpty()) {
    m_state->setText(tr("You have not sent reports. Help › Send Feedback… sends one with the files that show the "
                        "problem."));
    qInfo().noquote() << QStringLiteral("My reports: none");
    return;
  }
  m_state->setText(tr("Your reports in MitCad Cloud, newest first. Select one for its replies."));
  QTreeWidgetItem* again = nullptr;
  for (const QJsonValue& value : std::as_const(m_reports)) {
    const QJsonObject report = value.toObject();
    const int replies = report.value(QStringLiteral("replies_count")).toInt();
    auto* item = new QTreeWidgetItem(m_list, {str(report, "title"), statusOf(report), visibilityOf(report),
                                              replies == 0 ? QString() : QString::number(replies),
                                              when(str(report, "updated_at"))});
    item->setData(0, Qt::UserRole, str(report, "id"));
    item->setData(0, Qt::UserRole + 1, str(report, "url"));
    if (str(report, "status") == QLatin1String("needs_info")) {
      // The team waits for the reporter.
      QFont font = item->font(1);
      font.setBold(true);
      item->setFont(1, font);
    }
    if (str(report, "id") == current) {
      again = item;
    }
  }
  qInfo().noquote() << QStringLiteral("My reports: %1 reports").arg(m_reports.size());
  markNewRows();
  if (again != nullptr) {
    m_list->setCurrentItem(again);
  }
  TestSync::singleShot(100, this, [this] { logRows(); });
}

void MyReportsDialog::logRows() const {
  for (int row = 0; row < m_list->topLevelItemCount(); ++row) {
    QTreeWidgetItem* item = m_list->topLevelItem(row);
    const QJsonObject report = m_reports.at(row).toObject();
    qInfo().noquote() << QStringLiteral("My reports row: %1; %2; %3; %4 replies")
                             .arg(item->text(0), item->text(1), item->text(2))
                             .arg(report.value(QStringLiteral("replies_count")).toInt());
    logPlace(QStringLiteral("My reports row %1").arg(item->text(0)), m_list->viewport(), m_list->visualItemRect(item));
  }
}

void MyReportsDialog::selected() {
  QTreeWidgetItem* item = m_list->currentItem();
  m_openPage->setEnabled(static_cast<bool>(m_host.openInCloud) ||
                         (item != nullptr && !item->data(0, Qt::UserRole + 1).toString().isEmpty()));
  if (item == nullptr) {
    return;
  }
  const QString id = item->data(0, Qt::UserRole).toString();
  m_shown = id;
  for (const QJsonValue& value : std::as_const(m_reports)) {
    if (str(value.toObject(), "id") == id) {
      showDetail(value.toObject());
    }
  }
  // The replies come with the report itself.
  QPointer<MyReportsDialog> self(this);
  m_host.run({{QStringLiteral("cmd"), QStringLiteral("feedback_report")}, {QStringLiteral("id"), id}},
             [self, id](const QJsonObject& answer) {
               if (self.isNull() || self->m_shown != id || answer.value(QStringLiteral("error")).isObject()) {
                 return;
               }
               self->showDetail(answer.value(QStringLiteral("report")).toObject());
             });
}

void MyReportsDialog::showDetail(const QJsonObject& report) {
  QString html = QStringLiteral("<h3>%1</h3>").arg(str(report, "title").toHtmlEscaped());
  html += QStringLiteral("<p>%1 · %2</p>")
              .arg(statusOf(report).toHtmlEscaped(), visibilityOf(report).toHtmlEscaped());
  const qint64 occurrences = report.value(QStringLiteral("occurrences")).toInteger();
  if (occurrences > 1) {
    html += QStringLiteral("<p>%1</p>")
                .arg(tr("Reported %n time(s) in all.", nullptr, static_cast<int>(occurrences)).toHtmlEscaped());
  }
  QStringList parts;
  for (const QJsonValue& value : report.value(QStringLiteral("attachments")).toArray()) {
    const QJsonObject attachment = value.toObject();
    parts << QStringLiteral("%1 (%2)").arg(str(attachment, "name").toHtmlEscaped(),
                                           cloudVisibilityText(str(attachment, "visibility"), QString()));
  }
  if (!parts.isEmpty()) {
    html += QStringLiteral("<p>%1</p>").arg(tr("Files: %1").arg(parts.join(QStringLiteral(", "))));
  }
  const QJsonArray replies = report.value(QStringLiteral("replies")).toArray();
  QStringList logged;
  if (replies.isEmpty()) {
    html += QStringLiteral("<p><i>%1</i></p>").arg(report.value(QStringLiteral("replies_count")).toInt() > 0
                                                       ? tr("Reading the replies…")
                                                       : tr("No replies yet."));
  }
  for (const QJsonValue& value : replies) {
    const QJsonObject reply = value.toObject();
    const QString author = reply.value(QStringLiteral("staff")).toBool()
                               ? tr("%1, MitCad's team").arg(str(reply, "author_name"))
                               : str(reply, "author_name");
    html += QStringLiteral("<p><b>%1</b> %2<br>%3</p>")
                .arg(author.toHtmlEscaped(), when(str(reply, "created_at")).toHtmlEscaped(),
                     str(reply, "text").toHtmlEscaped().replace(QLatin1Char('\n'), QStringLiteral("<br>")));
    logged << QStringLiteral("%1: %2").arg(author, str(reply, "text"));
  }
  m_detail->setHtml(html);
  // The answer box for a report the team replied to or asked about; where
  // the service takes files, for every report that takes answers.
  bool teamReplied = str(report, "status") == QLatin1String("needs_info");
  for (const QJsonValue& value : replies) {
    teamReplied = teamReplied || value.toObject().value(QStringLiteral("staff")).toBool();
  }
  teamReplied = teamReplied || report.value(QStringLiteral("last_reply")).toObject().value(QStringLiteral("staff")).toBool();
  const QString issue = str(report, "issue_id");
  if (issue != m_shownIssue) {
    // What was written for the report shown before stays with it.
    if (!m_shownIssue.isEmpty()) {
      m_drafts.insert(m_shownIssue, Draft{m_answer->toPlainText(), m_files});
    }
    const Draft draft = m_drafts.take(issue);
    m_shownIssue = issue;
    m_files = draft.files;
    m_answer->setPlainText(draft.text);
    showFiles();
  }
  m_shownTitle = str(report, "title");
  m_shownStatus = str(report, "status");
  m_teamReplied = teamReplied;
  showAnswerRow();
  qInfo().noquote() << QStringLiteral("My reports detail: %1; %2; %3; replies: %4")
                           .arg(str(report, "title"), statusOf(report), visibilityOf(report),
                                logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral(" | ")));
}

void MyReportsDialog::showAnswerRow() {
  // A report joined to another one takes neither.
  const bool files = static_cast<bool>(m_host.start) && m_policy.value(QStringLiteral("issue_files")).toBool() &&
                     m_shownStatus != QLatin1String("duplicate");
  const bool answerable = (m_teamReplied || files) && !m_shownIssue.isEmpty() && static_cast<bool>(m_host.run);
  const bool wasShown = !m_answerRow->isHidden();
  const bool hadFiles = !m_addFiles->isHidden();
  m_answer->setPlaceholderText(m_teamReplied ? tr("Answer MitCad's team") : tr("Write to MitCad's team"));
  m_addFiles->setVisible(files);
  showFiles();
  m_answerRow->setVisible(answerable);
  if (!answerable || (wasShown && hadFiles == files)) {
    return;
  }
  TestSync::singleShot(100, this, [this] {
    logPlace(QStringLiteral("My reports answer"), m_answer, m_answer->rect());
    logPlace(QStringLiteral("My reports Send Answer"), m_sendAnswer, m_sendAnswer->rect());
    if (!m_addFiles->isHidden()) {
      logPlace(QStringLiteral("My reports Add Files"), m_addFiles, m_addFiles->rect());
    }
  });
}

void MyReportsDialog::pickFiles() {
  for (const QString& file : dialogOpenFileNames(this, tr("Add Files to the Report"))) {
    if (!m_files.contains(file)) {
      m_files << file;
    }
  }
  qInfo().noquote() << QStringLiteral("My reports files: %1").arg(m_files.size());
  showFiles();
}

void MyReportsDialog::showFiles() {
  showFileChips(m_filesBox, m_files, [this](const QString& file) {
    m_files.removeAll(file);
    qInfo().noquote() << QStringLiteral("My reports files: %1").arg(m_files.size());
    showFiles();
  });
  const bool shown = !m_files.isEmpty() && !m_addFiles->isHidden();
  m_filesBox->setVisible(shown);
  // Always private, in the words of Send Feedback's preview.
  m_filesNote->setText(
      ReportPreviewDialog::privateText(m_policy.value(QStringLiteral("organisation_name")).toString()) +
      QStringLiteral(". ") + tr("Files are sent as they are, not masked."));
  m_filesNote->setVisible(shown);
  updateSend();
}

void MyReportsDialog::updateSend() {
  const bool files = !m_files.isEmpty() && !m_addFiles->isHidden();
  m_sendAnswer->setEnabled(!m_sending && (files || !m_answer->toPlainText().trimmed().isEmpty()));
}

void MyReportsDialog::setSending(bool sending) {
  // The report the files go to stays the one shown.
  m_sending = sending;
  m_answer->setReadOnly(sending);
  m_addFiles->setEnabled(!sending);
  m_filesBox->setEnabled(!sending);
  m_list->setEnabled(!sending);
  m_refresh->setEnabled(!sending);
  m_cancelSending->setEnabled(sending);
  m_sendingBar->setValue(0);
  m_sendingText->setText(tr("Sending the files…"));
  m_sendingRow->setVisible(sending);
  updateSend();
}

void MyReportsDialog::sendFiles() {
  QJsonArray attachments;
  qint64 bytes = 0;
  for (const QString& file : std::as_const(m_files)) {
    const QFileInfo info(file);
    bytes += info.size();
    attachments.append(QJsonObject{{QStringLiteral("path"), file},
                                   {QStringLiteral("name"), info.fileName()},
                                   {QStringLiteral("section"), QStringLiteral("files")},
                                   {QStringLiteral("visibility"), QStringLiteral("private")}});
  }
  qInfo().noquote() << QStringLiteral("My reports files sending: %1 files, %2 bytes").arg(m_files.size()).arg(bytes);
  setSending(true);
  m_state->setText(tr("Sending your files to MitCad Cloud…"));
  const QString report = m_shown;
  QPointer<MyReportsDialog> self(this);
  const std::function<void(const QString&)> hint = m_host.hint;
  QPointer<RemoteTask> task = m_host.start(
      {{QStringLiteral("cmd"), QStringLiteral("feedback_add_files")},
       {QStringLiteral("issue_id"), m_shownIssue},
       {QStringLiteral("text"), m_answer->toPlainText().trimmed()},
       {QStringLiteral("attachments"), attachments},
       {QStringLiteral("policy"), m_policy}},
      [self, report, hint](const QJsonObject& answer) {
        const QString cls = str(answer.value(QStringLiteral("error")).toObject(), "class");
        qInfo().noquote() << (cls.isEmpty() ? QStringLiteral("My reports files sent")
                                            : QStringLiteral("My reports files not sent: %1").arg(cls));
        if (!self.isNull()) {
          self->filesAnswered(report, answer);
        } else if (hint) {
          // The dialog was closed meanwhile; the upload went on.
          hint(cls.isEmpty() ? tr("Your files are sent to MitCad's team.") : filesFailure(answer));
        }
      });
  if (task.isNull() || !m_sending) {
    return;
  }
  connect(task, &RemoteTask::progressed, this, [this](const QString& text, int percent) {
    if (percent >= 0) {
      m_sendingBar->setValue(percent);
    }
    // "Sending <name>": the file in words.
    const QString name = text.startsWith(QLatin1String("Sending ")) ? text.mid(8) : QString();
    if (!name.isEmpty() && name != QLatin1String("the report")) {
      m_sendingText->setText(tr("Sending %1…").arg(name));
    }
  });
  connect(m_cancelSending, &QPushButton::clicked, task, [this, task] {
    qInfo().noquote() << QStringLiteral("My reports files: Cancel");
    m_cancelSending->setEnabled(false);
    if (!task.isNull()) {
      task->cancel();
    }
  });
}

void MyReportsDialog::filesAnswered(const QString& report, const QJsonObject& answer) {
  setSending(false);
  if (answer.value(QStringLiteral("error")).isObject()) {
    // The files and the text stay for another try.
    m_state->setText(filesFailure(answer));
    return;
  }
  m_files.clear();
  m_answer->clear();
  showFiles();
  m_state->setText(tr("Your files are sent to MitCad's team."));
  // The list again (the status may change), the same report shown.
  m_shown = report;
  load();
}

void MyReportsDialog::sendAnswer() {
  if (!m_files.isEmpty() && !m_addFiles->isHidden() && !m_shownIssue.isEmpty()) {
    sendFiles();
    return;
  }
  const QString text = m_answer->toPlainText().trimmed();
  if (text.isEmpty() || m_shownIssue.isEmpty() || !m_host.run) {
    return;
  }
  m_sendAnswer->setEnabled(false);
  m_answer->setReadOnly(true);
  const QString report = m_shown;
  const QString title = m_shownTitle;
  qInfo().noquote() << QStringLiteral("My reports: Send Answer");
  QPointer<MyReportsDialog> self(this);
  m_host.run({{QStringLiteral("cmd"), QStringLiteral("feedback_answer")},
              {QStringLiteral("issue_id"), m_shownIssue},
              {QStringLiteral("text"), text}},
             [self, report, title](const QJsonObject& answer) {
               if (self.isNull()) {
                 return;
               }
               self->m_answer->setReadOnly(false);
               const QJsonObject error = answer.value(QStringLiteral("error")).toObject();
               if (!error.isEmpty()) {
                 const QString cls = str(error, "class");
                 self->m_state->setText(cls == QLatin1String("network")
                                            ? tr("MitCad Cloud is not reachable just now; your answer is kept "
                                                 "here. Send it again in a moment.")
                                            : tr("Could not send your answer: %1").arg(str(error, "message")));
                 self->m_sendAnswer->setEnabled(true);
                 qInfo().noquote() << QStringLiteral("My reports answer not sent: %1").arg(cls);
                 return;
               }
               qInfo().noquote() << QStringLiteral("My reports answer sent: %1").arg(title);
               self->m_answer->clear();
               self->m_state->setText(tr("Your answer is sent to MitCad's team."));
               // The list again (the status may change), the same report shown.
               self->m_shown = report;
               self->load();
             });
}

} // namespace mitcad::report
