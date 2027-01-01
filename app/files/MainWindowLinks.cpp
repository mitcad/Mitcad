// SPDX-License-Identifier: MIT
// Linked designs while their holder is open (mitcad#1416, app/COMMANDS.md
// "Linked designs"): an edit refused on a linked component says where to
// change it, with Open Linked Design; the context menus of a linked
// design's occurrence open it, read its file again now (Update Link) or
// every linked design's (Update All Links), each one undo step; what
// reading the linked files on opening did goes to the message band; and a
// linked file that changes on disk, or is saved in another tab, is offered
// in the band as "<file> changed" with Update, several in one message with
// Update All Links, and marked in the Browser until it is taken
// (mitcad#8096). Nothing updates on its own.
#include "../MainWindow.hpp"

#include <algorithm>
#include <exception>
#include <functional>
#include <optional>
#include <utility>

#include <QDir>
#include <QFileInfo>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QMessageBox>
#include <QPoint>
#include <QPushButton>
#include <QRegularExpression>
#include <QSaveFile>
#include <QStandardPaths>
#include <QStringList>
#include <QToolButton>
#include <QtLogging>

#include "../WindowManager.hpp"
#include "../browser/BrowserController.hpp"
#include "../drawings/DrawingWorkspace.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Json.hpp"
#include "../framework/MessageBand.hpp"
#include "BoardInsert.hpp"
#include "ChangedLinks.hpp"
#include "FileDialogs.hpp"
#include "LinkLines.hpp"
#include "LinkWatcher.hpp"
#include "LinkedFiles.hpp"
#include "LinkedSource.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

QString fileName(const QString& path) { return QFileInfo(path).fileName(); }

} // namespace

void MainWindow::showActionStatus(const QString& message, NoticeLevel level, const QString& action,
                                  std::function<void()> run, const QString& source, const QString& tooltip,
                                  MessageButton lead) {
  m_statusActionLabel = action;
  m_statusActionTooltip = tooltip;
  m_statusActionRun = std::move(run);
  m_statusLead = std::move(lead); // mitcad#3617
  m_nextStatusSource = source; // showFeatureStatus takes it (mitcad#2090)
  showFeatureStatus(message, level, QString());
}

void MainWindow::logStatusActionPlace() {
  if (!uiPlacesLogged()) {
    return;
  }
  // As the Floating band logs its button, so that a UI test clicks either.
  if (m_statusActionButton == nullptr) {
    return;
  }
  QString line;
  if (m_statusActionButton->isVisible()) {
    const QPoint at = GlassCard::mapToHost(m_statusActionButton, m_statusActionButton->rect().center());
    line = QStringLiteral("Message band action %1 at %2,%3").arg(m_statusActionButton->text()).arg(at.x()).arg(at.y());
  }
  if (line != m_loggedStatusAction) {
    m_loggedStatusAction = line;
    if (!line.isEmpty()) {
      qDebug().noquote() << line;
    }
  }
  // Its second button's (mitcad#3617), logged the same way.
  QString lead;
  if (m_statusLeadButton != nullptr && m_statusLeadButton->isVisible()) {
    const QPoint at = GlassCard::mapToHost(m_statusLeadButton, m_statusLeadButton->rect().center());
    lead = QStringLiteral("Message band action %1 at %2,%3").arg(m_statusLeadButton->text()).arg(at.x()).arg(at.y());
  }
  if (lead != m_loggedStatusLead) {
    m_loggedStatusLead = lead;
    if (!lead.isEmpty()) {
      qDebug().noquote() << lead;
    }
  }
}

bool MainWindow::showLinkedRefusal(const QString& message, const QString& lead) {
  const std::optional<LinkedRefusal> refusal = linkedRefusal(message);
  if (!refusal) {
    return false;
  }
  // The linked design it names, resolved against the snapshot (mitcad#3617):
  // none when no linked design or several match, never guessed.
  const QString owner = linkedRefusalOwner(m_snapshot, refusal->owner, refusal->path);
  if (refusal->part.isEmpty()) {
    showLinkedNotice(refusal->component, refusal->path, owner, QString(), QString(), refusal->more, lead);
  } else {
    // A component inside a design linked with its components (mitcad#3894):
    // the notice names the linked design that owns it, and Edit in Place
    // makes it active there when it is the one component of that name.
    showLinkedNotice(refusal->owner, refusal->path, owner, refusal->part,
                     linkedRefusalPart(m_snapshot, owner, refusal->part), refusal->more, lead);
  }
  return true;
}

