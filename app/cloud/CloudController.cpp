// SPDX-License-Identifier: MIT
#include "CloudController.hpp"
#include "framework/AppSettings.hpp"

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
#include <QPushButton>
#include <QSettings>
#include <QTimer>
#include <QToolBar>
#include <QtLogging>

#include <exception>
#include <memory>

#include <qtkeychain/keychain.h>

#include "../files/ProjectIndicator.hpp"
#include "../files/RemoteTask.hpp"
#include "../framework/Icons.hpp"
#include "../framework/Json.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/UiSizes.hpp"
#include "../projects/ProjectsTree.hpp"
#include "CloudActivity.hpp"
#include "CloudClient.hpp"
#include "CloudCommunity.hpp"
#include "CloudConsent.hpp"
#include "CloudPreview.hpp"
#include "CloudSpaces.hpp"
#include "CloudDialogs.hpp"
#include "CloudService.hpp"
#include "MoveProject.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {
namespace {

// The keychain's service; entries per MitCad Cloud address and secret
// (CloudService.hpp).
// The release's, or a trial's own (mitcad#5973): each refresh of the sign-in
// replaces its token, and a token used twice ends the whole sign-in, so a
// trial and a release running at once must not share one.
QString keychainService() { return keychainServiceName(QStringLiteral("MitCad Cloud")); }
// How often the live events are taken, and saves that wait retried.
constexpr int kEventsMs = 2000;
constexpr int kRetryMs = 60 * 1000;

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
    qInfo().noquote() << QStringLiteral("Cloud band: %1").arg(QString(line).remove(QLatin1Char('&')));
    TestSync::singleShot(50, this, [this] {
      QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
      if (!isVisible() || window() == nullptr) {
        return;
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

  void clear() {
    if (!m_shown.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Cloud band: cleared");
    }
    m_shown.clear();
  }

private:
  QLabel* m_icon = nullptr;
  QLabel* m_text = nullptr;
  QHBoxLayout* m_buttons = nullptr;
  QList<QPushButton*> m_list;
  QString m_shown;
};

CloudController::CloudController(QMainWindow& window, ProjectIndicator& indicator, Host host, QObject* parent)
    : QObject(parent), m_window(window), m_indicator(indicator), m_host(std::move(host)) {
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
          [this](const QJsonObject& answer) {
            if (cloudErrorClass(answer).isEmpty()) {
              showLock(answer);
            }
          });
    }
  });
}

