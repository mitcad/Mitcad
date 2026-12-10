// SPDX-License-Identifier: MIT
// The Library Manager and Submit to Community Library in the main window
// (mitcad#2776, app/COMMANDS.md "Library Manager"): Library Manager… on
// Manage › Libraries and in Tools › Libraries (it reaches the user's own
// libraries from the open design, and works with none open), Submit to
// Community Library… in Tools › Libraries only (it acts on a library, not
// on the design). (A Community library's component is got in Insert from
// Library since mitcad#4070, LibraryDialogs.hpp.)
#include "../MainWindow.hpp"

#include <QJsonArray>
#include <QTimer>
#include <QtLogging>

#include "../cloud/CloudCommunity.hpp"
#include "../cloud/CloudController.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../library/LibraryManager.hpp"
#include "Libraries.hpp"
#include "LibraryDialogs.hpp"

namespace mitcad {

void MainWindow::registerLibraryManagerCommands() {
  CommandDef manager;
  manager.id = QStringLiteral("tools.library_manager");
  manager.name = tr("Library Manager…");
  manager.icon = QStringLiteral("library");
  manager.tooltip = tr("Puts your own libraries together: components, their groups and details");
  manager.kind = CommandDef::Kind::Action;
  manager.mode = CommandDef::Mode::Any;
  manager.keywords = {QStringLiteral("library"),   QStringLiteral("libraries"), QStringLiteral("my library"),
                      QStringLiteral("groups"),    QStringLiteral("category"),  QStringLiteral("metadata"),
                      QStringLiteral("community"), QStringLiteral("manifest")};
  manager.run = [this] { showLibraryManager(false); };
  m_registry->add(manager);
  CommandDef submit;
  submit.id = QStringLiteral("tools.submit_community_library");
  submit.name = tr("Submit to Community Library…");
  submit.icon = QStringLiteral("library");
  submit.tooltip = tr("Sends a library of your own to the MitCad Cloud Community library for review");
  submit.kind = CommandDef::Kind::Action;
  submit.mode = CommandDef::Mode::Any;
  submit.keywords = {QStringLiteral("community library"), QStringLiteral("share"), QStringLiteral("publish"),
                     QStringLiteral("review"), QStringLiteral("mitcad cloud"), QStringLiteral("library")};
  submit.run = [this] { showLibraryManager(true); };
  m_registry->add(submit);
}

void MainWindow::showLibraryManager(bool submit, const QString& libraryDir, QWidget* parent) {
  LibraryManagerDialog::Context context;
  context.libraryDir = libraryDir;
  context.hasDesign = hasDesign();
  context.designPath = hasDesign() ? documentFilePath() : QString();
  context.cloud = m_cloud != nullptr && m_cloud->enabled() ? m_cloud->community() : nullptr;
  if (hasDesign()) {
    // The libraries of the design's components; those that are not the
    // user's own named for people.
    const QStringList own = ownLibraryIds();
    const QJsonArray parts =
        queryObject({{QStringLiteral("query"), QStringLiteral("library_parts")}}).value(QStringLiteral("parts")).toArray();
    for (const QJsonValue& value : parts) {
      const QJsonObject library = value.toObject().value(QStringLiteral("library")).toObject();
      const QString id = str(library, "library");
      if (id.isEmpty() || context.designLibraryIds.contains(id)) {
        continue;
      }
      context.designLibraryIds << id;
      if (own.contains(id)) {
        continue;
      }
      const QJsonObject shown = libraryCommand({{QStringLiteral("cmd"), QStringLiteral("library_show")},
                                                {QStringLiteral("url"), str(library, "url")},
                                                {QStringLiteral("id"), id}});
      const QString name = shown.value(QStringLiteral("manifest")).toObject().value(QStringLiteral("name")).toString();
      context.designLibraryNames << (name.isEmpty() ? id : name);
    }
  }
  LibraryManagerDialog dialog(context, parent != nullptr ? parent : this);
  prepareModal(&dialog);
  if (submit) {
    // Submit to Community Library… opens the manager on the library and its
    // Submit dialog at once.
    QTimer::singleShot(0, &dialog, [&dialog] { dialog.submit(); });
  }
  execDialog(&dialog);
}

} // namespace mitcad