void MainWindow::showLinkedNotice(const QString& component, const QString& path, const QString& owner,
                                  const QString& part, const QString& target, const QString& more,
                                  const QString& lead) {
  // A component inside a design linked with its components names the
  // linked design that owns it (mitcad#3894), as the model's refusal does.
  QString message = part.isEmpty()
                        ? tr("%1 is linked from %2").arg(component, fileName(path))
                        : tr("%1 is part of %2, which is linked from %3").arg(part, component, fileName(path));
  // The model's pointer after its refusal (mitcad#4005: Flexible on the
  // linked design's placement lets its parts move in this design).
  if (!more.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Linked notice adds: %1").arg(more);
    message += QStringLiteral(". ") + more;
  }
  // What it means for what was asked (mitcad#7409: nothing was deleted).
  if (!lead.isEmpty()) {
    message = lead + QLatin1Char(' ') + message;
  }
  showLinkedActions(message, path, owner, target,
                    QStringLiteral("Edit of linked %1")
                        .arg(part.isEmpty() ? component : part + QStringLiteral(" in ") + component));
}

void MainWindow::showLinkedStatus(const QString& message, const QString& component) {
  // The component linked, or the linked design it belongs to (mitcad#2209).
  const DocumentSnapshot::Component* own = m_snapshot.component(component);
  const bool inside = own != nullptr && own->link.isEmpty() && !own->linkedIn.isEmpty();
  const DocumentSnapshot::Component* linked = inside ? m_snapshot.component(own->linkedIn) : own;
  if (linked == nullptr || linked->link.isEmpty()) {
    showStatus(message, NoticeLevel::Information);
    return;
  }
  showLinkedActions(message, linked->link, linkedSourceOwner(m_snapshot, component), inside ? component : QString(),
                    QStringLiteral("Change of linked %1")
                        .arg(inside ? own->name + QStringLiteral(" in ") + linked->name : linked->name));
}

void MainWindow::showLinkedActions(const QString& message, const QString& path, const QString& owner,
                                   const QString& target, const QString& refused) {
  const QString file = linkedFilePath(editedDesignFile(), path);
  // The component Edit in Place starts with: the one inside the linked
  // design when it is known (mitcad#3894), else the linked design.
  const QString edited = target.isEmpty() ? owner : target;
  // Edit in Place before Open Linked Design (mitcad#3617,
  // docs/ui-conventions.md "The message band": the one notice with two
  // buttons) where it is available for the owner, as the context menus
  // offer it: a linked design, not a library part, readable, the window not
  // read-only.
  const auto available = [this](const QString& uid) {
    return linkedSourceCommands(m_snapshot, uid, windowReadOnly(), [this](const QString& link) {
      return linkWithoutAccess(link);
    }).editInPlace;
  };
  MessageButton edit;
  if (!owner.isEmpty() && available(owner)) {
    edit.label = tr("Edit in Place");
    edit.tooltip = tr("Edit the linked design inside this design");
    // Checked again when it is pressed: the component may have gone or the
    // window turned read-only; editInPlace checks the file, the lock and
    // the session.
    edit.run = [this, owner, edited, available] {
      if (!available(owner)) {
        qInfo().noquote() << QStringLiteral("Edit in Place from the notice: %1 not available any more").arg(owner);
        showHint(tr("Edit in Place is not available for this component now."));
        return;
      }
      editInPlace(edited);
    };
  }
  qInfo().noquote() << QStringLiteral("%1 refused; %2 offered (%3)")
                           .arg(logname::text(refused),
                                edit.label.isEmpty() ? QStringLiteral("Open Linked Design")
                                                     : QStringLiteral("Edit in Place and Open Linked Design"),
                                path);
  showActionStatus(message, NoticeLevel::Information, tr("Open Linked Design"),
                   [this, target, shown = file.isEmpty() ? path : file] {
                     // The component inside the linked design, when it is
                     // known: the design that owns it (mitcad#7205).
                     if (!target.isEmpty() && m_snapshot.component(target) != nullptr) {
                       openLinkedDesign(target);
                     } else {
                       openLinkedFile(shown);
                     }
                   },
                   QString(), QString(), std::move(edit));
}

