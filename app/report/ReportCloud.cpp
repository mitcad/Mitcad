// SPDX-License-Identifier: MIT
// Feedback and error reports through MitCad Cloud (mitcad#1961): the
// ReportCenter's part for a signed-in user (ReportCenter.hpp): the
// policy's preselection, Send with progress, reports that wait, Help › My
// Reports. The core's commands are reference/documents.md's "MitCad Cloud: feedback".
// Without an account (mitcad-cloud#36): the first send's sentence and the
// identity's registration, its notices, Open in MitCad Cloud ("MitCad
// Cloud: the app as an identity").
#include "ReportCenter.hpp"

#include <functional>
#include <memory>
#include <optional>
#include <utility>

#include <QApplication>
#include <QDateTime>
#include <QDir>
#include <QEventLoop>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QMainWindow>
#include <QMessageBox>
#include <QPointer>
#include <QProgressDialog>
#include <QPushButton>
#include <QScopedValueRollback>
#include <QStandardPaths>
#include <QTimer>
#include <QtLogging>

#include "../mcp/LogNames.hpp"
#include "cloud/CloudClient.hpp"
#include "cloud/CloudConsent.hpp"
#include "cloud/CloudService.hpp"
#include "files/RemoteTask.hpp"
#include "framework/Dialogs.hpp"
#include "framework/ModelMessages.hpp"
#include "framework/TestSync.hpp"
#include "report/MyReportsDialog.hpp"
#include "report/ReportDialogs.hpp"

namespace mitcad {
namespace {

// How long the preview waits for the policy's answer.
constexpr int kPolicyWaitMs = 10000;
// How long an error's offer waits for its known issue.
constexpr int kKnownWaitMs = 4000;

QString visibilityName(bool open) { return open ? QStringLiteral("public") : QStringLiteral("private"); }

// An answer waited for in an event loop. The task has its share of it: it
// may end after the wait was given up (too slow, the window closed).
struct Awaited {
  QJsonObject answer;
  bool done = false;
  QPointer<QEventLoop> loop;
};

std::function<void(const QJsonObject&)> takeInto(const std::shared_ptr<Awaited>& awaited) {
  return [awaited](const QJsonObject& result) {
    awaited->answer = result;
    awaited->done = true;
    if (!awaited->loop.isNull()) {
      awaited->loop->quit();
    }
  };
}

// A failure that leaves the report waiting in the outbox.
bool waits(const QString& cls) {
  return cls == QLatin1String("network") || cls == QLatin1String("too_many_requests") ||
         cls == QLatin1String("timed_out") || cls == QLatin1String("signed_out") ||
         cls == QLatin1String("sign_in_ended");
}

// The code of an answer's failure ("" none).
QString errorCode(const QJsonObject& answer) {
  return answer.value(QStringLiteral("error"))
      .toObject()
      .value(QStringLiteral("detail"))
      .toObject()
      .value(QStringLiteral("code"))
      .toString();
}

// Files made for a report that did not go; the ones that did are gone.
void removeFiles(const QStringList& files) {
  for (const QString& file : files) {
    QFile::remove(file);
  }
}

// The imported files are larger than a report takes once packed
// (mitcad#7096): whether the report goes without them.
bool sendWithoutFiles(const QJsonObject& error, QWidget* parent) {
  const QJsonObject detail = error.value(QStringLiteral("detail")).toObject();
  const qint64 size = detail.value(QStringLiteral("size")).toInteger();
  const qint64 limit = detail.value(QStringLiteral("limit")).toInteger();
  QMessageBox box(parent);
  box.setObjectName(QStringLiteral("cloudFilesTooLarge"));
  box.setIcon(QMessageBox::Warning);
  box.setWindowTitle(ReportCenter::tr("Send Feedback"));
  box.setText(ReportCenter::tr("The imported files are %1 packed. With them the report is larger than the %2 a "
                               "report takes, so nothing was sent.")
                  .arg(report::designZipSizeText(size), report::designZipSizeText(limit)));
  box.setInformativeText(ReportCenter::tr("Send the report without the files, or go back to it to change what it "
                                          "holds."));
  QPushButton* without = box.addButton(ReportCenter::tr("Send &Without the Files"), QMessageBox::AcceptRole);
  box.addButton(ReportCenter::tr("&Back to the Report"), QMessageBox::RejectRole);
  box.setDefaultButton(without);
  prepareModal(&box);
  qInfo().noquote() << QStringLiteral("Cloud report files too large: %1 bytes packed, limit %2").arg(size).arg(limit);
  execDialog(&box);
  const bool goes = box.clickedButton() == without;
  qInfo().noquote() << (goes ? QStringLiteral("Cloud report: sent without the imported files")
                             : QStringLiteral("Cloud report: back to the form"));
  return goes;
}

} // namespace

void ReportCenter::setCloud(CloudHooks hooks) { m_cloud = std::move(hooks); }

bool ReportCenter::leaveWaiting(std::function<void()> destroy) {
  if (m_cloudWait == nullptr) {
    return false;
  }
  qInfo().noquote() << QStringLiteral("Cloud report: the window closed while it waited for MitCad Cloud");
  m_windowClosed = true;
  m_destroyWindow = std::move(destroy);
  m_cloudWait->quit();
  return true;
}

bool ReportCenter::waitForCloud(QEventLoop& loop) {
  {
    const QScopedValueRollback<QEventLoop*> waiting(m_cloudWait, &loop);
    loop.exec();
  }
  if (!m_windowClosed) {
    return true;
  }
  if (m_cloudWait != nullptr) {
    // A wait around this one ends too, and destroys the window.
    m_cloudWait->quit();
  } else if (m_destroyWindow) {
    // deleteLater, so after this function's callers have returned.
    std::exchange(m_destroyWindow, nullptr)();
  }
  return false;
}

QString ReportCenter::cloudAccount() const { return m_cloud.account ? m_cloud.account() : QString(); }

// The route for a signed-in account or the app's registered identity.
bool ReportCenter::cloudOn() const {
  return cloudEnabled() && m_cloud.run && m_cloud.service && !cloudAccount().isEmpty();
}

bool ReportCenter::cloudRoute() const {
  // Without an account the first Send registers the app's identity, which
  // is what turns the cloud on (the controller), so it needs no cloudEnabled.
  return cloudOn() || (m_withoutAccount && m_cloud.run && m_cloud.service);
}

bool ReportCenter::cloudInstallation() const { return cloudOn() && m_cloud.installation && m_cloud.installation(); }

QString ReportCenter::servicePath(const QString& url) const {
  const QUrl page(url);
  const QUrl service(m_cloud.service ? m_cloud.service() : QString());
  if (page.scheme() != service.scheme() || page.host() != service.host() || page.port() != service.port()) {
    return {};
  }
  return page.path();
}

QString ReportCenter::outboxFolder() {
  return QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation) + QStringLiteral("/reports/outbox");
}

