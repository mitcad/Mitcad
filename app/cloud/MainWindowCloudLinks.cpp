// SPDX-License-Identifier: MIT
// MitCad links in the window (mitcad#2403, CloudLinks.hpp): a link handed
// over by the system, a later start or the start's argument is read by the
// core's strict parser (`link_parse`, nothing sent), weighed by the policy
// (MitCad Cloud on, Preferences › Links), read from the window's own
// configured service (`link_target`: its title and author; nothing of a
// design is fetched). Then (mitcad#2459):
// - a project the account may edit (or read, not being public), without a
//   question: its working copy, made or brought up to date as File › Open
//   from MitCad Cloud does, with the link's design open and selected in the
//   Projects panel; a version (`link_version`) opens beside it in a tab of
//   its own as an untitled design "housing v1", as Version History's Open
//   does;
// - someone else's public project: its designs in the link's panel
//   (CloudLinkPanel: a card beside the Projects card, a dock below the
//   Projects dock), the linked one selected, with its title, author and
//   license; nothing is fetched before Open as Copy, which opens the chosen
//   design as a copy in a new tab, unsaved, fetched as Insert from
//   Community fetches a part (a fork into the account's own space, its
//   files in the cache of Community parts), its origin, license and
//   attribution in the root's property set "Community"; Save asks where.
//   With Don't ask again (Preferences › Links) the linked design opens so
//   without the panel;
// - a lesson (MainWindowCloudTutorials.cpp): asked about once ("Open the
//   lesson “Your first sketch” from MitCad Cloud?", with Don't ask again
//   for MitCad Cloud links). A course not trusted yet (mitcad#2679) is
//   asked about with the warning also after Don't ask again, and Open
//   trusts it (by the service and its publication id, in the settings):
//   "Cloud link: the course is not trusted yet: the warning is shown",
//   "Cloud link: the course is trusted now".
// - a component of the Community library (mitcad#6182), without a question
//   or a sign-in: Insert from Library opened on it at the link's version,
//   with its row and Linked or Copy; nothing is fetched or inserted before
//   Insert there.
//
// Logs, one line when the link arrives and one with the answer (ids only in
// the log, never in what a person reads): "Cloud link from argument:
// cloud/open project <id> file <id> version 1; parser: ok; policy: ask",
// "Cloud link from system: <n> bytes; parser: refused (unknown); policy:
// not weighed", "Cloud link: answer: open (own project)" ("cancel", "open,
// design hex-key-tray.mitcad", "open (not asked)", "open, don't ask
// again", "cancel (another link)"), "Cloud link panel: shown, 2 designs
// (a.mitcad | b.mitcad), selected a.mitcad", "Cloud link panel: in
// sight|hidden", "Cloud link: waiting for the kept sign-in" (mitcad#2458),
// "Cloud link: target working_copy, title housing", "Cloud link: opened
// the working copy <project id>, design housing.mitcad", "Cloud link: the
// Projects panel shows housing.mitcad", "Cloud link: opened version 1 of
// <file id> beside it", "Cloud link: opened a copy of <project id> from
// the Community, license MIT, design hex-key-tray.mitcad", "Cloud link:
// not opened: <class>", "Cloud link message: <text>".
//
// A link the "Opening … in MitCad" web page handed over carries its one-off
// hand-over id (`&handoff=<id>`, mitcad#2460): MitCad reports `received`
// when it starts reading the link (before `link_target`), then `opened`,
// `cancelled` (Cancel in the panel or the lesson's question, the sign-in
// or the unsaved changes)
// or `failed` (an error shown), so that the page can go back to the
// project's page; nothing while MitCad Cloud or the links are off. Logged
// "Cloud link: handoff reported opened", "Cloud link: handoff not reported
// (opened): not_found" (never the id, never shown, never retried).
#include "../MainWindow.hpp"

#include <exception>
#include <memory>
#include <stdexcept>
#include <utility>

#include <QAction>
#include <QCheckBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QDockWidget>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QJsonValue>
#include <QLabel>
#include <QMargins>
#include <QPointer>
#include <QPushButton>
#include <QStandardPaths>
#include <QStringList>
#include <QTimer>
#include <QUrl>
#include <QUuid>
#include <QVBoxLayout>
#include <QVector>
#include <QtLogging>

#include "../WindowManager.hpp"
#include "../files/Projects.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/SavedState.hpp"
#include "../framework/FloatingLayout.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Icons.hpp"
#include "../framework/InputTurn.hpp"
#include "../framework/Json.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../projects/ProjectsPanel.hpp"
#include "../tutorials/TutorialSources.hpp"
#include "CloudClient.hpp"
#include "CloudCommunity.hpp"
#include "CloudConsent.hpp"
#include "CloudController.hpp"
#include "CloudLibraryData.hpp"
#include "CloudLinkData.hpp"
#include "CloudLinkPanel.hpp"
#include "CommunityData.hpp"
#include "CommunityPart.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

QString linkTitle() { return QCoreApplication::translate("mitcad::links", "MitCad Cloud Link"); }

// The service as a person reads it: its host (and port), without the scheme.
QString serviceName(const QString& service) {
  const QUrl url(service);
  if (url.host().isEmpty()) {
    return service;
  }
  return url.port() > 0 ? QStringLiteral("%1:%2").arg(url.host()).arg(url.port()) : url.host();
}