CloudController::~CloudController() {
  for (const QPointer<RemoteTask>& task : std::as_const(m_tasks)) {
    if (task != nullptr) {
      task->cancel();
    }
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
    auto* job = new QKeychain::ReadPasswordJob(keychainService());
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
  m_eventsTimer->stop();
  m_retryTimer->stop();
  m_renewTimer->stop();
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
                                 bool connecting) {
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
  auto* job = token.isEmpty() ? static_cast<QKeychain::Job*>(new QKeychain::DeletePasswordJob(keychainService()))
                              : static_cast<QKeychain::Job*>(new QKeychain::WritePasswordJob(keychainService()));
  job->setAutoDelete(true);
  job->setInsecureFallback(false);
  job->setKey(cloudKeychainEntry(m_service, CloudSecret::RefreshToken));
  if (auto* writing = qobject_cast<QKeychain::WritePasswordJob*>(job)) {
    writing->setTextData(token);
  }
  connect(job, &QKeychain::Job::finished, this, [this, erase = token.isEmpty()](QKeychain::Job* finished) {
    if (finished->error() == QKeychain::NoError || (erase && finished->error() == QKeychain::EntryNotFound)) {
      qInfo().noquote() << (erase ? QStringLiteral("Cloud: sign-in removed from the keychain")
                                  : QStringLiteral("Cloud: sign-in kept in the keychain"));
      return;
    }
    qWarning().noquote() << QStringLiteral("Cloud: keychain: %1").arg(finished->errorString());
    if (!erase) {
      m_host.status(tr("Could not store the sign-in in the system keychain. MitCad will ask again next time."), true);
    }
  });
  job->start();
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
  auto* job = new QKeychain::ReadPasswordJob(keychainService());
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
  auto* job = key.isEmpty() ? static_cast<QKeychain::Job*>(new QKeychain::DeletePasswordJob(keychainService()))
                            : static_cast<QKeychain::Job*>(new QKeychain::WritePasswordJob(keychainService()));
  job->setAutoDelete(true);
  job->setInsecureFallback(false);
  job->setKey(cloudKeychainEntry(m_service, CloudSecret::InstallationKey));
  if (auto* writing = qobject_cast<QKeychain::WritePasswordJob*>(job)) {
    writing->setTextData(key);
  }
  connect(job, &QKeychain::Job::finished, this, [this, erase = key.isEmpty()](QKeychain::Job* finished) {
    if (finished->error() == QKeychain::NoError || (erase && finished->error() == QKeychain::EntryNotFound)) {
      qInfo().noquote() << (erase ? QStringLiteral("Cloud: the app's key removed from the keychain")
                                  : QStringLiteral("Cloud: the app's key kept in the keychain"));
      return;
    }
    qWarning().noquote() << QStringLiteral("Cloud: keychain: %1").arg(finished->errorString());
    if (!erase) {
      m_host.status(tr("Could not keep this computer's MitCad Cloud key in the system keychain. Your reports are "
                       "sent; after a restart MitCad makes a new identity."),
                    true);
    }
  });
  job->start();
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
  auto* job = new QKeychain::ReadPasswordJob(keychainService());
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
  qInfo().noquote() << QStringLiteral("Cloud: opening %1 into %2").arg(choice->name, folder);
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
                                 .arg(choice.name)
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
                             .arg(name)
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
  if (root.isEmpty()) {
    // A project per folder (mitcad#2336): a folder named after the project,
    // a project for each part in it; nothing opens.
    qInfo().noquote() << QStringLiteral("Cloud: moved %1 as %2 projects").arg(name).arg(made);
    const QString moved = mitcad::moving::movedFolderText(name, where, publicCopy, made);
    if (tagsError.isEmpty()) {
      m_host.status(moved, false);
    } else {
      m_host.status(moved + QLatin1Char(' ') + tr("Their tags were not kept: %1").arg(tagsError), true);
    }
    return;
  }
  const QJsonObject project = answer.value(QStringLiteral("project")).toObject();
  qInfo().noquote() << QStringLiteral("Cloud: moved %1, %2 saved versions, licence %3")
                           .arg(name)
                           .arg(answer.value(QStringLiteral("history_versions")).toInt())
                           .arg(project.value(QStringLiteral("licence")).toString(QStringLiteral("none")));
  if (tagsError.isEmpty()) {
    m_host.status(tr("%1 is in MitCad Cloud; MitCad works in its MitCad Cloud copy from now on.").arg(name), false);
  } else {
    m_host.status(tr("%1 is in MitCad Cloud without its tags: %2").arg(name, tagsError), true);
  }
  // The band of the window that opens it says where it went (mitcad#2467),
  // with View on the Web.
  MovedNotice notice;
  notice.text = mitcad::moving::movedText(name, where, publicCopy);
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
                           .arg(file, name, project.value(QStringLiteral("licence")).toString(QStringLiteral("none")));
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
    qInfo().noquote() << QStringLiteral("Cloud: %1 in the gallery as %2").arg(name, shortId);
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
                               .arg(project.cloudProject);
      m_host.status(tr("MitCad Cloud is off: this project's saves stay on this computer until you turn it on."),
                    false);
    }
  }
  if (root == m_root) {
    return;
  }
  m_root = root;
  m_status = {};
  m_projectId.clear();
  m_design.clear();
  m_lock = {};
  m_lockMine = false;
  m_readOnlyReason.clear();
  if (m_root.isEmpty()) {
    m_eventsTimer->stop();
    m_retryTimer->stop();
    cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("unwatch")}, {QStringLiteral("service"), m_service}});
    updateBand();
    return;
  }
  qInfo().noquote() << QStringLiteral("Cloud: project %1 in %2").arg(project.cloudProject, project.cloudSpace);
  refreshStatus();
  m_eventsTimer->start();
  m_retryTimer->start();
  if (signedIn()) {
    upload();
  }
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

