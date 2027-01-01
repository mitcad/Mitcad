// SPDX-License-Identifier: MIT
// The Notebook in the window (mitcad#8137; docs/user-guide "Notebook"): the
// page's panel (notebook/PagePanel) as a card at the right of the Floating
// layout, a dock in the Docked one and a window of its own beside the AppKit
// one; what the Browser's rows of the Notebook and of single annotations do
// (runNotebookAction, browser/BrowserNotebook); the links between pages and
// the model; where pages, to-dos and Named Places are pinned; pictures and
// files; Search, Export and Import. Everything is the model's: this file asks
// `notebook`, `notebook_page`, `link_items` … and runs the commands, each one
// undo step.
#include "../MainWindow.hpp"

#include <algorithm>
#include <exception>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QAction>
#include <QApplication>
#include <QCursor>
#include <QDesktopServices>
#include <QDialog>
#include <QDir>
#include <QDockWidget>
#include <QFile>
#include <QFileInfo>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QMenu>
#include <QMessageBox>
#include <QPushButton>
#include <QSettings>
#include <QTemporaryDir>
#include <QToolButton>
#include <QUrl>
#include <QVBoxLayout>
#include <QtLogging>

#include "../OcctViewer.hpp"
#include "../agent/AgentContent.hpp"
#include "../agent/ChatController.hpp"
#include "../agent/ChatReferences.hpp"
#include "../agent/CloudInstructions.hpp"
#include "../browser/BrowserController.hpp"
#include "../browser/BrowserNotebook.hpp"
#include "../browser/BrowserPanel.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FloatingLayout.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/IdleCall.hpp"
#include "../framework/Json.hpp"
#include "../framework/TestSync.hpp"
#include "../mcp/LogNames.hpp"
#include "../view/AnnotationsWindow.hpp"
#include "../view/CommentImages.hpp"
#include "../view/Comments.hpp"
#include "../view/CommentsWindow.hpp"
#include "../view/ViewReveal.hpp"
#include "NotebookSearch.hpp"
#include "PagePanel.hpp"

namespace mitcad {
namespace {

constexpr int kPageCardWidth = 400;
constexpr int kPageCardMinimumWidth = 300;
const QString kPageCardWidthKey = QStringLiteral("notebook/cardWidth");
const QString kInstructions = QStringLiteral("instructions");
constexpr qint64 kMaxFile = qint64(32) << 20; // as the model's MAX_NOTEBOOK_FILE
constexpr int kOffered = 40; // items the list behind [[ shows at most

QString textOf(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// What an item of `link_items` is, for people.
QString kindSaid(const QString& kind) {
  if (kind == QLatin1String("component")) return QObject::tr("component");
  if (kind == QLatin1String("body")) return QObject::tr("body");
  if (kind == QLatin1String("feature")) return QObject::tr("feature");
  if (kind == QLatin1String("parameter")) return QObject::tr("parameter");
  if (kind == QLatin1String("annotation")) return QObject::tr("annotation");
  if (kind == QLatin1String("place")) return QObject::tr("Named Place");
  if (kind == QLatin1String("todo")) return QObject::tr("to-do");
  if (kind == QLatin1String("page")) return QObject::tr("page");
  if (kind == QLatin1String("drawing")) return QObject::tr("drawing");
  if (kind == QLatin1String("file")) return QObject::tr("file");
  return QObject::tr("item");
}

bool isProgram(const QJsonObject& file) { return file.value(QStringLiteral("program")).toBool(); }

} // namespace

// ---------------------------------------------------------------------------
// The panel

void MainWindow::createNotebook() {
  m_page = new PagePanel;
  PagePanel::Host host;
  host.read = [this](const QString& id, const QString& text, const QJsonArray& links) {
    return readPage(id, text, links);
  };
  host.save = [this](const QString& id, const QString& text, const QJsonArray& links, const QJsonArray& files,
                     bool continues, bool byAgent) { return savePage(id, text, links, files, continues, byAgent); };
  host.later = [this](std::function<void()> call) { afterEventWhenIdle(*this, m_page, std::move(call)); };
  host.picture = [this](const QString& name) { return notebookPicture(name); };
  host.items = [this](const QString& words) {
    const QJsonObject page = notebookPage(m_snapshot.notebook, m_page->page());
    return linkItems({{QStringLiteral("text"), words},
                      {QStringLiteral("component"), textOf(page, "component")},
                      {QStringLiteral("limit"), kOffered}});
  };
  host.openLink = [this](const PageLink& link) {
    afterEventWhenIdle(*this, this, [this, link] { openPageLink(link); });
  };
  host.check = [this](const PageLine& line) {
    afterEventWhenIdle(*this, this, [this, line] { checkTodo(line); });
  };
  host.pinTodo = [this](const PageLine& line, const QJsonObject& link) {
    afterEventWhenIdle(*this, this, [this, line, link] { pinTodo(line, link); });
  };
  host.freeName = [this](const QString& name) { return freeNotebookFileName(name); };
  host.fitPicture = [this](const QByteArray& bytes, QString& name) { return fittedPicture(bytes, name); };
  host.readFile = [this](const QString& path) { return readNotebookFile(path); };
  host.chooseFile = [this](bool picture) {
    afterEventWhenIdle(*this, this, [this, picture] {
      const QString path = dialogOpenFileName(this, picture ? tr("Add Picture") : tr("Attach File"), QString(),
                                              picture ? tr("Pictures (*.png *.jpg *.jpeg)") : tr("All files (*)"));
      if (!path.isEmpty()) {
        m_page->insertFiles({path});
      }
    });
  };
  host.namePlace = [this] { afterEventWhenIdle(*this, this, [this] { startNotebookPick(QStringLiteral("place"), QString()); }); };
  host.act = [this](const QString& action) {
    afterEventWhenIdle(*this, this, [this, action] { pageAction(action); });
  };
  m_page->setHost(std::move(host));
  if (qEnvironmentVariableIsSet("MITCAD_LOG_PICKS")) {
    // For UI tests: where a click in the view offers the page a link. No
    // command's input lists the places then.
    connect(qApp, &QApplication::focusChanged, m_page, [this](QWidget*, QWidget* now) {
      if (now != nullptr && now == m_page->text()) {
        TestSync::singleShot(0, m_page, [this] { logIdlePickPlaces(); });
      }
    });
  }
  if (m_chat != nullptr) {
    connect(m_chat, &agent::ChatController::setupChanged, m_page, [this] { followPageAssistant(); });
  }
  if (m_nativeUi) {
    // Beside the AppKit window, as the Annotations window is.
    auto* window = new QDialog(this);
    window->setObjectName(QStringLiteral("notebookWindow"));
    window->setWindowTitle(tr("Notebook"));
    auto* layout = new QVBoxLayout(window);
    layout->addWidget(m_page);
    window->resize(kPageCardWidth, 620);
    connect(window, &QDialog::finished, this, [this] { m_page->flush(); });
    m_pageContainer = window;
  } else if (m_floating != nullptr) {
    auto* card = new GlassCard;
    card->setObjectName(QStringLiteral("notebookCard"));
    card->setTitle(tr("Notebook"));
    QToolButton* close = cardHeaderButton(QStringLiteral("notebookClose"), QStringLiteral("dismiss"), 16, tr("Hide the page"));
    connect(close, &QToolButton::clicked, this, [this] { setPageShown(false); });
    card->addHeaderWidget(close);
    card->setContent(m_page, QMargins(8, 4, 8, 8));
    card->setWidthAdjustable(kPageCardMinimumWidth, Qt::LeftEdge);
    const int remembered = QSettings().value(kPageCardWidthKey).toInt();
    connect(card, &GlassCard::widthChosen, this, [card] {
      QSettings().setValue(kPageCardWidthKey, std::max(card->slot().width(), kPageCardMinimumWidth));
    });
    m_floating->addCard(card, FloatingLayout::Anchor::Right,
                        {remembered > 0 ? std::max(remembered, kPageCardMinimumWidth) : kPageCardWidth, {}, 1.0, false});
    m_pageContainer = card;
  } else {
    auto* dock = new QDockWidget(tr("Notebook"), this);
    dock->setObjectName(QStringLiteral("notebookDock"));
    dock->setWidget(m_page);
    addDockWidget(Qt::RightDockWidgetArea, dock);
    dock->toggleViewAction()->setVisible(false);
    dock->hide();
    m_pageContainer = dock;
  }
}

void MainWindow::setPageShown(bool shown) {
  if (m_pageContainer == nullptr || m_pageContainer->isHidden() != shown) {
    return;
  }
  if (!shown && !m_page->flush()) {
    return; // what is written cannot be saved now: it stays in sight
  }
  m_pageContainer->setVisible(shown);
  if (m_floating != nullptr) {
    m_floating->requestLayout();
  }
  qDebug().noquote() << QStringLiteral("Notebook panel %1").arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
}

PageShown MainWindow::readPage(const QString& id, const QString& text, const QJsonArray& links) {
  if (modelBusy()) {
    return {};
  }
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("notebook_page")},
                    {QStringLiteral("id"), id},
                    {QStringLiteral("editor"), true}};
  if (!text.isNull()) {
    asked.insert(QStringLiteral("text"), text);
    asked.insert(QStringLiteral("links"), links);
  }
  try {
    return pageShown(queryObject(asked).value(QStringLiteral("editor")).toObject());
  } catch (const std::exception& error) {
    qDebug().noquote() << QStringLiteral("Page not read: %1: %2").arg(id, logname::text(errorText(error)));
    return {};
  }
}