// "cloud/open project <id> file <id> version 3", "cloud/tutorial
// publication <id> lesson <id>", "library/insert <library>/<component>
// version 1.0.0 row M5x16 copy" (the log's form of a link).
QString linkLog(const QJsonObject& link) {
  if (link.value(QStringLiteral("form")).toString() == QLatin1String("cloud/tutorial")) {
    QString text = QStringLiteral("cloud/tutorial publication %1").arg(link.value(QStringLiteral("publication")).toString());
    if (const QString lesson = link.value(QStringLiteral("lesson")).toString(); !lesson.isEmpty()) {
      text += QStringLiteral(" lesson %1").arg(lesson);
    }
    return text;
  }
  if (link.value(QStringLiteral("form")).toString() == QLatin1String("library/insert")) {
    QString text = QStringLiteral("library/insert %1/%2 version %3")
                       .arg(link.value(QStringLiteral("library")).toString(),
                            link.value(QStringLiteral("component")).toString(),
                            link.value(QStringLiteral("version")).toString());
    if (const QString row = link.value(QStringLiteral("row")).toString(); !row.isEmpty()) {
      text += QStringLiteral(" row %1").arg(row);
    }
    return text + (link.value(QStringLiteral("copy")).toBool() ? QStringLiteral(" copy") : QStringLiteral(" linked"));
  }
  QString text = QStringLiteral("%1 project %2").arg(link.value(QStringLiteral("form")).toString(),
                                                     link.value(QStringLiteral("project")).toString());
  if (const QString file = link.value(QStringLiteral("file")).toString(); !file.isEmpty()) {
    text += QStringLiteral(" file %1").arg(file);
  }
  if (const int version = link.value(QStringLiteral("version")).toInt(); version > 0) {
    text += QStringLiteral(" version %1").arg(version);
  }
  return text;
}

// `done` for a task's answer, once no job holds `window`'s model
// (mitcad#6319): an answer comes in a job's wait too, and a link then
// reads, asks about or replaces the window's design.
template <typename Done>
auto whenModelReadable(const QPointer<MainWindow>& window, Done done) {
  return [window, done](const auto&... answer) {
    if (window == nullptr) {
      return;
    }
    onceReadable(*window, window, [done, answer...] { done(answer...); })();
  };
}

// A folder of its own for a version (new, empty) in the local application
// data's "cloud-versions"; "" when the system gives no place.
QString versionFolder(const QString& file, int version) {
  const QString base = QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation);
  if (base.isEmpty()) {
    return QString();
  }
  return QDir(base).filePath(QStringLiteral("cloud-versions/%1-v%2-%3")
                                 .arg(file)
                                 .arg(version)
                                 .arg(QUuid::createUuid().toString(QUuid::Id128).left(8)));
}

} // namespace

void MainWindow::linkMessage(const QString& text, bool warning) {
  qInfo().noquote() << QStringLiteral("Cloud link message: %1").arg(logname::text(text));
  if (warning) {
    sheetWarning(this, linkTitle(), text);
  } else {
    sheetInformation(this, linkTitle(), text);
  }
}

void MainWindow::reportLinkHandoff(const QString& handoff, const QString& state, const std::function<void()>& then) {
  if (handoff.isEmpty() || m_cloud == nullptr) {
    if (then) {
      then();
    }
    return;
  }
  m_cloud->runTask({{QStringLiteral("cmd"), QStringLiteral("link_handoff")},
                    {QStringLiteral("service"), m_cloud->service()},
                    {QStringLiteral("handoff"), handoff},
                    {QStringLiteral("state"), state}},
                   [state, then](const QJsonObject& answer) {
                     // Only logged: the link goes on whatever the page hears.
                     if (cloudErrorClass(answer).isEmpty()) {
                       qInfo().noquote() << QStringLiteral("Cloud link: handoff reported %1").arg(state);
                     } else {
                       qInfo().noquote() << QStringLiteral("Cloud link: handoff not reported (%1): %2")
                                                .arg(state, cloudErrorClass(answer));
                     }
                     if (then) {
                       then();
                     }
                   });
}