void MainWindow::openLinkedDesign(const QString& component) {
  // A component inside a design linked with its components: the design that
  // owns it, which that one may link in turn from another file (mitcad#7205).
  if (const DocumentSnapshot::Component* c = m_snapshot.component(component);
      c != nullptr && c->link.isEmpty() && !c->linkedIn.isEmpty()) {
    const DocumentSnapshot::Component* owner = m_snapshot.component(c->linkedIn);
    const QString link = owner != nullptr ? owner->link : QString();
    // A file that is not there, or that has no folder to be found from, is
    // said by openLinkedFile.
    if (!link.isEmpty() && QFileInfo::exists(linkedFilePath(editedDesignFile(), link))) {
      if (const QString file = owningDesignFile(component, link, true); !file.isEmpty()) {
        openLinkedFile(file);
      }
      return;
    }
    if (!link.isEmpty()) {
      openLinkedFile(link);
      return;
    }
  }
  // An occurrence of it machined by cuts made in this assembly
  // (mitcad#2131): its own design opens without them.
  std::function<bool(const QVector<DocumentSnapshot::Occurrence>&)> machined =
      [&](const QVector<DocumentSnapshot::Occurrence>& occurrences) {
        return std::any_of(occurrences.cbegin(), occurrences.cend(), [&](const DocumentSnapshot::Occurrence& o) {
          return (o.component == component && !o.machinedNote.isEmpty()) || machined(o.children);
        });
      };
  for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
    if (c.uid == component && !c.link.isEmpty()) {
      if (machined(m_snapshot.occurrences)) {
        qInfo().noquote() << QStringLiteral("Open Linked Design of machined %1").arg(component);
        showHint(tr("%1 opens as its own design, without the cuts this assembly machines it with.")
                     .arg(m_snapshot.componentName(component)));
      }
      openLinkedFile(c.link);
      return;
    }
  }
  showError(tr("%1 is not a linked design.").arg(component));
}

void MainWindow::registerLinkedDesignCommands() {
  // The context menus' Open Linked Design by a key of the user's own
  // (mitcad#6574): no default key, Keyboard Shortcuts binds it.
  CommandDef open;
  open.id = QStringLiteral("assemble.open_linked_design");
  open.name = tr("Open Linked Design");
  open.icon = QStringLiteral("open");
  open.tooltip = tr("Opens the selected component's linked design in its own tab");
  open.kind = CommandDef::Kind::Action;
  open.mode = CommandDef::Mode::Model;
  open.keywords = {QStringLiteral("linked"), QStringLiteral("link"),   QStringLiteral("open"),
                   QStringLiteral("source"), QStringLiteral("design"), QStringLiteral("component")};
  open.run = [this] { openSelectedLinkedDesign(); };
  m_registry->add(open);
  // Resolve Missing Links… of the Browser's root row (mitcad#7826).
  CommandDef resolve;
  resolve.id = QStringLiteral("assemble.resolve_missing_links");
  resolve.name = tr("Resolve Missing Links…");
  resolve.icon = QStringLiteral("open");
  resolve.tooltip = tr("Lists the linked designs whose files were not found, to locate them");
  resolve.kind = CommandDef::Kind::Action;
  resolve.mode = CommandDef::Mode::Model;
  resolve.keywords = {QStringLiteral("missing"), QStringLiteral("link"),   QStringLiteral("linked"),
                      QStringLiteral("locate"),  QStringLiteral("repair"), QStringLiteral("renamed"),
                      QStringLiteral("moved"),   QStringLiteral("file")};
  resolve.run = [this] { resolveMissingLinks(); };
  m_registry->add(resolve);
}

void MainWindow::openSelectedLinkedDesign() {
  const QString component = selectedComponent(m_snapshot, m_selection);
  const QString design = linkedDesignToOpen(m_snapshot, component,
                                            [this](const QString& link) { return linkWithoutAccess(link); });
  if (design.isEmpty()) {
    showStatus(tr("Select a linked component or a body of it to open its linked design."), NoticeLevel::Information);
    qDebug().noquote()
        << QStringLiteral("Open Linked Design: nothing to open in %1 item(s)").arg(m_selection.size());
    return;
  }
  openLinkedDesign(component);
}

void MainWindow::openLibrarySource(const QString& source) {
  QJsonObject answer;
  try {
    answer = queryObject({{QStringLiteral("query"), QStringLiteral("library_source")}, {QStringLiteral("source"), source}});
  } catch (const std::exception& e) {
    showError(tr("The source design cannot be opened: %1").arg(errorText(e)));
    return;
  }
  const QString text = answer.value(QStringLiteral("text")).toString();
  if (text.isEmpty()) {
    showWarning(tr("The source design is not read yet: save and open this design again, then try once more."));
    return;
  }
  // One file per version of the source (its SHA-256), named as the source
  // so that its tab says what it is: written once, opened read-only.
  QString name = answer.value(QStringLiteral("name")).toString().trimmed();
  static const QRegularExpression unsafe(QStringLiteral("[^A-Za-z0-9 ._()-]+"));
  name.replace(unsafe, QStringLiteral("_"));
  if (name.isEmpty()) {
    name = QStringLiteral("source");
  }
  const QString folder = QStandardPaths::writableLocation(QStandardPaths::CacheLocation) +
                         QStringLiteral("/library-sources/") +
                         answer.value(QStringLiteral("sha256")).toString().left(16);
  const QString file = folder + QLatin1Char('/') + name + QStringLiteral(".mitcad");
  if (!QFileInfo::exists(file)) {
    QSaveFile out(file);
    if (!QDir().mkpath(folder) || !out.open(QIODevice::WriteOnly) || out.write(text.toUtf8()) < 0 || !out.commit()) {
      showError(tr("The source design could not be written to %1.").arg(QDir::toNativeSeparators(folder)));
      return;
    }
  }
  qInfo().noquote() << QStringLiteral("Open Source Design: %1 (%2) read-only from %3")
                           .arg(answer.value(QStringLiteral("name")).toString(), source, file);
  openReadOnlyFile(file);
}