QJsonArray MainWindow::linkItems(const QJsonObject& asked) {
  if (modelBusy()) {
    return {};
  }
  QJsonObject query = asked;
  query.insert(QStringLiteral("query"), QStringLiteral("link_items"));
  QJsonArray items;
  try {
    for (const QJsonValue& value : queryObject(query).value(QStringLiteral("items")).toArray()) {
      QJsonObject item = value.toObject();
      item.insert(QStringLiteral("says"), kindSaid(textOf(item, "kind")));
      items.append(item);
    }
  } catch (const std::exception& error) {
    qDebug().noquote() << QStringLiteral("Link items not read: %1").arg(logname::text(errorText(error)));
  }
  return items;
}

bool MainWindow::runNotebookCommand(const QJsonObject& command, const QString& what, QJsonObject* answer) {
  // As a comment's change (runCommentCommand): also beside an open panel,
  // outside its undo range. The log has the command, never a page's words.
  const bool inPanel = m_mode == Mode::Command && m_session && !windowReadOnly();
  const QString name = textOf(command, "cmd");
  if (!inPanel && !canChangeModel(true)) {
    const QString readOnly = readOnlyReason();
    const QString why = readOnly.isEmpty() ? changeBlockedReason() : readOnly;
    showHint(why);
    qDebug().noquote() << QStringLiteral("Notebook command refused: %1: %2").arg(name, logname::text(why));
    return false;
  }
  qDebug().noquote() << QStringLiteral("Notebook command: %1 %2").arg(name, textOf(command, "id"));
  const bool done = inPanel || answer == nullptr ? runVisibilityCommands(QJsonArray{command}, what)
                                                 : runModelCommand(command, answer);
  if (!done) {
    qDebug().noquote() << QStringLiteral("Notebook command refused: %1: %2").arg(name, logname::text(lastError()));
  }
  return done;
}