void MainWindow::openLink(const QString& link, const QString& source) {
  if (deferForNativeCommand([this, link, source] { openLink(link, source); })) {
    return;
  }
  // The parser first: nothing else happens to a link it refuses.
  const QJsonObject parsed = cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("link_parse")},
                                              {QStringLiteral("link"), link}});
  if (!cloudErrorClass(parsed).isEmpty()) {
    const QString code = parsed.value(QStringLiteral("error"))
                             .toObject()
                             .value(QStringLiteral("detail"))
                             .toObject()
                             .value(QStringLiteral("code"))
                             .toString(QStringLiteral("unreadable"));
    qInfo().noquote() << QStringLiteral("Cloud link from %1: %2 bytes; parser: refused (%3); policy: not weighed")
                             .arg(source)
                             .arg(link.toUtf8().size())
                             .arg(code);
    linkMessage(links::refusedText(), true);
    return;
  }
  const QJsonObject read = parsed.value(QStringLiteral("link")).toObject();
  // The web page's hand-over id, "" none (mitcad#2460).
  const QString handoff = read.value(QStringLiteral("handoff")).toString();
  // A lesson of a tutorial course (mitcad#2401, MainWindowCloudTutorials.cpp).
  const bool lesson = read.value(QStringLiteral("form")).toString() == QLatin1String("cloud/tutorial");
  // A component of the Community library for Insert from Library (mitcad#6182).
  const bool component = read.value(QStringLiteral("form")).toString() == QLatin1String("library/insert");
  // MitCad Cloud not available here (mitcad#2988): refused, no setting
  // named (its Preferences pages are not shown).
  if (!cloudAvailable()) {
    qInfo().noquote() << QStringLiteral("Cloud link from %1: %2; parser: ok; policy: refused (MitCad Cloud is not "
                                        "available)")
                             .arg(source, linkLog(read));
    linkMessage(links::cloudUnavailableText(), false);
    return;
  }
  const bool cloudOn = m_cloud != nullptr && m_cloud->enabled();
  const links::Policy policy = links::policyFor(cloudOn, links::cloudLinksOn(), links::cloudLinksAsk());
  qInfo().noquote() << QStringLiteral("Cloud link from %1: %2; parser: ok; policy: %3")
                           .arg(source, linkLog(read), links::policyLog(policy));
  if (policy == links::Policy::CloudOff) {
    linkMessage(lesson      ? links::cloudOffLessonText()
                : component ? links::cloudOffComponentText()
                            : links::cloudOffText(),
                false);
    return;
  }
  if (policy == links::Policy::LinksOff) {
    linkMessage(links::linksOffText(), false);
    return;
  }
  // An account's sign-in: a project of one's own needs it, and so does a
  // copy (a fork into the account's own space), as Open from MitCad Cloud
  // and Insert from Community ask for it. A course is public: its
  // download signs in when the service asks for an account; so is the
  // Community library, whose files Insert from Library asks to sign in
  // for (mitcad#6182). A window
  // opened after another one signed in uses that sign-in (the link goes to
  // the active window, which may be the newest one). A link that started
  // MitCad comes before the keychain's sign-in has resumed: it waits for
  // that first, so that a kept sign-in is not asked for again
  // (mitcad#2458).
  const bool needsAccount = !lesson && !component;
  if (needsAccount && m_cloud->resumingSignIn()) {
    qInfo().noquote() << QStringLiteral("Cloud link: waiting for the kept sign-in");
    auto waiting = std::make_shared<QMetaObject::Connection>();
    *waiting = connect(m_cloud, &CloudController::resumeEnded, this, [this, link, source, waiting] {
      disconnect(*waiting);
      openLink(link, source);
    });
    return;
  }
  if (needsAccount && !m_cloud->signedInThisRun()) {
    qInfo().noquote() << QStringLiteral("Cloud link: signing in first");
    m_cloud->signIn();
    if (!m_cloud->signedIn()) {
      qInfo().noquote() << QStringLiteral("Cloud link: answer: not signed in");
      reportLinkHandoff(handoff, QStringLiteral("cancelled"));
      return;
    }
  }
  showHint(tr("Reading the link from MitCad Cloud…"));
  QPointer<MainWindow> self(this);
  // The page hears that the link arrived before it is read (mitcad#2460).
  reportLinkHandoff(handoff, QStringLiteral("received"), [self, link, policy, handoff] {
    if (self == nullptr) {
      return;
    }
    self->m_cloud->runTask({{QStringLiteral("cmd"), QStringLiteral("link_target")},
                            {QStringLiteral("service"), self->m_cloud->service()},
                            {QStringLiteral("link"), link}},
                           whenModelReadable(self, [self, policy, handoff](const QJsonObject& answer) {
                             if (self == nullptr) {
                               return;
                             }
                             if (!cloudErrorClass(answer).isEmpty()) {
                               qInfo().noquote()
                                   << QStringLiteral("Cloud link: not opened: %1").arg(cloudErrorClass(answer));
                               self->reportLinkHandoff(handoff, QStringLiteral("failed"));
                               // What a component's link names that the
                               // service does not have (mitcad#6182).
                               QString missing =
                                   links::missingComponentText(answer.value(QStringLiteral("error"))
                                                                   .toObject()
                                                                   .value(QStringLiteral("detail"))
                                                                   .toObject()
                                                                   .value(QStringLiteral("code"))
                                                                   .toString());
                               if (cloudErrorClass(answer) == QLatin1String("needs_mitcad")) {
                                 // Its library is for a newer MitCad (mitcad#7272).
                                 missing = cloudlibrary::errorText(answer);
                               }
                               self->linkMessage(tr("Could not open the link: %1")
                                                     .arg(missing.isEmpty() ? cloudErrorText(answer) : missing),
                                                 true);
                               return;
                             }
                             // The hand-over goes with the target to what opens it.
                             QJsonObject target = answer.value(QStringLiteral("target")).toObject();
                             target.insert(QStringLiteral("handoff"), handoff);
                             self->confirmLink(target, policy == links::Policy::Ask);
                           }));
  });
}

