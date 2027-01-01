// SPDX-License-Identifier: MIT
#include "CloudController.hpp"
#include "framework/AppSettings.hpp"

#include <algorithm>
#include <utility>

#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QHash>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QLabel>
#include <QLocale>
#include <QMainWindow>
#include <QProgressDialog>
#include <QPushButton>
#include <QSet>
#include <QSettings>
#include <QShowEvent>
#include <QTimer>
#include <QToolBar>
#include <QtLogging>

#include <algorithm>
#include <exception>
#include <memory>

#include <qtkeychain/keychain.h>

#include "../files/ProjectIndicator.hpp"
#include "../files/RemoteTask.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Icons.hpp"
#include "../framework/Json.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/UiSizes.hpp"
#include "../projects/ProjectsTree.hpp"
#include "CloudActivity.hpp"
#include "CloudChoice.hpp"
#include "CloudClient.hpp"
#include "CloudCommunity.hpp"
#include "CloudConsent.hpp"
#include "CloudPreview.hpp"
#include "CloudSecrets.hpp"
#include "CloudSpaces.hpp"
#include "CloudDialogs.hpp"
#include "CloudService.hpp"
#include "MoveProject.hpp"
#include "mitcad_bridge/lib.h"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// How often the live events are taken, and saves that wait retried.
constexpr int kEventsMs = 2000;
constexpr int kRetryMs = 60 * 1000;

// The releases of closed designs' edit locks still under way, by design
// (mitcad#6469).
QHash<QString, QPointer<RemoteTask>>& lockReleases() {
  static QHash<QString, QPointer<RemoteTask>> releases;
  return releases;
}

// The designs closed in this run and not shown since (mitcad#6925): the
// upload of a save made at the close takes the edit lock again, which is
// released once more after it.
QSet<QString>& closedDesigns() {
  static QSet<QString> designs;
  return designs;
}

// Whether a waiting save (the status' `waiting`) needs the user's choice.
bool needsChoice(const QJsonObject& waiting) {
  const QString state = waiting.value(QStringLiteral("state")).toString();
  return state == QLatin1String("conflict") || state == QLatin1String("gone") || state == QLatin1String("forbidden");
}

bool keychainOff() { return qEnvironmentVariable("MITCAD_TEST_KEYCHAIN") == QLatin1String("off"); }

QString shortTime(qint64 seconds) {
  return QLocale().toString(QDateTime::fromSecsSinceEpoch(seconds).time(), QLocale::ShortFormat);
}

QString fileName(const QString& path) { return QFileInfo(path).completeBaseName(); }

// The notice of a project just moved to MitCad Cloud (mitcad#2467): where
// it went, and its page on the web for View on the Web ("" none). Kept by
// its working copy's folder for the run, so that the window that opens it
// (another tab, mitcad#2461) shows it in its band until Dismiss.
struct MovedNotice {
  QString text;
  QString page;
};

QHash<QString, MovedNotice>& movedNotices() {
  static QHash<QString, MovedNotice> notices;
  return notices;
}

// The chat conversations saved in design files of the working copy's folder
// that a save or an upload kept in copies outside the project before the
// files were written without them (mitcad#3620): the answer's `kept`
// entries ({path, copy}) in words; "" for none.
QString keptConversationsText(const QJsonArray& kept) {
  QStringList notices;
  for (const QJsonValue& value : kept) {
    const QJsonObject entry = value.toObject();
    const QString path = entry.value(QStringLiteral("path")).toString();
    const QString copy = entry.value(QStringLiteral("copy")).toString();
    qInfo().noquote() << QStringLiteral("Cloud: the conversation saved in %1 kept as %2")
                             .arg(path, QDir::toNativeSeparators(copy));
    notices << QCoreApplication::translate("CloudController",
                                           "The chat conversation saved in %1 is kept in a copy of the design "
                                           "outside the project, %2; MitCad Cloud gets the design without it.")
                   .arg(QFileInfo(path).fileName(), QDir::toNativeSeparators(copy));
  }
  return notices.join(QLatin1Char(' '));
}

// The version queue (files/VersionQueue.hpp) a working copy's tasks wait
// in: its folder, one name for it however it was reached.
QString copyQueue(const QString& folder) {
  if (folder.isEmpty()) {
    return {};
  }
  const QString canonical = QFileInfo(folder).canonicalFilePath();
  return canonical.isEmpty() ? QDir::cleanPath(folder) : canonical;
}

// Whether the role lets the user change a design.
bool mayEdit(const QString& role) { return role == QLatin1String("editor") || role == QLatin1String("manager"); }

// The first request for a lock (the service's LockState) that waits for its
// holder's answer; empty for none.
QJsonObject openRequest(const QJsonObject& state) {
  for (const QJsonValue& value : state.value(QStringLiteral("requests")).toArray()) {
    const QJsonObject request = value.toObject();
    const QString answer = request.value(QStringLiteral("state")).toString();
    if (answer == QLatin1String("sent") || answer == QLatin1String("received")) {
      return request;
    }
  }
  return {};
}

QString lockClient() { return QStringLiteral("MitCad %1").arg(QCoreApplication::applicationVersion()); }

// The folder of the working copy that a command's task writes over the
// network, "" for none: two of them never run at once on one copy
// (mitcad#6484).
QString writtenCopy(const QJsonObject& command) {
  const QString name = command.value(QStringLiteral("cmd")).toString();
  if (name == QLatin1String("upload") || name == QLatin1String("pull") || name == QLatin1String("resolve")) {
    return copyQueue(command.value(QStringLiteral("root")).toString());
  }
  if (name == QLatin1String("open") || name == QLatin1String("create_project")) {
    return copyQueue(command.value(QStringLiteral("dir")).toString());
  }
  return {};
}

// Releases the edit lock of `design`, of the working copy at `root`, which
// no window shows any more. Nobody waits for the answer (mitcad#6469): the
// release is the application's, which gives it a moment as MitCad ends
// (WindowManager's destructor). One that does not get through is a crashed
// MitCad's lock, which the service frees when nobody renews it. A sign-in
// renewed meanwhile stays for the next command that hands it over.
void releaseEditLock(const QString& root, const QString& design) {
  RemoteTask* release = cloudTask({{QStringLiteral("cmd"), QStringLiteral("lock_release")},
                                   {QStringLiteral("root"), root},
                                   {QStringLiteral("path"), design},
                                   {QStringLiteral("leave_session"), true}},
                                  nullptr);
  // After an upload still under way, which needs the lock (mitcad#6484).
  release->setProject(copyQueue(root));
  release->endOnItsOwn(nullptr);
  lockReleases().insert(design, release);
  QObject::connect(release, &RemoteTask::finished, release, [release, design] {
    if (lockReleases().value(design) == release) {
      lockReleases().remove(design);
    }
    const QString failure = cloudErrorClass(release->answer());
    qInfo().noquote() << QStringLiteral("Cloud: released the edit lock at closing%1")
                             .arg(failure.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(failure));
  });
  qInfo().noquote() << QStringLiteral("Cloud: releasing the edit lock of %1")
                           .arg(logname::file(QFileInfo(design).fileName()));
  release->start();
}

// A task that is worth its end after its window closed: the save reaches
// MitCad Cloud, the user's choice is carried out, the report the user sent
// goes, this computer's identity and the copy of a Community project are
// kept, the sign-in is revoked (mitcad#6498). The others are cancelled: a
// question nobody hears the answer of, and a download, which the core ends
// without a half-made folder.
bool goesOnWithoutWindow(const QString& name) {
  static const QSet<QString> names{
      QStringLiteral("upload"),         QStringLiteral("resolve"),  QStringLiteral("feedback_send"),
      QStringLiteral("feedback_retry"), QStringLiteral("sign_out"), QStringLiteral("installation_register"),
      QStringLiteral("publication_fork")};
  return names.contains(name);
}

// The tasks that closed windows left, to stop when MitCad Cloud is turned
// off (not a report the user sent: stopping it would drop it, and signed
// out it waits in the outbox by itself).
QList<QPointer<RemoteTask>>& leftTasks() {
  static QList<QPointer<RemoteTask>> tasks;
  return tasks;
}

// The windows' controllers, the newest last.
QList<CloudController*>& controllers() {
  static QList<CloudController*> all;
  return all;
}

// The identity a closed window registered (mitcad#6498): its key goes into
// the keychain as that window would have kept it. `connecting`: the
// registration was the step that turns MitCad Cloud on; the other windows
// then find the key.
void keepLeftIdentity(const QJsonObject& answer, const QString& service, bool connecting) {
  const QString key = answer.value(QStringLiteral("installation_key")).toString();
  qInfo().noquote() << QStringLiteral("Cloud: the identity a closed window asked for: %1")
                           .arg(key.isEmpty() ? cloudErrorClass(answer) : QStringLiteral("registered"));
  if (key.isEmpty()) {
    return;
  }
  const auto kept = [connecting] {
    if (connecting) {
      setCloudEnabled(true);
    }
  };
  if (keychainOff()) {
    kept();
    return;
  }
  // Also when the keychain refused it.
  keepSecret(service, CloudSecret::InstallationKey, key, nullptr, [kept](const QString&) { kept(); });
}

// How a report ended that a closed window was sending, in the log and in
// words for a window still open (`warning`: it was not sent).
QString leftReportText(const QJsonObject& answer, bool* warning) {
  const QString failure = cloudErrorClass(answer);
  const int waiting = answer.value(QStringLiteral("waiting")).toInt();
  *warning = !failure.isEmpty();
  if (failure.isEmpty()) {
    const qint64 number =
        answer.value(QStringLiteral("report")).toObject().value(QStringLiteral("number")).toInteger();
    qInfo().noquote() << QStringLiteral("Cloud: report of a closed window: sent as issue %1").arg(number);
    return QCoreApplication::translate("CloudController", "Your report is in MitCad Cloud as issue %1.").arg(number);
  }
  qInfo().noquote() << QStringLiteral("Cloud: report of a closed window: not sent (%1), %2 waiting")
                           .arg(failure)
                           .arg(waiting);
  static const QSet<QString> passing{QStringLiteral("network"), QStringLiteral("too_many_requests"),
                                     QStringLiteral("timed_out"), QStringLiteral("signed_out"),
                                     QStringLiteral("sign_in_ended")};
  if (passing.contains(failure)) {
    return QCoreApplication::translate("CloudController",
                                       "Your report waits on this computer and is sent when MitCad Cloud is "
                                       "reachable and you are signed in.");
  }
  return QCoreApplication::translate("CloudController", "Could not send the report: %1").arg(cloudErrorText(answer));
}

// Leaves a closing window's task to end as the application's own: nobody
// waits for it but the next task of its working copy, and MitCad as it ends
// (RemoteTask::finishOwn). What its answer says that no window hears:
// a sign-in renewed on the way is kept (its old token is used up), a
// registered identity too (`connecting`: keepLeftIdentity), both also while
// MitCad quits (keepSecret holds its end, mitcad#6839), an upload's and
// a report's end are logged. What a download or the outbox keeps here the
// core itself keeps whole (mitcad#6498).
void leaveToEnd(RemoteTask* task, const QString& service, bool connecting) {
  task->endOnItsOwn(nullptr);
  leftTasks().removeIf([](const QPointer<RemoteTask>& left) { return left == nullptr; });
  if (task->name() != QLatin1String("feedback_send")) {
    leftTasks().append(task);
  }
  QObject::connect(task, &RemoteTask::finished, task, [task, service, connecting] {
    const QJsonObject answer = task->answer();
    const QString token =
        answer.value(QStringLiteral("session")).toObject().value(QStringLiteral("refresh_token")).toString();
    if (!token.isEmpty() && cloudEnabled() && !keychainOff()) {
      keepSecret(service, CloudSecret::RefreshToken, token, nullptr, {});
    }
    if (task->name() == QLatin1String("installation_register")) {
      // Turned off meanwhile in another window, it stays off.
      keepLeftIdentity(answer, service, connecting && !task->isCancelled());
      return;
    }
    if (task->name() == QLatin1String("feedback_send")) {
      bool warning = false;
      const QString text = leftReportText(answer, &warning);
      CloudController::tellOpenWindow(text, warning);
      return;
    }
    if (task->name() == QLatin1String("feedback_retry")) {
      qInfo().noquote() << QStringLiteral("Cloud: waiting reports of a closed window: %1 sent, %2 waiting")
                               .arg(answer.value(QStringLiteral("sent")).toArray().size())
                               .arg(answer.value(QStringLiteral("waiting")).toInt());
      return;
    }
    if (task->name() != QLatin1String("upload")) {
      return;
    }
    const QJsonObject uploaded = answer.value(QStringLiteral("uploaded")).toObject();
    const QString stopped = uploaded.value(QStringLiteral("stopped")).toObject().value(QStringLiteral("class")).toString();
    const QString failure = stopped.isEmpty() ? cloudErrorClass(answer) : stopped;
    qInfo().noquote() << QStringLiteral("Cloud: upload of a closed window: %1 sent, %2 held, %3")
                             .arg(uploaded.value(QStringLiteral("sent")).toArray().size())
                             .arg(uploaded.value(QStringLiteral("held")).toArray().size())
                             .arg(failure.isEmpty() ? QStringLiteral("done") : failure);
    // Logged: the conversations it kept outside the project.
    keptConversationsText(uploaded.value(QStringLiteral("kept")).toArray());
  });
}

} // namespace

// The band under the toolbar: a line of text and its buttons, as the edit
// lock's banner.
class CloudBand : public QWidget {
public:
  explicit CloudBand(QWidget* parent) : QWidget(parent) {
    setObjectName(QStringLiteral("cloudBand"));
    auto* layout = new QHBoxLayout(this);
    layout->setContentsMargins(8, 2, 8, 2);
    m_icon = new QLabel;
    layout->addWidget(m_icon);
    m_text = new QLabel;
    m_text->setWordWrap(true);
    m_text->setTextFormat(Qt::PlainText);
    m_text->setAccessibleName(QCoreApplication::translate("CloudController", "MitCad Cloud notice"));
    layout->addWidget(m_text, 1);
    m_buttons = new QHBoxLayout;
    layout->addLayout(m_buttons);
  }