bool MainWindow::savePage(const QString& id, const QString& text, const QJsonArray& links, const QJsonArray& files,
                          bool continues, bool byAgent) {
  if (id == kInstructions) {
    const std::optional<QJsonArray> before = reviewBeforeWriting(byAgent);
    if (!runNotebookCommand({{QStringLiteral("cmd"), QStringLiteral("set_design_instructions")},
                             {QStringLiteral("text"), text}},
                            tr("Design Instructions"))) {
      return false;
    }
    if (!byAgent) {
      // Written here: opening this text from MitCad Cloud later warns of
      // nothing.
      agent::noteAuthoredHere(text);
    }
    // What waits for the review is looked at a moment later, as after every
    // change of the design (registerAgentContentCommands): Share with AI saves
    // first and approves at once, and no notice may ask for that review.
    shareWritten(before);
    return true;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_page")}, {QStringLiteral("id"), id},
                      {QStringLiteral("text"), text},                      {QStringLiteral("unmarked"), true},
                      {QStringLiteral("continues"), continues}};
  if (!links.isEmpty()) {
    command.insert(QStringLiteral("links"), links);
  }
  if (!files.isEmpty()) {
    command.insert(QStringLiteral("files"), files);
  }
  const std::optional<QJsonArray> before = reviewBeforeWriting(byAgent);
  if (!runNotebookCommand(command, tr("Edit Page"))) {
    return false;
  }
  shareWritten(before);
  return true;
}

QString MainWindow::pageWhere(const QJsonObject& page) const {
  const QString component = textOf(page, "component");
  QStringList path{component == QLatin1String("C0") ? documentName() : m_snapshot.componentName(component)};
  if (const QString folder = textOf(page, "folder"); !folder.isEmpty()) {
    path << folder.split(QLatin1Char('/'));
  }
  return path.join(QStringLiteral(" › "));
}

void MainWindow::openPage(const QString& id, int line, bool keyboard) {
  if (m_page == nullptr) {
    return;
  }
  const bool instructions = id == kInstructions;
  const QJsonObject page = notebookPage(m_snapshot.notebook, id);
  if (!instructions && page.isEmpty()) {
    return;
  }
  if (!m_page->open(instructions ? PagePanel::Kind::Instructions : PagePanel::Kind::Page, id,
                    instructions ? tr("Design Instructions") : textOf(page, "name"),
                    instructions ? documentName() : pageWhere(page), keepsNoChange())) {
    if (modelBusy()) {
      showHint(tr("The design is being computed; open the page again when it is done."));
    }
    return;
  }
  lookForChatAgent(); // Plan and Run say whether they can be used
  followPageAssistant();
  setPageShown(true);
  if (m_nativeUi && keyboard) {
    m_pageContainer->raise();
    m_pageContainer->activateWindow();
  }
  if (line >= 0) {
    m_page->goToLine(line);
  }
  if (keyboard) {
    m_page->text()->setFocus(Qt::OtherFocusReason);
  }
}

void MainWindow::renameNotebookRow(BrowserNode::Type type, const QString& uid, const QString& component) {
  if (m_controller == nullptr) {
    return;
  }
  BrowserNode row;
  row.type = type;
  row.uid = uid;
  row.component = component;
  row.occurrence = component.isEmpty() || component == QLatin1String("C0") ? QString()
                                                                            : m_snapshot.firstOccurrence(component);
  m_controller->browser()->startRename(row);
}

void MainWindow::openAnnotationRow(const QString& name) {
  openAnnotations();
  if (auto* window = static_cast<AnnotationsWindow*>(m_annotationsWindow.data())) {
    window->selectNames({name});
  }
}

void MainWindow::followNotebook() {
  // A picture's name may be another file's now.
  if (const QJsonValue files = m_snapshot.notebook.value(QStringLiteral("files")); files != m_notebookFiles) {
    m_notebookFiles = files;
    m_notebookPictures.clear();
  }
  if (m_page == nullptr) {
    return;
  }
  // Another design in this window: its pages have the same ids.
  if (m_notebookDocument != m_mcpDocumentId) {
    m_notebookDocument = m_mcpDocumentId;
    m_page->closePage();
    setPageShown(false);
    return;
  }
  if (m_page->kind() == PagePanel::Kind::Instructions) {
    m_page->follow(tr("Design Instructions"), documentName(), keepsNoChange());
  } else if (m_page->kind() == PagePanel::Kind::Page) {
    const QJsonObject page = notebookPage(m_snapshot.notebook, m_page->page());
    if (page.isEmpty()) {
      m_page->closePage(); // deleted, or another design
      setPageShown(false);
    } else {
      m_page->follow(textOf(page, "name"), pageWhere(page), keepsNoChange());
      followPageAssistant();
    }
  }
}

bool MainWindow::flushNotebook() { return m_page == nullptr || m_page->flush(); }

bool MainWindow::notebookUnsaved() const { return m_page != nullptr && m_page->unsaved(); }

// ---------------------------------------------------------------------------
// The Browser's rows