void MainWindow::confirmLink(const QJsonObject& target, bool ask) {
  const QString kind = target.value(QStringLiteral("kind")).toString();
  const QString title = target.value(QStringLiteral("title")).toString();
  const bool copy = kind == QLatin1String("copy");
  // A lesson of a tutorial course (mitcad#2401).
  const bool lesson = kind == QLatin1String("tutorial");
  qInfo().noquote() << QStringLiteral("Cloud link: target %1, title %2").arg(kind, logname::design(title));
  if (target.value(QStringLiteral("version_left_out")).toBool()) {
    qInfo().noquote() << QStringLiteral("Cloud link: version left out: a copy is of the design as published");
  }
  if (kind == QLatin1String("library_component")) {
    // Insert from Library asks what there is to ask (mitcad#6182).
    qInfo().noquote() << QStringLiteral("Cloud link: answer: open (Insert from Library)");
    openLinkComponent(target);
    return;
  }
  if (!lesson && !copy) {
    // A project of one's own opens without a question (mitcad#2459): the
    // Projects panel shows it with the design selected.
    qInfo().noquote() << QStringLiteral("Cloud link: answer: open (own project)");
    openLinkWorkingCopy(target);
    return;
  }
  if (copy) {
    if (ask) {
      // Someone else's publication: its designs in the link's panel, nothing
      // fetched before Open as Copy (mitcad#2459).
      showLinkCopyPanel(target);
    } else {
      qInfo().noquote() << QStringLiteral("Cloud link: answer: open (not asked)");
      openLinkCopy(target);
    }
    return;
  }
  // A course not trusted yet (mitcad#2679, docs/tutorials.md "Trusted
  // sources"): its question with the warning, also with Don't ask again;
  // Open trusts it, by this service and its publication id.
  const QString publication =
      target.value(QStringLiteral("course")).toObject().value(QStringLiteral("id")).toString();
  const bool trusted = cloudCourseTrusted(m_cloud->service(), publication);
  if (links::lessonQuestionShown(ask, trusted)) {
    const QString author = target.value(QStringLiteral("author")).toString();
    const QString service = serviceName(m_cloud->service());
    const QString question = links::confirmLessonQuestion(title);
    // As the other MitCad Cloud dialogs (Sign In): the cloud's icon, the
    // question as the title, who and where dim under it, then what opening
    // does; Don't ask again on the buttons' row.
    QDialog dialog(this);
    dialog.setWindowTitle(linkTitle());
    dialog.setMinimumWidth(uiIconSize(440));
    auto* layout = new QVBoxLayout(&dialog);
    auto* head = new QHBoxLayout;
    head->setSpacing(uiIconSize(14));
    auto* icon = new QLabel;
    const int iconSize = uiIconSize(40);
    icon->setPixmap(themeIcon(QStringLiteral("cloud")).pixmap(iconSize, iconSize));
    icon->setFixedSize(iconSize, iconSize);
    head->addWidget(icon, 0, Qt::AlignTop);
    auto* texts = new QVBoxLayout;
    texts->setSpacing(uiIconSize(2));
    const auto wrapped = [](const QString& text) {
      auto* label = new QLabel(text);
      label->setWordWrap(true);
      label->setTextFormat(Qt::PlainText);
      return label;
    };
    QLabel* questionLabel = wrapped(question);
    QFont bold = questionLabel->font();
    bold.setBold(true);
    bold.setPointSizeF(bold.pointSizeF() * 1.15);
    questionLabel->setFont(bold);
    texts->addWidget(questionLabel);
    QLabel* from = wrapped(links::confirmFrom(author, service));
    setRoleStyleSheet(from, ColorRole::TextSecondary);
    texts->addWidget(from);
    texts->addSpacing(uiIconSize(10));
    texts->addWidget(wrapped(links::confirmLessonWhat(
        target.value(QStringLiteral("course")).toObject().value(QStringLiteral("title")).toString())));
    if (!trusted) {
      texts->addSpacing(uiIconSize(6));
      QLabel* warning = wrapped(tr("Warning: %1").arg(cloudCourseWarning()));
      warning->setObjectName(QStringLiteral("cloudLinkTrustWarning"));
      setRoleStyleSheet(warning, ColorRole::WarningText);
      texts->addWidget(warning);
      qInfo().noquote() << QStringLiteral("Cloud link: the course is not trusted yet: the warning is shown");
    }
    head->addLayout(texts, 1);
    layout->addLayout(head);
    layout->addSpacing(uiIconSize(12));
    auto* bottom = new QHBoxLayout;
    auto* never = new QCheckBox(tr("&Don't ask again for MitCad Cloud links"));
    never->setObjectName(QStringLiteral("cloudLinkDontAsk"));
    // Asked although the links are not asked about: the box says so.
    never->setChecked(!ask);
    bottom->addWidget(never, 1);
    auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
    QPushButton* open = buttons->addButton(tr("&Open"), QDialogButtonBox::AcceptRole);
    // Open has the focus and Return, as the message box gave it: Cancel
    // never takes the default from it.
    buttons->button(QDialogButtonBox::Cancel)->setAutoDefault(false);
    open->setDefault(true);
    open->setFocus();
    connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
    bottom->addWidget(buttons);
    layout->addLayout(bottom);
    qInfo().noquote() << QStringLiteral("Cloud link question: %1").arg(question);
    prepareModal(&dialog);
    if (execDialog(&dialog) != QDialog::Accepted) {
      qInfo().noquote() << QStringLiteral("Cloud link: answer: cancel");
      reportLinkHandoff(target.value(QStringLiteral("handoff")).toString(), QStringLiteral("cancelled"));
      showHint(tr("The link was not opened."));
      return;
    }
    if (never->isChecked()) {
      links::setCloudLinksAsk(false);
      qInfo().noquote() << QStringLiteral("Cloud link: answer: open, don't ask again");
    } else {
      if (!ask) {
        links::setCloudLinksAsk(true);
      }
      qInfo().noquote() << QStringLiteral("Cloud link: answer: open");
    }
    if (!trusted) {
      trustCloudCourse(m_cloud->service(), publication);
      qInfo().noquote() << QStringLiteral("Cloud link: the course is trusted now");
    }
  } else {
    qInfo().noquote() << QStringLiteral("Cloud link: answer: open (not asked)");
  }
  openLinkTutorial(target);
}

