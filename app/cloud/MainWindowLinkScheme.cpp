// SPDX-License-Identifier: MIT
// Whether MitCad Cloud links reach this MitCad, asked at start (mitcad#2450,
// LinkScheme.hpp): once the window shows and no dialog is open, while
// MitCad Cloud is on and Don't ask again was not chosen, the scheme's
// handler is checked; when it is another MitCad or nothing, the question
// "Let MitCad open MitCad Cloud links from web pages?" ("MitCad Cloud links
// open another MitCad. Open them in this one?") with Register, Not Now and
// Don't ask again (links/askScheme, saved as it is ticked). Not Now asks
// again at the next start. Register makes this MitCad the handler; a
// failure is said in the status bar.
//
// Logs: "Links: not asking (MitCad Cloud is off|don't ask again|links open
// this MitCad)", "Links: scheme question: <text>", "Links: don't ask again
// on|off", "Links: answer: register|not now", and LinkScheme.hpp's.
#include "../MainWindow.hpp"

#include <QApplication>
#include <QCheckBox>
#include <QMessageBox>
#include <QPushButton>
#include <QTimer>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "CloudController.hpp"
#include "LinkScheme.hpp"

namespace mitcad {

void MainWindow::askLinkSchemeAtStart() {
  if (!isVisible() || QApplication::activeModalWidget() != nullptr) {
    // The window first, and whatever dialog is open (the recovery's, a
    // link's question) answered.
    QTimer::singleShot(200, this, [this] { askLinkSchemeAtStart(); });
    return;
  }
  const bool cloudOn = m_cloud != nullptr && m_cloud->enabled();
  if (const QString why = links::askBlocker(cloudOn, links::schemeAsk()); !why.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Links: not asking (%1)").arg(why);
    return;
  }
  const links::SchemeLocation location = links::schemeLocation();
  const links::SchemeState state = links::linkSchemeState(location);
  if (const QString why = links::stateBlocker(state); !why.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Links: not asking (%1)").arg(why);
    return;
  }
  QMessageBox box(QMessageBox::Question, links::schemeTitle(), links::schemeQuestion(state), QMessageBox::NoButton,
                  this);
  box.setInformativeText(links::schemeQuestionDetail());
  QPushButton* registerButton = box.addButton(tr("&Register"), QMessageBox::AcceptRole);
  QPushButton* notNow = box.addButton(tr("&Not Now"), QMessageBox::RejectRole);
  box.setDefaultButton(registerButton);
  box.setEscapeButton(notNow);
  auto* never = new QCheckBox(tr("&Don't ask again"));
  never->setObjectName(QStringLiteral("linkSchemeDontAsk"));
  box.setCheckBox(never);
  // Saved at once, whatever the answer.
  connect(never, &QCheckBox::toggled, this, [](bool on) {
    links::setSchemeAsk(!on);
    qInfo().noquote() << QStringLiteral("Links: don't ask again %1").arg(on ? QStringLiteral("on")
                                                                              : QStringLiteral("off"));
  });
  qInfo().noquote() << QStringLiteral("Links: scheme question: %1").arg(box.text());
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() != registerButton) {
    qInfo().noquote() << QStringLiteral("Links: answer: not now");
    return;
  }
  qInfo().noquote() << QStringLiteral("Links: answer: register");
  links::SchemeFailure failure = links::SchemeFailure::Refused;
  if (links::registerLinkScheme(location, &failure)) {
    showStatus(links::registeredText(), NoticeLevel::Success);
  } else {
    showError(links::registerFailedText(failure));
  }
}

} // namespace mitcad
