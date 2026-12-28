// SPDX-License-Identifier: MIT
#include "SettingsSync.hpp"

#include <memory>
#include <utility>

#include <QApplication>
#include <QCoreApplication>
#include <QDir>
#include <QJsonArray>
#include <QJsonValue>
#include <QMetaType>
#include <QSettings>
#include <QStandardPaths>
#include <QSysInfo>
#include <QTimer>
#include <QtLogging>

#include "../framework/SettingsTransfer.hpp"
#include "../mcp/LogNames.hpp"
#include "CloudClient.hpp"
#include "CloudConsent.hpp"
#include "CloudController.hpp"
#include "SettingNames.hpp"

namespace mitcad {
namespace {

// How often the settings and the live events are looked at while sync is
// on. A change goes out once a look finds it unchanged since the last one,
// so that a slider's moves are one version.
constexpr int kTickMs = 1500;
// The user's library files.
constexpr qint64 kFilesMs = 20 * 1000;
// A failed round again; a round without a reason while the live events are
// not connected.
constexpr qint64 kRetryMs = 60 * 1000;
constexpr qint64 kUntoldMs = 5 * 60 * 1000;
// A round that found the state changed under it is run again at most this
// often in a row.
constexpr int kMostRepeats = 3;

// "shortcuts/<command>", and "shortcuts.sketch/<command>" for a key of its
// own in one context.
const QString kShortcuts = QStringLiteral("shortcuts");

QString statePath() {
  const QString data = QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
  return QDir(data).filePath(QStringLiteral("settings-sync.json"));
}

// A stored setting as the core takes it: a text or a list of texts, as a
// settings file holds it; undefined for a value that is neither.
QJsonValue stored(const QVariant& value) {
  if (!value.isValid()) {
    return QJsonValue(QJsonValue::Undefined);
  }
  if (value.typeId() == QMetaType::QStringList || value.typeId() == QMetaType::QVariantList) {
    return QJsonArray::fromStringList(value.toStringList());
  }
  if (!value.canConvert<QString>()) {
    return QJsonValue(QJsonValue::Undefined);
  }
  return value.toString();
}

} // namespace

SettingsSync& SettingsSync::instance() {
  static SettingsSync* sync = new SettingsSync(qApp);
  return *sync;
}

SettingsSync::SettingsSync(QObject* parent) : QObject(parent) {
  m_timer = new QTimer(this);
  m_timer->setInterval(kTickMs);
  connect(m_timer, &QTimer::timeout, this, &SettingsSync::look);
}

void SettingsSync::attach(Host host) {
  if (host.cloud == nullptr || !cloudAvailable()) {
    return;
  }
  CloudController* controller = host.cloud;
  m_controllers << controller;
  m_hosts << std::move(host);
  connect(controller, &CloudController::accountChanged, this, &SettingsSync::accountChanged);
  connect(controller, &CloudController::enabledChanged, this, &SettingsSync::accountChanged);
  connect(controller, &QObject::destroyed, this, [this] { prune(); });
  if (m_controllers.size() == 1) {
    readState();
  }
}

void SettingsSync::prune() {
  for (qsizetype i = m_controllers.size() - 1; i >= 0; --i) {
    if (m_controllers.at(i).isNull()) {
      m_controllers.removeAt(i);
      m_hosts.removeAt(i);
    }
  }
  if (m_running && m_runner.isNull()) {
    // Its window closed with the round: what it left is seen again.
    m_running = false;
    m_retry = true;
    m_rounded.invalidate();
  }
}

CloudController* SettingsSync::cloud() const {
  for (const QPointer<CloudController>& controller : m_controllers) {
    if (!controller.isNull() && controller->enabled() && controller->signedIn()) {
      return controller.data();
    }
  }
  return nullptr;
}

bool SettingsSync::on() const { return m_state.value(QStringLiteral("on")).toBool(); }

QStringList SettingsSync::locks() const {
  return m_state.value(QStringLiteral("locks")).toVariant().toStringList();
}

bool SettingsSync::signedIn() const { return cloud() != nullptr; }

QString SettingsSync::accountName() const {
  const CloudController* controller = cloud();
  return controller != nullptr ? controller->accountName() : QString();
}

QString SettingsSync::computerName() {
  const QString name = QSysInfo::machineHostName().section(QLatin1Char('.'), 0, 0);
  return name.isEmpty() ? tr("This computer") : name;
}

QJsonObject SettingsSync::values() {
  const QSettings settings;
  const QStringList keys = settings.allKeys();
  QJsonArray unknown;
  for (const QString& key : keys) {
    if (!m_known.contains(key)) {
      m_known.insert(key);
      unknown.append(key);
    }
  }
  if (!unknown.isEmpty()) {
    const QJsonObject answer = cloudCommandNow(
        {{QStringLiteral("cmd"), QStringLiteral("settings_keys")}, {QStringLiteral("keys"), unknown}});
    const QJsonObject synced = answer.value(QStringLiteral("synced")).toObject();
    for (auto it = synced.constBegin(); it != synced.constEnd(); ++it) {
      const QJsonObject row = it.value().toObject();
      m_synced.insert(it.key(), {row.value(QStringLiteral("category")).toString(),
                                 row.value(QStringLiteral("label")).toString(),
                                 row.value(QStringLiteral("restart")).toBool()});
    }
  }
  QJsonObject values;
  for (const QString& key : keys) {
    if (!m_synced.contains(key)) {
      continue;
    }
    const QJsonValue value = stored(settings.value(key));
    if (!value.isUndefined()) {
      values.insert(key, value);
    }
  }
  return values;
}

QJsonObject SettingsSync::labels(const QJsonObject& values) const {
  QJsonObject labels;
  if (m_hosts.isEmpty() || !m_hosts.first().commandName) {
    return labels;
  }
  for (auto it = values.constBegin(); it != values.constEnd(); ++it) {
    if (!it.key().startsWith(kShortcuts)) {
      continue;
    }
    const QString id = it.key().section(QLatin1Char('/'), 1);
    const QString name = m_hosts.first().commandName(id);
    if (!name.isEmpty()) {
      labels.insert(it.key(), tr("Shortcut for %1").arg(name));
    }
  }
  return labels;
}

QJsonObject SettingsSync::command(const char* name) {
  const QJsonObject here = values();
  const CloudController* controller = cloud();
  return {{QStringLiteral("cmd"), QLatin1String(name)},
          {QStringLiteral("service"), controller != nullptr ? controller->service() : cloudServiceAddress()},
          {QStringLiteral("state"), statePath()},
          {QStringLiteral("values"), here},
          {QStringLiteral("labels"), labels(here)},
          {QStringLiteral("platform"), settingsPlatform()},
          {QStringLiteral("device_name"), computerName()},
          {QStringLiteral("app_version"), QCoreApplication::applicationVersion()}};
}

QJsonObject SettingsSync::now(const char* name, QJsonObject fields) {
  const QJsonObject base = command(name);
  for (auto it = base.constBegin(); it != base.constEnd(); ++it) {
    fields.insert(it.key(), it.value());
  }
  const QJsonObject answer = cloudCommandNow(fields);
  if (!cloudErrorClass(answer).isEmpty()) {
    qWarning().noquote() << QStringLiteral("Settings sync: %1 failed: %2")
                                .arg(QLatin1String(name), logname::text(cloudErrorText(answer)));
  }
  return answer;
}

void SettingsSync::ask(const char* name, const QJsonObject& fields, Done done) {
  ++m_asking; // no round starts and nothing is applied meanwhile
  send(name, fields, std::move(done));
}

void SettingsSync::send(const char* name, const QJsonObject& fields, Done done) {
  if (m_running) {
    // Once the round under way has ended.
    QTimer::singleShot(100, this, [this, name, fields, done = std::move(done)] { send(name, fields, done); });
    return;
  }
  CloudController* controller = cloud();
  if (controller == nullptr) {
    --m_asking;
    done({{QStringLiteral("error"), QJsonObject{{QStringLiteral("class"), QStringLiteral("signed_out")}}}});
    return;
  }
  QJsonObject whole = command(name);
  for (auto it = fields.constBegin(); it != fields.constEnd(); ++it) {
    whole.insert(it.key(), it.value());
  }
  const auto left = std::make_shared<bool>(false);
  const auto leave = [this, left] {
    if (!*left) {
      *left = true;
      --m_asking;
    }
  };
  // A window that closes meanwhile takes its tasks with it.
  const QMetaObject::Connection gone = connect(controller, &QObject::destroyed, this, [this, leave] {
    leave();
    emit changed();
  });
  controller->runTask(whole, [leave, gone, done = std::move(done)](const QJsonObject& answer) {
    QObject::disconnect(gone);
    leave();
    done(answer);
  });
}

// ---------------------------------------------------------------------------
// The state

void SettingsSync::accountChanged() {
  readState();
  // Signed in again with the account sync was turned on with: the service
  // is told that this computer is here, and which profile it follows is
  // asked. Never more than that: a sign-in turns nothing on.
  if (on() && cloud() != nullptr) {
    round(QStringLiteral("register"));
  }
}

void SettingsSync::readState() {
  const CloudController* controller = m_controllers.isEmpty() ? nullptr : m_controllers.first().data();
  if (controller == nullptr) {
    return;
  }
  const QJsonObject answer = cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("settings_sync_state")},
                                              {QStringLiteral("service"), controller->service()},
                                              {QStringLiteral("state"), statePath()}});
  setState(answer);
}