void MainWindow::openLinkComponent(const QJsonObject& target) {
  if (modelBusy()) {
    whenIdle(this, [this, target] { openLinkComponent(target); });
    return;
  }
  // As Insert from Library's own button: not over a sketch or a command,
  // nor in a design that keeps no change; here it says why.
  if (!canChangeModel()) {
    qInfo().noquote() << QStringLiteral("Cloud link: not opened: the design takes no component now");
    linkMessage(tr("Could not open the link: %1").arg(changeBlockedReason()), true);
    return;
  }
  // From a drawing or the Start page to the model, as the button leads;
  // without a design, the empty untitled one that waits under the page.
  if (!leaveDrawing()) {
    qInfo().noquote() << QStringLiteral("Cloud link: not opened: the drawing stays open");
    return;
  }
  leaveStartPage();
  const cloudlibrary::LinkedComponent linked = cloudlibrary::readLinkedComponent(target);
  browseComponents(true, &linked);
}

void MainWindow::addCloudLinkCard() {
  if (m_floating == nullptr || m_linkPanel != nullptr) {
    return;
  }
  m_linkPanel = new CloudLinkPanel;
  auto* card = new GlassCard;
  card->setObjectName(QStringLiteral("cloudLinkDock"));
  card->setTitle(links::copyPanelTitle());
  card->setContent(m_linkPanel, QMargins(8, 0, 8, 8));
  // Beside the Projects card (made right after it: FloatingLayout stacks
  // the upper left cards in the order they were added), as high as its
  // rows, hidden until a link shows it.
  m_floating->addCard(card, FloatingLayout::Anchor::TopLeft,
                      {280, [panel = m_linkPanel] { return panel->contentHeight(); }, 1.0, false});
  connect(m_linkPanel, &CloudLinkPanel::contentChanged, m_floating, &FloatingLayout::requestLayout);
  m_linkPanelContainer = card;
  connect(m_linkPanel, &CloudLinkPanel::openRequested, this, [this](int design) { answerLinkCopyPanel(design); },
          Qt::QueuedConnection);
  connect(m_linkPanel, &CloudLinkPanel::cancelRequested, this, [this] { answerLinkCopyPanel(-1); },
          Qt::QueuedConnection);
}

void MainWindow::dockCloudLinkPanel() {
  if (m_linkPanel != nullptr) {
    return;
  }
  auto* projects = qobject_cast<QDockWidget*>(m_projectsContainer);
  m_linkPanel = new CloudLinkPanel;
  auto* dock = new QDockWidget(links::copyPanelTitle(), this);
  dock->setObjectName(QStringLiteral("cloudLinkDock"));
  // Answered by its own buttons, not closed: not in the window's menu of
  // its panels either.
  dock->setFeatures(QDockWidget::DockWidgetMovable | QDockWidget::DockWidgetFloatable);
  dock->toggleViewAction()->setVisible(false);
  dock->setWidget(m_linkPanel);
  addDockWidget(Qt::LeftDockWidgetArea, dock);
  if (projects != nullptr) {
    // Below the Projects dock, in its column.
    splitDockWidget(projects, dock, Qt::Vertical);
  }
  dock->hide();
  // Never in sight without a link to answer (a kept arrangement of the
  // docks that had it shown).
  connect(dock, &QDockWidget::visibilityChanged, this, [this, dock](bool visible) {
    if (visible && m_linkPanelTarget.isEmpty()) {
      QTimer::singleShot(0, dock, [dock] { dock->hide(); });
    }
  });
  m_linkPanelContainer = dock;
  connect(m_linkPanel, &CloudLinkPanel::openRequested, this, [this](int design) { answerLinkCopyPanel(design); },
          Qt::QueuedConnection);
  connect(m_linkPanel, &CloudLinkPanel::cancelRequested, this, [this] { answerLinkCopyPanel(-1); },
          Qt::QueuedConnection);
}

void MainWindow::setLinkPanelShown(bool shown) {
  if (m_linkPanelContainer == nullptr) {
    return;
  }
  if (auto* card = qobject_cast<GlassCard*>(m_linkPanelContainer.data())) {
    card->setVisible(shown);
    if (shown) {
      // In sight also where a page shows only its own cards (a drawing,
      // Render): the link waits for its answer.
      card->setSuppressed(false);
    }
    if (m_floating != nullptr) {
      m_floating->requestLayout();
    }
  } else if (auto* dock = qobject_cast<QDockWidget*>(m_linkPanelContainer.data())) {
    const QString name = dock->objectName();
    m_startHiddenDocks.removeAll(name);
    m_renderHiddenDocks.removeAll(name);
    m_drawingHiddenDocks.removeAll(name);
    dock->setVisible(shown);
    if (shown) {
      dock->raise();
    }
  }
  qInfo().noquote() << QStringLiteral("Cloud link panel: %1").arg(shown ? QStringLiteral("in sight")
                                                                        : QStringLiteral("hidden"));
}