void CloudController::designSaved(const QString& path, const QImage& picture) {
  if (m_root.isEmpty() || !QDir::cleanPath(path).startsWith(m_root + QLatin1Char('/'))) {
    return;
  }
  const QJsonObject answer = cloudCommandNow(
      withRoot({{QStringLiteral("cmd"), QStringLiteral("save")}, {QStringLiteral("paths"), QJsonArray{path}}}));
  if (!cloudErrorClass(answer).isEmpty()) {
    m_host.status(tr("Saved on this computer; MitCad Cloud cannot take it: %1").arg(cloudErrorText(answer)), true);
    return;
  }
  qInfo().noquote() << QStringLiteral("Cloud: saved %1, %2 waiting")
                           .arg(QFileInfo(path).fileName())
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
    return;
  }
  upload();
}

void CloudController::designsAdded(const QString& root, const QStringList& paths) {
  if (paths.isEmpty()) {
    return;
  }
  const bool own = !m_root.isEmpty() && QDir::cleanPath(root) == m_root;
  if (own && paths.size() == 1) {
    designSaved(paths.constFirst());
    return;
  }
  const QJsonObject saved = cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("save")},
                                             {QStringLiteral("root"), root},
                                             {QStringLiteral("paths"), QJsonArray::fromStringList(paths)}});
  if (!cloudErrorClass(saved).isEmpty()) {
    m_host.status(tr("Saved on this computer; MitCad Cloud cannot take it: %1").arg(cloudErrorText(saved)), true);
    return;
  }
  QStringList names;
  for (const QString& path : paths) {
    names << QFileInfo(path).fileName();
  }
  qInfo().noquote() << QStringLiteral("Cloud: added %1 to %2").arg(names.join(QStringLiteral(", ")), root);
  if (own) {
    setStatus(saved.value(QStringLiteral("status")).toObject());
    m_quotaDismissed.clear();
    upload();
    return;
  }
  if (!m_enabled || !signedIn()) {
    return; // it waits in the working copy until the project is opened signed in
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
      });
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
      qWarning().noquote() << QStringLiteral("Cloud: preview not written: %1").arg(problem);
    } else if (!answer.value(QStringLiteral("changed")).toBool()) {
      qInfo().noquote() << QStringLiteral("Cloud: preview unchanged: %1").arg(name);
    } else {
      const QJsonObject saved = cloudCommandNow(withRoot({{QStringLiteral("cmd"), QStringLiteral("save")},
                                                          {QStringLiteral("paths"),
                                                           QJsonArray{cloudpreview::filePath(root)}}}));
      if (!cloudErrorClass(saved).isEmpty()) {
        qWarning().noquote() << QStringLiteral("Cloud: preview not queued: %1").arg(cloudErrorText(saved));
      } else {
        const QJsonObject status = saved.value(QStringLiteral("status")).toObject();
        qInfo().noquote() << QStringLiteral("Cloud: preview written: %1 (%2 x %3, %4 kB), %5 waiting")
                                 .arg(name)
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
      [this](const QJsonObject& answer) { afterUpload(answer); });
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
  // A chat conversation a design file held, kept outside the project before
  // the file was uploaded without it (mitcad#3620).
  const QString kept = keptConversationsText(uploaded.value(QStringLiteral("kept")).toArray());
  if (!cloudErrorClass(answer).isEmpty() && cloudErrorClass(answer) != QLatin1String("sign_in_ended")) {
    m_host.status(cloudErrorText(answer), true);
  } else if (!sent.isEmpty() && stopped.isEmpty()) {
    m_host.status(kept.isEmpty() ? tr("Saved to MitCad Cloud.") : tr("Saved to MitCad Cloud.") + QLatin1Char(' ') + kept,
                  false);
  } else if (!kept.isEmpty()) {
    m_host.status(kept, false);
  }
  if (m_uploadAgain) {
    m_uploadAgain = false;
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
    const QString state = waiting.value(QStringLiteral("state")).toString();
    if (state != QLatin1String("conflict") && state != QLatin1String("gone") && state != QLatin1String("forbidden")) {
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
                  {QStringLiteral("choice"), *choice}}),
        [this, path, choice = *choice](const QJsonObject& answer) {
          if (!cloudErrorClass(answer).isEmpty()) {
            m_host.status(cloudErrorText(answer), true);
            return;
          }
          setStatus(answer.value(QStringLiteral("status")).toObject());
          const QString full = QDir(m_root).filePath(path);
          if (choice != QLatin1String("keep_mine") && QDir::cleanPath(full) == QDir::cleanPath(m_design)) {
            m_host.reload(full);
          }
          const QString copy = answer.value(QStringLiteral("resolved")).toObject().value(QStringLiteral("copy")).toString();
          if (choice == QLatin1String("save_copy")) {
            m_host.status(tr("Your changes are saved as %1.").arg(QFileInfo(copy).fileName()), false);
          } else if (choice == QLatin1String("take_theirs") || choice == QLatin1String("keep_local")) {
            m_host.status(tr("Your version is kept on this computer in the project's folder %1.")
                              .arg(QDir::toNativeSeparators(QFileInfo(QDir(m_root).filePath(copy)).path())),
                          false);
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
  if (m_lockMine && !m_design.isEmpty()) {
    run(withRoot({{QStringLiteral("cmd"), QStringLiteral("lock_release")}, {QStringLiteral("path"), m_design}}),
        [](const QJsonObject&) {});
  }
  m_design = clean;
  m_lock = {};
  m_lockMine = false;
  m_asked = false;
  m_finishedBy.clear();
  const QJsonObject file = cloudCommandNow(withRoot({{QStringLiteral("cmd"), QStringLiteral("file")},
                                                     {QStringLiteral("path"), m_design}}));
  m_designFile = file.value(QStringLiteral("file_id")).toString();
  m_role = file.value(QStringLiteral("role")).toString();
  m_linkedNoAccess.clear();
  for (const QJsonValue& value : file.value(QStringLiteral("linked_no_access")).toArray()) {
    m_linkedNoAccess << value.toString();
  }
  qInfo().noquote() << QStringLiteral("Cloud: design %1, role %2%3")
                           .arg(QFileInfo(m_design).fileName(), m_role.isEmpty() ? QStringLiteral("none") : m_role,
                                m_linkedNoAccess.isEmpty() ? QString()
                                                           : QStringLiteral(", %1 linked without access")
                                                                 .arg(m_linkedNoAccess.size()));
  checkLock();
}

void CloudController::checkLock() {
  if (m_design.isEmpty() || m_designFile.isEmpty() || !signedIn()) {
    updateBand();
    return;
  }
  const bool editor = m_role == QLatin1String("editor") || m_role == QLatin1String("manager");
  // An Editor takes the lock when it is free; others only look at it.
  run(withRoot({{QStringLiteral("cmd"), QStringLiteral("lock")}, {QStringLiteral("path"), m_design}}),
      [this, editor](const QJsonObject& answer) {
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
              [this](const QJsonObject& taken) {
                if (cloudErrorClass(taken).isEmpty()) {
                  showLock(taken);
                } else {
                  checkLock();
                }
              });
          return;
        }
        showLock(answer);
      });
}