QString ReportCenter::additionsFolder() {
  return QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation) + QStringLiteral("/reports/added");
}

void ReportCenter::resetCloudPolicy() {
  ++m_cloudPolicyRequest;
  m_cloudPolicy = QJsonObject();
  m_cloudPolicyWaiting = false;
  m_cloudPolicyAsked = false;
  m_cloudPolicyWithoutAccount = false;
}

void ReportCenter::loadCloudPolicy(bool withoutAccount) {
  const bool available = withoutAccount ? cloudAvailable() && m_cloud.run && m_cloud.service : cloudOn();
  if (!available || m_cloudPolicyWaiting) {
    return;
  }
  m_cloudPolicyWaiting = true;
  m_cloudPolicyAsked = true;
  m_cloudPolicyWithoutAccount = withoutAccount;
  const quint64 request = ++m_cloudPolicyRequest;
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("feedback_policy")},
                      {QStringLiteral("service"), m_cloud.service()}};
  if (withoutAccount) {
    command.insert(QStringLiteral("without_account"), true);
  }
  QPointer<ReportCenter> self(this);
  m_cloud.run(command, [self, request, withoutAccount](const QJsonObject& answer) {
    if (self.isNull() || request != self->m_cloudPolicyRequest) {
      return;
    }
    self->m_cloudPolicyWaiting = false;
    if (answer.value(QStringLiteral("error")).isObject()) {
      qInfo().noquote() << QStringLiteral("Cloud feedback policy: not read (%1); using the default report limit")
                               .arg(cloudErrorClass(answer));
    } else {
      self->m_cloudPolicy = answer.value(QStringLiteral("policy")).toObject();
      const QString organisation = self->m_cloudPolicy.value(QStringLiteral("organisation_name")).toString();
      if (withoutAccount) {
        qInfo().noquote() << QStringLiteral("Cloud feedback policy: community (without an account)");
      } else {
        const bool forcedPrivate = self->m_cloudPolicy.value(QStringLiteral("forced_private")).toBool();
        qInfo().noquote() << QStringLiteral("Cloud feedback policy: %1%2")
                                 .arg(organisation.isEmpty() ? QStringLiteral("community") : organisation,
                                      forcedPrivate ? QStringLiteral(", forced private") : QString());
      }
    }
    emit self->cloudPolicyReady();
  });
}

QJsonObject ReportCenter::cloudPolicy(bool withoutAccount) {
  if (m_cloudPolicyAsked && m_cloudPolicyWithoutAccount != withoutAccount) {
    resetCloudPolicy();
  }
  if (!m_cloudPolicyAsked) {
    loadCloudPolicy(withoutAccount);
  }
  if (m_cloudPolicyWaiting) {
    QEventLoop loop;
    QTimer::singleShot(kPolicyWaitMs, &loop, &QEventLoop::quit);
    connect(this, &ReportCenter::cloudPolicyReady, &loop, &QEventLoop::quit);
    // The open form whose preview waits says so (mitcad#7148). It may close
    // meanwhile, which ends the wait, or be deleted with the window.
    const QPointer<report::FeedbackDialog> form(m_feedbackPreviewing ? m_feedbackForm.data() : nullptr);
    if (!form.isNull()) {
      form->setWaiting(true);
    }
    const bool open = waitForCloud(loop);
    if (!form.isNull()) {
      form->setWaiting(false);
    }
    if (!open) {
      return {};
    }
  }
  return m_cloudPolicyWithoutAccount == withoutAccount ? m_cloudPolicy : QJsonObject();
}

