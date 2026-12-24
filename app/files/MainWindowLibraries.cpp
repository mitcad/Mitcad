// SPDX-License-Identifier: MIT
// Component libraries in the main window (mitcad#64, mitcad#63): Insert
// from Library (the Assemble group), and Tools > Libraries (mitcad#1250),
// grouped: Insert from Library... (mitcad#4070: one window of library
// components, Browse Components... of mitcad#1283 before; Community Library
// opens it with the Source Community; Insert from Community has a window
// of its own, cloud/CommunityInsertDialog.hpp); Components in
// This Design... (versions, sizes, updates, the parts list) and Publish to
// Library...; Material, Printer and Process Library... (the print managers
// on My library, also without a design); Library Sources... (which
// component libraries to use).
#include "../MainWindow.hpp"

#include <exception>

#include <QFileInfo>
#include <QJsonArray>
#include <QMenu>
#include <QStringList>
#include <QtLogging>

#include "../browser/BrowserController.hpp"
#include "../cloud/CloudConsent.hpp"
#include "../cloud/CloudController.hpp"
#include "../cloud/CloudLibraryData.hpp"
#include "../commands/EditOptionsCommand.hpp"
#include "../commands/MountCommands.hpp"
#include "../framework/CommandRegistry.hpp"
#include "ThreadLibraryDialog.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/ModelMessages.hpp"
#include "../library/MountFrames.hpp"
#include "../library/UsedParts.hpp"
#include "Libraries.hpp"
#include "LibraryAutoUpdate.hpp"
#include "LibraryDialogs.hpp"