  void present(const QString& icon, const QString& text, const QStringList& buttons,
               const std::function<void(const QString&)>& clicked) {
    const QString line = QStringLiteral("%1 [%2]").arg(text, buttons.join(QStringLiteral(", ")));
    if (line == m_shown) {
      return;
    }
    m_shown = line;
    m_icon->setPixmap(themeIcon(icon).pixmap(uiIconSize(20, 20)));
    m_text->setText(text);
    for (QPushButton* button : std::as_const(m_list)) {
      button->deleteLater();
    }
    m_list.clear();
    for (int i = 0; i < buttons.size(); ++i) {
      auto* button = new QPushButton(buttons[i]);
      button->setAutoDefault(false);
      if (i == 0) {
        // The band's one primary action.
        QFont font = button->font();
        font.setBold(true);
        button->setFont(font);
      }
      m_buttons->addWidget(button);
      m_list << button;
      const QString plain = QString(buttons[i]).remove(QLatin1Char('&'));
      connect(button, &QPushButton::clicked, this, [clicked, plain] {
        qInfo().noquote() << QStringLiteral("Cloud band: clicked %1").arg(plain);
        clicked(plain);
      });
    }
    qInfo().noquote() << QStringLiteral("Cloud band: %1").arg(logname::text(QString(line).remove(QLatin1Char('&'))));
    logPlaces();
  }

  void clear() {
    if (!m_shown.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Cloud band: cleared");
    }
    m_shown.clear();
  }

protected:
  // Shown later than its text was set: a window just opened for a project
  // moved to MitCad Cloud can take longer to show than the wait of
  // logPlaces, and its band's places were never logged (mitcad#7650).
  void showEvent(QShowEvent* event) override {
    QWidget::showEvent(event);
    if (!m_shown.isEmpty()) {
      logPlaces();
    }
  }

private:
  // Where the band's buttons are, for UI tests, once it is laid out.
  void logPlaces() {
    if (m_placesQueued) {
      return;
    }
    m_placesQueued = true;
    TestSync::singleShot(50, this, [this] {
      m_placesQueued = false;
      QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
      if (!isVisible() || window() == nullptr) {
        return; // showEvent logs them
      }
      for (const QPushButton* button : std::as_const(m_list)) {
        const QPoint center = button->mapTo(window(), button->rect().center());
        qDebug().noquote() << QStringLiteral("Cloud band %1 at %2,%3")
                                  .arg(button->text().remove(QLatin1Char('&')))
                                  .arg(center.x())
                                  .arg(center.y());
      }
    });
  }

  bool m_placesQueued = false;
  QLabel* m_icon = nullptr;
  QLabel* m_text = nullptr;
  QHBoxLayout* m_buttons = nullptr;
  QList<QPushButton*> m_list;
  QString m_shown;
};

CloudController::CloudController(QMainWindow& window, ProjectIndicator& indicator, Host host, QObject* parent)
    : QObject(parent), m_window(window), m_indicator(indicator), m_host(std::move(host)) {
  controllers().append(this);
  m_service = cloudServiceAddress();
  m_enabled = cloudEnabled();
  connect(&CloudConsent::instance(), &CloudConsent::enabledChanged, this, &CloudController::followConsent);
  m_eventsTimer = new QTimer(this);
  m_eventsTimer->setInterval(kEventsMs);
  connect(m_eventsTimer, &QTimer::timeout, this, &CloudController::pollEvents);
  m_retryTimer = new QTimer(this);
  m_retryTimer->setInterval(kRetryMs);
  connect(m_retryTimer, &QTimer::timeout, this, [this] {
    if (!m_root.isEmpty() && m_status.value(QStringLiteral("waiting_files")).toInt() > 0) {
      upload();
    }
  });
  m_renewTimer = new QTimer(this);
  m_renewTimer->setInterval(30 * 1000);
  connect(m_renewTimer, &QTimer::timeout, this, [this] {
    if (m_lockMine && !m_design.isEmpty()) {
      run(withRoot({{QStringLiteral("cmd"), QStringLiteral("lock_acquire")}, {QStringLiteral("path"), m_design}}),
          [this, root = m_root, design = m_design](const QJsonObject& answer) {
            if (cloudErrorClass(answer).isEmpty()) {
              showLockOf(root, design, answer);
            }
          });
    }
  });
  m_heldTimer = new QTimer(this);
  m_heldTimer->setInterval(m_renewTimer->interval());
  connect(m_heldTimer, &QTimer::timeout, this, &CloudController::renewHeld);
}

CloudController::~CloudController() {
  controllers().removeAll(this);
  const QList<QPointer<RemoteTask>> tasks = m_tasks;
  for (const QPointer<RemoteTask>& task : tasks) {
    if (task == nullptr) {
      continue;
    }
    // The window does not wait for the network (mitcad#6469, mitcad#6484,
    // mitcad#6498). What writes a working copy ends in the queue of its
    // folder, where the design opened again waits for it; what keeps
    // something else here is one at a time in the core, where another
    // window that asks for the same waits for it.
    const bool goesOn = goesOnWithoutWindow(task->name());
    const bool connecting = !m_enabled && !task->isCancelled();
    if (!goesOn) {
      task->cancel();
    }
    if (task->isRunning()) {
      leaveToEnd(task, m_service, connecting);
      if (goesOn) {
        qInfo().noquote() << QStringLiteral("Cloud: %1 goes on without its window").arg(task->name());
      }
    }
  }
}

void CloudController::tellOpenWindow(const QString& text, bool warning) {
  CloudController* window = nullptr;
  int best = -1;
  for (CloudController* controller : std::as_const(controllers())) {
    // The tab shown in the active window, else one that is shown.
    const bool shown = controller->m_window.isVisible();
    const int rank = !shown ? 0 : controller->m_window.isActiveWindow() ? 2 : 1;
    if (rank >= best) {
      best = rank;
      window = controller;
    }
  }
  if (window != nullptr && !text.isEmpty()) {
    window->m_host.status(text, warning);
  }
}

void CloudController::startUp() {
  m_bar = new QToolBar(tr("MitCad Cloud"), &m_window);
  m_bar->setObjectName(QStringLiteral("cloudBar"));
  m_bar->setMovable(false);
  m_bar->setFloatable(false);
  m_bar->toggleViewAction()->setVisible(false);
  m_band = new CloudBand(m_bar);
  m_bar->addWidget(m_band);
  m_window.addToolBarBreak(Qt::TopToolBarArea);
  m_window.addToolBar(Qt::TopToolBarArea, m_bar);
  m_bar->hide();
  const QString note = cloudServiceNote(m_service);
  if (!note.isEmpty()) {
    // A test build talking to staging (--cloud-service, mitcad-cloud#36).
    qInfo().noquote() << QStringLiteral("Cloud: %1 (not the default)").arg(m_service);
  }
  if (!m_enabled) {
    qInfo().noquote() << QStringLiteral("Cloud: off; no session to resume");
    migrate();
    return;
  }
  resume();
}

// ---------------------------------------------------------------------------
// On and off (mitcad#2322)

void CloudController::migrate() {
  // Not for a run whose environment decides (the UI tests), nor without
  // the keychain, nor once the preference is written.
  if (keychainOff() || qEnvironmentVariableIsSet("MITCAD_TEST_CLOUD_ENABLED") || cloudEnabledWritten(QSettings())) {
    return;
  }
  struct Answers {
    int pending = 2;
    bool found = false;
    bool certain = true; // every entry answered (found or not there)
  };
  auto answers = std::make_shared<Answers>();
  const QPointer<CloudController> self(this);
  for (const CloudSecret secret : {CloudSecret::RefreshToken, CloudSecret::InstallationKey}) {
    auto* job = new QKeychain::ReadPasswordJob(cloudKeychainService());
    job->setAutoDelete(true);
    job->setInsecureFallback(false);
    job->setKey(cloudKeychainEntry(m_service, secret));
    // The secret itself is not kept: only whether there is one.
    connect(job, &QKeychain::Job::finished, this, [self, answers](QKeychain::Job* finished) {
      auto* reading = static_cast<QKeychain::ReadPasswordJob*>(finished);
      if (reading->error() == QKeychain::NoError && !reading->textData().isEmpty()) {
        answers->found = true;
      } else if (reading->error() != QKeychain::NoError && reading->error() != QKeychain::EntryNotFound) {
        answers->certain = false;
      }
      if (--answers->pending > 0 || self == nullptr) {
        return;
      }
      QSettings settings;
      if (cloudEnabledWritten(settings)) {
        return; // turned on or off meanwhile, or by another window
      }
      if (migrateCloudEnabled(settings, answers->found, QDate::currentDate())) {
        settings.sync();
        qInfo().noquote() << QStringLiteral("Cloud: on, as a sign-in of an earlier version is kept");
        emit CloudConsent::instance().enabledChanged(true);
        return;
      }
      if (answers->certain) {
        // Asked once: nothing kept, so it stays off until turned on.
        setCloudEnabledIn(settings, false, QDate::currentDate());
        settings.sync();
        qInfo().noquote() << QStringLiteral("Cloud: off, no sign-in of an earlier version kept");
      }
    });
    job->start();
  }
}

void CloudController::followConsent(bool on) {
  if (on == m_enabled) {
    return;
  }
  m_enabled = on;
  if (on) {
    qInfo().noquote() << QStringLiteral("Cloud: turned on");
    resume();
    // A working copy open now is one again.
    m_notedRoot.clear();
    projectChanged(m_host.project ? m_host.project() : m_project);
    updateIndicator();
    emit enabledChanged(true);
    return;
  }
  qInfo().noquote() << QStringLiteral("Cloud: turned off; this computer signed out, uploads stopped");
  stopAll();
  emit enabledChanged(false);
}

void CloudController::stopAll() {
  for (const QPointer<RemoteTask>& task : std::as_const(m_tasks)) {
    if (task != nullptr) {
      task->cancel();
    }
  }
  // What closed windows left too.
  const QList<QPointer<RemoteTask>> left = leftTasks();
  for (const QPointer<RemoteTask>& task : left) {
    if (task != nullptr && task->isRunning()) {
      task->cancel();
    }
  }
  m_eventsTimer->stop();
  m_retryTimer->stop();
  m_renewTimer->stop();
  m_heldTimer->stop();
  m_held.clear();
  // The live events stop here (the core's events::stop: no request).
  cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("unwatch")}, {QStringLiteral("service"), m_service}});
  // Signed out on this computer: the sign-in kept goes, as Sign Out removes
  // it (not revoked: that would contact the service). The app's own key
  // stays, so that its reports stay linked to it.
  storeToken(QString());
  const bool hadAccount = !m_account.isEmpty();
  m_account.clear();
  m_accountId.clear();
  m_kind.clear();
  m_installation = false;
  m_signInEnded = false;
  m_generation = 0;
  // The working copy is a local folder from now on.
  m_root.clear();
  m_projectId.clear();
  m_status = {};
  m_uploading = false;
  m_uploadAgain = false;
  m_uploadPercent = -1;
  m_choosing = false;
  m_design.clear();
  m_designFile.clear();
  m_role.clear();
  m_lock = {};
  m_lockMine = false;
  m_asked = false;
  m_finishedBy.clear();
  m_linkedNoAccess.clear();
  m_letButton.clear();
  // The Start page's cloud groups keep nothing (mitcad#2336).
  if (m_spaces != nullptr) {
    m_spaces->reset();
  }
  // Nor its activity (mitcad#2347).
  if (m_activity != nullptr) {
    m_activity->clear();
  }
  updateBand();
  updateIndicator();
  if (m_project.kind == ProjectState::Kind::MitCadCloud) {
    m_notedRoot = QDir::cleanPath(m_project.root);
  }
  if (hadAccount) {
    emit accountChanged();
  }
}

// ---------------------------------------------------------------------------
// Tasks and the session

RemoteTask* CloudController::runTask(const QJsonObject& command,
                                     std::function<void(const QJsonObject& answer)> done) {
  return run(command, std::move(done));
}

CloudCommunity* CloudController::community() {
  if (m_community == nullptr) {
    CloudCommunity::Host host;
    host.enabled = [this] { return m_enabled; };
    host.service = [this] { return m_service; };
    host.run = [this](const QJsonObject& command, CloudCommunity::Answer done) { run(command, std::move(done)); };
    host.account = [this] { return signedIn(); };
    host.signIn = [this] { signIn(); };
    host.folder = [](const QString& space, const QString& project, const QString& id) {
      return cloudWorkingCopyFolder(space, project, id);
    };
    host.openWorkingCopy = [this](const QString& root) { m_host.openWorkingCopy(root, QString()); };
    host.caller = [this] { return m_accountId; };
    host.runCancellable = [this](const QJsonObject& command, CloudCommunity::Answer done) -> std::function<void()> {
      const QPointer<RemoteTask> task = run(command, std::move(done));
      return [task] {
        if (task != nullptr) {
          task->cancel();
        }
      };
    };
    m_community = new CloudCommunity(std::move(host), this);
  }
  return m_community;
}

CloudSpaces* CloudController::spaces() {
  if (m_spaces == nullptr) {
    CloudSpaces::Host host;
    host.enabled = [this] { return m_enabled; };
    host.account = [this] { return signedIn(); };
    host.service = [this] { return m_service; };
    host.run = [this](const QJsonObject& command, CloudSpaces::Answer done) { run(command, std::move(done)); };
    host.folder = [](const QString& space, const QString& project, const QString& id) {
      return cloudWorkingCopyFolder(space, project, id);
    };
    host.openWorkingCopy = [this](const QString& root) { m_host.openWorkingCopy(root, QString()); };
    m_spaces = new CloudSpaces(std::move(host), this);
  }
  return m_spaces;
}

CloudActivity* CloudController::activity() {
  if (m_activity == nullptr) {
    CloudActivity::Host host;
    host.enabled = [this] { return m_enabled; };
    host.account = [this] { return signedIn(); };
    host.service = [this] { return m_service; };
    host.run = [this](const QJsonObject& command, CloudActivity::Answer done) { run(command, std::move(done)); };
    m_activity = new CloudActivity(std::move(host), this);
  }
  return m_activity;
}