void MainWindow::openLinkedFile(const QString& path) { openLinkedWindow(path); }

MainWindow* MainWindow::openLinkedWindow(const QString& path) {
  const QString file = linkedFilePath(editedDesignFile(), path);
  if (file.isEmpty()) {
    showWarning(tr("%1 cannot be opened: this design is not saved yet, so its link has no folder.").arg(path));
    return nullptr;
  }
  if (!QFileInfo::exists(file)) {
    showFileStatus(tr("%1 is not there (%2).").arg(fileName(path), QDir::toNativeSeparators(file)),
                   NoticeLevel::Warning, {file});
    return nullptr;
  }
  qInfo().noquote() << QStringLiteral("Open Linked Design: %1").arg(file);
  QString error;
  MainWindow* opened = nullptr;
  if (m_windowManager != nullptr) {
    if (MainWindow* source = m_windowManager->openFileBeside(this, file, error)) {
      source->m_openedAsLinkedSource = true;
      source->updateWindowTitle();
      source->showHint(tr("Editing shared source %1. Saving it affects other assemblies that link it.")
                           .arg(fileName(file)));
      opened = source;
    }
  } else {
    // One window only: the linked design takes this one's place.
    if (!maybeSave()) {
      return nullptr;
    }
    if (openFile(file, error)) {
      opened = this;
    }
  }
  if (!error.isEmpty()) {
    showFileStatus(tr("Could not open %1: %2").arg(fileName(file), error), NoticeLevel::Error, {file});
    return nullptr;
  }
  return opened;
}

void MainWindow::updateLink(const QString& component) {
  if (m_filePath.isEmpty()) {
    showWarning(tr("Save the design first: its links are followed from its folder."));
    return;
  }
  if (!canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("update_link")},
                      {QStringLiteral("base"), QFileInfo(editedDesignFile()).absolutePath()}};
  if (!component.isEmpty()) {
    command.insert(QStringLiteral("component"), component);
  }
  runLinkUpdate(command, component.isEmpty(),
                component.isEmpty() ? QStringLiteral("Update All Links")
                                    : QStringLiteral("Update Link %1").arg(component));
}

void MainWindow::useSourceName(const QString& component) {
  if (!canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  // A design not saved yet: the model reads the file from where the
  // component's insert read it.
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("use_source_name")},
                      {QStringLiteral("component"), component}};
  if (!m_filePath.isEmpty()) {
    command.insert(QStringLiteral("base"), QFileInfo(editedDesignFile()).absolutePath());
  }
  QJsonObject result;
  if (!runModelCommand(command, &result)) {
    return; // the model's refusal is shown
  }
  const QString name = result.value(QStringLiteral("name")).toString();
  qInfo().noquote() << QStringLiteral("Use Source Name %1: %2").arg(component, logname::text(name));
  showStatus(tr("%1 is named after its linked design.").arg(name), NoticeLevel::Information);
}

bool MainWindow::runLinkUpdate(QJsonObject command, bool all, const QString& logName) {
  // What the update would leave broken, asked first (mitcad#3643): the
  // model holds an update that would, and lists the items; Cancel leaves
  // the design and its undo history as they were.
  command.insert(QStringLiteral("hold_if_breaking"), true);
  QJsonObject result;
  if (!runModelCommand(command, &result)) {
    return false; // the model's refusal is shown
  }
  if (result.value(QStringLiteral("held")).toBool()) {
    const QJsonArray broken = result.value(QStringLiteral("broken")).toArray();
    if (!confirmLinkUpdateBreaks(all, broken)) {
      qInfo().noquote() << QStringLiteral("%1: cancelled, %2 items would be broken").arg(logName).arg(broken.size());
      return false;
    }
    command.remove(QStringLiteral("hold_if_breaking"));
    result = QJsonObject();
    if (!runModelCommand(command, &result)) {
      return false;
    }
  }
  // A line may carry the agents' detail after its words (mitcad#3920: why
  // a linked file is not a design, which may name the file): the log
  // keeps it, the status bar shows the words.
  QStringList lines;
  QStringList logged;
  bool problem = false;
  for (const QJsonValue& value : result.value(QStringLiteral("messages")).toArray()) {
    lines << userText(value.toString());
    logged << agentText(value.toString());
    problem = problem || linkProblem(value.toString());
  }
  const int updated = static_cast<int>(result.value(QStringLiteral("updated")).toArray().size());
  qInfo().noquote() << QStringLiteral("%1: %2 updated; %3")
                           .arg(logName)
                           .arg(updated)
                           .arg(logname::text(logged.join(QStringLiteral(" | "))));
  // A linked board taken without a layer that could not be built
  // (mitcad#3161): a warning each; the board's line above says why, and
  // the status bar shows it.
  for (const QString& line : linkedBoardLayersLeftOutLines(result)) {
    qWarning().noquote() << logname::text(line);
  }
  showFileStatus(lines.join(QStringLiteral("; ")), problem ? NoticeLevel::Warning : NoticeLevel::Information,
                 unreadLinkFiles(result.value(QStringLiteral("unread_files")).toArray()));
  return true;
}

