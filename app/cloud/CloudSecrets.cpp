// SPDX-License-Identifier: MIT
#include "CloudSecrets.hpp"

#include <memory>
#include <utility>

#include <QObject>
#include <QPointer>
#include <QtLogging>

#include <qtkeychain/keychain.h>

#include "../files/RemoteTask.hpp"
#include "../framework/AppSettings.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

SecretKeeper& testKeeper() {
  static SecretKeeper keeper;
  return keeper;
}

// The system's keychain.
void keepInKeychain(const QString& entry, const QString& text, const SecretAnswered& answered) {
  const bool erase = text.isEmpty();
  QKeychain::Job* job = nullptr;
  if (erase) {
    job = new QKeychain::DeletePasswordJob(cloudKeychainService());
  } else {
    auto* writing = new QKeychain::WritePasswordJob(cloudKeychainService());
    writing->setTextData(text);
    job = writing;
  }
  job->setAutoDelete(true);
  job->setInsecureFallback(false);
  job->setKey(entry);
  QObject::connect(job, &QKeychain::Job::finished, job, [erase, answered](QKeychain::Job* ended) {
    if (ended->error() == QKeychain::NoError || (erase && ended->error() == QKeychain::EntryNotFound)) {
      answered(QString());
      return;
    }
    const QString error = ended->errorString();
    answered(error.isEmpty() ? QStringLiteral("error %1").arg(static_cast<int>(ended->error())) : error);
  });
  job->start();
}

} // namespace

QString cloudKeychainService() { return keychainServiceName(QStringLiteral("MitCad Cloud")); }

void keepSecret(const QString& service, CloudSecret secret, const QString& text, QObject* context,
                SecretAnswered answered) {
  // Shared by the callback's copies; let go too when the callback goes
  // without having run.
  const auto hold = std::make_shared<RemoteTask::EndHold>();
  const QPointer<QObject> listener(context);
  const SecretAnswered ended = [hold, listener, anyway = context == nullptr,
                                answered = std::move(answered)](const QString& error) {
    if (!error.isEmpty()) {
      qWarning().noquote() << QStringLiteral("Cloud: keychain: %1").arg(logname::text(error));
    }
    if (answered && (anyway || listener != nullptr)) {
      answered(error);
    }
    hold->release();
  };
  const QString entry = cloudKeychainEntry(service, secret);
  if (testKeeper()) {
    testKeeper()(entry, text, ended);
    return;
  }
  keepInKeychain(entry, text, ended);
}

void setSecretKeeperForTests(SecretKeeper keeper) { testKeeper() = std::move(keeper); }

} // namespace mitcad
