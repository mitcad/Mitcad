// SPDX-License-Identifier: MIT
// MitCad Cloud tutorial links and courses (mitcad#2401): the lesson a
// `mitcad://cloud/tutorial?publication=<id>[&lesson=<id>]` link names, after
// the core's strict parser, the policy and the one confirmation of
// MainWindowCloudLinks.cpp ("Open the lesson “Your first sketch” from
// MitCad Cloud?", its title and author read from the window's own
// configured service, never from the link):
// 1. its oldest MitCad checked, then the web browser component, offered for
//    download first when it is missing (the course is fetched only once it
//    is there);
// 2. its course installed into the tutorial store (TutorialSources.hpp's
//    tutorialsDirectory(), `_cloud/<course id>`) or brought up to date from
//    the service's package, its hash checked by the core
//    (`tutorial_course_install`, core/cloud/src/tutorial.rs); a download the
//    service gives only to an account signs in first, once;
// 3. the lesson started in an empty design of its own, as a tutorial opened
//    from the Start page is: this window's empty untitled design, else New
//    Design.
// A link's hand-over id (mitcad#2460, MainWindowCloudLinks.cpp) hears
// `opened` when the lesson starts, `failed` when the course or the lesson
// could not be had, `cancelled` when the download's sign-in was not done.
// The Start page tutorials' Sources › Update part (`tutorial_courses_update`,
// tutorials/TutorialChoice.hpp): each course
// from this window's service updated when the service has a newer version,
// removed when it no longer serves it (hidden or deleted), its trust
// (mitcad#2679, tutorials/TutorialSources.hpp) forgotten with it; a newer
// version of a trusted course stays trusted.
//
// Logs (ids only, never in what a person reads): "Cloud link: course <id>
// version <n> installed|updated|unchanged", "Cloud link: course not
// installed: <class>", "Cloud link: the course's download needs an
// account: signing in", "Tutorial: the lesson starts in a design of its
// own" (then openTutorialInDesign's lines), "Tutorials:
// MitCad Cloud course <id>: updated|unchanged|removed|failed|other_service
// (version <n>)", "Tutorials: the courses from MitCad Cloud were not
// updated: <why>".
#include "../MainWindow.hpp"

#include <QJsonArray>
#include <QPointer>
#include <QStringList>
#include <QtLogging>

#include "../tutorials/TutorialSources.hpp"
#include "../webbrowser/BrowserComponent.hpp"
#include "CloudClient.hpp"
#include "CloudController.hpp"