void MainWindow::runNotebookAction(const QString& action, const QString& uid, const QString& component) {
  // After the menu or the click has ended, never while a job has the model.
  afterEventWhenIdle(*this, this, [this, action, uid, component] {
    const QJsonObject page = notebookPage(m_snapshot.notebook, uid);
    const QString value = action.section(QLatin1Char(':'), 1);
    if (action == QLatin1String("open")) {
      openPage(uid);
    } else if (action == QLatin1String("instructions")) {
      openPage(kInstructions);
    } else if (action == QLatin1String("todos")) {
      openComments();
    } else if (action == QLatin1String("new_page")) {
      // In the folder the menu was opened on, if any.
      QJsonObject answer;
      if (flushNotebook() &&
          runNotebookCommand({{QStringLiteral("cmd"), QStringLiteral("add_page")},
                              {QStringLiteral("name"), tr("Page")},
                              {QStringLiteral("component"), component},
                              {QStringLiteral("folder"), uid}},
                             tr("New Page"), &answer)) {
        const QString id = textOf(answer, "id");
        openPage(id);
        renameNotebookRow(BrowserNode::Type::Page, id, component);
      }
    } else if (action == QLatin1String("new_folder")) {
      const QString parent = uid.isEmpty() ? QString() : uid + QLatin1Char('/');
      const QStringList there = notebookFoldersOf(m_snapshot.notebook, component);
      QString path = parent + tr("Folder");
      for (int n = 2; there.contains(path); ++n) {
        path = parent + tr("Folder %1").arg(n);
      }
      if (runNotebookCommand({{QStringLiteral("cmd"), QStringLiteral("add_page_folder")},
                              {QStringLiteral("component"), component},
                              {QStringLiteral("path"), path}},
                             tr("New Folder"))) {
        renameNotebookRow(BrowserNode::Type::PageFolder, path, component);
      }
    } else if (action == QLatin1String("search")) {
      searchNotebook();
    } else if (action == QLatin1String("export")) {
      exportNotebook();
    } else if (action == QLatin1String("import")) {
      importNotebook(component);
    } else if (action == QLatin1String("read_linked")) {
      readLinkedNotebook(component);
    } else if (action == QLatin1String("pin")) {
      startNotebookPick(QStringLiteral("page"), uid);
    } else if (action == QLatin1String("unpin")) {
      runNotebookCommand({{QStringLiteral("cmd"), QStringLiteral("pin_page")},
                          {QStringLiteral("id"), uid},
                          {QStringLiteral("target"), QJsonValue()}},
                         tr("Remove Pin"));
    } else if (action == QLatin1String("show_pin")) {
      const QJsonObject pin = page.value(QStringLiteral("pin")).toObject();
      revealLinkTarget(pin.value(QStringLiteral("target")).toObject(), pin.value(QStringLiteral("places")).toArray());
    } else if (action.startsWith(QLatin1String("shows:"))) {
      const QJsonObject pin = page.value(QStringLiteral("pin")).toObject();
      runNotebookCommand({{QStringLiteral("cmd"), QStringLiteral("pin_page")},
                          {QStringLiteral("id"), uid},
                          {QStringLiteral("target"), pin.value(QStringLiteral("target"))},
                          {QStringLiteral("shows"), value}},
                         tr("Pin Shows"));
    } else if (action == QLatin1String("up") || action == QLatin1String("down")) {
      bool possible = false;
      const QString before = pageBefore(m_snapshot.notebook, uid, action == QLatin1String("up"), possible);
      if (possible) {
        QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("move_page")}, {QStringLiteral("id"), uid}};
        if (!before.isEmpty()) {
          command.insert(QStringLiteral("before"), before);
        }
        runNotebookCommand(command, tr("Move Page"));
      }
    } else if (action.startsWith(QLatin1String("folder:"))) {
      runNotebookCommand({{QStringLiteral("cmd"), QStringLiteral("move_page")},
                          {QStringLiteral("id"), uid},
                          {QStringLiteral("folder"), value}},
                         tr("Move Page"));
    } else if (action == QLatin1String("new_place")) {
      startNotebookPick(QStringLiteral("place"), QString());
    } else if (action == QLatin1String("move_place")) {
      startNotebookPick(QStringLiteral("move_place"), uid);
    } else if (action == QLatin1String("show_place")) {
      showNamedPlace(uid);
    } else if (action == QLatin1String("annotation_edit")) {
      editAnnotationNamed(uid);
    } else if (action == QLatin1String("annotation_list")) {
      openAnnotationRow(uid);
    } else if (action.startsWith(QLatin1String("annotation:"))) {
      QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_annotation")}, {QStringLiteral("name"), uid},
                          {QStringLiteral("visible"), value != QLatin1String("hidden")}};
      if (value != QLatin1String("hidden")) {
        command.insert(QStringLiteral("shows"), value);
      }
      runAnnotationCommand(command, tr("Edit %1").arg(uid));
    }
  });
}

// ---------------------------------------------------------------------------
// Places: pins, Named Places, what a click in the view offers

namespace {

// What a pick is as a link's target: a component as such, everything else as
// a comment's target.
QJsonObject linkTargetOf(const SelectionItem& item, const QString& component) {
  if (item.kind == SelectKind::Component) {
    return {{QStringLiteral("component"), item.owner}};
  }
  const std::optional<QJsonObject> target = commentTargetOf(item, component, false);
  return target ? QJsonObject{{QStringLiteral("item"), *target}} : QJsonObject();
}

bool takesName(SelectKind kind) {
  return kind == SelectKind::Face || kind == SelectKind::Edge || kind == SelectKind::Vertex ||
         kind == SelectKind::SketchPoint || kind == SelectKind::Point;
}

} // namespace

void MainWindow::startNotebookPick(const QString& what, const QString& id) {
  if (m_mode != Mode::Idle || m_session) {
    showHint(changeBlockedReason());
    return;
  }
  m_notebookPick = what;
  m_notebookPickId = id;
  if (takeNotebookPick()) {
    return; // what is selected already
  }
  showHint(what == QLatin1String("page")
               ? tr("Click where the page is pinned: a component, a body, a face, an edge or a point. Esc cancels")
               : tr("Click the face, edge or point to name. Esc cancels"));
  qDebug().noquote() << QStringLiteral("Notebook waits for a pick: %1").arg(what);
}

bool MainWindow::endNotebookPick() {
  if (m_notebookPick.isEmpty()) {
    return false;
  }
  m_notebookPick.clear();
  m_notebookPickId.clear();
  qDebug().noquote() << QStringLiteral("Notebook pick ended");
  return true;
}