void MainWindow::showLinkCopyPanel(const QJsonObject& target) {
  if (m_linkPanel == nullptr) {
    // No panel in this window (none made for its layout): opened as Don't
    // ask again would.
    qInfo().noquote() << QStringLiteral("Cloud link: answer: open (no panel)");
    openLinkCopy(target);
    return;
  }
  // A link still waiting in the panel gives way to the new one.
  if (!m_linkPanelTarget.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Cloud link: answer: cancel (another link)");
    reportLinkHandoff(m_linkPanelTarget.value(QStringLiteral("handoff")).toString(), QStringLiteral("cancelled"));
  }
  // The designs of the publication, in the panel's order; the linked one
  // by its id (the link's own when the service listed none).
  const QJsonObject file = target.value(QStringLiteral("file")).toObject();
  const QString linked = file.value(QStringLiteral("id")).toString();
  QJsonArray shown;
  QVector<CloudLinkPanel::Design> designs;
  int selected = 0;
  for (const QJsonValue& value : target.value(QStringLiteral("designs")).toArray()) {
    const QJsonObject design = value.toObject();
    const QString id = design.value(QStringLiteral("id")).toString();
    const QString path = design.value(QStringLiteral("path")).toString();
    if (path.isEmpty()) {
      continue;
    }
    if (!linked.isEmpty() && id == linked) {
      selected = static_cast<int>(designs.size());
    }
    designs.append({id, path});
    shown.append(design);
  }
  if (designs.isEmpty() && !file.value(QStringLiteral("path")).toString().isEmpty()) {
    designs.append({linked, file.value(QStringLiteral("path")).toString()});
    shown.append(file);
  }
  m_linkPanelTarget = target;
  m_linkPanelTarget.insert(QStringLiteral("designs"), shown);
  const QJsonObject project = target.value(QStringLiteral("project")).toObject();
  QString title = project.value(QStringLiteral("title")).toString();
  if (title.isEmpty()) {
    title = target.value(QStringLiteral("title")).toString();
  }
  // The panel over the design, not over the Start page: the copy opens in
  // this window's empty design or beside it.
  if (startPageShown()) {
    leaveStartPage();
  }
  m_linkPanel->showPublication(title, target.value(QStringLiteral("author")).toString(),
                               target.value(QStringLiteral("licence")).toString(), designs, selected);
  QStringList paths;
  for (const CloudLinkPanel::Design& design : std::as_const(designs)) {
    paths << design.path;
  }
  qInfo().noquote() << links::copyPanelLog(paths, designs.isEmpty() ? QString() : designs.at(selected).path);
  setLinkPanelShown(true);
  showHint(tr("Choose the design to open as a copy."));
}

void MainWindow::answerLinkCopyPanel(int design) {
  if (m_linkPanelTarget.isEmpty()) {
    return;
  }
  QJsonObject target = m_linkPanelTarget;
  m_linkPanelTarget = QJsonObject();
  setLinkPanelShown(false);
  if (design < 0) {
    qInfo().noquote() << QStringLiteral("Cloud link: answer: cancel");
    reportLinkHandoff(target.value(QStringLiteral("handoff")).toString(), QStringLiteral("cancelled"));
    showHint(tr("The link was not opened."));
    return;
  }
  // The chosen design: its path for the copy, its name in the messages.
  const QJsonArray designs = target.value(QStringLiteral("designs")).toArray();
  if (design < designs.size()) {
    const QJsonObject chosen = designs.at(design).toObject();
    const QString linked = target.value(QStringLiteral("file")).toObject().value(QStringLiteral("id")).toString();
    if (chosen.value(QStringLiteral("id")).toString() != linked) {
      const QString path = chosen.value(QStringLiteral("path")).toString();
      const QString name = chosen.value(QStringLiteral("name")).toString();
      target.insert(QStringLiteral("file"), chosen);
      target.insert(QStringLiteral("title"), name.isEmpty() ? QFileInfo(path).completeBaseName() : name);
    }
    qInfo().noquote() << QStringLiteral("Cloud link: answer: open, design %1")
                             .arg(logname::file(chosen.value(QStringLiteral("path")).toString()));
  } else {
    qInfo().noquote() << QStringLiteral("Cloud link: answer: open");
  }
  openLinkCopy(target);
}