report::CloudPreview ReportCenter::cloudPreview(const QStringList& files) {
  if (!cloudOn()) {
    // Before registration, the public policy supplies Community's limit.
    report::CloudPreview cloud;
    cloud.withoutAccount = true;
    cloud.serviceNote = cloudServiceNote(m_cloud.service());
    cloud.publicByDefault = {{QStringLiteral("text"), true},        {QStringLiteral("diagnostics"), true},
                             {QStringLiteral("screenshot"), false}, {QStringLiteral("logs"), false},
                             {QStringLiteral("design"), false},     {QStringLiteral("files"), false}};
    cloud.files = files;
    cloud.applyPolicyLimit(cloudPolicy(true));
    return cloud;
  }
  // Ask again unless the signed-in policy is still being fetched.
  // The user may have joined an organisation since opening the form.
  if (!m_cloudPolicyWaiting) {
    resetCloudPolicy();
  }
  const QJsonObject policy = cloudPolicy();
  report::CloudPreview cloud;
  cloud.account = cloudAccount();
  cloud.organisation = policy.value(QStringLiteral("organisation_name")).toString();
  cloud.forcedPrivate = policy.value(QStringLiteral("forced_private")).toBool();
  const QJsonObject defaults = policy.value(QStringLiteral("defaults")).toObject();
  for (auto it = defaults.begin(); it != defaults.end(); ++it) {
    cloud.publicByDefault.insert(it.key(), it.value().toString() == QLatin1String("public"));
  }
  cloud.applyPolicyLimit(policy);
  cloud.files = files;
  cloud.serviceNote = cloudServiceNote(m_cloud.service());
  return cloud;
}