RemoteTask* CloudController::run(const QJsonObject& command, std::function<void(const QJsonObject& answer)> done,
                                 bool connecting, const QString& queue) {
  // While off, allow connecting and reading the public feedback limit
  // (mitcad#5194). The public request carries no identity.
  const bool publicFeedbackPolicy =
      command.value(QStringLiteral("cmd")).toString() == QLatin1String("feedback_policy") &&
      command.value(QStringLiteral("without_account")).toBool();
  RemoteTask* task = nullptr;
  if (m_enabled || connecting || publicFeedbackPolicy) {
    task = cloudTask(command, this);
  } else {
    qInfo().noquote() << QStringLiteral("Cloud: %1 not sent: MitCad Cloud is off")
                             .arg(command.value(QStringLiteral("cmd")).toString());
    const QJsonObject off{{QStringLiteral("error"),
                           QJsonObject{{QStringLiteral("class"), QStringLiteral("other")},
                                       {QStringLiteral("message"), tr("MitCad Cloud is off. Turn it on first.")},
                                       {QStringLiteral("detail"), QJsonValue()}}},
                          {QStringLiteral("session"), QJsonValue()}};
    task = RemoteTask::custom(command.value(QStringLiteral("cmd")).toString(),
                              [off](const SyncControl&) { return off; }, this);
  }
  // One after another on one working copy, a closed window's included.
  task->setProject(queue.isEmpty() ? writtenCopy(command) : queue);
  m_tasks << task;
  connect(task, &RemoteTask::progressed, this, [this, task](const QString&, int percent) {
    if (task->name() == QLatin1String("upload")) {
      m_uploadPercent = percent;
      updateIndicator();
    }
  });
  connect(task, &RemoteTask::finished, this, [this, task, done = std::move(done), publicFeedbackPolicy] {
    const QJsonObject answer = task->answer();
    m_tasks.removeAll(task);
    task->deleteLater();
    // A public policy cannot change the session, even if an older
    // service asks for sign-in. A task ending after turn-off also keeps nothing.
    if (!m_enabled || publicFeedbackPolicy) {
      done(answer);
      return;
    }
    keepSession(answer);
    // Signed out from elsewhere (the service revoked this computer's
    // sign-in, or it expired): the cloud is off until connected again.
    if (cloudErrorClass(answer) == QLatin1String("sign_in_ended")) {
      signedOutElsewhere();
    }
    done(answer);
  });
  task->start();
  return task;
}

void CloudController::keepSession(const QJsonObject& answer) {
  const QJsonObject session = answer.value(QStringLiteral("session")).toObject();
  const QString token = session.value(QStringLiteral("refresh_token")).toString();
  const qint64 generation = static_cast<qint64>(session.value(QStringLiteral("generation")).toDouble());
  if (token.isEmpty() || generation <= m_generation) {
    return;
  }
  m_generation = generation;
  storeToken(token);
}

void CloudController::storeToken(const QString& token) {
  if (keychainOff()) {
    qInfo().noquote() << QStringLiteral("Cloud: keychain off (test); the sign-in is kept for this run");
    return;
  }
  const bool erase = token.isEmpty();
  keepSecret(m_service, CloudSecret::RefreshToken, token, this, [this, erase](const QString& error) {
    if (error.isEmpty()) {
      qInfo().noquote() << (erase ? QStringLiteral("Cloud: sign-in removed from the keychain")
                                  : QStringLiteral("Cloud: sign-in kept in the keychain"));
      return;
    }
    if (!erase) {
      m_host.status(tr("Could not store the sign-in in the system keychain. MitCad will ask again next time."), true);
    }
  });
}

void CloudController::resume() {
  if (!m_enabled) {
    return;
  }
  if (keychainOff()) {
    // The app's key kept for this run (turned off and on again).
    resumeInstallation();
    return;
  }
  // Until the keychain and the service have answered, a MitCad link that
  // started MitCad waits instead of asking to sign in (mitcad#2458).
  m_resumingSignIn = true;
  auto* job = new QKeychain::ReadPasswordJob(cloudKeychainService());
  job->setAutoDelete(true);
  job->setInsecureFallback(false);
  job->setKey(cloudKeychainEntry(m_service, CloudSecret::RefreshToken));
  connect(job, &QKeychain::Job::finished, this, [this](QKeychain::Job* finished) {
    auto* reading = static_cast<QKeychain::ReadPasswordJob*>(finished);
    if (!m_enabled) {
      endResume();
      return; // turned off meanwhile
    }
    if (reading->error() != QKeychain::NoError || reading->textData().isEmpty()) {
      qInfo().noquote() << QStringLiteral("Cloud: no sign-in kept for %1").arg(m_service);
      endResume();
      // The app's own identity, when this computer has one.
      resumeInstallation();
      return;
    }
    m_generation = 0;
    run({{QStringLiteral("cmd"), QStringLiteral("resume")},
         {QStringLiteral("service"), m_service},
         {QStringLiteral("refresh_token"), reading->textData()}},
        [this](const QJsonObject& answer) {
          if (cloudErrorClass(answer).isEmpty()) {
            setAccount(answer.value(QStringLiteral("account")).toObject());
            endResume();
            return;
          }
          // sign_in_ended has turned the cloud off (run), the token gone.
          qInfo().noquote() << QStringLiteral("Cloud: resume failed: %1").arg(cloudErrorClass(answer));
          endResume();
        });
  });
  job->start();
}

void CloudController::endResume() {
  if (!m_resumingSignIn) {
    return;
  }
  m_resumingSignIn = false;
  emit resumeEnded();
}

// ---------------------------------------------------------------------------
// The app as an identity (mitcad-cloud#36)

void CloudController::storeInstallationKey(const QString& key) {
  m_installationKey = key;
  if (keychainOff()) {
    qInfo().noquote() << QStringLiteral("Cloud: keychain off (test); the app's key is kept for this run");
    return;
  }
  const bool erase = key.isEmpty();
  keepSecret(m_service, CloudSecret::InstallationKey, key, this, [this, erase](const QString& error) {
    if (error.isEmpty()) {
      qInfo().noquote() << (erase ? QStringLiteral("Cloud: the app's key removed from the keychain")
                                  : QStringLiteral("Cloud: the app's key kept in the keychain"));
      return;
    }
    if (!erase) {
      m_host.status(tr("Could not keep this computer's MitCad Cloud key in the system keychain. Your reports are "
                       "sent; after a restart MitCad makes a new identity."),
                    true);
    }
  });
}

void CloudController::resumeInstallation() {
  const auto signIn = [this](const QString& key) {
    m_installationKey = key;
    run({{QStringLiteral("cmd"), QStringLiteral("installation_resume")},
         {QStringLiteral("service"), m_service},
         {QStringLiteral("installation_key"), key}},
        [this](const QJsonObject& answer) {
          if (cloudErrorClass(answer).isEmpty()) {
            setAccount(answer.value(QStringLiteral("account")).toObject(), true);
            return;
          }
          const QString code =
              answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("detail")).toObject().value(
                  QStringLiteral("code")).toString();
          qInfo().noquote() << QStringLiteral("Cloud: the app's identity did not sign in: %1%2")
                                   .arg(cloudErrorClass(answer), code.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(code));
          // The service does not know the key (registered elsewhere, the
          // account deleted): a new identity at the next send.
          if (code == QLatin1String("unknown_key") || code == QLatin1String("account_disabled")) {
            storeInstallationKey(QString());
            // Nothing connects this computer any more (mitcad#2322).
            if (m_account.isEmpty()) {
              signedOutElsewhere();
            }
          }
        });
  };
  if (!m_enabled) {
    return;
  }
  if (!m_installationKey.isEmpty() || keychainOff()) {
    if (!m_installationKey.isEmpty()) {
      signIn(m_installationKey);
    }
    return;
  }
  auto* job = new QKeychain::ReadPasswordJob(cloudKeychainService());
  job->setAutoDelete(true);
  job->setInsecureFallback(false);
  job->setKey(cloudKeychainEntry(m_service, CloudSecret::InstallationKey));
  connect(job, &QKeychain::Job::finished, this, [this, signIn](QKeychain::Job* finished) {
    auto* reading = static_cast<QKeychain::ReadPasswordJob*>(finished);
    if (reading->error() != QKeychain::NoError || reading->textData().isEmpty()) {
      qInfo().noquote() << QStringLiteral("Cloud: no app identity kept for %1").arg(m_service);
      return;
    }
    // A sign-in made meanwhile wins; turned off meanwhile, nothing.
    if (!m_account.isEmpty() || !m_enabled) {
      return;
    }
    signIn(reading->textData());
  });
  job->start();
}

RemoteTask* CloudController::registerInstallation(std::function<void(const QJsonObject& answer)> done) {
  qInfo().noquote() << QStringLiteral("Cloud: registering this computer's identity");
  // While off, registering is the step that connects (mitcad#2322): once it
  // succeeds the cloud is on.
  const bool connecting = !m_enabled;
  return run({{QStringLiteral("cmd"), QStringLiteral("installation_register")}, {QStringLiteral("service"), m_service}},
             [this, connecting, done = std::move(done)](const QJsonObject& answer) {
               if (cloudErrorClass(answer).isEmpty()) {
                 if (connecting) {
                   m_enabled = true;
                 }
                 storeInstallationKey(answer.value(QStringLiteral("installation_key")).toString());
                 setAccount(answer.value(QStringLiteral("account")).toObject(), true);
                 if (connecting) {
                   connected();
                 }
               } else {
                 qInfo().noquote() << QStringLiteral("Cloud: the identity was not registered: %1")
                                          .arg(cloudErrorClass(answer));
               }
               // The key stays out of what the caller gets.
               QJsonObject shown = answer;
               shown.remove(QStringLiteral("installation_key"));
               done(shown);
             },
             connecting);
}

void CloudController::openInCloud(const QString& next, std::function<void(bool, const QString&)> done) {
  if (m_account.isEmpty()) {
    done(false, cloudErrorText({{QStringLiteral("error"), QJsonObject{{QStringLiteral("class"),
                                                                       QStringLiteral("signed_out")}}}}));
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("web_link")}, {QStringLiteral("service"), m_service}};
  if (!next.isEmpty()) {
    command.insert(QStringLiteral("next"), next);
  }
  const QString page = m_service + (next.isEmpty() ? QStringLiteral("/") : next);
  run(command, [done = std::move(done), page](const QJsonObject& answer) {
    if (!cloudErrorClass(answer).isEmpty()) {
      // No one-time link (the service may not allow this computer's token
      // one, owner 25.11.2026): the page itself, where the browser may be
      // signed in already, never only an error.
      const bool opened = openCloudSignInPage(page);
      qInfo().noquote() << QStringLiteral("Cloud web link: not made (%1); the page opened as it is%2")
                               .arg(cloudErrorClass(answer), opened ? QString() : QStringLiteral(" (no browser)"));
      done(opened, opened ? QString() : cloudErrorText(answer));
      return;
    }
    // Opened at once: it works once, within a minute. Never logged.
    const bool opened = openCloudSignInPage(answer.value(QStringLiteral("url")).toString());
    qInfo().noquote() << (opened ? QStringLiteral("Cloud web link: opened")
                                 : QStringLiteral("Cloud web link: the browser did not open"));
    done(opened, opened ? QString() : tr("Could not open the browser."));
  });
}

void CloudController::setAccount(const QJsonObject& account, bool installation) {
  if (!m_enabled) {
    return; // a sign-in that ended after the cloud was turned off
  }
  m_account =account.value(QStringLiteral("display_name")).toString();
  m_accountId = account.value(QStringLiteral("id")).toString();
  m_kind = account.value(QStringLiteral("kind")).toString();
  m_installation = installation;
  m_signInEnded = false;
  if (installation) {
    // Reports only: nothing of the projects changes.
    qInfo().noquote() << QStringLiteral("Cloud: the app's identity signed in as %1, %2")
                             .arg(m_account, m_kind.isEmpty() ? QStringLiteral("installation") : m_kind);
    emit accountChanged();
    return;
  }
  qInfo().noquote() << QStringLiteral("Cloud: signed in as %1").arg(m_account);
  m_host.status(tr("Signed in to MitCad Cloud as %1.").arg(m_account), false);
  updateBand();
  if (!m_root.isEmpty()) {
    refreshStatus();
    upload();
    checkLock();
  }
  renewHeld();
  emit accountChanged();
}

QJsonObject CloudController::withRoot(QJsonObject command) const {
  command.insert(QStringLiteral("root"), m_root);
  return command;
}

void CloudController::signIn() {
  // While off this is Turn on MitCad Cloud (mitcad#2322): the sign-in is
  // the step that connects, and the terms are accepted with it; a sign-in
  // that does not finish leaves the cloud off.
  const bool connecting = !m_enabled;
  if (connecting) {
    qInfo().noquote() << QStringLiteral("Cloud: connecting");
    m_enabled = true;
  }
  m_generation = 0;
  const std::optional<QJsonObject> answer = askCloudSignIn(&m_window, m_service);
  if (answer) {
    keepSession(*answer);
    setAccount(answer->value(QStringLiteral("account")).toObject());
  }
  if (!connecting) {
    return;
  }
  if (m_account.isEmpty()) {
    m_enabled = false;
    qInfo().noquote() << QStringLiteral("Cloud: the sign-in did not finish; MitCad Cloud stays off");
    return;
  }
  connected();
}

bool CloudController::signedInThisRun() {
  if (signedIn() || !m_enabled) {
    return signedIn();
  }
  const QJsonObject session =
      cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("session")}, {QStringLiteral("service"), m_service}});
  if (!cloudErrorClass(session).isEmpty() || !session.value(QStringLiteral("signed_in")).toBool() ||
      session.value(QStringLiteral("installation")).toBool()) {
    return false;
  }
  const QJsonObject account = session.value(QStringLiteral("account")).toObject();
  if (account.value(QStringLiteral("display_name")).toString().isEmpty()) {
    return false;
  }
  qInfo().noquote() << QStringLiteral("Cloud: this run's sign-in used");
  setAccount(account);
  return signedIn();
}

void CloudController::connected() {
  // Recorded (the terms' version and date) and told to the start page,
  // Send Feedback, Preferences and the other windows; this one is on
  // already.
  setCloudEnabled(true);
  qInfo().noquote() << QStringLiteral("Cloud: turned on");
  m_notedRoot.clear();
  projectChanged(m_host.project ? m_host.project() : m_project);
  updateIndicator();
  emit enabledChanged(true);
}