namespace mitcad {

void MainWindow::registerLibraryCommands() {
  configureLibraries();
  // Place Part (mitcad#525): a part with mount frames placed by one.
  m_mountPart = std::make_shared<MountPart>();
  registerMountCommands(*m_registry, *this, m_mountPart);
  // Edit Options as a tool card (mitcad#2778): opened from the Browser.
  m_optionsCard = std::make_shared<EditOptionsCard>();
  registerEditOptionsCommand(*m_registry, *this, m_optionsCard);
  const auto def = [](const char* id, const QString& name, const char* icon, const QString& tooltip,
                      std::function<void()> run) {
    CommandDef d;
    d.id = QString::fromLatin1(id);
    d.name = name;
    d.icon = QString::fromLatin1(icon);
    d.tooltip = tooltip;
    d.kind = CommandDef::Kind::Action;
    d.mode = CommandDef::Mode::Any;
    d.run = std::move(run);
    return d;
  };
  // Insert from Library (mitcad#4070): the Assemble group's button, its
  // shortcut and scripts keep this id.
  CommandDef insert = def("insert.library_component", tr("Insert from Library"), "insert-library",
                          tr("Places a library component, linked or as a copy"),
                          [this] { browseComponents(false); });
  insert.mode = CommandDef::Mode::Model;
  insert.keywords = {QStringLiteral("library"), QStringLiteral("fastener"), QStringLiteral("screw"),
                     QStringLiteral("bolt"), QStringLiteral("nut"), QStringLiteral("washer"),
                     QStringLiteral("standard part"), QStringLiteral("iso")};
  m_registry->add(insert);
  // The same window as Tools › Libraries' first entry (mitcad#4070; Browse
  // Components… of mitcad#1283 and GitHub #136 before, the id and the old
  // name as a keyword kept).
  CommandDef browse = def("tools.browse_components", tr("Insert from Library…"), "insert-library",
                          tr("Finds, gets and inserts library components, installed or from the Community"),
                          [this] { browseComponents(false); });
  browse.mode = CommandDef::Mode::Model;
  browse.keywords = {QStringLiteral("library"),       QStringLiteral("insert from library"),
                     QStringLiteral("community"),     QStringLiteral("community library"),
                     QStringLiteral("favorites"),     QStringLiteral("get library"),
                     QStringLiteral("download"),      QStringLiteral("fastener"),
                     QStringLiteral("standard part"), QStringLiteral("components"),
                     QStringLiteral("browse components")};
  m_registry->add(browse);
  // Named for what it shows, this design's library components (mitcad#1250:
  // once Library Components…, the id and the old name as a keyword kept).
  CommandDef parts = def("tools.library_parts", tr("Components in This Design…"), "parts-list",
                         tr("The design's library components: versions, sizes, updates, bill of materials"),
                         [this] { showLibraryParts(); });
  parts.keywords = {QStringLiteral("library components"), QStringLiteral("update library"),
                    QStringLiteral("bill of materials"), QStringLiteral("bom"), QStringLiteral("parts"),
                    QStringLiteral("license"), QStringLiteral("licence"), QStringLiteral("attribution")};
  m_registry->add(parts);
  // Which component libraries to use (mitcad#1250: once Libraries…, the id
  // and the old name as a keyword kept).
  CommandDef libraries = def("tools.libraries", tr("Library Sources…"), "library",
                             tr("The component libraries to use; fetch them"),
                             [this] { manageLibraries(); });
  libraries.keywords = {QStringLiteral("libraries"), QStringLiteral("library"), QStringLiteral("fetch"),
                        QStringLiteral("git"), QStringLiteral("sources")};
  m_registry->add(libraries);
  // Insert from Library with the Source Community (mitcad#4070): not in
  // the menu, the id kept for shortcuts, scripts and the command search.
  CommandDef community = def("tools.community_library", tr("Community Library…"), "library",
                             tr("Finds and inserts components of the MitCad Cloud Community library"),
                             [this] { browseComponents(true); });
  community.keywords = {QStringLiteral("community"), QStringLiteral("share"), QStringLiteral("download"),
                        QStringLiteral("library")};
  m_registry->add(community);
  CommandDef publish = def("tools.publish_library", tr("Publish to Library…"), "library",
                           tr("Adds this design to a library of your own and helps to publish it"),
                           [this] { publishToLibrary(); });
  publish.keywords = {QStringLiteral("share"), QStringLiteral("publish"), QStringLiteral("library"),
                      QStringLiteral("community")};
  m_registry->add(publish);
  // The print managers on My library (mitcad#1250, GitHub #132): also with
  // no design open, where they work on the libraries alone (mitcad#1135),
  // and in a sketch; with a design as the Make tab's buttons, the group of
  // My library in sight and the place New and Import offer first.
  const auto library = [this, &def](const char* id, const QString& name, const char* icon, const QString& tooltip,
                                    const QString& kind, const QStringList& keywords) {
    CommandDef entry = def(id, name, icon, tooltip, [this, kind] {
      if (m_controller != nullptr) {
        m_controller->openLibrary(kind);
      }
    });
    entry.keywords = keywords;
    entry.keywords << QStringLiteral("my library") << QStringLiteral("library");
    entry.enabled = [this] { return m_controller != nullptr; };
    m_registry->add(entry);
  };
  library("tools.material_library", tr("Material Library…"), "material",
          tr("Your own materials: create, edit, import and delete them"), QStringLiteral("material"),
          {QStringLiteral("material"), QStringLiteral("filament"), QStringLiteral("density"),
           QStringLiteral("physical material")});
  library("tools.printer_library", tr("Printer Library…"), "print-settings",
          tr("Your own printers: create, edit, import and delete them"), QStringLiteral("printer"),
          {QStringLiteral("printer"), QStringLiteral("print"), QStringLiteral("slicer"), QStringLiteral("profile"),
           QStringLiteral("nozzle")});
  library("tools.process_library", tr("Process Library…"), "print-process",
          tr("Your own print processes: create, edit, import and delete them"), QStringLiteral("process"),
          {QStringLiteral("process"), QStringLiteral("print"), QStringLiteral("slicer"), QStringLiteral("profile"),
           QStringLiteral("layer height"), QStringLiteral("infill")});
  // The Library Manager and Submit to Community Library (mitcad#2776,
  // files/MainWindowLibraryManager.cpp).
  registerLibraryManagerCommands();
  // Thread Library… (mitcad#4520): thread sizes of one's own in My library
  // and This project, one window, raised again when it is open.
  CommandDef threads = def("tools.thread_library", tr("Thread Library…"), "thread",
                           tr("Your own thread sizes: create, edit, import, export and update them"), [this] {
                             auto* open = findChild<ThreadLibraryDialog*>(QStringLiteral("threadLibrary"));
                             if (open == nullptr) {
                               open = new ThreadLibraryDialog(
                                   *this, [this](const QJsonObject& request) { return queryOrError(request); }, this);
                               open->setAttribute(Qt::WA_DeleteOnClose);
                             } else {
                               open->refresh();
                             }
                             open->show();
                             open->raise();
                             open->activateWindow();
                           });
  threads.keywords = {QStringLiteral("thread"), QStringLiteral("threads"), QStringLiteral("thread size"),
                      QStringLiteral("my library"), QStringLiteral("library")};
  threads.enabled = [this] { return m_controller != nullptr; };
  m_registry->add(threads);
}

void MainWindow::updateLibrariesAtStart() {
  LibraryAutoUpdate& update = LibraryAutoUpdate::instance();
  // Only a short note in the status bar: a failure was logged by the fetch,
  // and none of this opens a dialog.
  connect(&update, &LibraryAutoUpdate::finished, this, [this](const QString& message) {
    if (!message.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Library auto-update: %1").arg(message);
      showHint(message);
    }
  });
  update.start();
}

void MainWindow::prepareLibraryMenuActions() {
  // Tools › Libraries (the command layout's, mitcad#1951; grouped since
  // mitcad#1250): what to place, this design's components and publishing,
  // the print libraries, then where the libraries come from. Insert from
  // Library… (mitcad#4070, Browse Components… of mitcad#1283 before) is
  // the one entry to place: the Assemble group's Insert from Library and
  // Community Library open the same window from the ribbon, the shortcuts
  // and the command search. Their texts with the menu's underlined letters.
  const std::pair<const char*, QString> entries[] = {
      {"tools.browse_components", tr("&Insert from Library…")},
      {"tools.library_parts", tr("Components in This &Design…")},
      {"tools.publish_library", tr("P&ublish to Library…")},
      {"tools.library_manager", tr("Library Ma&nager…")},
      {"tools.submit_community_library", tr("Submit to &Community Library…")},
      {"tools.material_library", tr("&Material Library…")},
      {"tools.thread_library", tr("Thr&ead Library…")},
      {"tools.symbol_library", tr("S&ymbol Library…")},
      {"tools.printer_library", tr("P&rinter Library…")},
      {"tools.process_library", tr("Pr&ocess Library…")},
      // The CNC machines and their tools (mitcad#2839).
      {"tools.cam_machine_library", tr("Mac&hine Library…")},
      // Standard tool libraries and tool cribs.
      {"tools.cam_tool_library", tr("&Tool Library…")},
      {"tools.libraries", tr("Library &Sources…")}};
  for (const auto& [id, text] : entries) {
    if (QAction* action = m_registry->action(QString::fromLatin1(id))) {
      action->setText(text);
    }
  }
}

void MainWindow::logLibraryMenu(QMenu* menu) {
  // For the UI tests: the entries as the menu opens, `-` a separator.
  connect(menu, &QMenu::aboutToShow, this, [menu] {
    QStringList shown;
    for (const QAction* entry : menu->actions()) {
      // A hidden entry is not in the menu (MitCad Cloud's while it is not
      // available, mitcad#2988).
      if (!entry->isSeparator() && !entry->isVisible()) {
        continue;
      }
      shown << (entry->isSeparator() ? QStringLiteral("-") : entry->text().remove(QLatin1Char('&')));
    }
    qDebug().noquote() << QStringLiteral("Libraries menu: %1").arg(shown.join(QStringLiteral(" | ")));
  });
}

void MainWindow::browseComponents(bool community, const cloudlibrary::LinkedComponent* linked) {
  if (!canChangeModel()) {
    return;
  }
  // What was selected before the command (mitcad#1197): Place Component's
  // Place On where it takes it (a hole's rim or round face, an axis, a
  // flat face or a plane).
  const Selection before = m_selection;
  // The Community library's components only while MitCad Cloud is on
  // (mitcad#2776); Community Library opens with the Source Community, which
  // is All sources while it is off (mitcad#4070).
  CloudCommunity* cloudCommunity = m_cloud != nullptr && m_cloud->enabled() ? m_cloud->community() : nullptr;
  if (community && cloudCommunity == nullptr) {
    qInfo().noquote() << QStringLiteral("Community Library: MitCad Cloud is off, all sources shown");
  }
  // A library design's form (mitcad#2691): asked of this design's model,
  // which reads the library design in the values tried; given before the
  // browser selects its first component.
  LibraryBrowser browser(
      this, cloudCommunity,
      [this](const QJsonObject& query) {
        try {
          return model().queryObject(query);
        } catch (const std::exception& error) {
          return QJsonObject{
              {QStringLiteral("error"), QJsonObject{{QStringLiteral("message"), modelMessage(error.what())}}}};
        }
      },
      community ? QStringLiteral("community") : QString(), linked);
  // The picker's In this design (mitcad#418).
  browser.setUsedParts(usedLibraryParts(model()));
  prepareModal(&browser);
  if (execDialog(&browser) != QDialog::Accepted) {
    return;
  }
  if (!browser.choice()) {
    return;
  }
  const LibraryChoice choice = *browser.choice();
  QJsonObject library{{QStringLiteral("id"), choice.library},
                      {QStringLiteral("url"), choice.url},
                      {QStringLiteral("rev"), choice.rev},
                      {QStringLiteral("component"), choice.component}};
  if (!choice.config.isEmpty()) {
    library.insert(QStringLiteral("config"), choice.config);
  }
  // The Standard filter's standard names the part (mitcad#949).
  if (!choice.standard.isEmpty()) {
    library.insert(QStringLiteral("standard"), choice.standard);
  }
  // One part of a design of several parts alone (mitcad#2947); without,
  // every part (`together` in the answer). Place Part offers its frames only.
  if (!choice.part.isEmpty()) {
    library.insert(QStringLiteral("part"), choice.part);
    qInfo().noquote() << QStringLiteral("Insert from Library: %1/%2, the part %3 (%4) alone")
                             .arg(choice.library, choice.component, choice.part, choice.partName);
  }
  // A part with mount frames (mitcad#525): Place Part, where a click snaps a
  // frame to a face, a hole or a grid and Enter drops it in as below. The
  // selection made before is its Place On when it takes it, the part shown
  // there at once (mitcad#1197).
  const QVector<MountFrameInfo> frames = mountFramesOf(choice.mounts);
  if (insertPlacesByFrames(choice.mounts)) {
    MountPart chosen;
    chosen.library = library;
    // A part alone is named as its component will be: the whole, then the
    // part.
    chosen.name = choice.partName.isEmpty() ? choice.name : QStringLiteral("%1 %2").arg(choice.name, choice.partName);
    chosen.version = choice.version;
    chosen.license = choice.license;
    chosen.link = choice.link;
    chosen.frames = choice.mounts;
    chosen.parameters = choice.parameters;
    // Where the card's options start (mitcad#2778): the picker's choice.
    chosen.table = choice.table;
    chosen.formConfig = choice.formConfig;
    chosen.formValues = choice.formValues;
    *m_mountPart = chosen;
    QStringList names;
    for (const MountFrameInfo& frame : frames) {
      names << mountFrameLabel(frame);
    }
    qInfo().noquote() << QStringLiteral("Insert from Library: %1/%2 has mount frames %3: Place Part")
                             .arg(choice.library, choice.component, names.join(QStringLiteral(", ")));
    startCommand(QString::fromLatin1(kMountPartCommand), before, nullptr);
    return;
  }
  QJsonObject result;
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("insert_component")},
                      {QStringLiteral("library"), library},
                      {QStringLiteral("link"), choice.link},
                      // The first in an empty component grounded as the
                      // base (mitcad#5831).
                      {QStringLiteral("ground_first"), true}};
  // An open table's options as the component's own (mitcad#810).
  if (!choice.parameters.isEmpty()) {
    command.insert(QStringLiteral("parameters"), choice.parameters);
  }
  if (runModelCommand(command, &result)) {
    qInfo().noquote() << QStringLiteral("Inserted component %1 (%2) from %3 %4, licence %5")
                             .arg(result.value(QStringLiteral("name")).toString(),
                                  choice.link ? QStringLiteral("linked") : QStringLiteral("copy"), choice.library,
                                  choice.version, choice.license.isEmpty() ? QStringLiteral("none") : choice.license);
    if (!choice.parameters.isEmpty()) {
      QStringList options;
      for (auto it = choice.parameters.begin(); it != choice.parameters.end(); ++it) {
        options << QStringLiteral("%1 = %2").arg(it.key(), it.value().toString());
      }
      qInfo().noquote() << QStringLiteral("Inserted component %1 with options %2 (%3)")
                               .arg(result.value(QStringLiteral("name")).toString(),
                                    options.join(QStringLiteral(", ")),
                                    choice.config.isEmpty() ? QStringLiteral("no row")
                                                            : QStringLiteral("row %1").arg(choice.config));
    }
    // At the origin, never silently (mitcad#1197): the message band says
    // so and how to place it.
    qInfo().noquote() << QStringLiteral("Insert from Library: %1/%2 has no mount frame: dropped in at the origin")
                             .arg(choice.library, choice.component);
    const QString name = result.value(QStringLiteral("name")).toString();
    if (result.value(QStringLiteral("reused")).toBool()) {
      // A component of the same source and values was there (mitcad#2691):
      // another occurrence of it, said as no new component shows.
      qInfo().noquote() << QStringLiteral("Inserted component %1: reused").arg(name);
      showStatus(tr("Inserted another occurrence of %1, which has these options already, at the origin; join it "
                    "with Joint.")
                     .arg(name),
                 NoticeLevel::Information);
    } else {
      showStatus(tr("Inserted %1 at the origin: no mount frame; join it with Joint.").arg(name),
                 NoticeLevel::Information);
    }
    m_viewer->fitAll();
  }
}