bool ReportCenter::deliverToCloud(const report::Report& sent, const QImage& screenshot, QWidget* parent,
                                  const QString& logFile, const QString& designZip, const QStringList& sessionLogs,
                                  const QStringList& files, const report::ReportPreviewDialog& choices,
                                  const report::ImportedFile& imported) {
  const report::Report& report = sent;
  const QString importedFile = imported.path;
  QWidget* owner = parent != nullptr ? parent : &m_window;
  // Without an account (mitcad-cloud#36): this computer's identity first.
  if (!cloudOn()) {
    if (!registerForReport(owner)) {
      return true;
    }
    // Read the policy again for the newly registered identity.
    cloudPolicy();
  } else if (m_cloudPolicyWithoutAccount) {
    // The account may have changed while the public preview was open.
    cloudPolicy();
  }
  if (m_windowClosed || m_feedbackClosed) {
    // The window (mitcad#6498) or the form (mitcad#7095) closed while the
    // policy was read, before anything was sent.
    if (!designZip.isEmpty()) {
      QFile::remove(designZip);
    }
    if (m_feedbackClosed) {
      qInfo().noquote() << QStringLiteral("Cloud report: not sent, the form closed first");
      m_host.showHint(tr("The report was not sent."));
    }
    return true;
  }
  {
    const qint64 stated = m_cloudPolicy.value(QStringLiteral("max_report_bytes")).toInteger();
    qInfo().noquote() << QStringLiteral("Cloud report limit: %1 bytes, %2")
                             .arg(stated > 0 ? stated : report::CloudPreview().maxBytes)
                             .arg(stated > 0 ? QStringLiteral("MitCad Cloud's policy") : QStringLiteral("the default"));
  }
  const QString folder = reportsFolder();
  QDir().mkpath(folder);
  const QString stamp = QDateTime::currentDateTime().toString(QStringLiteral("yyyyMMdd-HHmmss"));
  QJsonArray attachments;
  QStringList names;
  // The files made for the report, which go into the outbox with it; left
  // here only when it was not sent.
  QStringList made;
  const auto add = [&](const QString& path, const QString& name, const QString& section, const QString& group,
                       bool owned) {
    attachments.append(QJsonObject{{QStringLiteral("path"), path},
                                   {QStringLiteral("name"), name},
                                   {QStringLiteral("section"), section},
                                   {QStringLiteral("visibility"), visibilityName(choices.groupPublic(group))},
                                   {QStringLiteral("owned"), owned}});
    names << QStringLiteral("%1 %2").arg(name, visibilityName(choices.groupPublic(group)));
    if (owned) {
      made << path;
    }
  };
  // The screenshot as cropped.
  if (!screenshot.isNull()) {
    const QString path = QDir(folder).filePath(QStringLiteral("screenshot-%1.png").arg(stamp));
    if (screenshot.save(path)) {
      add(path, QStringLiteral("screenshot.png"), QStringLiteral("screenshot"), QStringLiteral("screenshot"), true);
    }
  }
  // The design's zip made again with the report as sent; no logs in it.
  if (!designZip.isEmpty()) {
    report::Report named = report;
    named.designZip = QFileInfo(designZip).fileName();
    const report::DesignZip zip = writeDesignZip(
        designZip, report::reportBody(named, QApplication::applicationVersion()), QString(), QStringList(), false);
    if (zip.error.isEmpty()) {
      add(designZip, QFileInfo(designZip).fileName(), QStringLiteral("design"), QStringLiteral("design"), true);
    } else {
      qWarning().noquote() << QStringLiteral("Cloud report: the design's zip not made: %1")
                                  .arg(logname::text(zip.error));
    }
  }
  // An imported assembly with the other files its import read
  // (mitcad#7096): one zip the core packs before it sends the report, in
  // the design's part. Otherwise the file the design was imported from
  // (mitcad#4670): sent as it is, in the design's part, so private always;
  // the user's file, never removed.
  QJsonObject pack;
  if (!imported.files.isEmpty() && QFileInfo(importedFile).isFile()) {
    QJsonArray parts;
    for (const report::ImportedPart& part : imported.files) {
      parts.append(QJsonObject{{QStringLiteral("path"), part.path}, {QStringLiteral("saved"), part.saved}});
    }
    pack = QJsonObject{{QStringLiteral("zip"), QDir(folder).filePath(QStringLiteral("imported-%1.zip").arg(stamp))},
                       {QStringLiteral("name"), QFileInfo(importedFile).completeBaseName() + QStringLiteral(".zip")},
                       {QStringLiteral("main"), importedFile},
                       {QStringLiteral("files"), parts}};
    names << QStringLiteral("imported <files>.zip private");
  } else if (!importedFile.isEmpty()) {
    if (QFileInfo(importedFile).isFile()) {
      add(importedFile, QFileInfo(importedFile).fileName(), QStringLiteral("design"), QStringLiteral("design"),
          false);
      // The log names it by its kind: its name is the user's.
      names.last() = QStringLiteral("imported <file>.%1 %2")
                         .arg(QFileInfo(importedFile).suffix(),
                              visibilityName(choices.groupPublic(QStringLiteral("design"))));
    } else {
      qWarning().noquote() << QStringLiteral("Cloud report: the imported file is no longer there");
    }
  }
  const report::CloudParts parts = report::cloudParts(report);
  // The recent log (masked in the preview) as a file of the logs.
  if (!parts.log.isEmpty()) {
    const QString path = QDir(folder).filePath(QStringLiteral("recent-log-%1.txt").arg(stamp));
    QFile file(path);
    if (file.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
      file.write(parts.log.toUtf8());
      file.write("\n");
      file.close();
      add(path, QStringLiteral("recent-log.txt"), QStringLiteral("logs"), QStringLiteral("logs"), true);
    }
  }
  if (!logFile.isEmpty()) {
    add(logFile, QFileInfo(logFile).fileName(), QStringLiteral("logs"), QStringLiteral("logs"), false);
  }
  for (const QString& log : sessionLogs) {
    add(log, QFileInfo(log).fileName(), QStringLiteral("logs"), QStringLiteral("logs"), false);
  }
  for (const QString& file : files) {
    add(file, QFileInfo(file).fileName(), QStringLiteral("files"), QStringLiteral("files"), false);
  }

  QJsonObject body{{QStringLiteral("kind"), report::reportKind(report)},
                   {QStringLiteral("title"), report.title},
                   {QStringLiteral("text"), parts.text},
                   {QStringLiteral("text_visibility"), visibilityName(choices.groupPublic(QStringLiteral("text")))},
                   {QStringLiteral("diagnostics"), parts.diagnostics},
                   {QStringLiteral("diagnostics_visibility"),
                    visibilityName(choices.groupPublic(QStringLiteral("diagnostics")))},
                   {QStringLiteral("version"), QApplication::applicationVersion()},
                   {QStringLiteral("platform"), report::cloudPlatform()}};
  if (!report.key.isEmpty()) {
    body.insert(QStringLiteral("duplicate_key"), QStringLiteral("mitcad-") + report.key);
  }
  if (!parts.contact.isEmpty()) {
    body.insert(QStringLiteral("contact"), parts.contact);
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("feedback_send")},
                      {QStringLiteral("service"), m_cloud.service()},
                      {QStringLiteral("outbox"), outboxFolder()},
                      {QStringLiteral("report"), body},
                      {QStringLiteral("attachments"), attachments},
                      {QStringLiteral("policy"), m_cloudPolicy}};
  if (!pack.isEmpty()) {
    command.insert(QStringLiteral("imported_files"), pack);
  }
  qInfo().noquote() << QStringLiteral("Cloud report sending: '%1', %2, text %3, diagnostics %4%5; attachments: %6")
                           .arg(report.title, report::reportKind(report),
                                body.value(QStringLiteral("text_visibility")).toString(),
                                body.value(QStringLiteral("diagnostics_visibility")).toString(),
                                report.key.isEmpty() ? QString() : QStringLiteral(", key mitcad-") + report.key,
                                names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", ")));

  // An assembly's files take a while to pack and to send: the window stays
  // usable, the form is out of the way until the report is sent.
  const bool windowFree = !pack.isEmpty();
  const QScopedValueRollback<bool> sendingFiles(m_sendingFiles, windowFree || m_sendingFiles);
  if (windowFree) {
    owner = &m_window;
    if (parent != nullptr && parent == m_feedbackForm.data()) {
      parent->hide();
    }
  }
  std::optional<QJsonObject> given = sendToCloud(command, owner, windowFree);
  QString code = given ? errorCode(*given) : QString();
  if (code == QLatin1String("files_too_large")) {
    // Only known once packed (mitcad#7096): nothing was sent.
    if (!sendWithoutFiles(given->value(QStringLiteral("error")).toObject(), owner)) {
      removeFiles(made);
      return false;
    }
    command.remove(QStringLiteral("imported_files"));
    given = sendToCloud(command, owner, windowFree);
    code = given ? errorCode(*given) : QString();
  }
  if (!given) {
    return true;
  }
  const QJsonObject answer = *given;
  const QJsonObject error = answer.value(QStringLiteral("error")).toObject();
  // What was made for the report and did not go into the outbox.
  removeFiles(made);
  if (error.isEmpty()) {
    const QJsonObject packed = answer.value(QStringLiteral("packed")).toObject();
    if (!packed.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Cloud report imported files: %1 packed, %2 left out, %3 bytes")
                               .arg(packed.value(QStringLiteral("files")).toInt())
                               .arg(packed.value(QStringLiteral("left_out")).toInt())
                               .arg(packed.value(QStringLiteral("size")).toInteger());
    }
    showCloudSent(answer.value(QStringLiteral("report")).toObject(), owner);
    return true;
  }
  const QString cls = error.value(QStringLiteral("class")).toString();
  const int waiting = answer.value(QStringLiteral("waiting")).toInt();
  qInfo().noquote() << QStringLiteral("Cloud report not sent: %1; %2 waiting").arg(cls).arg(waiting);
  if (cls == QLatin1String("cancelled")) {
    m_host.showHint(tr("The report was not sent."));
    // With an assembly's files the form comes back with its draft.
    return !windowFree;
  }
  QString text;
  if (code == QLatin1String("report_kind_closed") || code == QLatin1String("vote_karma")) {
    // The reporting limits (mitcad-cloud#84): the service's own sentence
    // ("Could not send the report: a feature request needs more karma from
    // your earlier reports than you have now."), which the core keeps as
    // the message, in the interface language by the model's message
    // templates; the report is not kept for a retry.
    text = modelMessage(error.value(QStringLiteral("message")).toString());
    if (text.isEmpty()) {
      text = tr("Could not send the report: this kind of report is not open to you yet.");
    }
  } else if (waits(cls) && waiting > 0) {
    text = cls == QLatin1String("signed_out") || cls == QLatin1String("sign_in_ended")
               ? tr("Your report waits on this computer and is sent when you are signed in to MitCad Cloud again.")
               : tr("Your report waits and is sent when MitCad Cloud is reachable.");
  } else if (cls == QLatin1String("too_large")) {
    // The core's words name the file and the limit.
    text = error.value(QStringLiteral("message")).toString();
  } else if (code == QLatin1String("design_private")) {
    // The client never asks it; said in words should a service refuse it.
    text = tr("MitCad Cloud keeps a design private, always. The report was not sent: send it again.");
  } else if (cls == QLatin1String("forbidden") && code == QLatin1String("policy_private")) {
    const QString organisation = m_cloudPolicy.value(QStringLiteral("organisation_name")).toString();
    text = organisation.isEmpty()
               ? tr("Your organization keeps reports private. Send it again with every part private.")
               : tr("%1 keeps reports private. Send it again with every part private.").arg(organisation);
  } else {
    text = tr("Could not send the report: %1").arg(cloudErrorText(answer));
  }
  qInfo().noquote() << QStringLiteral("Cloud report note: %1").arg(logname::text(text));
  sheetInformation(owner, tr("Send Feedback"), text);
  return true;
}