void SettingsSync::setState(const QJsonObject& state) {
  const bool wasOn = on();
  const bool switched = m_state.contains(QStringLiteral("before")) &&
                        !m_state.value(QStringLiteral("before")).isObject() &&
                        state.value(QStringLiteral("before")).isObject();
  m_state = state;
  if (on() != wasOn) {
    qInfo().noquote() << QStringLiteral("Settings sync: %1").arg(on() ? QStringLiteral("on") : QStringLiteral("off"));
  }
  m_waiting = on() && m_state.value(QStringLiteral("waiting")).toInt() > 0;
  if (on() && cloud() != nullptr) {
    if (!m_timer->isActive()) {
      m_seen = values();
      m_pending = true; // what changed while MitCad was closed
      m_files.invalidate();
      m_timer->start();
    }
    cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("settings_sync_watch")},
                     {QStringLiteral("service"), cloud()->service()},
                     {QStringLiteral("state"), statePath()}});
  } else {
    m_timer->stop();
    m_connected = false;
  }
  if (switched) {
    qInfo().noquote() << QStringLiteral("Settings sync: switched to %1 on the web")
                             .arg(m_state.value(QStringLiteral("profile_name")).toString());
    status(tr("This computer now follows the settings profile “%1”, chosen on the web. Preferences › Sync undoes it.")
               .arg(m_state.value(QStringLiteral("profile_name")).toString()),
           NoticeLevel::Information);
  }
  emit changed();
}