void CloudController::showLock(const QJsonObject& answer) {
  m_lock = answer.value(QStringLiteral("lock_state")).toObject();
  const bool mine = answer.value(QStringLiteral("mine")).toBool();
  if (mine != m_lockMine) {
    m_lockMine = mine;
    qInfo().noquote() << QStringLiteral("Cloud: %1 the edit lock of %2")
                             .arg(mine ? QStringLiteral("holds") : QStringLiteral("does not hold"),
                                  QFileInfo(m_design).fileName());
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
                                                                         : QStringLiteral("read-only: %1").arg(reason));
  if (m_host.readOnlyChanged) {
    m_host.readOnlyChanged();
  }
}

void CloudController::updateBand() {
  if (m_band == nullptr) {
    return;
  }
  m_movedShown = false;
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
    show(QStringLiteral("warning"),
         personal ? tr("Could not upload: your storage is full. Your save is kept on this computer and uploads when "
                       "there is space.")
                  : tr("Could not upload: %1's storage is full. Your save is kept on this computer and uploads when "
                       "there is space.")
                        .arg(space.value(QStringLiteral("name")).toString()),
         {tr("Retry Now"), tr("Dismiss")});
    return;
  }
  if (!m_design.isEmpty() && m_lockMine) {
    // A request to the holder.
    for (const QJsonValue& value : m_lock.value(QStringLiteral("requests")).toArray()) {
      const QJsonObject request = value.toObject();
      const QString state = request.value(QStringLiteral("state")).toString();
      if (state == QLatin1String("sent") || state == QLatin1String("received")) {
        const QString who = request.value(QStringLiteral("requester_name")).toString();
        m_letButton = tr("Let %1 Edit").arg(who.section(QLatin1Char(' '), 0, 0));
        show(QStringLiteral("lock"), tr("%1 asked to edit %2.").arg(who, file), {m_letButton, tr("Not Now")});
        return;
      }
    }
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
        [this](const QJsonObject& answer) {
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
        [this](const QJsonObject& answer) {
          if (!cloudErrorClass(answer).isEmpty()) {
            m_host.status(cloudErrorText(answer), true);
            return;
          }
          showLock(answer);
        });
    return;
  }
  if (button == tr("Not Now") || button == QString(m_letButton).remove(QLatin1Char('&'))) {
    QString request;
    QString requester;
    for (const QJsonValue& value : m_lock.value(QStringLiteral("requests")).toArray()) {
      const QJsonObject entry = value.toObject();
      const QString state = entry.value(QStringLiteral("state")).toString();
      if (state == QLatin1String("sent") || state == QLatin1String("received")) {
        request = entry.value(QStringLiteral("id")).toString();
        requester = entry.value(QStringLiteral("requester_id")).toString();
        break;
      }
    }
    if (request.isEmpty()) {
      return;
    }
    if (button == tr("Not Now")) {
      run(withRoot({{QStringLiteral("cmd"), QStringLiteral("lock_answer")},
                    {QStringLiteral("path"), m_design},
                    {QStringLiteral("request_id"), request},
                    {QStringLiteral("answer"), QStringLiteral("keep")}}),
          [this](const QJsonObject& answer) { showLock(answer); });
      return;
    }
    // Let … Edit: saved first, then handed over.
    run(withRoot({{QStringLiteral("cmd"), QStringLiteral("lock_release")},
                  {QStringLiteral("path"), m_design},
                  {QStringLiteral("hand_to"), requester}}),
        [this](const QJsonObject& answer) { showLock(answer); });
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

void CloudController::windowClosing() {
  if (m_lockMine && !m_design.isEmpty() &&
      m_status.value(QStringLiteral("last_failure")).toString() != QLatin1String("network")) {
    const QJsonObject answer = cloudCommandNow(
        withRoot({{QStringLiteral("cmd"), QStringLiteral("lock_release")}, {QStringLiteral("path"), m_design}}));
    qInfo().noquote() << QStringLiteral("Cloud: released the edit lock at closing%1")
                             .arg(cloudErrorClass(answer).isEmpty() ? QString()
                                                                    : QStringLiteral(" (%1)").arg(cloudErrorClass(answer)));
    m_lockMine = false;
  }
}

} // namespace mitcad