bool MainWindow::takeNotebookPick() {
  if (m_notebookPick.isEmpty() || m_selection.size() != 1 || m_mode != Mode::Idle) {
    return false;
  }
  const SelectionItem item = m_selection.first();
  const QJsonObject target = linkTargetOf(item, m_snapshot.bodies.value(item.owner).component);
  const bool page = m_notebookPick == QLatin1String("page");
  if (target.isEmpty() || (!page && !takesName(item.kind))) {
    return false;
  }
  const QString what = std::exchange(m_notebookPick, QString());
  const QString id = std::exchange(m_notebookPickId, QString());
  afterEventWhenIdle(*this, this, [this, what, id, target] {
    if (what == QLatin1String("page")) {
      const QJsonObject pin = notebookPage(m_snapshot.notebook, id).value(QStringLiteral("pin")).toObject();
      QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("pin_page")},
                          {QStringLiteral("id"), id},
                          {QStringLiteral("target"), target}};
      if (!pin.isEmpty()) {
        command.insert(QStringLiteral("shows"), pin.value(QStringLiteral("shows")));
      }
      runNotebookCommand(command, tr("Pin Page"));
      return;
    }
    const QJsonValue place = target.value(QStringLiteral("item"));
    if (what == QLatin1String("move_place")) {
      runNotebookCommand({{QStringLiteral("cmd"), QStringLiteral("edit_named_place")},
                          {QStringLiteral("id"), id},
                          {QStringLiteral("target"), place}},
                         tr("Move Named Place"));
      return;
    }
    bool given = false;
    const QString name = dialogText(this, tr("New Named Place"), tr("Name of this place"), QString(), &given).trimmed();
    if (!given || name.isEmpty()) {
      return;
    }
    QJsonObject answer;
    if (!runNotebookCommand({{QStringLiteral("cmd"), QStringLiteral("add_named_place")},
                             {QStringLiteral("name"), name},
                             {QStringLiteral("target"), place}},
                            tr("New Named Place"), &answer)) {
      showError(lastError());
      return;
    }
    if (m_page != nullptr && m_page->writing()) {
      // The link to it where the page is being written, by the name that
      // finds it from there.
      const int number = textOf(answer, "id").mid(1).toInt();
      const QJsonObject open = notebookPage(m_snapshot.notebook, m_page->page());
      for (const QJsonValue& value : linkItems({{QStringLiteral("text"), name},
                                                {QStringLiteral("component"), textOf(open, "component")}})) {
        const QJsonObject offered = value.toObject();
        const QJsonObject found = offered.value(QStringLiteral("target")).toObject();
        if (found.value(QStringLiteral("place")).toInt() == number) {
          m_page->insertLink(textOf(offered, "link"), found, false);
          break;
        }
      }
    }
  });
  return true;
}

void MainWindow::followNotebookSelection() {
  if (takeNotebookPick()) {
    return;
  }
  if (m_page == nullptr || !m_page->writing() || m_pageContainer->isHidden()) {
    return;
  }
  if (m_selection.size() != 1 || modelBusy() || m_mode != Mode::Idle) {
    m_page->offer({}, false);
    return;
  }
  const SelectionItem& item = m_selection.first();
  const QJsonObject target = linkTargetOf(item, m_snapshot.bodies.value(item.owner).component);
  const QJsonObject page = notebookPage(m_snapshot.notebook, m_page->page());
  QJsonArray items;
  if (target.contains(QStringLiteral("item"))) {
    items = linkItems({{QStringLiteral("at"), target.value(QStringLiteral("item"))},
                       {QStringLiteral("component"), textOf(page, "component")}});
  } else if (!target.isEmpty()) {
    for (const QJsonValue& value : linkItems({{QStringLiteral("text"), m_snapshot.componentName(item.owner)},
                                              {QStringLiteral("component"), textOf(page, "component")}})) {
      if (value.toObject().value(QStringLiteral("target")).toObject() == target) {
        items.append(value);
      }
    }
  }
  m_page->offer(items, takesName(item.kind));
}

void MainWindow::showNamedPlace(const QString& id) {
  for (const QJsonValue& value : m_snapshot.notebook.value(QStringLiteral("places")).toArray()) {
    const QJsonObject place = value.toObject();
    if (textOf(place, "id") == id) {
      if (place.value(QStringLiteral("lost")).toBool()) {
        showWarning(tr("The place %1 named is no longer in the design: choose another in its menu.").arg(textOf(place, "name")));
      }
      revealLinkTarget({{QStringLiteral("item"), place.value(QStringLiteral("target"))}},
                       place.value(QStringLiteral("places")).toArray());
      return;
    }
  }
}

void MainWindow::revealLinkTarget(const QJsonObject& target, const QJsonArray& places) {
  if (m_mode != Mode::Idle || m_session) {
    showHint(changeBlockedReason());
    return;
  }
  Selection items;
  if (target.contains(QStringLiteral("component"))) {
    const QString component = textOf(target, "component");
    items.append(SelectionItem{SelectKind::Component, component, QString(), QString(),
                               m_snapshot.firstOccurrence(component)});
  } else {
    items = commentTargetItems(target.value(QStringLiteral("item")).toObject());
  }
  std::vector<gp_Pnt> points;
  if (!items.isEmpty()) {
    setSelection(items);
    QString missing;
    if (!mcpItemCorners(items, points, &missing)) {
      points.clear();
    }
  }
  const bool whole = !points.empty();
  if (!whole) {
    // A free point, or a place that is gone: where it was.
    if (const QJsonArray at = places.isEmpty() ? QJsonArray() : places.first().toArray(); at.size() == 3) {
      points.push_back(gp_Pnt(at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble()));
    }
  }
  if (!points.empty()) {
    revealInView(*m_viewer, points, whole);
  }
  qDebug().noquote() << QStringLiteral("Link target shown: %1")
                            .arg(items.isEmpty() ? QStringLiteral("nothing selected") : items.first().logDescription());
}

// ---------------------------------------------------------------------------
// Links and to-dos on the page

void MainWindow::openPageLink(const PageLink& link) {
  if (link.state == QLatin1String("missing")) {
    showHint(tr("Nothing in the design is called %1.").arg(link.name));
    return;
  }
  if (link.state == QLatin1String("broken")) {
    showWarning(tr("%1 is no longer in the design. Undo brings it back, or link to something else.").arg(link.name));
    return;
  }
  if (link.state == QLatin1String("several")) {
    // Never guessed: the user says which.
    QMenu menu(this);
    for (const QJsonValue& value : link.candidates) {
      const QJsonObject item = value.toObject();
      QAction* action = menu.addAction(tr("%1  (%2)").arg(textOf(item, "whole"), kindSaid(textOf(item, "kind"))));
      connect(action, &QAction::hovered, this, [this, target = item.value(QStringLiteral("target")).toObject()] {
        if (target.contains(QStringLiteral("item"))) {
          setSelection(commentTargetItems(target.value(QStringLiteral("item")).toObject()));
        }
      });
      connect(action, &QAction::triggered, this,
              [this, chosen = QJsonObject{{QStringLiteral("name"), link.name},
                                          {QStringLiteral("target"), item.value(QStringLiteral("target"))},
                                          {QStringLiteral("line"), link.line},
                                          {QStringLiteral("column"), link.column}}] {
                afterEventWhenIdle(*this, this, [this, chosen] {
                  if (m_page != nullptr && m_page->flush()) {
                    savePage(m_page->page(), m_page->text()->pageText(), QJsonArray{chosen}, {}, false, false);
                  }
                });
              });
    }
    execMenu(&menu, QCursor::pos());
    return;
  }
  openLinkTarget(link.target);
}