// ---------------------------------------------------------------------------
// Rounds

void SettingsSync::look() {
  prune();
  CloudController* controller = cloud();
  if (!on() || controller == nullptr) {
    m_timer->stop();
    return;
  }
  if (m_asking > 0) {
    return;
  }
  const QJsonObject told = cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("settings_sync_events")},
                                            {QStringLiteral("service"), controller->service()}});
  const bool connected = told.value(QStringLiteral("connected")).toBool();
  // What changed before the live events were connected was not told.
  bool wanted = told.value(QStringLiteral("run")).toBool() || (connected && !m_connected);
  m_connected = connected;
  QString asking = told.value(QStringLiteral("followed")).toBool() ? QStringLiteral("followed") : QString();
  if (m_again && !m_running) {
    // Asked for while a command of the page ran.
    m_again = false;
    wanted = true;
    if (asking.isEmpty()) {
      asking = m_againAsking;
    }
    m_againAsking.clear();
  }

  const bool filesDue = !m_files.isValid() || m_files.hasExpired(kFilesMs);
  if (filesDue && m_state.value(QStringLiteral("categories")).toArray().contains(QStringLiteral("layout"))) {
    for (const Host& host : std::as_const(m_hosts)) {
      if (host.keepLayout) {
        host.keepLayout();
        break;
      }
    }
  }
  const QJsonObject here = values();
  const bool moved = here != m_seen;
  m_seen = here;
  if (moved) {
    m_pending = true;
    if (!locks().isEmpty()) {
      take(); // a locked setting goes back at once
    }
  }
  if (!m_running && m_pending && !moved) {
    m_pending = false;
    wanted = wanted || now("settings_sync_changed").value(QStringLiteral("changed")).toBool();
  }
  if (!m_running && filesDue) {
    // The library's files are read on a thread.
    m_files.start();
    QJsonObject whole = command("settings_sync_changed");
    whole.insert(QStringLiteral("files"), true);
    controller->runTask(whole, [this](const QJsonObject& answer) {
      if (answer.value(QStringLiteral("changed")).toBool()) {
        round(QString());
      }
    });
  }
  if (m_waiting) {
    take();
  }
  const qint64 since = m_rounded.isValid() ? m_rounded.elapsed() : kUntoldMs;
  wanted = wanted || (m_retry && since >= kRetryMs) || (!connected && since >= kUntoldMs);
  if (wanted) {
    round(asking);
  }
}