bool MainWindow::confirmLinkUpdateBreaks(bool all, const QJsonArray& broken) {
  // Update Link's preview (mitcad#3643): the joints, constraints, other
  // features and annotations that would use a face of the linked design
  // that is no longer there, by the names the Browser and the drawing
  // panel show; Update makes the update, Cancel keeps everything.
  const QString ownerChanged = QStringLiteral("owner_changed");
  QStringList items;
  const qsizetype shown = std::min<qsizetype>(broken.size(), 12);
  for (qsizetype i = 0; i < shown; ++i) {
    const QJsonObject item = broken.at(i).toObject();
    const QString kind = item.value(QStringLiteral("kind")).toString();
    const QString name = item.value(QStringLiteral("name")).toString();
    if (kind == QStringLiteral("drawing_annotation")) {
      const QString type = item.value(QStringLiteral("type")).toString();
      const bool dimension = type == QStringLiteral("linear") || type == QStringLiteral("angle") ||
                             type == QStringLiteral("radius") || type == QStringLiteral("diameter") ||
                             type == QStringLiteral("ordinate");
      const QString what = dimension ? tr("Dimension %1") : tr("Annotation %1");
      items << tr("%1, %2: %3")
                   .arg(name, item.value(QStringLiteral("sheet")).toString(),
                        what.arg(item.value(QStringLiteral("annotation")).toInt()));
    } else if (kind == QStringLiteral("annotation")) {
      items << tr("Annotation %1").arg(name);
    } else {
      items << name;
    }
    if (item.value(QStringLiteral("reason")).toString() == ownerChanged) {
      items.last() = tr("%1 (its geometry may be on another body now)").arg(items.last());
    }
  }
  if (broken.size() > shown) {
    items << tr("and %n more", nullptr, static_cast<int>(broken.size() - shown));
  }
  // Geometry that may only have changed its body is not said to be gone
  // (mitcad#7366).
  const bool moved = std::any_of(broken.begin(), broken.end(), [&ownerChanged](const QJsonValue& item) {
    return item.toObject().value(QStringLiteral("reason")).toString() == ownerChanged;
  });
  const int count = static_cast<int>(broken.size());
  QMessageBox box(QMessageBox::Question, all ? tr("Update All Links") : tr("Update Link"),
                  moved ? tr("Updating leaves %n item(s) broken: the geometry they use was not found for certain in the "
                             "linked design.",
                             nullptr, count)
                        : tr("Updating leaves %n item(s) broken: they use geometry that is no longer in the linked "
                             "design.",
                             nullptr, count),
                  QMessageBox::NoButton, this);
  box.setInformativeText(items.join(QLatin1Char('\n')) + QStringLiteral("\n\n") +
                         tr("They stay in the design, marked as broken, until Re-attach… gives them new geometry."));
  QPushButton* update = box.addButton(tr("&Update"), QMessageBox::AcceptRole);
  QPushButton* cancel = box.addButton(QMessageBox::Cancel);
  box.setDefaultButton(cancel);
  box.setEscapeButton(cancel);
  prepareModal(&box);
  execDialog(&box);
  return box.clickedButton() == update;
}

namespace {

// The faces, edges and vertices `now` names where `was` named others (the
// proposed ones, mitcad#3643), as places a notice paints: each with its
// body and the occurrence the reference is seen through.
void proposedPlaces(const QJsonValue& was, const QJsonValue& now, const QString& occurrence, QJsonArray& places) {
  if (now.isObject() && was.isObject()) {
    const QJsonObject before = was.toObject();
    const QJsonObject after = now.toObject();
    const QString through = after.value(QStringLiteral("occurrence")).isString()
                                ? after.value(QStringLiteral("occurrence")).toString()
                                : occurrence;
    for (auto it = after.begin(); it != after.end(); ++it) {
      const bool named = it.key() == QStringLiteral("face") || it.key() == QStringLiteral("edge") ||
                         it.key() == QStringLiteral("vertex");
      if (named && it.value().isString() && before.value(it.key()) != it.value()) {
        places.append(QJsonObject{{QStringLiteral("kind"), it.key()},
                                  {QStringLiteral("body"), after.value(QStringLiteral("body")).toString()},
                                  {QStringLiteral("name"), it.value().toString()},
                                  {QStringLiteral("occurrence"), through}});
      } else {
        proposedPlaces(before.value(it.key()), it.value(), through, places);
      }
    }
  } else if (now.isArray() && was.isArray()) {
    const QJsonArray before = was.toArray();
    const QJsonArray after = now.toArray();
    for (qsizetype i = 0; i < after.size() && i < before.size(); ++i) {
      proposedPlaces(before.at(i), after.at(i), occurrence, places);
    }
  }
}

} // namespace