void MainWindow::showLibraryParts() {
  const QJsonArray parts =
      queryObject({{QStringLiteral("query"), QStringLiteral("library_parts")}}).value(QStringLiteral("parts")).toArray();
  const QJsonArray list =
      queryObject({{QStringLiteral("query"), QStringLiteral("parts_list")}}).value(QStringLiteral("rows")).toArray();
  LibraryPartsDialog dialog(parts, list, this);
  // Check for Newer Versions asks MitCad Cloud for the Community
  // libraries' versions while it is on (mitcad#4192); Get Missing Libraries
  // gets them, turning it on with the sign-in (mitcad#6099).
  dialog.setCommunity(m_cloud != nullptr && cloudAvailable() ? m_cloud->community() : nullptr);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted || !canChangeModel()) {
    return;
  }
  QJsonArray changes;
  QStringList described;
  for (const LibraryPartChange& change : dialog.changes()) {
    QJsonObject entry{{QStringLiteral("component"), change.component}};
    if (!change.rev.isEmpty()) {
      entry.insert(QStringLiteral("rev"), change.rev);
    }
    if (!change.config.isEmpty()) {
      entry.insert(QStringLiteral("config"), change.config);
    }
    changes.append(entry);
  }
  if (changes.isEmpty()) {
    return;
  }
  QJsonObject result;
  if (runModelCommand({{QStringLiteral("cmd"), QStringLiteral("update_library_parts")},
                       {QStringLiteral("changes"), changes}},
                      &result)) {
    for (const QJsonValue& line : result.value(QStringLiteral("changes")).toArray()) {
      described << line.toString();
    }
    qInfo().noquote() << QStringLiteral("Updated library parts: %1").arg(described.join(QStringLiteral("; ")));
    showHint(tr("Updated %n library component(s).", nullptr, int(changes.size())));
  }
}