std::optional<QJsonObject> ReportCenter::sendToCloud(const QJsonObject& command, QWidget* owner, bool windowFree) {
  // Send with its progress; Cancel ends it (nothing then reaches anyone).
  QProgressDialog progress(tr("Sending the report to MitCad Cloud…"), tr("Cancel"), 0, 100, owner);
  progress.setObjectName(QStringLiteral("cloudReportProgress"));
  progress.setWindowTitle(tr("Send Feedback"));
  progress.setWindowModality(windowFree ? Qt::NonModal : Qt::WindowModal);
  progress.setMinimumDuration(0);
  progress.setAutoClose(false);
  progress.setAutoReset(false);
  progress.setValue(0);
  QEventLoop loop;
  const auto awaited = std::make_shared<Awaited>();
  awaited->loop = &loop;
  QMetaObject::Connection cancelled;
  QPointer<RemoteTask> task = m_cloud.run(command, takeInto(awaited));
  if (!task.isNull()) {
    connect(task, &RemoteTask::progressed, &progress, [&progress](const QString& text, int percent) {
      if (percent >= 0) {
        progress.setValue(percent);
      }
      if (text == QLatin1String("Packing the files")) {
        progress.setLabelText(tr("Packing the imported files…"));
        return;
      }
      // "Sending <name>": the file in words.
      if (text.startsWith(QLatin1String("Sending "))) {
        const QString name = text.mid(8);
        progress.setLabelText(name == QLatin1String("the report") ? tr("Sending the report to MitCad Cloud…")
                                                                  : tr("Sending %1 to MitCad Cloud…").arg(name));
      }
    });
    cancelled = connect(&progress, &QProgressDialog::canceled, task, [task] {
      qInfo().noquote() << QStringLiteral("Cloud report: Cancel");
      if (!task.isNull()) {
        task->cancel();
      }
    });
  }
  progress.show();
  qInfo().noquote() << QStringLiteral("Cloud report progress shown");
  const bool open = awaited->done || task.isNull() || waitForCloud(loop);
  // Hidden, not closed: closing it would ask the finished task to cancel.
  disconnect(cancelled);
  progress.hide();
  if (!open || (!awaited->done && !task.isNull())) {
    // The window closed, or MitCad ends: the report goes on without it, and
    // what its answer says is told by the window left (mitcad#6498).
    qInfo().noquote() << QStringLiteral("Cloud report: its sending goes on without the window");
    return std::nullopt;
  }
  if (!awaited->done) {
    return QJsonObject{{QStringLiteral("error"), QJsonObject{{QStringLiteral("class"), QStringLiteral("other")},
                                                             {QStringLiteral("message"), tr("the send did not start")}}}};
  }
  return awaited->answer;
}

