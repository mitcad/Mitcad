// SPDX-License-Identifier: MIT
// Insert from Community in the window (mitcad#2360, CommunityPart.hpp): the
// part chosen in Insert from Community's window (CommunityInsertDialog.hpp,
// mitcad#4070; a tab of Browse Components before) is fetched into this
// computer's cache of Community parts (CloudCommunity::fetchPart: a fork
// into the account's own projects that is reused, the fork's files
// downloaded once) and inserted into the open design as a linked
// component, as Insert Component links a design: copied into the project's
// parts folder first when a link to the cache would not be followed when
// the design opens again (insert_component's copy_into_project), linked by
// its path when the design is not saved yet. Its component keeps where it
// came from, its license and the attribution the license asks for in the
// property set "Community", and the insert is one undo step ("Insert
// Planetary gear set from the Community"). Nothing is sent while MitCad
// Cloud is off.
//
// Logs: "Insert from Community: fetching p1", "Inserted component
// planetary-gear-set (linked) from the Community p1, license CC-BY-4.0",
// "Insert from Community properties of planetary-gear-set: Title, Author,
// License, Attribution, …", "Insert from Community: not inserted, the
// design changed while fetching", "Insert from Community: MitCad Cloud is
// off".
#include "../MainWindow.hpp"

#include <exception>
#include <optional>

#include <QFileInfo>
#include <QJsonArray>
#include <QJsonValue>
#include <QPointer>
#include <QStringList>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "CloudCommunity.hpp"
#include "CloudController.hpp"
#include "CommunityData.hpp"
#include "CommunityInsertDialog.hpp"
#include "CommunityPart.hpp"

namespace mitcad {

void MainWindow::insertFromCommunity() {
  if (m_cloud == nullptr || !m_cloud->enabled()) {
    qInfo().noquote() << QStringLiteral("Insert from Community: MitCad Cloud is off");
    showHint(tr("MitCad Cloud is off: the account indicator's Turn on MitCad Cloud… connects it"));
    return;
  }
  if (!canChangeModel()) {
    return;
  }
  CommunityInsertDialog dialog(m_cloud->community(), this);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  if (const std::optional<CommunityInsertDialog::Choice> part = dialog.choice()) {
    insertCommunityPart(part->publication, part->meta, part->licence, part->design);
  }
}

void MainWindow::insertCommunityPart(const community::Publication& publication, const community::Meta& meta,
                                     const QString& licence, const QString& design) {
  if (m_cloud == nullptr || !m_cloud->enabled()) {
    showHint(tr("MitCad Cloud is off: the account indicator's Turn on MitCad Cloud… connects it"));
    return;
  }
  if (!canChangeModel()) {
    return;
  }
  const QString designBefore = designId();
  const QString title = publication.title;
  qInfo().noquote() << QStringLiteral("Insert from Community: fetching %1").arg(publication.shortId);
  showHint(tr("Getting %1 from the Community…").arg(title));
  QPointer<MainWindow> self(this);
  m_cloud->community()->fetchPart(publication, licence, [self, designBefore, meta, design, title](
                                                            const community::Part& part, const QString& error) {
    if (self == nullptr) {
      return;
    }
    // A model job may run as the part arrives (mitcad#6114).
    afterEventWhenReadable(*self, self, [self, designBefore, meta, design, title, part, error] {
      if (!error.isEmpty()) {
        self->showError(tr("Could not insert %1 from the Community: %2").arg(title, error));
        return;
      }
      // Another design in the window meanwhile: the part stays in the cache.
      if (self->designId() != designBefore || !self->canChangeModel()) {
        qInfo().noquote() << QStringLiteral("Insert from Community: not inserted, the design changed while fetching");
        self->showHint(tr("%1 is ready on this computer; the design changed meanwhile, so insert it again.").arg(title));
        return;
      }
      const QString path = QFileInfo(community::partDesign(part, design)).absoluteFilePath();
      const QString base = self->m_filePath.isEmpty() ? QString() : QFileInfo(self->m_filePath).absolutePath();
      QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("insert_component")},
                          {QStringLiteral("path"), path},
                          {QStringLiteral("link"), true},
                          // The first in an empty component grounded as the
                          // base (mitcad#5831).
                          {QStringLiteral("ground_first"), true}};
      if (!base.isEmpty()) {
        command.insert(QStringLiteral("base"), base);
        // The cache is outside the project: a link to it would not be
        // followed when the design opens again, so the part is copied into
        // the project's parts folder and that copy linked (mitcad#1719).
        try {
          const QJsonObject check = self->queryObject({{QStringLiteral("query"), QStringLiteral("link_check")},
                                                       {QStringLiteral("path"), path},
                                                       {QStringLiteral("base"), base}});
          if (check.value(QStringLiteral("followed")) == QJsonValue(false)) {
            command.insert(QStringLiteral("copy_into_project"), true);
          }
        } catch (const std::exception& e) {
          qWarning().noquote() << QStringLiteral("Insert from Community: the link not checked: %1").arg(errorText(e));
        }
      }
      const int depth = self->undoDepth();
      QJsonObject result;
      if (!self->runModelCommand(command, &result)) {
        return;
      }
      const QString component = result.value(QStringLiteral("component")).toString();
      const QString name = result.value(QStringLiteral("name")).toString();
      // Where it came from, its license and attribution: the component's
      // properties, in the same undo step.
      const QJsonArray properties = community::propertyCommands(component, part, meta);
      bool kept = !component.isEmpty();
      QStringList keys;
      for (const QJsonValue& value : properties) {
        if (!kept) {
          break;
        }
        kept = self->runCommand(value.toObject());
        keys << value.toObject().value(QStringLiteral("key")).toString();
      }
      if (!kept) {
        const QString reason = self->lastError();
        for (int guard = 0; guard < properties.size() + 2 && self->undoDepth() > depth; ++guard) {
          self->runCommand({{QStringLiteral("cmd"), QStringLiteral("undo")}});
        }
        self->refreshScene();
        self->showError(tr("Could not keep the license of %1 with it, so it is not inserted: %2").arg(title, reason));
        return;
      }
      if (self->undoDepth() > depth + 1) {
        self->runCommand({{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                          {QStringLiteral("depth"), depth},
                          {QStringLiteral("label"), community::insertLabel(part)}});
      }
      self->updateActions();
      qInfo().noquote() << QStringLiteral("Inserted component %1 (linked%2) from the Community %3, license %4")
                               .arg(name,
                                    command.contains(QStringLiteral("copy_into_project"))
                                        ? QStringLiteral(", copied into the project")
                                        : QString(),
                                    part.shortId, part.licence.isEmpty() ? QStringLiteral("none") : part.licence);
      qInfo().noquote() << QStringLiteral("Insert from Community properties of %1: %2")
                               .arg(name, keys.join(QStringLiteral(", ")));
      self->showStatus(
          tr("Inserted %1 from the Community, linked; its license and attribution are in the component's properties.")
              .arg(title),
          NoticeLevel::Information);
      self->m_viewer->fitAll();
    });
  });
}

} // namespace mitcad