void MainWindow::manageLibraries() {
  LibrariesDialog dialog(this);
  prepareModal(&dialog);
  execDialog(&dialog);
}

void MainWindow::publishToLibrary() {
  const VersionSettings author = VersionSettings::load();
  PublishLibraryDialog dialog(
      [this] {
        const rust::String json = idleDocument().to_json();
        return QString::fromUtf8(json.data(), static_cast<qsizetype>(json.size()));
      },
      // The preview: the bodies alone, fitted, without the view's own
      // overlays (mitcad#5612: the view's frame had the cube, the grid and
      // the construction planes around a small model).
      [this] { return m_viewer->libraryPreview(); }, author.complete() ? author.author() : QString(), this);
  // MitCad Cloud first (mitcad#2907): Publish sends the library to the
  // Community library, turning MitCad Cloud on and signing in first as
  // Publish Design does; the group picker's Community tree (mitcad#2776).
  dialog.setCommunity(m_cloud != nullptr ? m_cloud->community() : nullptr);
  // A new library's author: the account's name while signed in, else the
  // version settings' name (never the e-mail address).
  const QString settingsName = author.name.trimmed();
  dialog.setAuthorName([this, settingsName] {
    return m_cloud != nullptr && m_cloud->signedIn() && !m_cloud->accountName().isEmpty() ? m_cloud->accountName()
                                                                                         : settingsName;
  });
  // The component's name at first: the design's.
  dialog.setDesignName(m_filePath.isEmpty() ? documentName() : QFileInfo(m_filePath).completeBaseName());
  // The design remembered with the library (mitcad#2776): the dialog opens
  // on the library it was published to last.
  dialog.setDesignPath(documentFilePath());
  dialog.setOpenManager([this, &dialog](const QString& dir) { showLibraryManager(false, dir, &dialog); });
  // Not available (mitcad#2988): the library on this computer only.
  if (!cloudAvailable()) {
    dialog.hideCloud();
  }
  prepareModal(&dialog);
  execDialog(&dialog);
}

} // namespace mitcad
