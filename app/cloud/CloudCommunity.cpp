// SPDX-License-Identifier: MIT
#include "CloudCommunity.hpp"

#include <utility>

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QFileInfo>
#include <QPointer>
#include <QSettings>
#include <QtLogging>

#include "CloudLibraryData.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The caller whom MitCad Cloud showed the Pro and Enterprise libraries last.
const QString kSubscriberKey = QStringLiteral("libraryBrowser/subscriberLibrariesShown");

QString errorClass(const QJsonObject& answer) {
  return answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("class")).toString();
}

void logFailure(const QJsonObject& answer) {
  const QString cls = errorClass(answer);
  if (!cls.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Cloud community: failed: %1").arg(cls);
  }
}

} // namespace

CloudCommunity::CloudCommunity(Host host, QObject* parent) : QObject(parent), m_host(std::move(host)) {}

bool CloudCommunity::enabled() const { return m_host.enabled && m_host.enabled(); }

bool CloudCommunity::hasAccount() const { return enabled() && m_host.account && m_host.account(); }

QString CloudCommunity::service() const { return m_host.service ? m_host.service() : QString(); }

void CloudCommunity::signIn() {
  if (m_host.signIn) {
    m_host.signIn();
  }
}

void CloudCommunity::send(const QJsonObject& command, Answer done) {
  if (!enabled() || !m_host.run) {
    qInfo().noquote() << QStringLiteral("Cloud community: not sent (MitCad Cloud is off)");
    done(community::offAnswer());
    return;
  }
  m_host.run(command, tellingFetched(command, std::move(done)));
}

CloudCommunity::Answer CloudCommunity::tellingFetched(const QJsonObject& command, Answer done) {
  if (command.value(QStringLiteral("cmd")).toString() != QLatin1String("community_library_fetch")) {
    return done;
  }
  return [self = QPointer<CloudCommunity>(this), done = std::move(done)](const QJsonObject& answer) {
    if (done) {
      done(answer);
    }
    if (self != nullptr && errorClass(answer).isEmpty()) {
      emit self->libraryFetched();
    }
  };
}

void CloudCommunity::command(const QJsonObject& cmd, Answer done) { send(cmd, std::move(done)); }

void CloudCommunity::pictureSignIn(const QString& refused, std::function<void(const QString&)> done) {
  if (!hasAccount()) {
    done(QString());
    return;
  }
  QJsonObject cmd{{QStringLiteral("cmd"), QStringLiteral("picture_sign_in")}, {QStringLiteral("service"), service()}};
  if (!refused.isEmpty()) {
    cmd.insert(QStringLiteral("refused"), refused);
  }
  send(cmd, [done = std::move(done)](const QJsonObject& answer) {
    done(answer.value(QStringLiteral("bearer")).toString());
  });
}

std::function<void()> CloudCommunity::cancellable(const QJsonObject& cmd, Answer done) {
  if (!enabled() || !m_host.runCancellable) {
    send(cmd, std::move(done));
    return {};
  }
  return m_host.runCancellable(cmd, tellingFetched(cmd, std::move(done)));
}

QString CloudCommunity::subscriberCaller() const {
  const QString caller = m_host.caller ? m_host.caller() : QString();
  const QByteArray name = QStringLiteral("%1\n%2").arg(service(), caller).toUtf8();
  return QString::fromLatin1(QCryptographicHash::hash(name, QCryptographicHash::Sha256).toHex());
}

bool CloudCommunity::subscriberLibrariesShown() const {
  return enabled() && QSettings().value(kSubscriberKey).toString() == subscriberCaller();
}

void CloudCommunity::askSubscriberLibraries() {
  if (!enabled()) {
    return;
  }
  const QPointer<CloudCommunity> self = this;
  send(cloudlibrary::groupsCommand(service(), QString()),
       [self, asked = subscriberCaller()](const QJsonObject& answer) {
         // Of an account that signed in or out meanwhile: not this one's.
         if (self == nullptr || self->subscriberCaller() != asked) {
           return;
         }
         logFailure(answer);
         if (errorClass(answer).isEmpty()) {
           self->m_groups = cloudlibrary::readGroups(answer);
           self->m_groupsCaller = asked;
           if (cloudlibrary::readSubscriberLibrariesShown(answer)) {
             QSettings().setValue(kSubscriberKey, asked);
           } else {
             QSettings().remove(kSubscriberKey);
           }
         }
         const bool shown = self->subscriberLibrariesShown();
         qInfo().noquote() << QStringLiteral("Cloud community: Pro and Enterprise libraries %1")
                                  .arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
         emit self->subscriberLibrariesAnswered(shown);
       });
}