void ReportCenter::showCloudSent(const QJsonObject& sent, QWidget* parent) {
  const qint64 number = sent.value(QStringLiteral("number")).toInteger();
  const bool known = sent.value(QStringLiteral("duplicate_of_known")).toBool();
  const qint64 occurrences = sent.value(QStringLiteral("occurrences")).toInteger();
  const QString visibility = sent.value(QStringLiteral("visibility")).toString();
  const QString organisation = sent.value(QStringLiteral("organisation_name")).toString();
  const QString url = sent.value(QStringLiteral("url")).toString();
  QMessageBox box(parent);
  box.setObjectName(QStringLiteral("cloudReportSent"));
  box.setIcon(QMessageBox::Information);
  box.setWindowTitle(tr("Report Sent"));
  QString text = tr("Your report is in MitCad Cloud as issue %1.").arg(number);
  if (known) {
    text += QLatin1Char(' ') + tr("It joined a known issue, reported %n time(s) so far.", nullptr,
                                  static_cast<int>(occurrences));
  }
  box.setText(text);
  QString more = visibility == QLatin1String("public")
                     ? tr("Its text and the parts you made public show on MitCad's feedback board; private parts "
                          "only you and MitCad's developers see.")
                     : organisation.isEmpty()
                           ? tr("It is private: only you and MitCad's developers see it.")
                           : tr("It is private to %1: only you, its admins and support contacts and MitCad's "
                                "developers see it.")
                                 .arg(organisation);
  more += QLatin1Char(' ') + tr("Help › My Reports shows its status and MitCad's replies.");
  // The app's own identity (mitcad-cloud#36): the page opens signed in.
  const bool inCloud = cloudInstallation() && static_cast<bool>(m_cloud.openInCloud);
  if (inCloud) {
    more += QLatin1Char(' ') + tr("Sent without an account: the replies come there, not by e-mail.");
  }
  box.setInformativeText(more);
  QPushButton* open =
      url.isEmpty() ? nullptr
                    : box.addButton(inCloud ? tr("&Open in MitCad Cloud") : tr("&Open Report"), QMessageBox::ActionRole);
  QPushButton* close = box.addButton(QMessageBox::Close);
  box.setDefaultButton(close);
  prepareModal(&box);
  qInfo().noquote() << QStringLiteral("Cloud report sent: issue %1, %2, %3 attachments, %4; %5 occurrences")
                           .arg(number)
                           .arg(visibility)
                           .arg(sent.value(QStringLiteral("attachments")).toArray().size())
                           .arg(known ? QStringLiteral("known issue") : QStringLiteral("new issue"))
                           .arg(occurrences);
  if (open != nullptr) {
    TestSync::singleShot(100, &box, [open, inCloud] {
      report::logPlace(inCloud ? QStringLiteral("Cloud report Open in MitCad Cloud") : QStringLiteral("Cloud report Open Report"),
                       open, open->rect());
    });
  }
  execDialog(&box);
  if (open != nullptr && box.clickedButton() == open) {
    if (inCloud) {
      qInfo().noquote() << QStringLiteral("Cloud report: Open in MitCad Cloud");
      QPointer<ReportCenter> self(this);
      m_cloud.openInCloud(servicePath(url), [self](bool opened, const QString& error) {
        if (!opened && !self.isNull()) {
          self->m_host.showHint(tr("Could not open MitCad Cloud: %1").arg(error));
        }
      });
      return;
    }
    qInfo().noquote() << QStringLiteral("Cloud report: Open Report");
    openExternalUrl(QUrl(url));
  }
}

bool ReportCenter::registerForReport(QWidget* parent) {
  if (!m_cloud.registerInstallation) {
    return false;
  }
  // The one sentence of what is sent, before anything reaches the service.
  QMessageBox box(parent);
  box.setObjectName(QStringLiteral("cloudWithoutAccount"));
  box.setIcon(QMessageBox::Information);
  box.setWindowTitle(tr("Send Without an Account"));
  box.setText(tr("MitCad makes a key on this computer and registers its public half with MitCad Cloud, which then "
                 "keeps this report with the parts you chose under the name “MitCad app user”, without an e-mail "
                 "address."));
  const QString note = cloudServiceNote(m_cloud.service());
  if (!note.isEmpty()) {
    box.setInformativeText(note);
  }
  QPushButton* send = box.addButton(tr("&Send"), QMessageBox::AcceptRole);
  box.addButton(QMessageBox::Cancel);
  box.setDefaultButton(send);
  prepareModal(&box);
  qInfo().noquote() << QStringLiteral("Cloud identity: asked");
  execDialog(&box);
  if (box.clickedButton() != send) {
    qInfo().noquote() << QStringLiteral("Cloud identity: not made, the report not sent");
    m_host.showHint(tr("The report was not sent."));
    return false;
  }
  QProgressDialog progress(tr("Registering this computer with MitCad Cloud…"), tr("Cancel"), 0, 0, parent);
  progress.setObjectName(QStringLiteral("cloudIdentityProgress"));
  progress.setWindowTitle(tr("Send Feedback"));
  progress.setWindowModality(Qt::WindowModal);
  progress.setMinimumDuration(0);
  progress.setAutoClose(false);
  progress.setAutoReset(false);
  QEventLoop loop;
  const auto awaited = std::make_shared<Awaited>();
  awaited->loop = &loop;
  QPointer<RemoteTask> task = m_cloud.registerInstallation(takeInto(awaited));
  QMetaObject::Connection cancelled;
  if (!task.isNull()) {
    cancelled = connect(&progress, &QProgressDialog::canceled, task, [task] {
      qInfo().noquote() << QStringLiteral("Cloud identity: Cancel");
      if (!task.isNull()) {
        task->cancel();
      }
    });
  }
  progress.show();
  const bool open = awaited->done || task.isNull() || waitForCloud(loop);
  disconnect(cancelled);
  progress.hide();
  const bool done = awaited->done;
  const QJsonObject answer = awaited->answer;
  if (!open || (!done && !task.isNull())) {
    // The window closed, or MitCad ends: the identity is registered without
    // it (mitcad#6498); the report, not yet written here, is not sent.
    qInfo().noquote() << QStringLiteral("Cloud identity: registered without the window, the report not sent");
    return false;
  }
  const QJsonObject error = answer.value(QStringLiteral("error")).toObject();
  if (done && error.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Cloud identity: registered, %1")
                             .arg(m_cloud.kind ? m_cloud.kind() : QStringLiteral("installation"));
    return true;
  }
  const QString cls = done ? error.value(QStringLiteral("class")).toString() : QStringLiteral("other");
  qInfo().noquote() << QStringLiteral("Cloud identity: not registered (%1)").arg(cls);
  if (cls == QLatin1String("cancelled")) {
    m_host.showHint(tr("The report was not sent."));
    return false;
  }
  // The service's own words (written for people: the limit of new app
  // accounts, a failed check) when it gave them.
  const QString words = error.value(QStringLiteral("detail")).toObject().value(QStringLiteral("message")).toString();
  const QString text = tr("Could not send without an account: %1")
                           .arg(!words.isEmpty() ? words
                                : done           ? cloudErrorText(answer)
                                                 : tr("the registration did not start"));
  qInfo().noquote() << QStringLiteral("Cloud report note: %1").arg(logname::text(text));
  sheetInformation(parent, tr("Send Feedback"), text);
  return false;
}