void MainWindow::openLinkTarget(const QJsonObject& target) {
  const auto number = [&target](const char* key) { return target.value(QLatin1String(key)).toInt(); };
  if (target.contains(QStringLiteral("page"))) {
    openPage(QStringLiteral("N%1").arg(number("page")));
  } else if (target.contains(QStringLiteral("place"))) {
    showNamedPlace(QStringLiteral("P%1").arg(number("place")));
  } else if (target.contains(QStringLiteral("todo"))) {
    openComments();
    if (auto* window = static_cast<CommentsWindow*>(m_commentsWindow.data())) {
      window->selectComment(QStringLiteral("C%1").arg(number("todo")));
    }
  } else if (target.contains(QStringLiteral("annotation"))) {
    for (const QJsonValue& value : std::as_const(m_snapshot.measurements)) {
      if (value.toObject().value(QStringLiteral("number")).toInt() == number("annotation")) {
        openAnnotationRow(textOf(value.toObject(), "name"));
      }
    }
  } else if (target.contains(QStringLiteral("drawing"))) {
    openDrawing(textOf(target, "drawing"));
  } else if (target.contains(QStringLiteral("file"))) {
    openNotebookFile(number("file"));
  } else if (const QJsonObject item = target.value(QStringLiteral("item")).toObject();
             item.contains(QStringLiteral("parameter"))) {
    trigger(QStringLiteral("solid.parameters"));
  } else {
    revealLinkTarget(target, {});
  }
}

void MainWindow::checkTodo(const PageLine& line) {
  if (line.todo <= 0) {
    return;
  }
  const QString id = QStringLiteral("C%1").arg(line.todo);
  if (line.status == QLatin1String("addressed")) {
    QMenu menu(this);
    connect(menu.addAction(tr("Accept")), &QAction::triggered, this, [this, id] {
      afterEventWhenIdle(*this, this, [this, id] {
        runCommentCommand({{QStringLiteral("cmd"), QStringLiteral("resolve_comment")}, {QStringLiteral("id"), id}},
                          tr("Accept To-do %1").arg(id.mid(1)));
      });
    });
    connect(menu.addAction(tr("Send Back…")), &QAction::triggered, this,
            [this, id] { afterEventWhenIdle(*this, this, [this, id] { sendBackTodo(id); }); });
    execMenu(&menu, QCursor::pos());
    return;
  }
  const bool done = line.status == QLatin1String("resolved");
  runCommentCommand({{QStringLiteral("cmd"), done ? QStringLiteral("reopen_comment") : QStringLiteral("resolve_comment")},
                     {QStringLiteral("id"), id}},
                    done ? tr("Open To-do %1").arg(id.mid(1)) : tr("Finish To-do %1").arg(id.mid(1)));
}

void MainWindow::sendBackTodo(const QString& id) {
  const CommentsShown shown = commentsOf(m_commentsAnswer);
  const CommentShown* comment = commentById(shown.comments, id);
  if (comment == nullptr) {
    return;
  }
  const std::optional<QString> text =
      askCommentText(this, tr("Send Back To-do %1").arg(comment->number), comment->label, true,
                     commentEntry(*comment, commentAnswered(*comment, 0)));
  if (!text) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("reopen_comment")}, {QStringLiteral("id"), id}};
  if (!text->isEmpty()) {
    command.insert(QStringLiteral("text"), *text);
    command.insert(QStringLiteral("author"), QStringLiteral("user"));
  }
  runCommentCommand(command, tr("Send Back To-do %1").arg(comment->number), true);
}

void MainWindow::pinTodo(const PageLine& line, const QJsonObject& link) {
  if (line.todo <= 0) {
    return;
  }
  const QString id = QStringLiteral("C%1").arg(line.todo);
  QJsonObject target = link.value(QStringLiteral("item")).toObject();
  if (const int place = link.value(QStringLiteral("place")).toInt(); place > 0) {
    for (const QJsonValue& value : m_snapshot.notebook.value(QStringLiteral("places")).toArray()) {
      if (textOf(value.toObject(), "id") == QStringLiteral("P%1").arg(place)) {
        target = value.toObject().value(QStringLiteral("target")).toObject();
      }
    }
  }
  if (line.pin == QLatin1String("none") && link.contains(QStringLiteral("component"))) {
    runCommentCommand({{QStringLiteral("cmd"), QStringLiteral("pin_todo_to_component")},
                       {QStringLiteral("id"), id},
                       {QStringLiteral("component"), textOf(link, "component")}},
                      tr("Pin To-do %1").arg(line.todo));
  } else if (line.pin == QLatin1String("none") && !target.isEmpty()) {
    runCommentCommand({{QStringLiteral("cmd"), QStringLiteral("retarget_comment")},
                       {QStringLiteral("id"), id},
                       {QStringLiteral("target"), target}},
                      tr("Pin To-do %1").arg(line.todo));
  } else {
    retargetComment(id); // a pick, or what is selected
  }
}

// ---------------------------------------------------------------------------
// Pictures and files

QImage MainWindow::notebookPicture(const QString& name) {
  if (m_page != nullptr && m_page->kind() == PagePanel::Kind::Linked) {
    return m_linkedPictures.value(name);
  }
  const auto known = m_notebookPictures.constFind(name);
  if (known != m_notebookPictures.cend()) {
    return known.value();
  }
  if (modelBusy()) {
    return {};
  }
  try {
    const QJsonObject file = queryObject({{QStringLiteral("query"), QStringLiteral("notebook_file")},
                                          {QStringLiteral("name"), name}});
    const QImage image = commentThumbnail(QByteArray::fromBase64(textOf(file, "data").toLatin1()), QSize(1600, 1200));
    m_notebookPictures.insert(name, image);
    return image;
  } catch (const std::exception&) {
    return {}; // the page says that it is not there
  }
}