QList<cloudlibrary::Group> CloudCommunity::communityGroups() const {
  return enabled() && m_groupsCaller == subscriberCaller() ? m_groups : QList<cloudlibrary::Group>();
}

void CloudCommunity::meta(std::function<void(const community::Meta&, const QString&)> done) {
  send(community::metaCommand(service()), [done = std::move(done)](const QJsonObject& answer) {
    logFailure(answer);
    done(community::readMeta(answer), community::errorText(answer));
  });
}

void CloudCommunity::search(const community::Query& query,
                            std::function<void(const community::Page&, const QString&)> done) {
  if (enabled()) {
    QString line = query.text.trimmed().isEmpty() ? QStringLiteral("all")
                                                  : QStringLiteral("\"%1\"").arg(query.text.trimmed());
    if (!query.category.isEmpty()) {
      line += QStringLiteral(" in %1").arg(query.category);
    }
    if (!query.tags.isEmpty()) {
      line += QStringLiteral(" tagged %1").arg(query.tags.join(QStringLiteral(", ")));
    }
    if (!query.cursor.isEmpty()) {
      line += QStringLiteral(", more");
    }
    qInfo().noquote() << QStringLiteral("Cloud community: search %1").arg(line);
  }
  send(community::searchCommand(service(), query), [done = std::move(done)](const QJsonObject& answer) {
    logFailure(answer);
    done(community::readPage(answer), community::errorText(answer));
  });
}

void CloudCommunity::projects(const community::Query& query,
                              std::function<void(const community::Page&, const QString&)> done) {
  if (enabled()) {
    QString line = query.text.trimmed().isEmpty() ? QStringLiteral("all")
                                                  : QStringLiteral("\"%1\"").arg(query.text.trimmed());
    if (!query.category.isEmpty()) {
      line += QStringLiteral(" in %1").arg(query.category);
    }
    if (query.includeDrafts) {
      line += QStringLiteral(", drafts");
    }
    if (!query.cursor.isEmpty()) {
      line += QStringLiteral(", more");
    }
    qInfo().noquote() << QStringLiteral("Cloud community: projects %1").arg(line);
  }
  send(community::projectsCommand(service(), query), [done = std::move(done)](const QJsonObject& answer) {
    logFailure(answer);
    done(community::readProjectPage(answer), community::errorText(answer));
  });
}

void CloudCommunity::draft(const QString& projectId,
                           std::function<void(const community::Publication&, const QString&)> done) {
  if (enabled()) {
    qInfo().noquote() << QStringLiteral("Cloud community: draft %1").arg(projectId);
  }
  send(community::draftCommand(service(), projectId), [done = std::move(done)](const QJsonObject& answer) {
    logFailure(answer);
    done(community::readDraft(answer), community::errorText(answer));
  });
}

void CloudCommunity::publication(const QString& ref,
                                 std::function<void(const community::Publication&, const QString&)> done) {
  if (enabled()) {
    qInfo().noquote() << QStringLiteral("Cloud community: publication %1").arg(ref);
  }
  send(community::publicationCommand(service(), ref), [done = std::move(done)](const QJsonObject& answer) {
    logFailure(answer);
    done(community::readPublication(answer), community::errorText(answer));
  });
}

void CloudCommunity::picture(const QString& ref, int ord, std::function<void(const QString&)> done) {
  const QString path = community::picturePath(service(), ref, ord);
  keepPicture(community::pictureCommand(service(), ref, ord, path), path, std::move(done));
}

void CloudCommunity::cardPicture(const community::Card& card, std::function<void(const QString&)> done) {
  if (!card.publicationRef.isEmpty() && card.thumbnailOrd >= 0) {
    picture(card.publicationRef, card.thumbnailOrd, std::move(done));
    return;
  }
  const QString path = community::projectPicturePath(service(), card);
  keepPicture(community::projectPictureCommand(service(), card, path), path, std::move(done));
}

void CloudCommunity::keepPicture(const QJsonObject& command, const QString& path,
                                 std::function<void(const QString&)> done) {
  if (path.isEmpty()) {
    done(QString());
    return;
  }
  // Kept on this computer already: no call.
  if (QFileInfo(path).isFile()) {
    done(path);
    return;
  }
  if (!enabled()) {
    done(QString());
    return;
  }
  // Asked for again while it waits or is fetched: told with the first.
  for (QList<PictureJob>* jobs : {&m_pictures, &m_running}) {
    for (PictureJob& job : *jobs) {
      if (job.path == path) {
        job.done << std::move(done);
        return;
      }
    }
  }
  PictureJob job;
  job.command = command;
  job.path = path;
  job.done << std::move(done);
  m_pictures << job;
  nextPicture();
}

