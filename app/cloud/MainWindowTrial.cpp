// SPDX-License-Identifier: MIT
// A trial version's channel in MitCad Cloud (mitcad#5973,
// update/UpdateControllerTrial.cpp): the update belongs to the
// application, the sign-in to the windows' CloudControllers, so the
// channel's commands run through the active design window's.
#include "../MainWindow.hpp"

#include <functional>
#include <memory>
#include <utility>

#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include "../WindowManager.hpp"
#include "../update/TrialCloud.hpp"
#include "../update/UpdateController.hpp"
#include "CloudConsent.hpp"
#include "CloudController.hpp"

namespace mitcad {
namespace {

using Answer = std::function<void(const QJsonObject& answer)>;

// The answer given once: by the command, or by the window that closed
// before it came.
struct Once {
  explicit Once(Answer answer) : done(std::move(answer)) {}

  void give(const QJsonObject& answer) {
    const Answer call = std::exchange(done, Answer());
    if (call) {
      call(answer);
    }
  }

  Answer done;
};

QJsonObject failure(const QString& message) {
  return QJsonObject{{QStringLiteral("error"), QJsonObject{{QStringLiteral("class"), QStringLiteral("other")},
                                                           {QStringLiteral("message"), message},
                                                           {QStringLiteral("detail"), QJsonValue()}}}};
}

void runTrialCommand(CloudController* cloud, QJsonObject command, const std::shared_ptr<Once>& once) {
  if (!cloud->enabled()) {
    // Off is not signed in: Sign In turns it on.
    once->give(QJsonObject{{QStringLiteral("state"), QStringLiteral("signed_out")}});
    return;
  }
  command.insert(QStringLiteral("service"), cloud->service());
  cloud->runTask(command, [once](const QJsonObject& answer) { once->give(answer); });
}

} // namespace

TrialCloud MainWindow::trialCloud() {
  const auto active = []() -> CloudController* {
    const WindowManager* manager = WindowManager::instance();
    const MainWindow* window = manager != nullptr ? manager->activeWindow() : nullptr;
    return window != nullptr ? window->m_cloud : nullptr;
  };
  TrialCloud channel;
  channel.run = [active](const QJsonObject& command, Answer done) {
    const auto once = std::make_shared<Once>(std::move(done));
    if (!cloudAvailable()) {
      once->give(failure(tr("MitCad Cloud is not available on this computer.")));
      return;
    }
    CloudController* cloud = active();
    if (cloud == nullptr) {
      once->give(failure(tr("No window is open to sign in to MitCad Cloud with.")));
      return;
    }
    UpdateController* updates = &UpdateController::application();
    QObject::connect(cloud, &QObject::destroyed, updates,
                     [once] { once->give(failure(tr("The window that asked MitCad Cloud was closed."))); });
    if (!cloud->resumingSignIn()) {
      runTrialCommand(cloud, command, once);
      return;
    }
    // The sign-in kept in the keychain is still being resumed.
    QObject::connect(
        cloud, &CloudController::resumeEnded, updates,
        [cloud, command, once] {
          if (once->done) {
            runTrialCommand(cloud, command, once);
          }
        },
        Qt::SingleShotConnection);
  };
  channel.signIn = [active] {
    CloudController* cloud = cloudAvailable() ? active() : nullptr;
    if (cloud == nullptr) {
      return false;
    }
    if (!cloud->signedInThisRun()) {
      cloud->signIn();
    }
    return cloud->signedIn();
  };
  return channel;
}

} // namespace mitcad