void MainWindow::reattachFeature(const QString& uid) {
  // Re-attach… (mitcad#3643): a joint (or another feature) that uses
  // geometry a linked design no longer has. The geometry proposed for it
  // (at the same place among the linked part's faces) is highlighted and
  // taken on Use Proposed, its other settings kept; Pick Again… opens Edit
  // Feature, whose panel marks the pick that is gone. Nothing proposed:
  // Edit Feature at once.
  if (m_mode != Mode::Idle || !canChangeModel()) {
    return;
  }
  QJsonObject feature;
  QJsonValue proposed;
  try {
    feature = queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}});
    proposed = queryObject({{QStringLiteral("query"), QStringLiteral("reattach_proposal")},
                            {QStringLiteral("pick"), feature.value(QStringLiteral("def"))}})
                   .value(QStringLiteral("pick"));
  } catch (const std::exception& e) {
    showError(errorText(e));
    return;
  }
  const QString name = feature.value(QStringLiteral("name")).toString();
  QJsonArray places;
  if (proposed.isObject()) {
    proposedPlaces(feature.value(QStringLiteral("def")), proposed, QString(), places);
  }
  qInfo().noquote() << QStringLiteral("Re-attach %1 (%2): %3 proposed").arg(name, uid).arg(places.size());
  if (places.isEmpty()) {
    editFeature(uid);
    return;
  }
  hoverNoticePlaces(QStringLiteral("reattach"), places, {});
  QMessageBox box(QMessageBox::Question, tr("Re-attach %1").arg(name),
                  tr("%1 uses geometry that was not found when the linked design was read again. The geometry at the "
                     "same place among the linked part's faces is highlighted.")
                      .arg(name),
                  QMessageBox::NoButton, this);
  box.setInformativeText(
      tr("Use Proposed re-attaches it there; Pick Again… opens it to pick the geometry. Its other settings stay."));
  QPushButton* use = box.addButton(tr("&Use Proposed"), QMessageBox::AcceptRole);
  QPushButton* again = box.addButton(tr("&Pick Again…"), QMessageBox::ActionRole);
  QPushButton* cancel = box.addButton(QMessageBox::Cancel);
  box.setDefaultButton(use);
  box.setEscapeButton(cancel);
  prepareModal(&box);
  execDialog(&box);
  hoverNoticePlaces(QStringLiteral("reattach"), QJsonArray(), {});
  if (box.clickedButton() == use) {
    runModelCommand({{QStringLiteral("cmd"), QStringLiteral("reattach_feature")}, {QStringLiteral("uid"), uid}});
  } else if (box.clickedButton() == again) {
    editFeature(uid);
  }
}

void MainWindow::chooseLinkedParts(const QString& component) {
  // Choose Linked Parts… (mitcad#2130): the parts of its design a linked
  // component holds, chosen again in the list Insert Component's Choose
  // Parts… shows, as one undo step (`set_link_parts`).
  if (!canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  const QString base = m_filePath.isEmpty() ? QString() : QFileInfo(editedDesignFile()).absolutePath();
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("link_parts")},
                      {QStringLiteral("component"), component}};
  if (!base.isEmpty()) {
    request.insert(QStringLiteral("base"), base);
  }
  QJsonObject tree;
  try {
    tree = queryObject(request);
  } catch (const std::exception& e) {
    showError(tr("Could not read the linked design: %1").arg(errorText(e)));
    return;
  }
  const std::optional<LinkPartsChoice> choice = chooseLinkParts(this, tr("Choose Linked Parts"), tree, true);
  if (!choice) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_link_parts")},
                      {QStringLiteral("component"), component}};
  command.insert(QStringLiteral("parts"), choice->whole ? QJsonValue() : QJsonValue(choice->parts));
  if (!base.isEmpty()) {
    command.insert(QStringLiteral("base"), base);
  }
  QJsonObject result;
  if (!runModelCommand(command, &result)) {
    return; // the model's refusal is shown
  }
  QStringList names;
  const QJsonValue parts = result.value(QStringLiteral("parts"));
  for (const QJsonValue& value : parts.toObject().value(QStringLiteral("names")).toArray()) {
    names << value.toString();
  }
  qInfo().noquote() << QStringLiteral("Choose Linked Parts of %1: %2; %3 bodies")
                           .arg(component,
                                parts.isObject() ? names.join(QStringLiteral(", ")) : QStringLiteral("the whole design"),
                                QString::number(result.value(QStringLiteral("bodies")).toArray().size()));
  if (!result.value(QStringLiteral("changed")).toBool()) {
    return;
  }
  showLinkMessages(result.value(QStringLiteral("messages")).toArray(), QJsonArray());
}