void CloudController::signOut() {
  // Signing out and turning MitCad Cloud off are one thing (mitcad#2322).
  if (!m_enabled) {
    return;
  }
  if (!signedIn()) {
    // The app's own identity, or nothing: its key stays in the keychain.
    qInfo().noquote() << QStringLiteral("Cloud: signed out");
    setCloudEnabled(false);
    followConsent(false);
    m_host.status(tr("MitCad Cloud is off. Saves stay on this computer until you turn it on again."), false);
    return;
  }
  // Off at once (everything stopped, the refresh token removed), then the
  // sign-in revoked on the service: the last request of the step.
  qInfo().noquote() << QStringLiteral("Cloud: signed out");
  setCloudEnabled(false);
  followConsent(false);
  m_host.status(tr("Signed out of MitCad Cloud; it is off now. Saves stay on this computer until you turn it on "
                   "again."),
                false);
  run({{QStringLiteral("cmd"), QStringLiteral("sign_out")}, {QStringLiteral("service"), m_service}},
      [](const QJsonObject& answer) {
        qInfo().noquote() << QStringLiteral("Cloud: sign-in revoked%1")
                                 .arg(cloudErrorClass(answer).isEmpty()
                                          ? QString()
                                          : QStringLiteral(" (not: %1)").arg(cloudErrorClass(answer)));
      },
      true);
}

void CloudController::signedOutElsewhere() {
  if (!m_enabled) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Cloud: the sign-in has ended (signed out from elsewhere); turned off");
  setCloudEnabled(false);
  followConsent(false);
  m_host.status(tr("You were signed out of MitCad Cloud, so it is off now. Your saves stay on this computer; turn "
                   "it on to connect again."),
                false);
}

// ---------------------------------------------------------------------------
// Open, New Project, Rights

void CloudController::openFromCloud() {
  if (!signedIn()) {
    signIn();
    if (!signedIn()) {
      return;
    }
  }
  const std::optional<CloudChoice> choice = askCloudOpen(&m_window, m_service, m_account);
  if (!choice) {
    return;
  }
  const QString folder = cloudWorkingCopyFolder(choice->space, QFileInfo(choice->name).completeBaseName().isEmpty()
                                                                   ? choice->name
                                                                   : (choice->kind == QLatin1String("file")
                                                                          ? QFileInfo(choice->name).completeBaseName()
                                                                          : choice->name),
                                                choice->id);
  m_host.status(tr("Getting %1 from MitCad Cloud…").arg(choice->name), false);
  qInfo().noquote() << QStringLiteral("Cloud: opening %1 into %2").arg(logname::project(choice->name), folder);
  run({{QStringLiteral("cmd"), QStringLiteral("open")},
       {QStringLiteral("service"), m_service},
       {QStringLiteral("id"), choice->id},
       {QStringLiteral("dir"), folder}},
      [this, choice = *choice](const QJsonObject& answer) {
        if (!cloudErrorClass(answer).isEmpty()) {
          m_host.status(tr("Could not open %1: %2").arg(choice.name, cloudErrorText(answer)), true);
          return;
        }
        const QJsonObject pulled = answer.value(QStringLiteral("pulled")).toObject();
        const int files = pulled.value(QStringLiteral("added")).toArray().size() +
                          pulled.value(QStringLiteral("updated")).toArray().size();
        qInfo().noquote() << QStringLiteral("Cloud: opened %1, %2 files fetched, %3 without access")
                                 .arg(logname::project(choice.name))
                                 .arg(files)
                                 .arg(pulled.value(QStringLiteral("no_access")).toArray().size());
        m_host.status(tr("Opened %1 from MitCad Cloud.").arg(choice.name), false);
        m_host.openWorkingCopy(answer.value(QStringLiteral("root")).toString(),
                               choice.kind == QLatin1String("file") ? choice.name : QString());
      });
}

// The name the Projects panel shows for the local project at `root`: its
// display name set in Project Settings, else its default (a git remote's
// address without the scheme, else the folder's name).
QString CloudController::shownProjectName(const QString& root, const QString& remoteUrl) {
  try {
    const rust::Box<Project> project = open_project(rustStr(root.toUtf8()));
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("project_settings")}};
    const QJsonObject settings = parseObject(project->command(rustStr(compactJson(command))));
    const QString name = settings.value(QStringLiteral("local")).toObject().value(QStringLiteral("name")).toString();
    if (!name.trimmed().isEmpty()) {
      return name.trimmed();
    }
  } catch (const std::exception&) {
    // Its default name, below.
  }
  return defaultProjectName(root, remoteUrl);
}

void CloudController::newProject() {
  if (!signedIn()) {
    signIn();
    if (!signedIn()) {
      return;
    }
  }
  const std::optional<CloudNewProject> chosen = askCloudNewProject(&m_window, m_service);
  if (!chosen) {
    return;
  }
  const QString folder = cloudWorkingCopyFolder(chosen->space, chosen->name, QString());
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("create_project")},
                      {QStringLiteral("service"), m_service},
                      {QStringLiteral("parent_id"), chosen->parentId},
                      {QStringLiteral("name"), chosen->name},
                      {QStringLiteral("dir"), folder},
                      {QStringLiteral("client"), QStringLiteral("MitCad %1").arg(QCoreApplication::applicationVersion())}};
  if (!chosen->license.isEmpty()) {
    command.insert(QStringLiteral("licence"), chosen->license);
  }
  m_host.status(tr("Making %1 in MitCad Cloud…").arg(chosen->name), false);
  run(command, [this, name = chosen->name](const QJsonObject& answer) {
    if (!cloudErrorClass(answer).isEmpty()) {
      m_host.status(tr("Could not make %1 in MitCad Cloud: %2").arg(name, cloudErrorText(answer)), true);
      return;
    }
    qInfo().noquote() << QStringLiteral("Cloud: made %1, %2 saved versions, licence %3")
                             .arg(logname::project(name))
                             .arg(answer.value(QStringLiteral("history_versions")).toInt())
                             .arg(answer.value(QStringLiteral("project"))
                                      .toObject()
                                      .value(QStringLiteral("licence"))
                                      .toString(QStringLiteral("none")));
    m_host.status(tr("%1 is in MitCad Cloud.").arg(name), false);
    m_host.openWorkingCopy(answer.value(QStringLiteral("root")).toString(), QString());
    updateBand();
  });
}

void CloudController::projectMoved(const QString& name, const QString& where, bool publicCopy, int made,
                                   const QJsonObject& answer, const QString& tagsError) {
  const QString root = answer.value(QStringLiteral("root")).toString();
  // All saved history, interrupted: which designs' versions wait for the
  // next upload (mitcad#6491), said here and in the band that stays.
  const QString versions = mitcad::moving::savedVersionsText(answer);
  if (!versions.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Cloud: the move of %1 was interrupted: %2")
                             .arg(logname::project(name), versions);
  }
  if (root.isEmpty()) {
    // A project per folder (mitcad#2336): a folder named after the project,
    // a project for each part in it; nothing opens.
    qInfo().noquote() << QStringLiteral("Cloud: moved %1 as %2 projects").arg(logname::project(name)).arg(made);
    QString moved = mitcad::moving::movedFolderText(name, where, publicCopy, made);
    if (!versions.isEmpty()) {
      moved += QLatin1Char(' ') + versions;
    }
    if (tagsError.isEmpty()) {
      m_host.status(moved, !versions.isEmpty());
    } else {
      m_host.status(moved + QLatin1Char(' ') + tr("Their tags were not kept: %1").arg(tagsError), true);
    }
    return;
  }
  const QJsonObject project = answer.value(QStringLiteral("project")).toObject();
  qInfo().noquote() << QStringLiteral("Cloud: moved %1, %2 saved versions, licence %3")
                           .arg(logname::project(name))
                           .arg(answer.value(QStringLiteral("history_versions")).toInt())
                           .arg(project.value(QStringLiteral("licence")).toString(QStringLiteral("none")));
  if (tagsError.isEmpty() && !versions.isEmpty()) {
    m_host.status(versions, true);
  } else if (tagsError.isEmpty()) {
    m_host.status(tr("%1 is in MitCad Cloud; MitCad works in its MitCad Cloud copy from now on.").arg(name), false);
  } else {
    m_host.status(tr("%1 is in MitCad Cloud without its tags: %2").arg(name, tagsError), true);
  }
  // The band of the window that opens it says where it went (mitcad#2467),
  // with View on the Web.
  MovedNotice notice;
  notice.text = mitcad::moving::movedText(name, where, publicCopy);
  if (!versions.isEmpty()) {
    notice.text += QLatin1Char(' ') + versions;
  }
  notice.page = mitcad::moving::projectPage(project.value(QStringLiteral("id")).toString());
  movedNotices().insert(QDir::cleanPath(root), notice);
  m_host.openWorkingCopy(root, QString());
  updateBand();
}

void CloudController::designPublished(const QString& design, const QString& name, const QString& where,
                                      bool publicCopy, const QJsonObject& project, const QString& tagsError,
                                      const QJsonObject& publication, const QString& publishError, bool saved) {
  const QString file = mitcad::moving::designName(design);
  qInfo().noquote() << QStringLiteral("Cloud: published %1 as %2, licence %3")
                           .arg(logname::file(file), logname::project(name),
                                project.value(QStringLiteral("licence")).toString(QStringLiteral("none")));
  const QString shortId = publication.value(QStringLiteral("short_id")).toString();
  if (!publishError.isEmpty()) {
    // The project was made, its publication refused: a draft, which the
    // project card's Publish… publishes (mitcad#2487).
    m_host.status(mitcad::moving::notPublishedText(name, publishError), true);
  } else if (saved) {
    // The untitled design is the project's design now (owner 26.11.2026).
    if (!tagsError.isEmpty()) {
      m_host.status(tr("%1 is saved in MitCad Cloud as %2, without its tags: %3").arg(file, name, tagsError), true);
    } else if (!publication.isEmpty()) {
      m_host.status(tr("%1 is saved in MitCad Cloud as %2 and published in the Community gallery.").arg(file, name),
                    false);
    } else {
      m_host.status(tr("%1 is saved in MitCad Cloud as %2.").arg(file, name), false);
    }
  } else if (!tagsError.isEmpty()) {
    m_host.status(tr("A copy of %1 is in MitCad Cloud as %2, without its tags: %3").arg(file, name, tagsError), true);
  } else if (!publication.isEmpty()) {
    m_host.status(tr("A copy of %1 is published in the Community gallery as %2; the design here stays as it is.")
                      .arg(file, name),
                  false);
  } else {
    m_host.status(tr("A copy of %1 is in MitCad Cloud as %2; the design here stays as it is.").arg(file, name), false);
  }
  // The window's own design stays open; its band says where the copy is:
  // in the gallery, with the publication's page, or a draft.
  if (!publication.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Cloud: %1 in the gallery as %2").arg(logname::project(name), shortId);
    m_publishedText = saved ? mitcad::moving::savedGalleryText(name, where) : mitcad::moving::galleryText(name, where);
    m_publishedPage = mitcad::moving::publicationPage(shortId);
  } else {
    m_publishedText = saved ? mitcad::moving::savedText(name, where, publicCopy)
                            : mitcad::moving::publishedText(name, where, publicCopy);
  }
  if (m_publishedPage.isEmpty() || publication.isEmpty()) {
    m_publishedPage = mitcad::moving::projectPage(project.value(QStringLiteral("id")).toString());
  }
  updateBand();
}

void CloudController::showRights() {
  if (m_root.isEmpty()) {
    m_host.status(tr("Rights… is for a MitCad Cloud project: open one first."), false);
    return;
  }
  showCloudRights(&m_window, m_root, m_design);
}

void CloudController::retryNow() {
  if (m_root.isEmpty()) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Cloud: retry now");
  m_quotaDismissed.clear();
  upload();
}

void CloudController::pullNow() {
  if (m_root.isEmpty()) {
    return;
  }
  run(withRoot({{QStringLiteral("cmd"), QStringLiteral("pull")}}), [this](const QJsonObject& answer) {
    if (!cloudErrorClass(answer).isEmpty()) {
      m_host.status(cloudErrorText(answer), true);
      return;
    }
    setStatus(answer.value(QStringLiteral("status")).toObject());
    const QJsonObject pulled = answer.value(QStringLiteral("pulled")).toObject();
    for (const QJsonValue& value : pulled.value(QStringLiteral("updated")).toArray()) {
      const QString path = QDir(m_root).filePath(value.toString());
      if (QDir::cleanPath(path) == QDir::cleanPath(m_design) && !m_host.modified()) {
        qInfo().noquote() << QStringLiteral("Cloud: took the newer version of %1").arg(value.toString());
        m_host.reload(path);
      }
    }
    // Saved here while the update ran: the save's own upload asks (mitcad#6889).
    for (const QJsonValue& value : pulled.value(QStringLiteral("kept")).toArray()) {
      qInfo().noquote() << QStringLiteral("Cloud: %1 was saved here meanwhile and stays").arg(value.toString());
    }
    for (const QJsonValue& value : pulled.value(QStringLiteral("removed")).toArray()) {
      if (QDir::cleanPath(QDir(m_root).filePath(value.toString())) == QDir::cleanPath(m_design)) {
        m_host.status(tr("%1 was deleted in MitCad Cloud. Your open copy is not saved there: Save As keeps it.")
                          .arg(fileName(m_design)),
                      true);
      }
    }
  });
}

void CloudController::openProjectPage() {
  const QString page = mitcad::moving::projectPage(m_projectId);
  if (m_root.isEmpty() || page.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Cloud: the project's page is not known");
    m_host.status(tr("This project's page in MitCad Cloud is not known yet: try again once it is synced."), true);
    return;
  }
  qInfo().noquote() << QStringLiteral("Cloud: open the project's page");
  openInCloud(page, [this](bool opened, const QString& error) {
    if (!opened && !error.isEmpty()) {
      m_host.status(error, true);
    }
  });
}

// ---------------------------------------------------------------------------
// The project and its uploads

void CloudController::projectChanged(const ProjectState& project) {
  m_project = project;
  const bool workingCopy = project.kind == ProjectState::Kind::MitCadCloud;
  // Off (mitcad#2322): a working copy is a local folder, with a note.
  const QString root = workingCopy && m_enabled ? QDir::cleanPath(project.root) : QString();
  if (!m_enabled) {
    updateIndicator();
    if (workingCopy && QDir::cleanPath(project.root) != m_notedRoot) {
      m_notedRoot = QDir::cleanPath(project.root);
      qInfo().noquote() << QStringLiteral("Cloud: %1 opened as a local folder: MitCad Cloud is off")
                               .arg(logname::project(project.cloudProject));
      m_host.status(tr("MitCad Cloud is off: this project's saves stay on this computer until you turn it on."),
                    false);
    }
  }
  if (root == m_root) {
    return;
  }
  // The design of the working copy left goes, its edit lock and its
  // read-only state with it (mitcad#6925).
  letDesignGo();
  m_root = root;
  m_status = {};
  m_projectId.clear();
  setReadOnly(QString());
  if (m_root.isEmpty()) {
    m_eventsTimer->stop();
    m_retryTimer->stop();
    cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("unwatch")}, {QStringLiteral("service"), m_service}});
    updateBand();
    return;
  }
  qInfo().noquote() << QStringLiteral("Cloud: project %1 in %2")
                           .arg(logname::project(project.cloudProject), logname::project(project.cloudSpace));
  refreshStatus();
  m_eventsTimer->start();
  m_retryTimer->start();
  followLeftTasks();
  if (signedIn()) {
    upload();
  }
}