QString MainWindow::freeNotebookFileName(const QString& name) const {
  QStringList there;
  for (const QJsonValue& value : m_snapshot.notebook.value(QStringLiteral("files")).toArray()) {
    there << textOf(value.toObject(), "name").toLower();
  }
  const QFileInfo info(name);
  const QString end = info.suffix().isEmpty() ? QString() : QLatin1Char('.') + info.suffix();
  // A link's own signs would end the link.
  QString base = info.completeBaseName();
  for (const QChar sign : {QLatin1Char('['), QLatin1Char(']'), QLatin1Char('|')}) {
    base.replace(sign, QLatin1Char(' '));
  }
  base = base.trimmed().isEmpty() ? tr("File") : base.trimmed();
  QString free = base + end;
  for (int n = 2; there.contains(free.toLower()); ++n) {
    free = QStringLiteral("%1 %2%3").arg(base).arg(n).arg(end);
  }
  return free;
}

QByteArray MainWindow::fittedPicture(const QByteArray& bytes, QString& name) {
  CommentImageFile file;
  const QString problem = commentImageProblem(bytes, &file);
  if (problem.isEmpty()) {
    return bytes;
  }
  QImage image = QImage::fromData(bytes);
  if (image.isNull() || bytes.size() <= kMaxCommentImageBytes) {
    showWarning(tr("The picture cannot go on the page: %1.").arg(problem));
    return {};
  }
  // Too large: scaled down until it fits.
  const agent::ReferenceLimits limits;
  const QSize was = image.size();
  for (int tries = 0; tries < 12; ++tries) {
    QString why;
    const QByteArray smaller = agent::encodeReferencePicture(image, limits, &why);
    if (!smaller.isEmpty()) {
      name = agent::pictureFileName(name, smaller);
      showStatus(tr("The picture was larger than 4 MB and is kept at %1 × %2 pixels").arg(image.width()).arg(image.height()),
                 NoticeLevel::Information);
      qInfo().noquote() << QStringLiteral("Page picture scaled: %1 x %2 to %3 x %4")
                               .arg(was.width())
                               .arg(was.height())
                               .arg(image.width())
                               .arg(image.height());
      return smaller;
    }
    image = image.scaled(image.size() * 3 / 4, Qt::KeepAspectRatio, Qt::SmoothTransformation);
  }
  showWarning(tr("The picture cannot be made small enough for the page."));
  return {};
}

QByteArray MainWindow::readNotebookFile(const QString& path) {
  QFile file(path);
  if (QFileInfo(path).isDir() || !file.open(QIODevice::ReadOnly)) {
    showWarning(tr("The file %1 cannot be read.").arg(QFileInfo(path).fileName()));
    return {};
  }
  if (file.size() > kMaxFile) {
    showWarning(tr("The file %1 is larger than 32 MB.").arg(QFileInfo(path).fileName()));
    return {};
  }
  const QByteArray bytes = file.readAll();
  if (bytes.isEmpty()) {
    showWarning(tr("The file %1 is empty.").arg(QFileInfo(path).fileName()));
  }
  return bytes;
}

void MainWindow::openNotebookFile(int number) {
  QJsonObject file;
  try {
    file = queryObject({{QStringLiteral("query"), QStringLiteral("notebook_file")},
                        {QStringLiteral("name"), QStringLiteral("F%1").arg(number)}});
  } catch (const std::exception& error) {
    showError(errorText(error));
    return;
  }
  const QString name = textOf(file, "name");
  const QByteArray bytes = QByteArray::fromBase64(textOf(file, "data").toLatin1());
  if (file.value(QStringLiteral("picture")).toBool()) {
    showCommentImage(this, bytes, name, name, false, tr("Picture"));
    return;
  }
  // Another program gets it only when the user says so, and a program or a
  // script is never started: it can only be saved.
  const bool program = isProgram(file);
  QMessageBox box(QMessageBox::Question, tr("Attached File"),
                  program ? tr("%1 is a program or a script. MitCad does not open it; you can save it.").arg(name)
                          : tr("Open %1 in another program?").arg(name),
                  QMessageBox::Cancel, this);
  QPushButton* open = program ? nullptr : box.addButton(tr("Open"), QMessageBox::AcceptRole);
  QPushButton* save = box.addButton(tr("Save As…"), QMessageBox::ActionRole);
  agent::markUserOnly(open, tr("Only the user opens an attached file."));
  box.setDefaultButton(QMessageBox::Cancel);
  prepareModal(&box);
  execDialog(&box);
  const auto write = [this, &bytes](const QString& path) {
    QFile out(path);
    if (!out.open(QIODevice::WriteOnly) || out.write(bytes) != bytes.size()) {
      showError(tr("The file %1 could not be written.").arg(QFileInfo(path).fileName()));
      return false;
    }
    return true;
  };
  if (box.clickedButton() == save) {
    const QString path = dialogSaveFileName(this, tr("Save Attached File"), name);
    if (!path.isEmpty()) {
      write(path);
    }
  } else if (open != nullptr && box.clickedButton() == open) {
    // A copy in a folder of its own, gone with the window.
    if (!m_notebookOpened) {
      m_notebookOpened = std::make_shared<QTemporaryDir>();
    }
    const QString path = m_notebookOpened->filePath(QFileInfo(name).fileName());
    QFile::setPermissions(path, QFile::ReadOwner | QFile::WriteOwner); // one opened before
    QFile::remove(path);
    if (write(path)) {
      QFile::setPermissions(path, QFile::ReadOwner);
      qInfo().noquote() << QStringLiteral("Attached file opened: %1").arg(logname::file(name));
      QDesktopServices::openUrl(QUrl::fromLocalFile(path));
    }
  }
}

// ---------------------------------------------------------------------------
// Search, Export, Import, a linked design's pages