namespace mitcad {

void MainWindow::openLinkTutorial(const QJsonObject& target) {
  const QJsonObject lesson = target.value(QStringLiteral("lesson")).toObject();
  const QString id = lesson.value(QStringLiteral("id")).toString();
  const QString title = target.value(QStringLiteral("title")).toString();
  if (!tutorialRunsHere(id, title, lesson.value(QStringLiteral("min_mitcad")).toString())) {
    qInfo().noquote() << QStringLiteral("Cloud link: not opened: the lesson needs a newer MitCad");
    reportLinkHandoff(target.value(QStringLiteral("handoff")).toString(), QStringLiteral("failed"));
    return;
  }
  // The web browser component first: nothing of the course is fetched
  // while its download is only offered.
  withBrowserComponent(tr("Tutorials"),
                       tr("Tutorials are shown in MitCad's web browser component (the Chromium Embedded Framework "
                          "%1), a download of %2. Download it now?"),
                       [this, target](const BrowserComponentInfo&) {
                         installLinkCourse(target, false);
                         return true;
                       });
}

void MainWindow::installLinkCourse(const QJsonObject& target, bool signedInFirst) {
  const QJsonObject course = target.value(QStringLiteral("course")).toObject();
  const QString publication = course.value(QStringLiteral("id")).toString();
  const QString lessonId = target.value(QStringLiteral("lesson")).toObject().value(QStringLiteral("id")).toString();
  const QString title = target.value(QStringLiteral("title")).toString();
  // The web page's hand-over id, "" none (mitcad#2460).
  const QString handoff = target.value(QStringLiteral("handoff")).toString();
  showHint(tr("Getting the course %1 from MitCad Cloud…").arg(course.value(QStringLiteral("title")).toString()));
  QPointer<MainWindow> self(this);
  m_cloud->runTask(
      {{QStringLiteral("cmd"), QStringLiteral("tutorial_course_install")},
       {QStringLiteral("service"), m_cloud->service()},
       {QStringLiteral("publication"), publication},
       {QStringLiteral("folder"), tutorialsDirectory()}},
      [self, target, publication, lessonId, title, handoff, signedInFirst](const QJsonObject& answer) {
        if (self == nullptr) {
          return;
        }
        if (!cloudErrorClass(answer).isEmpty()) {
          const QString code = answer.value(QStringLiteral("error"))
                                   .toObject()
                                   .value(QStringLiteral("detail"))
                                   .toObject()
                                   .value(QStringLiteral("code"))
                                   .toString();
          if (code == QLatin1String("sign_in_needed") && !signedInFirst) {
            // The service gives the package only to an account.
            qInfo().noquote() << QStringLiteral("Cloud link: the course's download needs an account: signing in");
            self->m_cloud->signIn();
            if (self == nullptr) {
              return;
            }
            if (!self->m_cloud->signedIn()) {
              qInfo().noquote() << QStringLiteral("Cloud link: answer: not signed in");
              self->reportLinkHandoff(handoff, QStringLiteral("cancelled"));
              return;
            }
            self->installLinkCourse(target, true);
            return;
          }
          qInfo().noquote() << QStringLiteral("Cloud link: course not installed: %1").arg(cloudErrorClass(answer));
          self->reportLinkHandoff(handoff, QStringLiteral("failed"));
          self->linkMessage(tr("The course could not be installed: %1").arg(cloudErrorText(answer)), true);
          return;
        }
        const QJsonObject installed = answer.value(QStringLiteral("course")).toObject();
        qInfo().noquote() << QStringLiteral("Cloud link: course %1 version %2 %3")
                                 .arg(publication)
                                 .arg(installed.value(QStringLiteral("version")).toInt())
                                 .arg(answer.value(QStringLiteral("state")).toString());
        for (const QJsonValue& value : installed.value(QStringLiteral("tutorials")).toArray()) {
          const QJsonObject tutorial = value.toObject();
          if (tutorial.value(QStringLiteral("id")).toString() == lessonId) {
            self->reportLinkHandoff(handoff, QStringLiteral("opened"));
            self->startLesson(tutorial.value(QStringLiteral("folder")).toString(),
                              tutorial.value(QStringLiteral("start_path")).toString(), title);
            return;
          }
        }
        qInfo().noquote() << QStringLiteral("Cloud link: the lesson %1 is not in the installed course").arg(lessonId);
        self->reportLinkHandoff(handoff, QStringLiteral("failed"));
        self->linkMessage(tr("The lesson is not in its course as MitCad Cloud gave it."), true);
      });
}

void MainWindow::startLesson(const QString& folder, const QString& page, const QString& title) {
  // As a tutorial started from the Start page (mitcad#2168, mitcad#2311):
  // the web browser component first, then this window's empty design (the
  // Start page left for it) or else a new design; the user's design stays
  // as it is.
  qInfo().noquote() << QStringLiteral("Tutorial: the lesson starts in a design of its own");
  openTutorialInDesign(folder, page, title);
}

void MainWindow::updateCloudTutorials(const std::function<void(const QString& note)>& done) {
  if (m_cloud == nullptr || !m_cloud->enabled()) {
    // Installed courses stay as they are while MitCad Cloud is off.
    qInfo().noquote() << QStringLiteral("Tutorials: the courses from MitCad Cloud were not updated: MitCad Cloud is off");
    done(QString());
    return;
  }
  const std::function<void(const QString&)> finish = done;
  const QString service = m_cloud->service();
  m_cloud->runTask({{QStringLiteral("cmd"), QStringLiteral("tutorial_courses_update")},
                    {QStringLiteral("service"), service},
                    {QStringLiteral("folder"), tutorialsDirectory()}},
                   [finish, service](const QJsonObject& answer) {
                     if (!cloudErrorClass(answer).isEmpty()) {
                       qInfo().noquote()
                           << QStringLiteral("Tutorials: the courses from MitCad Cloud were not updated: %1")
                                  .arg(cloudErrorClass(answer));
                       finish(tr("The courses from MitCad Cloud could not be updated: %1")
                                  .arg(cloudErrorText(answer)));
                       return;
                     }
                     QStringList removed;
                     QStringList failed;
                     bool signInNeeded = false;
                     for (const QJsonValue& value : answer.value(QStringLiteral("courses")).toArray()) {
                       const QJsonObject course = value.toObject();
                       const QString state = course.value(QStringLiteral("state")).toString();
                       const QString title = course.value(QStringLiteral("title")).toString();
                       qInfo().noquote() << QStringLiteral("Tutorials: MitCad Cloud course %1: %2 (version %3)")
                                                .arg(course.value(QStringLiteral("publication")).toString(), state)
                                                .arg(course.value(QStringLiteral("version")).toInt());
                       if (state == QLatin1String("removed")) {
                         removed << title;
                         // Its trust goes with it (mitcad#2679): installed
                         // again, it is asked about again.
                         forgetCloudCourse(service, course.value(QStringLiteral("publication")).toString());
                       } else if (state == QLatin1String("failed")) {
                         failed << title;
                         signInNeeded = signInNeeded || course.value(QStringLiteral("error"))
                                                                .toObject()
                                                                .value(QStringLiteral("class"))
                                                                .toString() == QLatin1String("signed_out");
                       }
                     }
                     QStringList notes;
                     if (!removed.isEmpty()) {
                       notes << tr("No longer in MitCad Cloud, so removed: %1").arg(removed.join(QStringLiteral(", ")));
                     }
                     if (!failed.isEmpty()) {
                       notes << (signInNeeded ? tr("Sign in to MitCad Cloud to update: %1")
                                              : tr("Could not be updated from MitCad Cloud: %1"))
                                    .arg(failed.join(QStringLiteral(", ")));
                     }
                     finish(notes.join(QLatin1Char('\n')));
                   });
}

} // namespace mitcad