void CloudController::followLeftTasks() {
  const QString copy = copyQueue(m_root);
  if (copy.isEmpty()) {
    return;
  }
  const QList<QPointer<RemoteTask>> left = leftTasks();
  for (const QPointer<RemoteTask>& task : left) {
    if (task == nullptr || !task->isRunning() || task->project() != copy) {
      continue;
    }
    qInfo().noquote() << QStringLiteral("Cloud: the %1 of a closed window still runs here").arg(task->name());
    connect(task.data(), &RemoteTask::finished, this, [this, task = task.data(), root = m_root] {
      if (root == m_root) {
        leftTaskEnded(task->answer());
      }
    });
  }
}

void CloudController::leftTaskEnded(const QJsonObject& answer) {
  refreshStatus();
  if (m_design.isEmpty() || !cloudErrorClass(answer).isEmpty()) {
    return;
  }
  // The design's file is another version now: an update, or a choice that
  // took the service's (it kept a copy of the user's own).
  const QString design = QDir(m_root).relativeFilePath(m_design);
  const QJsonObject resolved = answer.value(QStringLiteral("resolved")).toObject();
  const bool replaced =
      answer.value(QStringLiteral("pulled")).toObject().value(QStringLiteral("updated")).toArray().contains(design) ||
      (resolved.value(QStringLiteral("path")).toString() == design && fileReplaced(resolved));
  if (!replaced) {
    return;
  }
  if (m_host.modified()) {
    m_host.status(tr("%1 has a newer version from MitCad Cloud on this computer now. Your open design has changes that "
                     "are not in it: Save As keeps them.")
                      .arg(fileName(m_design)),
                  true);
    return;
  }
  qInfo().noquote() << QStringLiteral("Cloud: took the newer version of %1").arg(logname::file(design));
  m_host.reload(m_design);
}

void CloudController::refreshStatus() {
  if (m_root.isEmpty()) {
    return;
  }
  const QJsonObject answer = cloudCommandNow(withRoot({{QStringLiteral("cmd"), QStringLiteral("status")}}));
  if (!cloudErrorClass(answer).isEmpty()) {
    return;
  }
  setStatus(answer);
}

void CloudController::setStatus(const QJsonObject& status) {
  if (status.isEmpty() || !m_enabled) {
    return;
  }
  m_status = status;
  const QJsonObject project = status.value(QStringLiteral("project")).toObject();
  QString id = project.value(QStringLiteral("id")).toString();
  if (id.isEmpty()) {
    // A file shared alone: its own id is followed.
    const QJsonObject file = cloudCommandNow(withRoot({{QStringLiteral("cmd"), QStringLiteral("file")},
                                                       {QStringLiteral("path"), m_design}}));
    id = file.value(QStringLiteral("file_id")).toString();
  }
  if (!id.isEmpty() && id != m_projectId && signedIn()) {
    m_projectId = id;
    cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("watch")},
                     {QStringLiteral("service"), m_service},
                     {QStringLiteral("resource_ids"), QJsonArray{id}}});
  }
  updateIndicator();
  updateBand();
}

QString CloudController::previewRoot(const QString& path) const {
  return cloudpreview::rootFor(m_project, m_enabled, path);
}

bool CloudController::holds(const QString& path) const {
  return !m_root.isEmpty() && QDir::cleanPath(path).startsWith(m_root + QLatin1Char('/'));
}

QString CloudController::designSaved(const QString& path, const QImage& picture, const QString& over) {
  if (!holds(path)) {
    return QString();
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("save")}, {QStringLiteral("paths"), QJsonArray{path}}};
  if (!over.isEmpty()) {
    command.insert(QStringLiteral("from"), over);
  }
  const QJsonObject answer = cloudCommandNow(withRoot(command));
  if (!cloudErrorClass(answer).isEmpty()) {
    const QString failure = tr("Saved on this computer; MitCad Cloud cannot take it: %1").arg(cloudErrorText(answer));
    m_host.status(failure, true);
    return failure;
  }
  qInfo().noquote() << QStringLiteral("Cloud: saved %1, %2 waiting")
                           .arg(logname::file(QFileInfo(path).fileName()))
                           .arg(answer.value(QStringLiteral("status")).toObject().value(QStringLiteral("waiting_files")).toInt());
  setStatus(answer.value(QStringLiteral("status")).toObject());
  m_quotaDismissed.clear();
  // A chat conversation the design file held, kept outside the project
  // (mitcad#3620).
  const QString kept = keptConversationsText(answer.value(QStringLiteral("kept")).toArray());
  if (!kept.isEmpty()) {
    m_host.status(kept, false);
  }
  // The project's picture (mitcad#2357): the upload follows it.
  if (!picture.isNull()) {
    savePreview(m_root, picture);
    return QString();
  }
  upload();
  return QString();
}

QString CloudController::designsAdded(const QString& root, const QStringList& paths, const QString& over) {
  if (paths.isEmpty()) {
    return QString();
  }
  const bool own = !m_root.isEmpty() && QDir::cleanPath(root) == m_root;
  if (own && paths.size() == 1) {
    return designSaved(paths.constFirst(), QImage(), over);
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("save")},
                      {QStringLiteral("root"), root},
                      {QStringLiteral("paths"), QJsonArray::fromStringList(paths)}};
  if (!over.isEmpty()) {
    command.insert(QStringLiteral("from"), over);
  }
  const QJsonObject saved = cloudCommandNow(command);
  if (!cloudErrorClass(saved).isEmpty()) {
    const QString failure = tr("Saved on this computer; MitCad Cloud cannot take it: %1").arg(cloudErrorText(saved));
    m_host.status(failure, true);
    return failure;
  }
  QStringList names;
  for (const QString& path : paths) {
    names << QFileInfo(path).fileName();
  }
  qInfo().noquote() << QStringLiteral("Cloud: added %1 to %2")
                           .arg(logname::file(names).join(QStringLiteral(", ")), root);
  if (own) {
    setStatus(saved.value(QStringLiteral("status")).toObject());
    m_quotaDismissed.clear();
    upload();
    return QString();
  }
  if (!m_enabled || !signedIn()) {
    return QString(); // it waits in the working copy until the project is opened signed in
  }
  run({{QStringLiteral("cmd"), QStringLiteral("upload")},
       {QStringLiteral("root"), root},
       {QStringLiteral("client"), QStringLiteral("MitCad %1").arg(QCoreApplication::applicationVersion())}},
      [this, root](const QJsonObject& answer) {
        const QString failure = cloudErrorClass(answer);
        qInfo().noquote() << QStringLiteral("Cloud: upload of %1: %2")
                                 .arg(root, failure.isEmpty() ? QStringLiteral("done") : failure);
        if (!failure.isEmpty() && failure != QLatin1String("sign_in_ended")) {
          m_host.status(cloudErrorText(answer), true);
        }
        if (failure.isEmpty()) {
          releaseUploadLocks(root, answer.value(QStringLiteral("uploaded")).toObject());
          // The project's own window asks (askChoices); this one says so.
          QStringList choices;
          for (const QJsonValue& value :
               answer.value(QStringLiteral("status")).toObject().value(QStringLiteral("waiting")).toArray()) {
            const QJsonObject waiting = value.toObject();
            if (needsChoice(waiting)) {
              choices << QFileInfo(waiting.value(QStringLiteral("path")).toString()).fileName();
            }
          }
          if (!choices.isEmpty()) {
            m_host.status(tr("The save of %1 needs your choice: open its MitCad Cloud project and use Retry Uploads "
                             "Now.")
                              .arg(choices.join(QStringLiteral(", "))),
                          true);
          }
        }
      });
  return QString();
}

// Releases the edit lock of `design` in the working copy at `root` by a task
// of the application's own, after the work under way on the copy (an upload
// needs the lock, mitcad#6484). A window that opens the design meanwhile
// asks for the lock after it (lockReleases). `logged` is said at its end.
static void startLockRelease(const QString& root, const QString& design, const QString& logged) {
  RemoteTask* release = cloudTask({{QStringLiteral("cmd"), QStringLiteral("lock_release")},
                                   {QStringLiteral("root"), root},
                                   {QStringLiteral("path"), design},
                                   {QStringLiteral("leave_session"), true}},
                                  nullptr);
  release->setProject(copyQueue(root));
  release->endOnItsOwn(nullptr);
  lockReleases().insert(design, release);
  QObject::connect(release, &RemoteTask::finished, release, [release, design, logged] {
    if (lockReleases().value(design) == release) {
      lockReleases().remove(design);
    }
    const QString failure = cloudErrorClass(release->answer());
    qInfo().noquote() << logged + (failure.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(failure));
  });
  release->start();
}

void CloudController::releaseUploadLocks(const QString& root, const QJsonObject& uploaded) {
  for (const QJsonValue& value : uploaded.value(QStringLiteral("locks")).toArray()) {
    const QString path = QDir::cleanPath(QDir(root).filePath(value.toString()));
    if (m_host.designOpen && m_host.designOpen(path)) {
      continue; // its window holds it from now on
    }
    if (CloudController* holder = holderOf(path)) {
      // Edit in Place started while the service was out of reach: the lock
      // is the mode's now, released when it ends.
      holder->heldTaken(holder->m_held[path], path, {});
      continue;
    }
    startLockRelease(root, path,
                     QStringLiteral("Cloud: released the edit lock of %1 after its upload")
                         .arg(logname::file(QFileInfo(path).fileName())));
  }
}

void CloudController::savePreview(const QString& root, const QImage& picture) {
  // The PNG made, compared and written off the UI thread.
  RemoteTask* task = RemoteTask::custom(
      QStringLiteral("cloud_preview"),
      [root, picture](const SyncControl&) {
        const cloudpreview::Written written = cloudpreview::write(root, picture);
        return QJsonObject{{QStringLiteral("changed"), written.changed},
                           {QStringLiteral("width"), written.size.width()},
                           {QStringLiteral("height"), written.size.height()},
                           {QStringLiteral("bytes"), static_cast<double>(written.bytes)},
                           {QStringLiteral("problem"), written.error}};
      },
      this);
  connect(task, &RemoteTask::finished, this, [this, task, root] {
    const QJsonObject answer = task->answer();
    task->deleteLater();
    if (root != m_root) {
      return; // another project now (or the cloud turned off)
    }
    const QString name = cloudpreview::relativePath();
    const QString problem = answer.value(QStringLiteral("problem")).toString();
    if (!problem.isEmpty()) {
      qWarning().noquote() << QStringLiteral("Cloud: preview not written: %1").arg(logname::text(problem));
    } else if (!answer.value(QStringLiteral("changed")).toBool()) {
      qInfo().noquote() << QStringLiteral("Cloud: preview unchanged: %1").arg(logname::file(name));
    } else {
      const QJsonObject saved = cloudCommandNow(withRoot({{QStringLiteral("cmd"), QStringLiteral("save")},
                                                          {QStringLiteral("paths"),
                                                           QJsonArray{cloudpreview::filePath(root)}}}));
      if (!cloudErrorClass(saved).isEmpty()) {
        qWarning().noquote() << QStringLiteral("Cloud: preview not queued: %1")
                                    .arg(logname::text(cloudErrorText(saved)));
      } else {
        const QJsonObject status = saved.value(QStringLiteral("status")).toObject();
        qInfo().noquote() << QStringLiteral("Cloud: preview written: %1 (%2 x %3, %4 kB), %5 waiting")
                                 .arg(logname::file(name))
                                 .arg(answer.value(QStringLiteral("width")).toInt())
                                 .arg(answer.value(QStringLiteral("height")).toInt())
                                 .arg(static_cast<qint64>(answer.value(QStringLiteral("bytes")).toDouble() + 999) / 1000)
                                 .arg(status.value(QStringLiteral("waiting_files")).toInt());
        setStatus(status);
      }
    }
    upload();
  });
  task->start();
}

void CloudController::upload() {
  if (m_root.isEmpty()) {
    return;
  }
  if (!signedIn()) {
    updateIndicator();
    return;
  }
  if (m_uploading) {
    m_uploadAgain = true;
    return;
  }
  if (m_status.value(QStringLiteral("waiting_files")).toInt() == 0) {
    return;
  }
  m_uploading = true;
  m_uploadPercent = -1;
  updateIndicator();
  run(withRoot({{QStringLiteral("cmd"), QStringLiteral("upload")},
                {QStringLiteral("client"), QStringLiteral("MitCad %1").arg(QCoreApplication::applicationVersion())}}),
      [this, root = m_root](const QJsonObject& answer) {
        releaseSent(root, answer);
        afterUpload(answer);
      });
}

void CloudController::releaseSent(const QString& root, const QJsonObject& answer) {
  if (!m_enabled) {
    return; // signed out: nothing can be released
  }
  const QJsonArray sent =
      answer.value(QStringLiteral("uploaded")).toObject().value(QStringLiteral("sent")).toArray();
  for (const QJsonValue& path : sent) {
    const QString design = QDir::cleanPath(QDir(root).filePath(path.toString()));
    // One edited in place meanwhile keeps its lock (mitcad#6900).
    if (!closedDesigns().contains(design) || shownInWindow(design) || holderOf(design) != nullptr) {
      continue;
    }
    // A release that waited for this upload follows it anyway.
    const QPointer<RemoteTask> release = lockReleases().value(design);
    if (release == nullptr || !release->isRunning()) {
      releaseEditLock(root, design);
    }
  }
}