void ReportCenter::cloudAccountChanged() {
  if (cloudOn()) {
    checkNotices();
  }
  // An open Send Feedback form follows the account with its draft kept
  // (mitcad#3295). Once the controller is done: a sign-in that turns the
  // cloud on tells the account before it records the cloud as on.
  QTimer::singleShot(0, this, [this] { refreshFeedbackForm(); });
}

void ReportCenter::checkNotices() {
  if (!cloudOn() || m_checkingNotices) {
    return;
  }
  m_checkingNotices = true;
  const QString account = cloudAccount();
  QPointer<ReportCenter> self(this);
  m_cloud.run({{QStringLiteral("cmd"), QStringLiteral("notices")}, {QStringLiteral("service"), m_cloud.service()}},
              [self, account](const QJsonObject& answer) {
                if (self.isNull()) {
                  return;
                }
                self->m_checkingNotices = false;
                if (answer.value(QStringLiteral("error")).isObject()) {
                  qInfo().noquote() << QStringLiteral("Cloud notices: not read (%1)").arg(cloudErrorClass(answer));
                  return;
                }
                const QJsonArray items = answer.value(QStringLiteral("items")).toArray();
                const int unread = answer.value(QStringLiteral("unread")).toInt();
                if (self->m_unread != unread) {
                  self->m_unread = unread;
                  emit self->noticesChanged();
                }
                QStringList kinds;
                for (const QJsonValue& item : items) {
                  kinds << item.toObject().value(QStringLiteral("kind")).toString();
                }
                qInfo().noquote() << QStringLiteral("Cloud notices: %1 unread%2")
                                         .arg(unread)
                                         .arg(kinds.isEmpty() ? QString() : QStringLiteral(": ") + kinds.join(QStringLiteral(", ")));
                // Told once per account and run; My Reports shows them all.
                if (unread == 0 || items.isEmpty() || self->m_noticesAccount == account) {
                  return;
                }
                self->m_noticesAccount = account;
                const QJsonObject first = items.first().toObject();
                QString text = report::cloudNoticeText(first.value(QStringLiteral("kind")).toString(),
                                                       first.value(QStringLiteral("title")).toString(),
                                                       first.value(QStringLiteral("detail")).toString());
                text += QLatin1Char(' ') + (unread > 1 ? tr("Help › My Reports shows %n new notice(s).", nullptr, unread)
                                                       : tr("Help › My Reports shows it."));
                self->m_host.showHint(text);
              });
}

QJsonObject ReportCenter::knownIssue(const QString& key) {
  if (!cloudOn() || key.isEmpty()) {
    return {};
  }
  QEventLoop loop;
  const auto awaited = std::make_shared<Awaited>();
  awaited->loop = &loop;
  QPointer<RemoteTask> task = m_cloud.run(
      {{QStringLiteral("cmd"), QStringLiteral("feedback_known")},
       {QStringLiteral("service"), m_cloud.service()},
       {QStringLiteral("key"), QStringLiteral("mitcad-") + key}},
      takeInto(awaited));
  if (!awaited->done && !task.isNull()) {
    QTimer::singleShot(kKnownWaitMs, &loop, &QEventLoop::quit);
    if (!waitForCloud(loop)) {
      return {};
    }
  }
  if (!awaited->done) {
    // Too slow: the offer shows without it; the answer is dropped.
    if (!task.isNull()) {
      task->cancel();
    }
    qInfo().noquote() << QStringLiteral("Cloud known issue: no answer in time");
    return {};
  }
  const QJsonObject known = awaited->answer.value(QStringLiteral("known")).toObject();
  qInfo().noquote() << (known.isEmpty() ? QStringLiteral("Cloud known issue: none for mitcad-%1").arg(key)
                                        : QStringLiteral("Cloud known issue: issue %1, %2, %3 reports")
                                              .arg(known.value(QStringLiteral("number")).toInteger())
                                              .arg(known.value(QStringLiteral("status")).toString())
                                              .arg(known.value(QStringLiteral("occurrences")).toInteger()));
  return known;
}