void MainWindow::openLinkWorkingCopy(const QJsonObject& target) {
  const QJsonObject project = target.value(QStringLiteral("project")).toObject();
  const QString id = project.value(QStringLiteral("id")).toString();
  const QString name = project.value(QStringLiteral("name")).toString();
  const QString file = target.value(QStringLiteral("file")).toObject().value(QStringLiteral("id")).toString();
  const QJsonObject versionInfo = target.value(QStringLiteral("version")).toObject();
  const int version = versionInfo.value(QStringLiteral("number")).toInt();
  const QString handoff = target.value(QStringLiteral("handoff")).toString();
  const QString folder = cloudWorkingCopyFolder(project.value(QStringLiteral("space")).toString(), name, id);
  showHint(tr("Getting %1 from MitCad Cloud…").arg(name));
  QPointer<MainWindow> self(this);
  m_cloud->runTask({{QStringLiteral("cmd"), QStringLiteral("open")},
                    {QStringLiteral("service"), m_cloud->service()},
                    {QStringLiteral("id"), id},
                    {QStringLiteral("dir"), folder}},
                   whenModelReadable(self, [self, id, name, file, version, handoff](const QJsonObject& answer) {
                     if (self == nullptr) {
                       return;
                     }
                     if (!cloudErrorClass(answer).isEmpty()) {
                       qInfo().noquote()
                           << QStringLiteral("Cloud link: not opened: %1").arg(cloudErrorClass(answer));
                       self->reportLinkHandoff(handoff, QStringLiteral("failed"));
                       self->showError(tr("Could not open %1: %2").arg(name, cloudErrorText(answer)));
                       return;
                     }
                     const QString root = answer.value(QStringLiteral("root")).toString();
                     // The link's design by its id, in the working copy.
                     QString design;
                     if (!file.isEmpty()) {
                       const QJsonObject found = cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("link_file")},
                                                                  {QStringLiteral("root"), root},
                                                                  {QStringLiteral("file"), file}});
                       design = found.value(QStringLiteral("path")).toString();
                       if (design.isEmpty()) {
                         qInfo().noquote() << QStringLiteral("Cloud link: the design %1 is not in the working copy")
                                                  .arg(file);
                         self->showError(tr("%1 is open, but the link's design is not in it on this computer: "
                                            "you may not be able to read it.")
                                             .arg(name));
                       }
                     }
                     if (self->projectReplacesDesign() && !self->maybeSave()) {
                       qInfo().noquote() << QStringLiteral("Cloud link: not opened: unsaved changes kept");
                       self->reportLinkHandoff(handoff, QStringLiteral("cancelled"));
                       return;
                     }
                     // Instructions for AI assistants of another computer or
                     // of unknown origin: asked about as when the project is
                     // opened without a link (mitcad#5776, mitcad#6100).
                     if (!self->confirmCloudInstructions(root, design)) {
                       qInfo().noquote() << QStringLiteral("Cloud link: not opened: cancelled at its instructions");
                       self->reportLinkHandoff(handoff, QStringLiteral("cancelled"));
                       return;
                     }
                     // The design open here stays (mitcad#2461).
                     MainWindow* target = self->windowForProject();
                     target->setCurrentProject(projectOfInspection(inspectFolder(root)), false);
                     target->openProjectDesign(root, design);
                     qInfo().noquote() << QStringLiteral("Cloud link: opened the working copy %1, design %2")
                                              .arg(id,
                                                   design.isEmpty() ? QStringLiteral("none") : logname::file(design));
                     // The project in the Projects panel (openProjectDesign
                     // shows and expands it), the link's design selected
                     // (mitcad#2459).
                     if (!design.isEmpty() && target->m_projectsPanel != nullptr) {
                       const QString relative = QDir(root).relativeFilePath(QDir(root).filePath(design));
                       target->m_projectsPanel->revealDesign(root, QDir::fromNativeSeparators(relative));
                       qInfo().noquote() << QStringLiteral("Cloud link: the Projects panel shows %1").arg(relative);
                     }
                     target->reportLinkHandoff(handoff, QStringLiteral("opened"));
                     target->showHint(tr("Opened %1 from MitCad Cloud.").arg(name));
                     if (version > 0 && !design.isEmpty()) {
                       target->openLinkVersion(root, file, design, version);
                     }
                   }));
}

void MainWindow::openLinkVersion(const QString& root, const QString& file, const QString& design, int version) {
  const QString folder = versionFolder(file, version);
  // Named as Version History's Open names a version ("housing v1").
  const QString name = QStringLiteral("%1 v%2").arg(QFileInfo(design).completeBaseName()).arg(version);
  if (folder.isEmpty()) {
    showError(tr("Could not open version %1: this computer gives no folder for it.").arg(version));
    return;
  }
  QPointer<MainWindow> self(this);
  m_cloud->runTask({{QStringLiteral("cmd"), QStringLiteral("link_version")},
                    {QStringLiteral("root"), root},
                    {QStringLiteral("file"), file},
                    {QStringLiteral("version"), version},
                    {QStringLiteral("dir"), folder}},
                   whenModelReadable(self, [self, file, name, version](const QJsonObject& answer) {
                     if (self == nullptr) {
                       return;
                     }
                     if (!cloudErrorClass(answer).isEmpty()) {
                       qInfo().noquote()
                           << QStringLiteral("Cloud link: version not opened: %1").arg(cloudErrorClass(answer));
                       self->showError(
                           tr("Could not open version %1: %2").arg(version).arg(cloudErrorText(answer)));
                       return;
                     }
                     QString error;
                     if (!self->openLinkDesign(answer.value(QStringLiteral("path")).toString(), name, QJsonArray(),
                                               true, error)) {
                       if (!error.isEmpty()) {
                         self->showError(tr("Could not open version %1: %2").arg(version).arg(error));
                       }
                       return;
                     }
                     qInfo().noquote() << QStringLiteral("Cloud link: opened version %1 of %2 beside it")
                                              .arg(version)
                                              .arg(file);
                   }));
}