void MainWindow::showLinkMessages(const QJsonArray& messages, const QJsonArray& unread) {
  // Its words; the agents' detail after them stays in the log
  // (mitcad#3920).
  for (const LinkLine& line : linkLines(messages, unread)) {
    showFileStatus(line.text, line.level, line.files);
  }
}

void MainWindow::noteLinkMessages(const QString& command, const QJsonObject& result) {
  // As Update Link shows its lines (mitcad#4253): what Edit Options or a
  // parameter edit lost in a design linked with its options, a warning in
  // the message area and its history each.
  for (const LinkLine& line : commandLinkLines(result)) {
    showStatus(line.text, line.level);
    // "Link line (set_parameter): slide:1: its own value of Joint1 is
    // dropped, …", for UI tests.
    qInfo().noquote() << QStringLiteral("Link line (%1): %2").arg(command, logname::text(line.text));
  }
}

QVector<ChangedLink> MainWindow::changedLinks() const {
  QVector<ChangedLink> links;
  // A MitCad Cloud file the user cannot read is shown as saved
  // (mitcad#1957): nothing to update.
  for (ChangedLink link : m_linkStates.changed) {
    link.files.removeIf([this](const QString& file) { return linkWithoutAccess(file); });
    if (link.files.isEmpty() || linkWithoutAccess(link.path)) {
      continue;
    }
    link.file = link.files.first();
    links.append(std::move(link));
  }
  return links;
}

bool MainWindow::markChangedLinks(bool readFiles) {
  const bool linked =
      std::any_of(m_snapshot.components.cbegin(), m_snapshot.components.cend(),
                  [](const DocumentSnapshot::Component& c) { return c.linked && !c.library; });
  if (!linked || m_filePath.isEmpty()) {
    m_linkStates = LinkStates();
  } else {
    QJsonObject query{{QStringLiteral("query"), QStringLiteral("links")},
                      {QStringLiteral("base"), QFileInfo(editedDesignFile()).absolutePath()}};
    // The files are read when the links are others than those the last
    // answer was of; what changes the files themselves is told by the
    // watcher and by the other tabs.
    if (!readFiles && !m_linkStates.revision.isEmpty()) {
      query.insert(QStringLiteral("since"), m_linkStates.revision);
    }
    try {
      const QJsonObject answer = queryObject(query);
      if (!answer.value(QStringLiteral("same")).toBool()) {
        m_linkStates = linkStates(answer);
        m_linkStates.milestones = milestonesOfLinks(m_linkStates.taken);
      }
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Linked files not checked: %1").arg(logname::text(errorText(e)));
      return false;
    }
  }
  QHash<QString, ChangedLink> changed;
  for (const ChangedLink& link : changedLinks()) {
    changed.insert(link.component, link);
  }
  bool differs = false;
  for (DocumentSnapshot::Component& component : m_snapshot.components) {
    if (const QString milestone = m_linkStates.milestones.value(component.uid); component.milestone != milestone) {
      component.milestone = milestone; // mitcad#8118
      differs = true;
      m_snapshot.key += QByteArrayLiteral("\nmilestone ") + component.uid.toUtf8() + ' ' + milestone.toUtf8();
    }
    const ChangedLink link = changed.value(component.uid);
    if (component.changedLinkFile == link.file && component.changedLinkIn == link.linkedIn) {
      continue;
    }
    component.changedLinkFile = link.file;
    component.changedLinkIn = link.linkedIn;
    differs = true;
    // The Browser is built again for it.
    m_snapshot.key += QByteArrayLiteral("\nchanged ") + component.uid.toUtf8() + ' ' + link.file.toUtf8();
  }
  return differs;
}

void MainWindow::followChangedLinks() {
  if (modelBusy()) {
    whenIdle(this, [this] { followChangedLinks(); });
    return;
  }
  if (markChangedLinks(true) && m_controller != nullptr) {
    m_controller->refresh(m_snapshot);
  }
  // A file that changed may link others than before (mitcad#8206).
  refreshLinkWatch();
}