void MainWindow::searchNotebook() {
  if (m_notebookSearch == nullptr) {
    auto* search = new NotebookSearch(this);
    search->find = [this](const QString& words) {
      if (modelBusy() || !flushNotebook()) {
        return QJsonObject();
      }
      try {
        return queryObject({{QStringLiteral("query"), QStringLiteral("notebook_search")}, {QStringLiteral("text"), words}});
      } catch (const std::exception& error) {
        qDebug().noquote() << QStringLiteral("Notebook not searched: %1").arg(logname::text(errorText(error)));
        return QJsonObject();
      }
    };
    search->nameOf = [this](const QString& id) {
      return textOf(notebookPage(m_snapshot.notebook, id), "name");
    };
    search->open = [this](const QString& id, int line) {
      afterEventWhenIdle(*this, this, [this, id, line] { openPage(id, line); });
    };
    m_notebookSearch = search;
  }
  showDialog(m_notebookSearch);
  m_notebookSearch->raise();
  m_notebookSearch->activateWindow();
}

void MainWindow::exportNotebook() {
  if (!flushNotebook()) {
    return;
  }
  const QString parent = dialogDirectory(this, tr("Export Notebook"));
  if (parent.isEmpty()) {
    return;
  }
  // A folder of its own in the one chosen: nothing there is overwritten.
  const QString base = tr("%1 Notebook").arg(QFileInfo(documentName()).completeBaseName());
  QString folder = QDir(parent).filePath(base);
  for (int n = 2; QFileInfo::exists(folder); ++n) {
    folder = QDir(parent).filePath(QStringLiteral("%1 %2").arg(base).arg(n));
  }
  QJsonObject answer;
  if (!runCommand({{QStringLiteral("cmd"), QStringLiteral("export_notebook")}, {QStringLiteral("path"), folder}}, &answer)) {
    showError(tr("The Notebook could not be exported: %1").arg(lastError()));
    return;
  }
  const int pages = answer.value(QStringLiteral("pages")).toInt();
  showStatus(tr("%n page(s) exported to %1", nullptr, pages).arg(QFileInfo(folder).fileName()), NoticeLevel::Information);
  qInfo().noquote() << QStringLiteral("Notebook exported: %1 page(s)").arg(pages);
}

void MainWindow::importNotebook(const QString& component) {
  if (!flushNotebook()) {
    return;
  }
  const QString folder = dialogDirectory(this, tr("Import Notebook"));
  if (folder.isEmpty()) {
    return;
  }
  QJsonObject answer;
  if (!runNotebookCommand({{QStringLiteral("cmd"), QStringLiteral("import_notebook")},
                           {QStringLiteral("path"), folder},
                           {QStringLiteral("component"), component}},
                          tr("Import Notebook"), &answer)) {
    showError(tr("The folder could not be imported: %1").arg(lastError()));
    return;
  }
  const auto pages = static_cast<int>(answer.value(QStringLiteral("pages")).toArray().size());
  const QJsonArray out = answer.value(QStringLiteral("left_out")).toArray();
  qInfo().noquote() << QStringLiteral("Notebook imported: %1 page(s), %2 left out").arg(pages).arg(out.size());
  if (out.isEmpty()) {
    showStatus(tr("%n page(s) imported", nullptr, pages), NoticeLevel::Information);
    return;
  }
  QStringList lines;
  for (const QJsonValue& value : out) {
    lines << tr("%1: %2").arg(textOf(value.toObject(), "file"), textOf(value.toObject(), "why"));
  }
  QMessageBox box(QMessageBox::Information, tr("Import Notebook"),
                  tr("%n page(s) imported.", nullptr, pages) + QLatin1Char(' ') +
                      tr("%n file(s) or link(s) were left out.", nullptr, static_cast<int>(out.size())),
                  QMessageBox::Ok, this);
  box.setDetailedText(lines.join(QLatin1Char('\n')));
  prepareModal(&box);
  execDialog(&box);
}

void MainWindow::readLinkedNotebook(const QString& component) {
  QJsonObject answer;
  try {
    answer = queryObject({{QStringLiteral("query"), QStringLiteral("linked_notebook")},
                          {QStringLiteral("component"), component}});
  } catch (const std::exception& error) {
    showError(tr("The linked design's Notebook cannot be read: %1").arg(errorText(error)));
    return;
  }
  const QJsonArray pages = answer.value(QStringLiteral("pages")).toArray();
  if (pages.isEmpty()) {
    showHint(tr("The linked design has no pages in its Notebook."));
    return;
  }
  int chosen = 0;
  if (pages.size() > 1) {
    QStringList names;
    for (const QJsonValue& value : pages) {
      const QString folder = textOf(value.toObject(), "folder");
      names << QString(folder.isEmpty() ? QString() : QString(folder + QLatin1Char('/'))) + textOf(value.toObject(), "name");
    }
    bool given = false;
    const QString name = dialogItem(this, tr("Read Notebook"), tr("Page"), names, 0, &given);
    if (!given) {
      return;
    }
    chosen = std::max(0, static_cast<int>(names.indexOf(name)));
  }
  // Its pictures by name, for as long as the page is open.
  m_linkedPictures.clear();
  for (const QJsonValue& value : answer.value(QStringLiteral("files")).toArray()) {
    const QJsonObject file = value.toObject();
    m_linkedPictures.insert(textOf(file, "name"), QImage::fromData(QByteArray::fromBase64(textOf(file, "data").toLatin1())));
  }
  m_linkedNotebook = component;
  const QJsonObject page = pages.at(chosen).toObject();
  m_page->openLinked(textOf(page, "name"), m_snapshot.componentName(component),
                     pageShown(page.value(QStringLiteral("editor")).toObject()));
  setPageShown(true);
}

void MainWindow::pageAction(const QString& action) {
  if (action == QLatin1String("open_linked")) {
    openLinkedDesign(m_linkedNotebook);
  } else if (action == QLatin1String("share")) {
    shareInstructionsPage();
  } else if (action == QLatin1String("plan") || action == QLatin1String("run")) {
    startPageAssistant(action, m_page->page());
  }
}

} // namespace mitcad