void CloudController::afterUpload(const QJsonObject& answer) {
  m_uploading = false;
  if (!m_enabled) {
    return; // stopped as the cloud was turned off
  }
  const QJsonObject status = answer.value(QStringLiteral("status")).toObject();
  setStatus(status);
  const QJsonObject uploaded = answer.value(QStringLiteral("uploaded")).toObject();
  const QJsonArray sent = uploaded.value(QStringLiteral("sent")).toArray();
  const QString stopped = uploaded.value(QStringLiteral("stopped")).toObject().value(QStringLiteral("class")).toString();
  qInfo().noquote() << QStringLiteral("Cloud: upload: %1 sent, %2 held, %3")
                           .arg(sent.size())
                           .arg(uploaded.value(QStringLiteral("held")).toArray().size())
                           .arg(stopped.isEmpty() ? (cloudErrorClass(answer).isEmpty() ? QStringLiteral("done")
                                                                                       : cloudErrorClass(answer))
                                                  : stopped);
  releaseUploadLocks(m_root, uploaded);
  // Saves that had changed nothing but what is hidden or shown met a newer
  // version, which was taken without asking (mitcad#7679).
  QString taken;
  for (const QJsonValue& value : uploaded.value(QStringLiteral("taken")).toArray()) {
    const QString path = QDir(m_root).filePath(value.toString());
    qInfo().noquote() << QStringLiteral("Cloud: took the newer version of %1, only the display differed here")
                             .arg(logname::file(value.toString()));
    if (QDir::cleanPath(path) == QDir::cleanPath(m_design) && !m_host.modified()) {
      m_host.reload(path);
    }
    taken = tr("Someone else saved a newer version of %1 first. It was taken: you had changed only what is hidden or "
               "shown.")
                .arg(fileName(path));
  }
  // A chat conversation a design file held, kept outside the project before
  // the file was uploaded without it (mitcad#3620).
  const QString kept = keptConversationsText(uploaded.value(QStringLiteral("kept")).toArray());
  // An interrupted move with all saved history went on (mitcad#6491).
  const int versions = uploaded.value(QStringLiteral("history_versions")).toInt();
  const QString leftOut = mitcad::moving::versionsLeftOutText(answer);
  if (versions > 0 || !leftOut.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Cloud: the move's saved versions are done: %1 stored%2")
                             .arg(versions)
                             .arg(leftOut.isEmpty() ? QString() : QStringLiteral("; ") + leftOut);
  }
  if (!cloudErrorClass(answer).isEmpty() && cloudErrorClass(answer) != QLatin1String("sign_in_ended")) {
    m_host.status(cloudErrorText(answer), true);
  } else if (!taken.isEmpty()) {
    m_host.status(kept.isEmpty() ? taken : taken + QLatin1Char(' ') + kept, false);
  } else if (!leftOut.isEmpty()) {
    m_host.status(kept.isEmpty() ? leftOut : leftOut + QLatin1Char(' ') + kept, true);
  } else if ((!sent.isEmpty() || versions > 0) && stopped.isEmpty()) {
    m_host.status(kept.isEmpty() ? tr("Saved to MitCad Cloud.") : tr("Saved to MitCad Cloud.") + QLatin1Char(' ') + kept,
                  false);
  } else if (!kept.isEmpty()) {
    m_host.status(kept, false);
  }
  if (m_uploadAgain) {
    m_uploadAgain = false;
    // The save made meanwhile, maybe after the answer was put together.
    refreshStatus();
    upload();
    return;
  }
  askChoices();
}

void CloudController::askChoices() {
  if (m_choosing || m_root.isEmpty()) {
    return;
  }
  for (const QJsonValue& value : m_status.value(QStringLiteral("waiting")).toArray()) {
    const QJsonObject waiting = value.toObject();
    if (!needsChoice(waiting)) {
      continue;
    }
    m_choosing = true;
    const std::optional<QString> choice = askCloudChoice(&m_window, waiting);
    m_choosing = false;
    if (!choice) {
      return; // asked again at the next upload
    }
    const QString path = waiting.value(QStringLiteral("path")).toString();
    run(withRoot({{QStringLiteral("cmd"), QStringLiteral("resolve")},
                  {QStringLiteral("path"), path},
                  {QStringLiteral("choice"), *choice},
                  // The saves the user was asked about: a later one stays (mitcad#6838).
                  {QStringLiteral("saves"), waiting.value(QStringLiteral("saves"))}}),
        [this, path](const QJsonObject& answer) {
          if (!cloudErrorClass(answer).isEmpty()) {
            m_host.status(cloudErrorText(answer), true);
            return;
          }
          setStatus(answer.value(QStringLiteral("status")).toObject());
          const QJsonObject resolved = answer.value(QStringLiteral("resolved")).toObject();
          const QString full = QDir(m_root).filePath(path);
          if (fileReplaced(resolved) && QDir::cleanPath(full) == QDir::cleanPath(m_design)) {
            m_host.reload(full);
          }
          if (resolved.value(QStringLiteral("saved_again")).toBool()) {
            qInfo().noquote() << QStringLiteral("Cloud: %1 was saved again since the choice; that save waits").arg(path);
          }
          const QString kept = resolvedText(resolved, m_root);
          if (!kept.isEmpty()) {
            m_host.status(kept, false);
          }
          upload();
        });
    return; // one question at a time
  }
}

void CloudController::updateIndicator() {
  ProjectIndicator::Cloud cloud;
  if (!m_enabled && m_project.kind == ProjectState::Kind::MitCadCloud) {
    // A working copy while the cloud is off (mitcad#2322).
    cloud.off = true;
    cloud.shown = tr("Off");
    cloud.logged = QStringLiteral("off");
    cloud.tip = tr("MitCad Cloud is off: this project's saves stay on this computer until you turn it on.");
    m_indicator.setCloud(cloud);
    return;
  }
  if (m_root.isEmpty()) {
    m_indicator.setCloud(cloud);
    return;
  }
  const int files = m_status.value(QStringLiteral("waiting_files")).toInt();
  const int saves = m_status.value(QStringLiteral("waiting_saves")).toInt();
  const QString failure = m_status.value(QStringLiteral("last_failure")).toString();
  const qint64 last = static_cast<qint64>(m_status.value(QStringLiteral("last_upload")).toDouble());
  const int choices = m_status.value(QStringLiteral("needs_choice")).toInt();
  QStringList waiting;
  for (const QJsonValue& value : m_status.value(QStringLiteral("waiting")).toArray()) {
    const QJsonObject entry = value.toObject();
    waiting << tr("%1 (%2 KB)")
                   .arg(entry.value(QStringLiteral("path")).toString())
                   .arg(qMax<qint64>(1, static_cast<qint64>(entry.value(QStringLiteral("size")).toDouble()) / 1024));
  }
  if (!signedIn()) {
    cloud.shown = files > 0 ? tr("Signed out: %n saves wait", nullptr, saves) : tr("Signed out");
    cloud.logged = files > 0 ? QStringLiteral("signed out, %1 saves wait").arg(saves) : QStringLiteral("signed out");
  } else if (m_uploading) {
    cloud.shown = m_uploadPercent >= 0 ? tr("Uploading %n versions… %1%", nullptr, files).arg(m_uploadPercent)
                                       : tr("Uploading %n versions…", nullptr, files);
    cloud.logged = QStringLiteral("uploading %1").arg(files);
  } else if (choices > 0) {
    cloud.shown = tr("A save needs your choice");
    cloud.logged = QStringLiteral("needs a choice");
  } else if (files > 0 && failure == QLatin1String("quota_exceeded")) {
    cloud.shown = tr("Offline copy: %n saves wait (storage full)", nullptr, saves);
    cloud.logged = QStringLiteral("%1 saves wait, storage full").arg(saves);
    cloud.failing = true;
  } else if (files > 0) {
    cloud.shown = tr("Offline: %n saves wait", nullptr, saves);
    cloud.logged = QStringLiteral("offline, %1 saves wait").arg(saves);
    cloud.failing = true;
  } else if (last > 0) {
    cloud.shown = tr("Saved to MitCad Cloud %1").arg(shortTime(last));
    cloud.logged = QStringLiteral("saved");
  } else {
    // Nothing waits and nothing was sent from here yet (mitcad#2628).
    cloud.shown = tr("Up to date");
    cloud.logged = QStringLiteral("up to date");
  }
  if (!waiting.isEmpty()) {
    cloud.tip = tr("Saves stay on this computer until they are uploaded:") + QLatin1Char('\n') +
                waiting.join(QLatin1Char('\n'));
  }
  m_indicator.setCloud(cloud);
}

// ---------------------------------------------------------------------------
// The open design: its lock and the band

void CloudController::designShown(const QString& path) {
  const QString clean = QDir::cleanPath(path);
  if (m_root.isEmpty() || !clean.startsWith(m_root + QLatin1Char('/'))) {
    return;
  }
  if (clean == m_design) {
    return;
  }
  // The previous design's lock is released.
  letDesignGo();
  m_design = clean;
  closedDesigns().remove(clean);
  const QJsonObject file = cloudCommandNow(withRoot({{QStringLiteral("cmd"), QStringLiteral("file")},
                                                     {QStringLiteral("path"), m_design}}));
  m_designFile = file.value(QStringLiteral("file_id")).toString();
  m_role = file.value(QStringLiteral("role")).toString();
  for (const QJsonValue& value : file.value(QStringLiteral("linked_no_access")).toArray()) {
    m_linkedNoAccess << value.toString();
  }
  qInfo().noquote() << QStringLiteral("Cloud: design %1, role %2%3")
                           .arg(logname::file(QFileInfo(m_design).fileName()),
                                m_role.isEmpty() ? QStringLiteral("none") : m_role,
                                m_linkedNoAccess.isEmpty() ? QString()
                                                           : QStringLiteral(", %1 linked without access")
                                                                 .arg(m_linkedNoAccess.size()));
  checkLock();
}

void CloudController::designClosed() {
  if (m_design.isEmpty()) {
    return;
  }
  letDesignGo();
  updateBand();
}

void CloudController::letDesignGo() {
  m_renewTimer->stop();
  if (!m_design.isEmpty()) {
    closedDesigns().insert(m_design);
    if (m_lockMine) {
      releaseEditLock(m_root, m_design);
    }
  }
  m_design.clear();
  m_designFile.clear();
  m_role.clear();
  m_lock = {};
  m_lockMine = false;
  m_asked = false;
  m_finishedBy.clear();
  m_linkedNoAccess.clear();
}

bool CloudController::shownInWindow(const QString& design) {
  return std::any_of(controllers().cbegin(), controllers().cend(),
                     [&design](const CloudController* window) { return window->m_design == design; });
}

void CloudController::checkLock() {
  if (m_design.isEmpty() || m_designFile.isEmpty() || !signedIn()) {
    updateBand();
    return;
  }
  // Closed and opened again at once: its lock is asked for only after the
  // release of its close has ended, which would free the new one.
  if (const QPointer<RemoteTask> release = lockReleases().value(m_design); release != nullptr && release->isRunning()) {
    connect(release.data(), &RemoteTask::finished, this, [this, design = m_design] {
      if (m_design == design) {
        checkLock();
      }
    });
    updateBand();
    return;
  }
  const bool editor = m_role == QLatin1String("editor") || m_role == QLatin1String("manager");
  // An Editor takes the lock when it is free; others only look at it.
  run(withRoot({{QStringLiteral("cmd"), QStringLiteral("lock")}, {QStringLiteral("path"), m_design}}),
      [this, editor, root = m_root, design = m_design](const QJsonObject& answer) {
        if (m_design != design) {
          return; // closed meanwhile: its lock is not taken
        }
        if (!cloudErrorClass(answer).isEmpty()) {
          updateBand();
          return;
        }
        const QJsonObject state = answer.value(QStringLiteral("lock_state")).toObject();
        if (editor && state.value(QStringLiteral("lock")).isNull()) {
          run(withRoot({{QStringLiteral("cmd"), QStringLiteral("lock_acquire")},
                        {QStringLiteral("path"), m_design},
                        {QStringLiteral("client"),
                         QStringLiteral("MitCad %1").arg(QCoreApplication::applicationVersion())}}),
              [this, root, design](const QJsonObject& taken) {
                if (cloudErrorClass(taken).isEmpty()) {
                  showLockOf(root, design, taken);
                } else if (m_design == design) {
                  checkLock();
                }
              });
          return;
        }
        showLock(answer);
      });
}

void CloudController::showLockOf(const QString& root, const QString& design, const QJsonObject& answer) {
  if (m_design == design) {
    showLock(answer);
    return;
  }
  // Closed before the answer came: a lock taken or renewed after the
  // design went is released (mitcad#6925), unless it is edited in place now.
  if (answer.value(QStringLiteral("mine")).toBool() && !shownInWindow(design) && holderOf(design) == nullptr) {
    releaseEditLock(root, design);
  }
}

void CloudController::showLock(const QJsonObject& answer) {
  m_lock = answer.value(QStringLiteral("lock_state")).toObject();
  const bool mine = answer.value(QStringLiteral("mine")).toBool();
  if (mine != m_lockMine) {
    m_lockMine = mine;
    qInfo().noquote() << QStringLiteral("Cloud: %1 the edit lock of %2")
                             .arg(mine ? QStringLiteral("holds") : QStringLiteral("does not hold"),
                                  logname::file(QFileInfo(m_design).fileName()));
  }
  if (m_lockMine) {
    m_renewTimer->start();
  } else {
    m_renewTimer->stop();
  }
  updateBand();
}

void CloudController::setReadOnly(const QString& reason) {
  if (reason == m_readOnlyReason) {
    return;
  }
  m_readOnlyReason = reason;
  qInfo().noquote() << QStringLiteral("Cloud: %1").arg(reason.isEmpty() ? QStringLiteral("editable")
                                                                         : QStringLiteral("read-only: %1").arg(logname::text(reason)));
  if (m_host.readOnlyChanged) {
    m_host.readOnlyChanged();
  }
}