void CloudCommunity::nextPicture() {
  while (m_running.size() < kPicturesAtOnce && !m_pictures.isEmpty()) {
    PictureJob job = m_pictures.takeFirst();
    const QString path = job.path;
    m_running << job;
    send(job.command, [this, path](const QJsonObject& answer) {
      QList<std::function<void(const QString&)>> waiting;
      for (int i = 0; i < m_running.size(); ++i) {
        if (m_running.at(i).path == path) {
          waiting = m_running.takeAt(i).done;
          break;
        }
      }
      const bool kept = errorClass(answer).isEmpty() && QFileInfo(path).isFile();
      for (const auto& done : std::as_const(waiting)) {
        done(kept ? path : QString());
      }
      nextPicture();
    });
  }
}

void CloudCommunity::copyToProjects(const community::Publication& publication, const QString& licence,
                                    std::function<void(const QString&)> done) {
  if (enabled()) {
    qInfo().noquote() << QStringLiteral("Cloud community: copying %1").arg(publication.shortId);
  }
  const QString ref = publication.shortId;
  send(community::forkCommand(service(), ref, licence),
       [this, ref, done = std::move(done)](const QJsonObject& answer) {
         const QString error = community::errorText(answer);
         if (!error.isEmpty()) {
           logFailure(answer);
           done(error);
           return;
         }
         const QJsonObject project =
             answer.value(QStringLiteral("fork")).toObject().value(QStringLiteral("project")).toObject();
         const QString id = project.value(QStringLiteral("id")).toString();
         const QString name = project.value(QStringLiteral("name")).toString();
         const QString space = answer.value(QStringLiteral("space_name")).toString();
         const QString folder = m_host.folder ? m_host.folder(space, name, id) : QString();
         if (id.isEmpty() || folder.isEmpty()) {
           done(QCoreApplication::translate("StartCommunity", "MitCad Cloud could not answer this just now."));
           return;
         }
         // The new project as a working copy, then the window's project.
         send(community::openCommand(service(), id, folder), [this, ref, name, done](const QJsonObject& opened) {
           const QString failure = community::errorText(opened);
           if (!failure.isEmpty()) {
             logFailure(opened);
             done(failure);
             return;
           }
           qInfo().noquote() << QStringLiteral("Cloud community: copied %1 into %2").arg(ref, logname::project(name));
           done(QString());
           if (m_host.openWorkingCopy) {
             m_host.openWorkingCopy(opened.value(QStringLiteral("root")).toString());
           }
         });
       });
}

void CloudCommunity::fetchPart(const community::Publication& publication, const QString& licence,
                               std::function<void(const community::Part&, const QString&)> done) {
  fetch(community::partCommand(service(), publication, licence, community::partsFolder()), publication.shortId, false,
        std::move(done));
}

void CloudCommunity::openPart(const community::Publication& publication,
                              std::function<void(const community::Part&, const QString&)> done) {
  fetch(community::openPartCommand(service(), publication.shortId, community::partsFolder()), publication.shortId, true,
        std::move(done));
}

void CloudCommunity::fetch(const QJsonObject& cmd, const QString& ref, bool opening,
                           std::function<void(const community::Part&, const QString&)> done) {
  if (enabled()) {
    qInfo().noquote() << QStringLiteral("Cloud community: fetching part %1").arg(ref);
  }
  if (enabled() && community::partsFolder().isEmpty()) {
    done(community::Part(), QCoreApplication::translate("StartCommunity", "MitCad Cloud could not answer this just now."));
    return;
  }
  send(cmd, [ref, opening, done = std::move(done)](const QJsonObject& answer) {
    const QString error = opening ? community::openErrorText(answer) : community::errorText(answer);
    if (!error.isEmpty()) {
      logFailure(answer);
      done(community::Part(), error);
      return;
    }
    const community::Part part = community::readPart(answer);
    if (!part.read) {
      done(part, QCoreApplication::translate("StartCommunity", "MitCad Cloud could not answer this just now."));
      return;
    }
    qInfo().noquote() << QStringLiteral("Cloud community: part %1 %2")
                             .arg(ref, part.cached ? QStringLiteral("from the cache") : QStringLiteral("fetched"));
    done(part, QString());
  });
}

} // namespace mitcad