void SettingsSync::round(const QString& asking) {
  CloudController* controller = cloud();
  if (!on() || controller == nullptr) {
    return;
  }
  if (m_running || m_asking > 0) {
    m_again = true;
    if (!asking.isEmpty()) {
      m_againAsking = asking;
    }
    return;
  }
  m_running = true;
  m_runner = controller;
  QJsonObject whole = command("settings_sync_run");
  if (!asking.isEmpty()) {
    whole.insert(asking, true);
  }
  controller->runTask(whole, [this](const QJsonObject& answer) { roundEnded(answer); });
}

void SettingsSync::roundEnded(const QJsonObject& answer) {
  m_running = false;
  m_rounded.start();
  const QString failure = cloudErrorClass(answer);
  if (!failure.isEmpty()) {
    // The core keeps why; the settings stay as they are.
    m_retry = failure != QLatin1String("signed_out") && failure != QLatin1String("sign_in_ended");
    qInfo().noquote() << QStringLiteral("Settings sync: round failed: %1").arg(failure);
    m_again = false;
    readState();
    return;
  }
  m_retry = false;
  bool again = m_again;
  if (answer.value(QStringLiteral("again")).toBool()) {
    again = again || ++m_repeats < kMostRepeats;
    m_retry = !again;
  } else {
    m_repeats = 0;
    qInfo().noquote() << QStringLiteral("Settings sync: round done, %1: %2 sent, %3 received, %4 on both sides")
                             .arg(answer.value(QStringLiteral("profile_name")).toString())
                             .arg(answer.value(QStringLiteral("pushed")).toInt())
                             .arg(answer.value(QStringLiteral("incoming")).toInt())
                             .arg(answer.value(QStringLiteral("both")).toInt());
    setState(answer);
    take();
  }
  m_again = false;
  if (again) {
    round(std::exchange(m_againAsking, QString()));
  }
}

bool SettingsSync::mayApply() const {
  if (QApplication::activeModalWidget() != nullptr) {
    return false;
  }
  for (const Host& host : m_hosts) {
    if (host.settingsShown && host.settingsShown()) {
      return false;
    }
  }
  return true;
}

void SettingsSync::takeNow() {
  readState();
  take();
}

QStringList SettingsSync::storedKeys() { return QSettings().allKeys(); }

void SettingsSync::dropNewDefaults(const QStringList& before) {
  const QJsonObject answer = cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("settings_at_default")},
                                              {QStringLiteral("values"), values()},
                                              {QStringLiteral("platform"), settingsPlatform()}});
  const QSet<QString> had(before.cbegin(), before.cend());
  QSettings settings;
  int dropped = 0;
  for (const QString& key : answer.value(QStringLiteral("keys")).toVariant().toStringList()) {
    if (!had.contains(key)) {
      settings.remove(key);
      ++dropped;
    }
  }
  qInfo().noquote() << QStringLiteral("Settings sync: %1 unchanged settings left at their default").arg(dropped);
}

void SettingsSync::take() {
  if (!on()) {
    return;
  }
  if (!mayApply()) {
    m_waiting = true;
    // Said once per wait, and only when changes came: a round that brought
    // none ends here too, and saying it then would leave the wait of the
    // next changes unsaid.
    const bool came = m_state.value(QStringLiteral("waiting")).toInt() > 0;
    if (came && !m_waitTold) {
      qInfo().noquote() << QStringLiteral("Settings sync: changes wait until the open dialog closes");
    }
    m_waitTold = came;
    return;
  }
  m_waiting = false;
  m_waitTold = false;
  const QJsonObject answer = now("settings_sync_take");
  const QJsonObject apply = answer.value(QStringLiteral("apply")).toObject();
  const int files = answer.value(QStringLiteral("files")).toInt();
  if (files > 0) {
    qInfo().noquote() << QStringLiteral("Settings sync: %1 library files taken").arg(files);
  }
  if (apply.isEmpty()) {
    return;
  }
  QMap<QString, QVariant> written;
  for (auto it = apply.constBegin(); it != apply.constEnd(); ++it) {
    written.insert(it.key(), it.value().isNull()    ? QVariant()
                             : it.value().isArray() ? QVariant(it.value().toVariant().toStringList())
                                                    : QVariant(it.value().toString()));
  }
  // The first window writes and applies them; what each other window keeps
  // for itself it reads again.
  QStringList groups;
  bool applied = false;
  const QList<Host> hosts = m_hosts;
  for (const Host& host : hosts) {
    if (!applied && host.apply) {
      groups = host.apply(written);
      applied = true;
    } else if (applied && host.follow) {
      host.follow(groups);
    }
  }
  m_seen = values();
  qInfo().noquote() << QStringLiteral("Settings sync: applied %1").arg(written.keys().join(QStringLiteral(", ")));

  const QStringList refused = answer.value(QStringLiteral("refused")).toVariant().toStringList();
  const QStringList restart = answer.value(QStringLiteral("restart")).toVariant().toStringList();
  if (!refused.isEmpty()) {
    status(tr("“%1” is set by the organization's profile “%2” and stays as it is.")
               .arg(settingName(refused.first()), m_state.value(QStringLiteral("organization")).toString()),
           NoticeLevel::Information);
  } else if (!restart.isEmpty()) {
    status(tr("%n synced setting(s) take effect when MitCad starts again.", nullptr, int(restart.size())),
           NoticeLevel::Information);
  }
  emit changed();
}