void MainWindow::checkLinkedFiles(const QString& file) {
  if (m_filePath.isEmpty()) {
    return; // no folder: no link is followed
  }
  if (modelBusy()) {
    whenIdle(this, [this, file] { checkLinkedFiles(file); });
    return;
  }
  followChangedLinks();
  // The changed files, each with the components that take it: those that link
  // it, or whose design links it in turn, at any depth (mitcad#8206).
  QStringList changed;
  QHash<QString, QStringList> components;
  bool told = file.isEmpty();
  for (const ChangedLink& link : changedLinks()) {
    if (!link.linkedIn.isEmpty()) {
      continue; // the linked design it is in has its file
    }
    for (const QString& newer : link.files) {
      if (!components.contains(newer)) {
        changed << newer;
        told = told || sameFile(newer, file);
      }
      components[newer] << link.component;
    }
  }
  if (changed.isEmpty() || !told) {
    return;
  }
  // Said once: a save seen on disk and by its tab come together.
  const auto shown = [this](const QString& text) {
    const MessageEntry* full = m_messages != nullptr ? m_messages->log().full() : nullptr;
    return full != nullptr && full->text == text && !full->action.isEmpty();
  };
  // Several: one message for them all, as another one would take its place
  // (mitcad#8096).
  if (changed.size() > 1) {
    const QStringList names = fileLabels(changed, QFileInfo(editedDesignFile()).absolutePath());
    const QString text = tr("%n linked files changed: %1", nullptr, static_cast<int>(changed.size()))
                             .arg(names.join(QStringLiteral(", ")));
    if (!shown(text)) {
      qInfo().noquote() << QStringLiteral("Linked files changed: %1; Update All Links offered")
                               .arg(logname::text(names.join(QStringLiteral(", "))));
      showActionStatus(text, NoticeLevel::Information, tr("Update All Links"), [this] { updateLink(QString()); });
    }
    return;
  }
  const QString name = fileName(changed.first());
  const QString text = tr("%1 changed").arg(name);
  if (shown(text)) {
    return;
  }
  const QStringList uids = components.value(changed.first());
  qInfo().noquote() << QStringLiteral("Linked file changed: %1 (%2); Update offered")
                           .arg(logname::file(name), uids.join(QStringLiteral(", ")));
  showActionStatus(text, NoticeLevel::Information, tr("Update"), [this, uids, name] {
    if (uids.size() == 1) {
      updateLink(uids.first());
      return;
    }
    // Several components link the file: one undo step for them all.
    // Save As may have changed the links' base since this notice.
    const QString base = QFileInfo(editedDesignFile()).absolutePath();
    QJsonArray commands;
    for (const QString& uid : uids) {
      commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("update_link")},
                                  {QStringLiteral("component"), uid},
                                  {QStringLiteral("base"), base}});
    }
    if (runNamedModelCommands(commands, tr("Update Link %1").arg(name))) {
      qInfo().noquote() << QStringLiteral("Update Link %1: %2 components").arg(logname::file(name)).arg(uids.size());
      showStatus(tr("Updated from %1").arg(name), NoticeLevel::Information);
    }
  });
}

void MainWindow::linkedDesignSaved(const QString& path) {
  // A design that uses this one (mitcad#5815): the open drawing's views of
  // its drawings are drawn again from the saved file; no link to it.
  if (m_drawingWorkspace != nullptr) {
    for (const QString& file : m_drawingWorkspace->containingSourceFiles()) {
      if (sameFile(file, path)) {
        qInfo().noquote() << QStringLiteral("Design that uses this one saved in another tab: %1")
                                 .arg(logname::file(fileName(path)));
        refreshLinkedDrawing();
        return;
      }
    }
  }
  if (m_linkWatcher == nullptr) {
    return;
  }
  for (const QString& file : m_linkWatcher->files()) {
    if (sameFile(file, path)) {
      qInfo().noquote() << QStringLiteral("Linked design saved in another tab: %1").arg(logname::file(fileName(path)));
      checkLinkedFiles(file);
      refreshLinkedDrawing();
      return;
    }
  }
}

void MainWindow::refreshLinkWatch() {
  QStringList files;
  for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
    if (c.linked && !c.library) {
      const QString file = linkedFilePath(editedDesignFile(), c.link);
      if (!file.isEmpty()) {
        files << file;
      }
    }
  }
  // Those the linked designs link in turn, at any depth: their components'
  // rows are marked (mitcad#8096), and Update takes them (mitcad#8206).
  files << m_linkStates.nestedFiles;
  if (files.isEmpty() && m_linkWatcher == nullptr) {
    return;
  }
  if (m_linkWatcher == nullptr) {
    m_linkWatcher = new LinkWatcher(this);
    connect(m_linkWatcher, &LinkWatcher::changed, this, [this](const QString& file) {
      followMissingLinks(); // it may be back
      checkLinkedFiles(file);
      refreshLinkedDrawing();
    });
    connect(m_linkWatcher, &LinkWatcher::removed, this, [this] {
      followMissingLinks();
      followChangedLinks();
    });
  }
  m_linkWatcher->setFiles(files);
}

} // namespace mitcad