void MainWindow::openLinkCopy(const QJsonObject& target) {
  const QJsonObject project = target.value(QStringLiteral("project")).toObject();
  const QString title = target.value(QStringLiteral("title")).toString();
  // The publication (or a draft by its project), as Insert from Community
  // names it.
  community::Publication publication;
  publication.projectId = project.value(QStringLiteral("id")).toString();
  publication.title = project.value(QStringLiteral("title")).toString();
  publication.projectName = project.value(QStringLiteral("name")).toString();
  publication.author = target.value(QStringLiteral("author")).toString();
  publication.licence = target.value(QStringLiteral("licence")).toString();
  publication.shortId = target.value(QStringLiteral("publication")).toString();
  publication.draft = publication.shortId.isEmpty();
  if (publication.draft) {
    publication.shortId = publication.projectId;
  }
  const QString chosen = target.value(QStringLiteral("file")).toObject().value(QStringLiteral("path")).toString();
  const QString handoff = target.value(QStringLiteral("handoff")).toString();
  showHint(tr("Getting %1 from the Community…").arg(title));
  QPointer<MainWindow> self(this);
  CloudCommunity* community = m_cloud->community();
  community->fetchPart(publication, QString(),
                       [self, community, chosen, title, handoff, projectId = publication.projectId](
                           const community::Part& part, const QString& error) {
    if (self == nullptr) {
      return;
    }
    if (!error.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Cloud link: not opened: the copy was not fetched");
      self->reportLinkHandoff(handoff, QStringLiteral("failed"));
      self->showError(tr("Could not open %1: %2").arg(title, error));
      return;
    }
    const QString path = community::partDesign(part, chosen);
    if (path.isEmpty()) {
      self->reportLinkHandoff(handoff, QStringLiteral("failed"));
      self->showError(tr("Could not open %1: it has no MitCad design.").arg(title));
      return;
    }
    // Its origin, license and attribution, as Insert from Community keeps
    // them on a component: here on the copy's root.
    community->meta(whenModelReadable(self, [self, part, path, title, handoff, projectId](const community::Meta& meta,
                                                                                         const QString&) {
      if (self == nullptr) {
        return;
      }
      const QJsonArray properties = community::propertyCommands(QStringLiteral("C0"), part, meta);
      QString failure;
      if (!self->openLinkDesign(path, QFileInfo(path).completeBaseName(), properties, false, failure)) {
        if (self == nullptr) {
          return;
        }
        // No failure in words: the user kept what was open.
        self->reportLinkHandoff(handoff, failure.isEmpty() ? QStringLiteral("cancelled") : QStringLiteral("failed"));
        if (!failure.isEmpty()) {
          self->showError(tr("Could not open %1: %2").arg(title, failure));
        }
        return;
      }
      qInfo().noquote() << QStringLiteral("Cloud link: opened a copy of %1 from the Community, license %2, design %3")
                               .arg(projectId, part.licence.isEmpty() ? QStringLiteral("none") : part.licence,
                                    logname::file(QFileInfo(path).fileName()));
      if (self != nullptr) {
        self->reportLinkHandoff(handoff, QStringLiteral("opened"));
      }
    }));
  });
}

bool MainWindow::openLinkDesign(const QString& path, const QString& name, const QJsonArray& commands, bool saved,
                                QString& error) {
  // Beside this window's design (a tab of its own), or here when this
  // window holds an empty untitled design; never in place of a version
  // the earlier link opened, empty as it may be (mitcad#2455).
  QPointer<MainWindow> target = this;
  bool made = false;
  if (m_windowManager != nullptr && !m_windowManager->reusable(this)) {
    target = m_windowManager->createWindow(false, this, false);
    made = true;
  }
  if (target == nullptr) {
    error = tr("No window could be made for it.");
    return false;
  }
  const bool opened = target->installLinkDesign(path, name, commands, saved, error);
  if (target == nullptr) {
    return false;
  }
  if (!opened) {
    if (made && m_windowManager != nullptr) {
      m_windowManager->windowClosed(target);
    }
    return false;
  }
  if (m_windowManager != nullptr) {
    m_windowManager->present(target);
  }
  return true;
}

bool MainWindow::installLinkDesign(const QString& path, const QString& name, const QJsonArray& commands, bool saved,
                                   QString& error) {
  const QByteArray file = path.toUtf8();
  const DocumentMaker read = [&](ModelJob& job) {
    job.setStage(tr("Reading %1").arg(name));
    rust::Box<Document> document = load_design(rustStr(file));
    for (const QJsonValue& command : commands) {
      const QJsonObject answer =
          parseObject(document->command(rustStr(compactJson(command.toObject()))));
      const QJsonValue failure = answer.value(QStringLiteral("error"));
      if (!failure.isUndefined() && !failure.isNull()) {
        throw std::runtime_error(tr("its license could not be kept with it").toStdString());
      }
    }
    if (saved) {
      // As Version History's Open: nothing to save until it changes; not
      // marked (logged, mitcad#4281), it opens as changed.
      markSavedState(*document, name);
    }
    return document;
  };
  if (!installDocument(name, QString(), read, error)) {
    return false;
  }
  m_documentName = name;
  updateWindowTitle();
  return true;
}

} // namespace mitcad