void SettingsSync::status(const QString& message, NoticeLevel level) const {
  for (const Host& host : m_hosts) {
    if (host.status) {
      host.status(message, level);
    }
  }
}

// ---------------------------------------------------------------------------
// The page's commands

void SettingsSync::askProfiles(Done done) { ask("settings_sync_profiles", {}, std::move(done)); }

void SettingsSync::askPreview(const QString& profile, const QString& base, bool clearBase, Done done) {
  QJsonObject fields{{QStringLiteral("profile_id"), profile}, {QStringLiteral("clear_base"), clearBase}};
  if (!base.isEmpty()) {
    fields.insert(QStringLiteral("base_id"), base);
  }
  ask("settings_sync_preview", fields, std::move(done));
}

void SettingsSync::startNew(const QString& name, Done done) {
  ask("settings_sync_start", {{QStringLiteral("new_profile"), name}},
      [this, done = std::move(done)](const QJsonObject& answer) {
        if (cloudErrorClass(answer).isEmpty()) {
          qInfo().noquote() << QStringLiteral("Settings sync: started as %1, %2 sent")
                                   .arg(answer.value(QStringLiteral("profile_name")).toString())
                                   .arg(answer.value(QStringLiteral("pushed")).toInt());
          m_rounded.start();
        }
        readState();
        done(answer);
      });
}

void SettingsSync::follow(const QString& profile, Done done) {
  ask("settings_sync_start", {{QStringLiteral("profile_id"), profile}},
      [this, done = std::move(done)](const QJsonObject& answer) {
        if (cloudErrorClass(answer).isEmpty()) {
          qInfo().noquote() << QStringLiteral("Settings sync: follows %1, %2 received")
                                   .arg(answer.value(QStringLiteral("profile_name")).toString())
                                   .arg(answer.value(QStringLiteral("incoming")).toInt());
          m_rounded.start();
        }
        readState();
        done(answer);
      });
}

void SettingsSync::edit(const QString& profile, const QString& action, const QJsonObject& fields, Done done) {
  QJsonObject whole = fields;
  whole.insert(QStringLiteral("profile_id"), profile);
  whole.insert(QStringLiteral("action"), action);
  ask("settings_sync_edit", whole, [this, action, done = std::move(done)](const QJsonObject& answer) {
    if (cloudErrorClass(answer).isEmpty()) {
      qInfo().noquote() << QStringLiteral("Settings sync: profile changed: %1").arg(action);
      if (answer.value(QStringLiteral("followed")).toBool()) {
        // The round that follows is the page's to wait for.
        syncNow(done);
        return;
      }
    }
    done(answer);
  });
}

void SettingsSync::renameComputer(const QString& name, Done done) {
  ask("settings_sync_device", {{QStringLiteral("name"), name}},
      [this, done = std::move(done)](const QJsonObject& answer) {
        readState();
        done(answer);
      });
}

void SettingsSync::setOwnShortcuts(bool own) {
  now("settings_sync_options", {{QStringLiteral("own_shortcuts"), own}});
  readState();
}

void SettingsSync::syncNow(Done done) {
  ask("settings_sync_run", {{QStringLiteral("followed"), true}},
      [this, done = std::move(done)](const QJsonObject& answer) {
        m_rounded.start();
        const QString failure = cloudErrorClass(answer);
        qInfo().noquote() << (failure.isEmpty()
                                  ? QStringLiteral("Settings sync: synced now, %1 sent, %2 received")
                                        .arg(answer.value(QStringLiteral("pushed")).toInt())
                                        .arg(answer.value(QStringLiteral("incoming")).toInt())
                                  : QStringLiteral("Settings sync: synced now: %1").arg(failure));
        readState();
        done(answer);
      });
}

void SettingsSync::stop() {
  now("settings_sync_stop");
  readState();
}

} // namespace mitcad