void CloudController::updateBand() {
  if (m_band == nullptr) {
    return;
  }
  m_movedShown = false;
  m_heldAsked.clear();
  const auto show = [this](const QString& icon, const QString& text, const QStringList& buttons) {
    m_band->present(icon, text, buttons, [this](const QString& button) { bandClicked(button); });
    m_bar->show();
  };
  const QString file = fileName(m_design);
  QString readOnly;
  const QJsonObject lock = m_lock.value(QStringLiteral("lock")).toObject();
  const QString holder = lock.value(QStringLiteral("holder_name")).toString();
  const bool reader = !m_design.isEmpty() && !m_role.isEmpty() && m_role != QLatin1String("editor") &&
                      m_role != QLatin1String("manager");
  if (!m_design.isEmpty() && reader) {
    readOnly = tr("You can read this design but not change it (%1).").arg(cloudRoleText(m_role));
  } else if (!m_design.isEmpty() && !lock.isEmpty() && !m_lockMine) {
    readOnly = tr("%1 is editing this design.").arg(holder);
  }
  setReadOnly(readOnly);
  // The bands that come before the read-only ones below say first why the
  // window's tools are off (mitcad#8060).
  const auto withReason = [&readOnly](const QString& text) {
    return readOnly.isEmpty() ? text : readOnly + QLatin1Char(' ') + text;
  };
  // A design just published from this window (mitcad#2470): where its copy
  // is, until Dismiss; shown whatever project the window is in.
  m_publishedShown = false;
  const auto published = [&] {
    if (m_publishedText.isEmpty()) {
      return false;
    }
    show(QStringLiteral("cloud-synced"), m_publishedText,
         m_publishedPage.isEmpty() ? QStringList{tr("Dismiss")} : QStringList{tr("View on the Web"), tr("Dismiss")});
    m_publishedShown = true;
    return true;
  };
  if (m_root.isEmpty() && !m_signInEnded) {
    if (published()) {
      return;
    }
    m_band->clear();
    m_bar->hide();
    return;
  }
  if (m_signInEnded && !m_root.isEmpty()) {
    show(QStringLiteral("warning"),
         tr("Your MitCad Cloud sign-in has ended. Your saves are kept on this computer."), {tr("Sign in Again")});
    return;
  }
  if (m_status.value(QStringLiteral("last_failure")).toString() == QLatin1String("quota_exceeded") &&
      m_status.value(QStringLiteral("waiting_files")).toInt() > 0 &&
      !m_quotaDismissed.contains(m_root)) {
    const QJsonObject space = m_status.value(QStringLiteral("space")).toObject();
    const bool personal = space.value(QStringLiteral("kind")).toString() == QLatin1String("personal");
    const QString full =
        personal ? tr("Could not upload: your storage is full. Your save is kept on this computer and uploads when "
                      "there is space.")
                 : tr("Could not upload: %1's storage is full. Your save is kept on this computer and uploads when "
                      "there is space.")
                       .arg(space.value(QStringLiteral("name")).toString());
    show(QStringLiteral("warning"), withReason(full), {tr("Retry Now"), tr("Dismiss")});
    return;
  }
  if (!m_design.isEmpty() && m_lockMine) {
    // A request to the holder.
    if (const QJsonObject request = openRequest(m_lock); !request.isEmpty()) {
      const QString who = request.value(QStringLiteral("requester_name")).toString();
      m_letButton = tr("Let %1 Edit").arg(who.section(QLatin1Char(' '), 0, 0));
      show(QStringLiteral("lock"), tr("%1 asked to edit %2.").arg(who, file), {m_letButton, tr("Not Now")});
      return;
    }
  }
  // A request for the design edited in place here (mitcad#6900): its lock is
  // free once the mode ends.
  for (auto held = m_held.cbegin(); held != m_held.cend(); ++held) {
    const QJsonObject request = openRequest(held->state);
    if (!held->mine || held->use != LockUse::EditInPlace || request.isEmpty()) {
      continue;
    }
    show(QStringLiteral("lock"),
         withReason(tr("%1 asked to edit %2, which you are editing in place. They can edit it when you finish.")
                        .arg(request.value(QStringLiteral("requester_name")).toString(), fileName(held.key()))),
         {tr("Finish Edit in Place"), tr("Not Now")});
    m_heldAsked = held.key();
    return;
  }
  if (!m_design.isEmpty() && reader) {
    show(QStringLiteral("lock"), readOnly, {tr("Who Has Access")});
    return;
  }
  if (!m_design.isEmpty() && !lock.isEmpty() && !m_lockMine) {
    const QDateTime stale = QDateTime::fromString(lock.value(QStringLiteral("stale_at")).toString(), Qt::ISODate);
    if (m_role == QLatin1String("manager") && stale.isValid() && stale < QDateTime::currentDateTimeUtc()) {
      show(QStringLiteral("lock"),
           tr("%1 has not been active for a while and still holds the edit lock.").arg(holder),
           {tr("Take Over Editing…"), tr("Open a Copy")});
      return;
    }
    show(QStringLiteral("lock"),
         m_asked ? tr("%1 is editing this design. Waiting for %1's answer; you can look and measure.").arg(holder)
                 : tr("%1 is editing this design. You can look and measure.").arg(holder),
         m_asked ? QStringList{tr("Open a Copy")} : QStringList{tr("Ask to Edit"), tr("Open a Copy")});
    return;
  }
  if (!m_design.isEmpty() && !m_finishedBy.isEmpty() && !m_lockMine) {
    show(QStringLiteral("lock"), tr("%1 finished editing.").arg(m_finishedBy), {tr("Start Editing")});
    return;
  }
  if (!m_design.isEmpty() && !m_linkedNoAccess.isEmpty()) {
    show(QStringLiteral("lock"),
         tr("Some components come from files you cannot open. MitCad shows them as they were saved; you cannot "
            "update or open them."),
         {tr("Who Has Access")});
    return;
  }
  if (published()) {
    return;
  }
  // A project just moved here (mitcad#2467): where it went, until Dismiss.
  const auto moved = movedNotices().constFind(m_root);
  if (moved != movedNotices().constEnd()) {
    show(QStringLiteral("cloud-synced"), moved->text,
         moved->page.isEmpty() ? QStringList{tr("Dismiss")} : QStringList{tr("View on the Web"), tr("Dismiss")});
    m_movedShown = true;
    return;
  }
  m_band->clear();
  m_bar->hide();
}

void CloudController::bandClicked(const QString& button) {
  if (button == tr("Sign in Again")) {
    signIn();
    return;
  }
  if (button == tr("Retry Now")) {
    retryNow();
    return;
  }
  if (button == tr("Dismiss")) {
    if (m_publishedShown) {
      m_publishedText.clear();
      m_publishedPage.clear();
    } else if (m_movedShown) {
      movedNotices().remove(m_root);
    } else {
      m_quotaDismissed.insert(m_root);
    }
    updateBand();
    return;
  }
  if (button == tr("View on the Web")) {
    // The moved project's page (mitcad#2467), as the Start page's View on
    // the Web opens it.
    // A published design's copy (mitcad#2470) likewise.
    const QString page = m_publishedShown ? m_publishedPage : movedNotices().value(m_root).page;
    openInCloud(page, [this](bool opened, const QString& error) {
      if (!opened && !error.isEmpty()) {
        m_host.status(error, true);
      }
    });
    return;
  }
  if (button == tr("Who Has Access")) {
    showRights();
    return;
  }
  if (button == tr("Open a Copy")) {
    if (m_host.saveAsCopy) {
      m_host.saveAsCopy();
    }
    return;
  }
  if (button == tr("Ask to Edit")) {
    run(withRoot({{QStringLiteral("cmd"), QStringLiteral("lock_request")}, {QStringLiteral("path"), m_design}}),
        [this, design = m_design](const QJsonObject& answer) {
          if (m_design != design) {
            return; // closed meanwhile
          }
          if (!cloudErrorClass(answer).isEmpty()) {
            m_host.status(cloudErrorText(answer), true);
            return;
          }
          m_asked = true;
          showLock(answer);
        });
    return;
  }
  if (button == tr("Start Editing")) {
    m_finishedBy.clear();
    checkLock();
    return;
  }
  if (button == tr("Take Over Editing…")) {
    run(withRoot({{QStringLiteral("cmd"), QStringLiteral("lock_take_over")}, {QStringLiteral("path"), m_design}}),
        [this, root = m_root, design = m_design](const QJsonObject& answer) {
          if (!cloudErrorClass(answer).isEmpty()) {
            m_host.status(cloudErrorText(answer), true);
            return;
          }
          showLockOf(root, design, answer);
        });
    return;
  }
  if (!m_heldAsked.isEmpty() && button == tr("Finish Edit in Place")) {
    if (m_host.finishInPlace) {
      m_host.finishInPlace();
    }
    return;
  }
  if (!m_heldAsked.isEmpty() && button == tr("Not Now")) {
    const HeldLock held = m_held.value(m_heldAsked);
    run({{QStringLiteral("cmd"), QStringLiteral("lock_answer")},
         {QStringLiteral("root"), held.root},
         {QStringLiteral("path"), m_heldAsked},
         {QStringLiteral("request_id"), openRequest(held.state).value(QStringLiteral("id")).toString()},
         {QStringLiteral("answer"), QStringLiteral("keep")}},
        [this, file = m_heldAsked, root = held.root](const QJsonObject& answer) { heldAnswered(file, root, answer); });
    return;
  }
  if (button == tr("Not Now") || button == QString(m_letButton).remove(QLatin1Char('&'))) {
    const QJsonObject open = openRequest(m_lock);
    const QString request = open.value(QStringLiteral("id")).toString();
    const QString requester = open.value(QStringLiteral("requester_id")).toString();
    if (request.isEmpty()) {
      return;
    }
    if (button == tr("Not Now")) {
      run(withRoot({{QStringLiteral("cmd"), QStringLiteral("lock_answer")},
                    {QStringLiteral("path"), m_design},
                    {QStringLiteral("request_id"), request},
                    {QStringLiteral("answer"), QStringLiteral("keep")}}),
          [this, root = m_root, design = m_design](const QJsonObject& answer) { showLockOf(root, design, answer); });
      return;
    }
    // Let … Edit: saved first, then handed over.
    run(withRoot({{QStringLiteral("cmd"), QStringLiteral("lock_release")},
                  {QStringLiteral("path"), m_design},
                  {QStringLiteral("hand_to"), requester}}),
        [this, root = m_root, design = m_design](const QJsonObject& answer) { showLockOf(root, design, answer); });
  }
}

void CloudController::pollEvents() {
  if (m_root.isEmpty() || !signedIn()) {
    return;
  }
  const QJsonObject polled =
      cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("events")}, {QStringLiteral("service"), m_service}});
  bool pull = false;
  for (const QJsonValue& value : polled.value(QStringLiteral("events")).toArray()) {
    const QJsonObject event = value.toObject();
    if (event.value(QStringLiteral("type")).toString() == QLatin1String("version.created") &&
        event.value(QStringLiteral("account_id")).toString() != m_accountId) {
      pull = true;
    }
    handleEvent(event);
  }
  if (pull) {
    pullNow();
  }
}

void CloudController::handleEvent(const QJsonObject& event) {
  const QString type = event.value(QStringLiteral("type")).toString();
  const QString resource = event.value(QStringLiteral("resource_id")).toString();
  qInfo().noquote() << QStringLiteral("Cloud: event %1%2")
                           .arg(type, resource == m_designFile && !m_designFile.isEmpty() ? QStringLiteral(" (this design)")
                                                                                          : QString());
  // A new notice or activity entry of the account (mitcad#2347): the Start
  // page's card reads its activity again while it shows.
  if (type == QLatin1String("notification.created")) {
    emit notificationArrived();
    return;
  }
  // A folder or project renamed, moved or deleted elsewhere (mitcad#2336):
  // the Start page's groups read their listing again, once.
  if ((type == QLatin1String("resource.changed") || type == QLatin1String("resource.deleted")) &&
      m_spaces != nullptr && m_spaces->loaded() && m_spaces->item(resource) != nullptr) {
    m_spaces->load();
  }
  if (type.startsWith(QLatin1String("lock."))) {
    // A design held for Edit in Place (mitcad#6900). An event may be older
    // than the lock: one that names another holder, or none, has the lock
    // asked for again, whose answer tells.
    const QJsonObject state = event.value(QStringLiteral("lock")).toObject();
    const QString holder =
        state.value(QStringLiteral("lock")).toObject().value(QStringLiteral("holder_id")).toString();
    for (auto held = m_held.begin(); held != m_held.end(); ++held) {
      if (held->fileId != resource || resource.isEmpty()) {
        continue;
      }
      if (holder == m_accountId && !holder.isEmpty()) {
        heldTaken(*held, held.key(), state);
      } else {
        renewHeld();
      }
      break;
    }
  }
  if (resource != m_designFile || m_designFile.isEmpty()) {
    return;
  }
  if (type.startsWith(QLatin1String("lock."))) {
    const QString before = m_lock.value(QStringLiteral("lock")).toObject().value(QStringLiteral("holder_name")).toString();
    const QJsonObject state = event.value(QStringLiteral("lock")).toObject();
    m_lock = state;
    const QJsonObject lock = state.value(QStringLiteral("lock")).toObject();
    const bool mine = lock.value(QStringLiteral("holder_id")).toString() == m_accountId && !m_accountId.isEmpty();
    if (type == QLatin1String("lock.released") && !m_lockMine && !before.isEmpty() && lock.isEmpty()) {
      m_finishedBy = before;
      m_asked = false;
    }
    if (mine != m_lockMine) {
      m_lockMine = mine;
      if (mine) {
        m_finishedBy.clear();
        m_host.status(tr("You can edit %1 now.").arg(fileName(m_design)), false);
      }
    }
    updateBand();
  } else if (type == QLatin1String("resource.deleted")) {
    pullNow();
  }
}

bool CloudController::linkWithoutAccess(const QString& link) const {
  if (m_design.isEmpty() || m_linkedNoAccess.isEmpty() || link.isEmpty()) {
    return false;
  }
  const QString target = QDir::cleanPath(QDir(QFileInfo(m_design).path()).absoluteFilePath(link));
  return m_linkedNoAccess.contains(QDir(m_root).relativeFilePath(target));
}

// ---------------------------------------------------------------------------
// Another design written from this window (Edit in Place, the project's Bill
// of Materials): its edit lock held meanwhile (mitcad#6900)

namespace {

// What a lock is held for, in the log.
QString lockUseName(CloudController::LockUse use) {
  return use == CloudController::LockUse::EditInPlace ? QStringLiteral("Edit in Place")
                                                      : QStringLiteral("the Bill of Materials");
}

QJsonObject lockCommand(const char* name, const QString& root, const QString& file) {
  return {{QStringLiteral("cmd"), QLatin1String(name)},
          {QStringLiteral("root"), root},
          {QStringLiteral("path"), file},
          {QStringLiteral("client"), lockClient()}};
}

// Who holds the lock of a lock command's answer ("" nobody).
QString lockHolder(const QJsonObject& answer) {
  return answer.value(QStringLiteral("lock_state"))
      .toObject()
      .value(QStringLiteral("lock"))
      .toObject()
      .value(QStringLiteral("holder_name"))
      .toString();
}

} // namespace