QString ReportCenter::knownIssueText(const QJsonObject& known) {
  const int count = static_cast<int>(known.value(QStringLiteral("occurrences")).toInteger());
  const QString status = known.value(QStringLiteral("status")).toString();
  QString state;
  if (status == QLatin1String("fixed")) {
    const QString version = known.value(QStringLiteral("fixed_in")).toString();
    state = version.isEmpty() ? tr("It is fixed.") : tr("It is fixed in MitCad %1.").arg(version);
  } else if (status == QLatin1String("in_progress") || status == QLatin1String("planned") ||
             status == QLatin1String("confirmed")) {
    state = tr("It is being fixed.");
  } else {
    state = tr("MitCad's developers look at it.");
  }
  return tr("This error is known: %n report(s) so far.", nullptr, count) + QLatin1Char(' ') + state + QLatin1Char(' ') +
         tr("Sending adds yours with this computer's version and platform; the design and logs stay private.");
}

int ReportCenter::waitingReports() const {
  const QJsonObject answer = cloudCommandNow(
      {{QStringLiteral("cmd"), QStringLiteral("feedback_waiting")}, {QStringLiteral("outbox"), outboxFolder()}});
  return answer.value(QStringLiteral("waiting")).toInt();
}

void ReportCenter::sendWaiting(bool quiet) {
  if (!cloudOn() || m_sendingWaiting || waitingReports() == 0) {
    return;
  }
  m_sendingWaiting = true;
  QPointer<ReportCenter> self(this);
  m_cloud.run({{QStringLiteral("cmd"), QStringLiteral("feedback_retry")},
               {QStringLiteral("service"), m_cloud.service()},
               {QStringLiteral("outbox"), outboxFolder()}},
              [self, quiet](const QJsonObject& answer) {
                if (self.isNull()) {
                  return;
                }
                self->m_sendingWaiting = false;
                const int sent = static_cast<int>(answer.value(QStringLiteral("sent")).toArray().size());
                const int waiting = answer.value(QStringLiteral("waiting")).toInt();
                const int refused = static_cast<int>(answer.value(QStringLiteral("refused")).toArray().size());
                // Those that another window sends now, a closed one's too
                // (mitcad#6498).
                const int sending = answer.value(QStringLiteral("sending")).toInt();
                qInfo().noquote() << QStringLiteral("Cloud reports that waited: %1 sent, %2 refused, %3 waiting%4%5")
                                         .arg(sent)
                                         .arg(refused)
                                         .arg(waiting)
                                         .arg(sending > 0 ? QStringLiteral(", %1 being sent").arg(sending) : QString())
                                         .arg(answer.value(QStringLiteral("error")).isObject()
                                                  ? QStringLiteral(" (%1)").arg(cloudErrorClass(answer))
                                                  : QString());
                if (sent > 0) {
                  self->m_host.showHint(tr("%n report(s) that waited sent to MitCad Cloud.", nullptr, sent));
                } else if (refused > 0) {
                  self->m_host.showHint(tr("MitCad Cloud did not take %n report(s) that waited.", nullptr, refused));
                } else if (!quiet && sending > 0) {
                  self->m_host.showHint(tr("%n report(s) are being sent to MitCad Cloud already.", nullptr, sending));
                } else if (!quiet) {
                  self->m_host.showHint(tr("MitCad Cloud is not reachable; the reports wait."));
                }
              });
}

void ReportCenter::showMyReports() {
  // MitCad Cloud off (mitcad#2322): the list is the service's.
  if (!cloudEnabled()) {
    qInfo().noquote() << QStringLiteral("My reports: MitCad Cloud is off");
    m_host.showHint(tr("MitCad Cloud is off. Turn it on in Preferences › MitCad Cloud to see your reports."));
    return;
  }
  report::MyReportsDialog::Host host;
  host.account = cloudAccount();
  if (m_cloud.signIn) {
    host.signIn = m_cloud.signIn;
  }
  // The app's own identity (mitcad-cloud#36): its kind, and its pages
  // opened signed in.
  host.installation = cloudInstallation();
  host.kind = m_cloud.kind ? m_cloud.kind() : QString();
  host.serviceNote = m_cloud.service ? cloudServiceNote(m_cloud.service()) : QString();
  if (host.installation && m_cloud.openInCloud) {
    host.openInCloud = m_cloud.openInCloud;
    host.pathOf = [this](const QString& url) { return servicePath(url); };
  }
  if (cloudOn()) {
    host.run = [this](const QJsonObject& command, std::function<void(const QJsonObject&)> done) {
      QJsonObject withService = command;
      withService.insert(QStringLiteral("service"), m_cloud.service());
      m_cloud.run(withService, std::move(done));
    };
    host.start = [this](const QJsonObject& command, std::function<void(const QJsonObject&)> done) {
      QJsonObject withService = command;
      withService.insert(QStringLiteral("service"), m_cloud.service());
      withService.insert(QStringLiteral("folder"), additionsFolder());
      return m_cloud.run(withService, std::move(done));
    };
  }
  host.hint = m_host.showHint;
  host.waiting = [this] { return waitingReports(); };
  host.sendWaiting = [this](std::function<void()> done) {
    sendWaiting(false);
    // The answer's hint tells the result; the list is read again after it.
    QTimer::singleShot(1500, this, [done = std::move(done)] { done(); });
  };
  host.open = [](const QUrl& url) { openExternalUrl(url); };
  report::MyReportsDialog dialog(std::move(host), &m_window);
  prepareModal(&dialog);
  execDialog(&dialog);
}

} // namespace mitcad