QString CloudController::workingCopyOf(const QString& file) const {
  if (!m_enabled) {
    return {};
  }
  if (holds(file)) {
    return m_root;
  }
  const ProjectState place = projectOfFile(file);
  return place.kind == ProjectState::Kind::MitCadCloud ? QDir::cleanPath(place.root) : QString();
}

CloudController* CloudController::holderOf(const QString& file) {
  for (CloudController* controller : std::as_const(controllers())) {
    if (controller->m_held.contains(file)) {
      return controller;
    }
  }
  return nullptr;
}

bool CloudController::waitUntil(const std::function<bool()>& completed, const QString& label) {
  QProgressDialog dialog(label, tr("Cancel"), 0, 0, &m_window);
  dialog.setWindowTitle(tr("Edit Lock"));
  dialog.setWindowModality(Qt::WindowModal);
  prepareProgressDialog(&dialog);
  dialog.setMinimumDuration(400);
  dialog.setAutoReset(false);
  dialog.setAutoClose(false);
  bool canceled = false;
  connect(&dialog, &QProgressDialog::canceled, &dialog, [&canceled] { canceled = true; });
  waitDialogUntil([&] { return canceled || completed(); });
  const bool done = completed();
  dialog.reset();
  return done;
}

QJsonObject CloudController::ask(const QJsonObject& command, const QString& label, const QString& queue,
                                 std::function<void(const QJsonObject& answer)> late) {
  struct Reply {
    bool come = false;
    bool left = false; // nobody waits for it any more
    QJsonObject answer;
  };
  const auto reply = std::make_shared<Reply>();
  const QPointer<RemoteTask> task = run(
      command,
      [reply, late = std::move(late)](const QJsonObject& answer) {
        reply->answer = answer;
        reply->come = true;
        if (reply->left && late) {
          late(answer);
        }
      },
      false, queue);
  if (waitUntil([reply] { return reply->come; }, label)) {
    return reply->answer;
  }
  reply->left = true;
  if (task != nullptr) {
    task->cancel(); // one that waits in its queue does not run any more
  }
  return {{QStringLiteral("error"), QJsonObject{{QStringLiteral("class"), QStringLiteral("cancelled")}}}};
}

CloudController::WriteLock CloudController::holdLock(const QString& path, LockUse use) {
  WriteLock result;
  const QString file = QDir::cleanPath(QFileInfo(path).absoluteFilePath());
  const QString root = workingCopyOf(file);
  if (root.isEmpty() || holderOf(file) != nullptr) {
    return result;
  }
  const QString name = QFileInfo(file).fileName();
  const bool forMode = use == LockUse::EditInPlace;
  const auto refuse = [&](const QString& refusal, const QString& why) {
    qInfo().noquote() << QStringLiteral("Cloud: %1 not taken for %2: %3")
                             .arg(logname::file(name), lockUseName(use), why);
    result.allowed = false;
    result.refusal = refusal;
    return result;
  };
  const auto readOnly = [&] {
    return refuse(forMode ? tr("You can read %1 but not change it: it cannot be edited in place.").arg(name)
                          : tr("You can read %1 but not change it.").arg(name),
                  QStringLiteral("read only"));
  };
  const QJsonObject known = cloudCommandNow(
      {{QStringLiteral("cmd"), QStringLiteral("file")}, {QStringLiteral("root"), root}, {QStringLiteral("path"), file}});
  if (!known.value(QStringLiteral("in_cloud")).toBool()) {
    // Its first upload makes it there, maybe while it is edited: the lock
    // that upload takes is kept then (releaseUploadLocks).
    HeldLock coming;
    coming.root = root;
    coming.use = use;
    m_held.insert(file, coming);
    m_heldTimer->start();
    return result;
  }
  const QString role = known.value(QStringLiteral("role")).toString();
  if (!role.isEmpty() && !mayEdit(role)) {
    return readOnly();
  }
  HeldLock held;
  held.root = root;
  held.fileId = known.value(QStringLiteral("file_id")).toString();
  held.use = use;
  if (signedIn()) {
    // After a release of this lock still under way, which would free the new
    // one, and after an update that may bring a newer version of the file.
    const QPointer<RemoteTask> release = lockReleases().value(file);
    const QString copy = copyQueue(root);
    const bool updating = std::any_of(m_tasks.cbegin(), m_tasks.cend(), [&copy](const QPointer<RemoteTask>& task) {
      return task != nullptr && task->isRunning() && task->name() == QLatin1String("pull") && task->project() == copy;
    });
    const QString queue = updating || (release != nullptr && release->isRunning()) ? copy : QString();
    const QString label = tr("Taking the edit lock of %1…").arg(name);
    // Canceled while the service was taking it: let go again.
    const auto late = [this, file, root](const QJsonObject& answer) { heldAnswered(file, root, answer); };
    QString cls;
    // A lock that was freed while its holder was asked for is taken again.
    for (int attempt = 0; attempt < 3; ++attempt) {
      const QJsonObject taken = ask(lockCommand("lock_acquire", root, file), label, queue, late);
      cls = cloudErrorClass(taken);
      if (cls.isEmpty()) {
        held.mine = true;
        held.state = taken.value(QStringLiteral("lock_state")).toObject();
        break;
      }
      if (cls == QLatin1String("forbidden")) {
        return readOnly(); // the right was taken away since the last update
      }
      if (cls == QLatin1String("cancelled")) {
        return refuse(QString(), QStringLiteral("canceled"));
      }
      if (cls != QLatin1String("locked")) {
        break;
      }
      const QJsonObject state = ask(lockCommand("lock", root, file), label, QString(), {});
      if (cloudErrorClass(state) == QLatin1String("cancelled")) {
        return refuse(QString(), QStringLiteral("canceled"));
      }
      const QString holder = lockHolder(state);
      if (cloudErrorClass(state).isEmpty() && holder.isEmpty()) {
        continue;
      }
      if (holder.isEmpty()) {
        return refuse(forMode ? tr("Someone else is editing %1: it cannot be edited in place.").arg(name)
                              : tr("Someone else is editing %1.").arg(name),
                      QStringLiteral("someone else holds it"));
      }
      return refuse(forMode ? tr("%1 is being edited by %2: it cannot be edited in place. To ask for it, open the "
                                 "linked design and choose Ask to Edit.")
                                  .arg(name, holder)
                            : tr("%1 is being edited by %2.").arg(name, holder),
                    QStringLiteral("held by %1").arg(holder));
    }
    if (cls == QLatin1String("locked")) {
      return refuse(tr("The edit lock of %1 changed while it was taken: try again.").arg(name),
                    QStringLiteral("changed meanwhile"));
    }
    if (!cls.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Cloud: the edit lock of %1 is not confirmed for %2 (%3)")
                               .arg(logname::file(name), lockUseName(use), cls);
    }
  } else {
    qInfo().noquote() << QStringLiteral("Cloud: the edit lock of %1 is not confirmed for %2 (signed out)")
                             .arg(logname::file(name), lockUseName(use));
  }
  if (held.mine) {
    qInfo().noquote() << QStringLiteral("Cloud: holds the edit lock of %1 for %2")
                             .arg(logname::file(name), lockUseName(use));
  }
  m_held.insert(file, held);
  m_heldTimer->start();
  updateBand();
  return result;
}

void CloudController::releaseHeld(const QString& path, LockUse use) {
  const QString file = QDir::cleanPath(QFileInfo(path).absoluteFilePath());
  const auto found = m_held.constFind(file);
  if (found == m_held.constEnd() || found->use != use) {
    return;
  }
  const HeldLock held = *found;
  m_held.erase(found);
  if (m_held.isEmpty()) {
    m_heldTimer->stop();
  }
  updateBand();
  if (held.mine) {
    startLockRelease(held.root, file,
                     QStringLiteral("Cloud: released the edit lock of %1 taken for %2")
                         .arg(logname::file(QFileInfo(file).fileName()), lockUseName(held.use)));
  }
}

void CloudController::renewHeld() {
  if (!signedIn()) {
    return;
  }
  for (auto held = m_held.cbegin(); held != m_held.cend(); ++held) {
    run(lockCommand("lock_acquire", held->root, held.key()),
        [this, file = held.key(), root = held->root](const QJsonObject& answer) { heldAnswered(file, root, answer); });
  }
}

void CloudController::heldAnswered(const QString& file, const QString& root, const QJsonObject& answer) {
  const QString cls = cloudErrorClass(answer);
  const auto held = m_held.find(file);
  if (held == m_held.end()) {
    // Released, or canceled, before the answer: the lock taken since goes,
    // unless a window has the design by now.
    if (cls.isEmpty() && answer.value(QStringLiteral("mine")).toBool() && holderOf(file) == nullptr &&
        !(m_host.designOpen && m_host.designOpen(file))) {
      startLockRelease(root, file,
                       QStringLiteral("Cloud: released the edit lock of %1, taken too late")
                           .arg(logname::file(QFileInfo(file).fileName())));
    }
    return;
  }
  if (cls.isEmpty()) {
    if (answer.value(QStringLiteral("mine")).toBool()) {
      heldTaken(*held, file, answer.value(QStringLiteral("lock_state")).toObject());
    }
    return;
  }
  if (cls != QLatin1String("locked")) {
    return; // out of reach: the next renewal asks again
  }
  run(lockCommand("lock", root, file), [this, file](const QJsonObject& state) {
    if (cloudErrorClass(state).isEmpty() && !state.value(QStringLiteral("mine")).toBool()) {
      heldLost(file, lockHolder(state));
    }
  });
}

void CloudController::heldTaken(HeldLock& held, const QString& file, const QJsonObject& state) {
  if (!held.mine) {
    qInfo().noquote() << QStringLiteral("Cloud: holds the edit lock of %1 for %2")
                             .arg(logname::file(QFileInfo(file).fileName()), lockUseName(held.use));
  }
  if (held.fileId.isEmpty()) {
    // It was not uploaded yet when it was asked for.
    held.fileId = cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("file")},
                                   {QStringLiteral("root"), held.root},
                                   {QStringLiteral("path"), file}})
                      .value(QStringLiteral("file_id"))
                      .toString();
  }
  held.mine = true;
  held.holder.clear();
  held.state = state;
  updateBand();
}

void CloudController::heldLost(const QString& file, const QString& holder) {
  const auto held = m_held.find(file);
  if (held == m_held.end() || holder.isEmpty() || held->holder == holder) {
    return; // free again: the next renewal takes it
  }
  held->mine = false;
  held->holder = holder;
  held->state = {};
  const QString name = QFileInfo(file).fileName();
  qInfo().noquote() << QStringLiteral("Cloud: %1 has the edit lock of %2").arg(holder, logname::file(name));
  updateBand();
  m_host.status(tr("%1 is editing %2 now: what you save to it in place stays on this computer until they finish.")
                    .arg(holder, name),
                true);
}

QHash<QString, QString> CloudController::readOnlyDesigns(const QString& root, const QStringList& files) {
  QHash<QString, QString> reasons;
  if (!m_enabled || files.isEmpty() || workingCopyOf(files.constFirst()).isEmpty()) {
    return reasons;
  }
  // One task for all of them; a sign-in renewed on the way stays in the core
  // for the next command that hands it over.
  RemoteTask* task = RemoteTask::custom(
      QStringLiteral("project_locks"),
      [root, files, online = signedIn()](const SyncControl& control) {
        QJsonObject found;
        bool reached = online;
        for (const QString& file : files) {
          if (control.is_cancelled()) {
            break;
          }
          const QJsonObject known = cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("file")},
                                                     {QStringLiteral("root"), root},
                                                     {QStringLiteral("path"), file}});
          if (!known.value(QStringLiteral("in_cloud")).toBool()) {
            continue;
          }
          const QString role = known.value(QStringLiteral("role")).toString();
          if (!role.isEmpty() && !mayEdit(role)) {
            found.insert(file, QJsonObject{{QStringLiteral("role"), role}});
            continue;
          }
          if (!reached) {
            continue;
          }
          QJsonObject command = lockCommand("lock", root, file);
          command.insert(QStringLiteral("leave_session"), true);
          const QJsonObject state = cloudCommandNow(command);
          const QString cls = cloudErrorClass(state);
          if (cls == QLatin1String("network") || cls == QLatin1String("signed_out") ||
              cls == QLatin1String("sign_in_ended")) {
            reached = false; // the others are not waited for either
          } else if (cls.isEmpty() && !state.value(QStringLiteral("mine")).toBool() && !lockHolder(state).isEmpty()) {
            found.insert(file, QJsonObject{{QStringLiteral("holder"), lockHolder(state)}});
          }
        }
        return found;
      },
      this);
  m_tasks << task;
  bool finished = false;
  QObject waiting;
  connect(task, &RemoteTask::finished, &waiting, [&finished] { finished = true; });
  task->start();
  const bool done = waitUntil([&finished] { return finished; }, tr("Looking for who edits the project's designs…"));
  m_tasks.removeAll(task);
  if (!done) {
    qInfo().noquote() << QStringLiteral("Cloud: the edit locks of the project were not read: canceled");
    task->cancel();
    task->endOnItsOwn(nullptr);
    return reasons;
  }
  const QJsonObject found = task->answer();
  task->deleteLater();
  for (auto entry = found.constBegin(); entry != found.constEnd(); ++entry) {
    const QJsonObject why = entry.value().toObject();
    const QString holder = why.value(QStringLiteral("holder")).toString();
    reasons.insert(entry.key(),
                   holder.isEmpty()
                       ? tr("You can read this design but not change it (%1).")
                             .arg(cloudRoleText(why.value(QStringLiteral("role")).toString()))
                       : tr("%1 is editing this design: its rows can be set when they finish.").arg(holder));
  }
  return reasons;
}

void CloudController::windowClosing() {
  // Edit in Place has ended by now; what is left of its locks goes too.
  const QStringList held = m_held.keys();
  for (const QString& file : held) {
    releaseHeld(file, m_held.value(file).use);
  }
  if (m_status.value(QStringLiteral("last_failure")).toString() == QLatin1String("network")) {
    m_lockMine = false; // out of reach: MitCad's end does not wait for a release
  }
  letDesignGo();
}

} // namespace mitcad
