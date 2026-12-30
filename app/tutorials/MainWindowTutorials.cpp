// SPDX-License-Identifier: MIT
// In-app tutorials (mitcad#2012, docs/tutorials.md): the tutorial pane, a
// tutorial package's pages on MitCad's web browser component (CEF,
// webbrowser/TutorialPageView in the component's module) at the left of the
// design's window in both chrome styles, at the right or centred over the
// view as its page asks (mitcad#2367), the component downloaded first when
// it is missing; and the bridge window.mitcad that its pages (of the
// package's own folder only) call: guide steps, the pane's place, the page's
// input demonstrations over a step's target and the learner's keys and
// gestures (mitcad#2366), the package's starting design opened, the
// application's state read, read-only queries of the window's design
// (mitcad#2371), Leave Tutorial or back to the tutorials list (mitcad#2610),
// and the guide's events back. No file access and no model edits through
// it. A tutorial in progress continues in the design it was left in while a
// window still shows it (mitcad#2610). Every page is treated as someone
// else's (mitcad#2615, docs/tutorials.md "What a page cannot do"): it runs
// in a design of its own and reads no other design, opens only the starting
// designs its manifest lists, into its own window, a few times; a link to
// the web goes to the system's browser after a question; the pane says where
// the tutorial comes from (a course from MitCad Cloud by its author and
// service, mitcad#2401), and a tutorial of another source than the public
// repository (a course from MitCad Cloud too) shows no outward command and
// opens where the browser keeps its pages in a sandbox or, without it, when
// the user trusts its source (mitcad#2679, docs/tutorials.md "Trusted
// sources"; a listed source or an installed course not trusted yet is asked
// about once).
#include "../MainWindow.hpp"
#include "../WindowManager.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <optional>
#include <utility>

#include <QCoreApplication>
#include <QDateTime>
#include <QDesktopServices>
#include <QDir>
#include <QDockWidget>
#include <QDynamicPropertyChangeEvent>
#include <QEvent>
#include <QFile>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QLabel>
#include <QMessageBox>
#include <QPropertyAnimation>
#include <QPushButton>
#include <QTimer>
#include <QUrl>
#include <QVBoxLayout>
#include <QtLogging>

#include "../WindowManager.hpp"
#include "../browser/BrowserBackground.hpp"
#include "../cloud/CloudCourses.hpp"
#include "../files/Libraries.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FloatingLayout.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Json.hpp"
#include "../framework/PaneMotion.hpp"
#include "../framework/Theme.hpp"
#include "../sketch/SketchController.hpp"
#include "../webbrowser/BrowserComponent.hpp"
#include "../webbrowser/BrowserModuleLoad.hpp"
#include "../webbrowser/ComponentBrowserHost.hpp"
#include "../webbrowser/TutorialPageRules.hpp"
#include "../files/StartPage.hpp"
#include "../framework/Ribbon.hpp"
#include "GuideBindings.hpp"
#include "GuideDemonstration.hpp"
#include "GuideStep.hpp"
#include "TutorialChoice.hpp"
#include "TutorialGuide.hpp"
#include "TutorialSources.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The pane at the left or the right of the window.
constexpr int kTutorialCardWidth = 360;

// Floating: the pane's card at the left or the right, as tall as its column
// lets it be, its width and the room it leaves the view as given.
FloatingLayout::Sizing sideSizing(std::function<int(int, int)> widthFor, std::function<int()> leastBeside) {
  FloatingLayout::Sizing sizing{kTutorialCardWidth, [] { return 4000; }, 1.0, false};
  sizing.widthFor = std::move(widthFor);
  sizing.leastBeside = std::move(leastBeside);
  return sizing;
}

// What the tutorial's page asks of MitCad: the bridge's calls, the
// component's and the profile's folders, and (watching the page widget's
// property, TutorialPageRules.hpp, mitcad#2615) a link to the web the user
// clicked. A child of the page's widget.
class TutorialHost final : public QObject, public TutorialPageHost {
public:
  using Call = std::function<bool(const QString& request, QString* answer, QString* error)>;
  using Link = std::function<void(const QUrl& url)>;
  TutorialHost(Call call, Link link, QString folder)
      : m_call(std::move(call)), m_link(std::move(link)), m_folder(std::move(folder)) {}
  bool bridgeCall(const QString& request, QString* answer, QString* error) override {
    return m_call(request, answer, error);
  }
  QString componentFolder() override { return m_folder; }
  QString profileFolder() override { return browserProfileFolder(); }

  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::DynamicPropertyChange &&
        static_cast<QDynamicPropertyChangeEvent*>(event)->propertyName() == tutorialrules::kWebLinkProperty) {
      const QUrl url = watched->property(tutorialrules::kWebLinkProperty).toUrl();
      if (url.isValid()) {
        // After the module's call: the question is a dialog.
        QTimer::singleShot(0, this, [this, url] { m_link(url); });
      }
    }
    return QObject::eventFilter(watched, event);
  }

private:
  Call m_call;
  Link m_link;
  QString m_folder;
};

// The text of a page's call for one line of the log (mitcad#2615).
QString loggedCall(const QString& call) { return tutorialrules::logSafeText(call, tutorialrules::kLoggedCallName); }

// open_design's limits (mitcad#2615): how often one tutorial pane opens a
// starting design, and the largest one (a whole tutorial is at most 100 MB).
constexpr int kTutorialDesignOpens = 20;
constexpr qint64 kTutorialDesignBytes = 100LL * 1024 * 1024;

// Whether `path` is inside `folder` (both as they are on the disk).
bool inside(const QString& folder, const QString& path) {
  const QString root = QFileInfo(folder).canonicalFilePath();
  const QString file = QFileInfo(path).canonicalFilePath();
#ifdef Q_OS_WIN
  const Qt::CaseSensitivity sensitivity = Qt::CaseInsensitive;
#else
  const Qt::CaseSensitivity sensitivity = Qt::CaseSensitive;
#endif
  return !root.isEmpty() && !file.isEmpty() && file.startsWith(root + QLatin1Char('/'), sensitivity);
}

} // namespace

void MainWindow::showTutorials() {
  // The Start page's tutorials (mitcad#2346, TutorialChoice), from a design
  // too: the page shows them in its centre, where Start starts the chosen
  // one in an empty design of its own.
  if (m_ribbon == nullptr) {
    qWarning().noquote() << QStringLiteral("Tutorials: no Start page in this window");
    return;
  }
  createStartPage();
  if (!leaveDrawingForStart()) {
    return; // the drawing's title block is edited on (mitcad#6417)
  }
  m_startPage->showTutorials();
  if (!startPageShown()) {
    showStartTab();
  }
  qInfo().noquote() << QStringLiteral("Start page tutorials shown");
}

bool MainWindow::tutorialRunsHere(const QString& id, const QString& title, const QString& oldest) {
  const QString version = QCoreApplication::applicationVersion();
  if (!version.isEmpty() && compareVersions(version, oldest) < 0) {
    qInfo().noquote() << QStringLiteral("Tutorial: %1 needs MitCad %2, this is %3").arg(id, oldest, version);
    sheetWarning(this, tr("Tutorials"), tr("%1 needs MitCad %2 or newer.").arg(title, oldest));
    return false;
  }
  return true;
}

void MainWindow::openCloudLesson(const QString& folder, const QString& page, const QJsonObject& tutorial,
                                 const QString& course) {
  // A lesson of a course from MitCad Cloud (mitcad#2401): installed
  // already, started from its folder.
  const QString id = tutorial.value(QStringLiteral("id")).toString();
  const QString title = tutorial.value(QStringLiteral("title")).toString();
  if (!tutorialRunsHere(id, title, tutorial.value(QStringLiteral("min_mitcad")).toString())) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Tutorial: %1 of the MitCad Cloud course %2").arg(id, course);
  openTutorialInDesign(folder, page, title);
}

void MainWindow::openListedTutorial(const QString& url, const QJsonObject& tutorial) {
  const QString id = tutorial.value(QStringLiteral("id")).toString();
  const QString title = tutorial.value(QStringLiteral("title")).toString();
  if (!tutorialRunsHere(id, title, tutorial.value(QStringLiteral("min_mitcad")).toString())) {
    return;
  }
  // Installed, or updated, at the version of its source fetched last.
  const QJsonObject answer = libraryCommand({{QStringLiteral("cmd"), QStringLiteral("tutorial_install")},
                                             {QStringLiteral("url"), url},
                                             {QStringLiteral("id"), id},
                                             {QStringLiteral("folder"), tutorialsDirectory()}});
  if (answer.contains(QStringLiteral("error"))) {
    const QString reason = answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString();
    qWarning().noquote() << QStringLiteral("Tutorial: %1 was not installed: %2").arg(id, reason);
    sheetWarning(this, tr("Tutorials"), tr("The tutorial could not be installed:\n%1").arg(reason));
    return;
  }
  const QString folder = answer.value(QStringLiteral("folder")).toString();
  qInfo().noquote() << QStringLiteral("Tutorial: installed %1 %2 (%3 files) into %4")
                           .arg(id, tutorial.value(QStringLiteral("version")).toString())
                           .arg(answer.value(QStringLiteral("files")).toInt())
                           .arg(QDir::toNativeSeparators(folder));
  const QString start = answer.value(QStringLiteral("start")).toString();
  // Continue (mitcad#2610): in the design the tutorial is open in, or was
  // left in, while a window still shows it, so that what the learner made
  // is there; its page goes on from what that design has.
  const QString key = sourceTutorialKey(url, id);
  if (loadTutorialProgress(key).state == TutorialProgress::State::InProgress) {
    if (MainWindow* target = tutorialDesignWindow(key); target != nullptr) {
      target->continueTutorial(folder, start, title);
      return;
    }
  }
  openTutorialInDesign(folder, start, title);
}

MainWindow* MainWindow::tutorialDesignWindow(const QString& key) {
  QList<MainWindow*> windows;
  if (m_windowManager != nullptr) {
    windows = m_windowManager->windows();
  } else {
    windows << this;
  }
  // Open there still (the Start page shown over it, or another window).
  for (MainWindow* window : std::as_const(windows)) {
    if (window != nullptr && window->tutorialOpen() && window->m_tutorialKey == key) {
      return window;
    }
  }
  // Left there, and the window shows the same design (a design opened,
  // made new or closed since has another m_mcpDocumentId).
  for (MainWindow* window : std::as_const(windows)) {
    if (window != nullptr && !window->tutorialOpen() && !window->m_noDesign && !window->m_tutorialLeftKey.isEmpty() &&
        window->m_tutorialLeftKey == key && window->m_tutorialLeftDesign == window->m_mcpDocumentId) {
      return window;
    }
  }
  return nullptr;
}

void MainWindow::continueTutorial(const QString& folder, const QString& page, const QString& title) {
  if (m_windowManager != nullptr) {
    m_windowManager->present(this);
  }
  if (tutorialOpen()) {
    // Its page is where the learner is.
    qInfo().noquote() << QStringLiteral("Tutorial: continues where it is open");
    leaveStartPage();
    return;
  }
  qInfo().noquote() << QStringLiteral("Tutorial: continues in the design it was left in");
  // The web browser component first, as for a start over the Start page
  // (mitcad#2311): a declined download leaves the page as it was.
  withTutorialComponent([this, folder, page, title](const BrowserComponentInfo& component) {
    if (!tutorialMayOpen(component, folder)) {
      return false;
    }
    leaveStartPage();
    return showTutorialPane(component, folder, page, title);
  });
}

void MainWindow::openTutorialInDesign(const QString& folder, const QString& page, const QString& title) {
  // The web browser component comes first (mitcad#2311): a declined or
  // failed download leaves the page, the design under it and the windows as
  // they were, with no empty new design left open.
  withTutorialComponent([this, folder, page, title](const BrowserComponentInfo& component) {
    // Refused before any design is made or the page left (mitcad#2679).
    if (!tutorialMayOpen(component, folder)) {
      return false;
    }
    return showTutorialInDesign(component, folder, page, title);
  });
}

bool MainWindow::tutorialMayOpen(const BrowserComponentInfo& component, const QString& folder) {
  QString componentFolder;
  QString error;
  bool tooOld = false;
  if (loadTutorialPageModule(component, &componentFolder, &error, &tooOld) == nullptr) {
    if (tooOld) {
      // A component from before the tutorials' rules (mitcad#2842): stays
      // refused, its verified update started now, before any design is made
      // or the page left.
      replaceTutorialBrowserComponent(component, error);
      return false;
    }
    return true; // showTutorialPane says why the browser could not be loaded
  }
  // Before a design of its own is made for it and CEF starts, where CEF's
  // start would end MitCad (mitcad#2802, GitHub mitcad/Mitcad#867): the
  // user's designs stay as they are.
  if (!browserMayStartHere(tr("Tutorials"))) {
    qInfo().noquote() << QStringLiteral("Tutorial: %1 not opened: the web browser cannot start here")
                             .arg(logname::file(QFileInfo(folder).fileName()));
    return false;
  }
  const QString id = QFileInfo(folder).fileName();
  // Whose it is (mitcad#2679, docs/tutorials.md "Trusted sources"). A lesson
  // of a course from MitCad Cloud is another source, whatever record its
  // package brought (mitcad#2401): trusted when the user confirmed its
  // course (by service and publication, in the settings). A source's
  // tutorial: MitCad's public repository, or a listed source the user
  // trusts.
  using tutorialrules::TutorialTrust;
  TutorialTrust trust = TutorialTrust::NotTrusted;
  std::optional<CloudLesson> lesson;
  std::optional<InstalledTutorial> installed;
  SourceTrust sourceTrust = SourceTrust::Unknown;
  TutorialSettings settings = TutorialSettings::load();
  const QString store = tutorialsDirectory();
  if (tutorialInCloudStore(store, folder)) {
    for (const CloudLesson& candidate : installedCloudLessons(store)) {
      if (QFileInfo(candidate.folder) == QFileInfo(folder)) {
        lesson = candidate;
        break;
      }
    }
    if (lesson && cloudCourseTrusted(lesson->service, lesson->course)) {
      trust = TutorialTrust::TrustedByUser;
    }
  } else {
    installed = installedTutorial(QFileInfo(folder).absolutePath(), id);
    sourceTrust = installed ? tutorialSourceTrust(settings, installed->url) : SourceTrust::Unknown;
    if (sourceTrust == SourceTrust::PublicRepository) {
      trust = TutorialTrust::PublicRepository;
    } else if (sourceTrust == SourceTrust::Trusted) {
      trust = TutorialTrust::TrustedByUser;
    }
  }
  const tutorialrules::BrowserIsolation isolation = loadedTutorialIsolation();
  const tutorialrules::TutorialOpening opening =
      tutorialrules::tutorialOpening(trust, isolation, tutorialrules::unsandboxedTutorialsAllowedForTest());
  const auto sandboxWords = [](tutorialrules::BrowserSandbox sandbox) {
    switch (sandbox) {
    case tutorialrules::BrowserSandbox::On:
      return QStringLiteral("on");
    case tutorialrules::BrowserSandbox::Unsupported:
      return QStringLiteral("not built for this platform");
    case tutorialrules::BrowserSandbox::Unavailable:
      return QStringLiteral("not allowed by the system");
    case tutorialrules::BrowserSandbox::Unknown:
      break;
    }
    return QStringLiteral("unknown");
  };
  qInfo().noquote() << QStringLiteral("Tutorial: %1 from %2, browser sandbox %3%4: %5")
                           .arg(id,
                                trust == TutorialTrust::PublicRepository ? QStringLiteral("MitCad's public repository")
                                : trust == TutorialTrust::TrustedByUser  ? QStringLiteral("a trusted source")
                                                                         : QStringLiteral("another source"),
                                sandboxWords(isolation.sandbox),
                                isolation.softwareWebgl ? QStringLiteral(", WebGL in software") : QString(),
                                tutorialrules::tutorialOpeningWords(opening));
  QString reason;
  switch (opening) {
  case tutorialrules::TutorialOpening::Allowed:
  case tutorialrules::TutorialOpening::AllowedTrusted:
  case tutorialrules::TutorialOpening::AllowedForTest:
    return true;
  case tutorialrules::TutorialOpening::RefusedOldModule:
    // A component from before the sandbox's entry point (mitcad#2679): its
    // verified update started now (mitcad#2842).
    replaceTutorialBrowserComponent(component,
                                    tr("This tutorial does not come from MitCad's own tutorials, and this web "
                                       "browser component is too old to show such tutorials safely."));
    return false;
  case tutorialrules::TutorialOpening::RefusedNotTrusted:
    // A course or a listed source not trusted yet (one added before
    // mitcad#2679, a course installed before it): the warning once, and
    // trusted when the user accepts it.
    if (lesson) {
      if (confirmTutorialTrust(this, tr("Tutorials"),
                               tr("Trust the course “%1” from MitCad Cloud?").arg(lesson->courseTitle),
                               cloudCourseWarning(), tr("Trust and Open"))) {
        trustCloudCourse(lesson->service, lesson->course);
        qInfo().noquote() << QStringLiteral("Tutorial: %1: its course is trusted now").arg(id);
        return true;
      }
      qInfo().noquote() << QStringLiteral("Tutorial: %1 not opened: its course is not trusted").arg(id);
      return false;
    }
    if (installed && sourceTrust == SourceTrust::NotConfirmed) {
      if (confirmTutorialTrust(this, tr("Tutorials"),
                               tr("Trust the tutorials from %1?").arg(tutorialSourceName(installed->url)),
                               tutorialSourceWarning(), tr("Trust and Open"))) {
        settings.trust(installed->url);
        settings.save();
        qInfo().noquote() << QStringLiteral("Tutorial: %1: its source is trusted now").arg(id);
        return true;
      }
      qInfo().noquote() << QStringLiteral("Tutorial: %1 not opened: its source is not trusted").arg(id);
      return false;
    }
    // Neither: a tutorial whose source was removed.
    reason = tr("This tutorial does not open: it comes neither from MitCad's own tutorials nor from a source you "
                "trust, and MitCad's web browser cannot keep its pages in a sandbox on this computer. To trust its "
                "source, add it with Sources › Add Source… in Help › Tutorials….");
    break;
  case tutorialrules::TutorialOpening::RefusedSoftwareWebgl:
    reason = tr("This tutorial does not come from MitCad's own tutorials, and MitCad's web browser already runs "
                "for Component from Web, drawing 3D previews in software, which such tutorials are not shown "
                "with. Start MitCad again and open the tutorial before Component from Web.");
    break;
  }
  sheetWarning(this, tr("Tutorials"), reason);
  return false;
}

bool MainWindow::showTutorialInDesign(const BrowserComponentInfo& component, const QString& folder,
                                      const QString& page, const QString& title) {
  // The tutorial starts in an empty design of its own (mitcad#2168), never
  // in the user's design (mitcad#2615: its page reads the design it runs
  // in), whether the Start page is shown or was left meanwhile (the
  // component downloaded): its first step's target is on the design's
  // toolbar, and the page's own controls are no part of any step.
  if (modelBusy()) {
    whenIdle(this, [this, component, folder, page, title] { showTutorialInDesign(component, folder, page, title); });
    return true;
  }
  if (m_noDesign || emptyUntitledDesign()) {
    if (startPageShown()) {
      // The empty untitled design that waits under the page (the launch's,
      // or the one a close to the page installed): the page is left for it.
      qInfo().noquote() << QStringLiteral("Tutorial: starts in the empty design under the Start page");
      leaveStartPage();
    } else {
      qInfo().noquote() << QStringLiteral("Tutorial: starts in the empty design of this window");
    }
    return showTutorialPane(component, folder, page, title);
  }
  // The user's design: New Design, in a new window or (Open in current
  // window) in this one after its unsaved-changes question.
  qInfo().noquote() << QStringLiteral("Tutorial: starts in a new design");
  QPointer<MainWindow> target = newDocument();
  if (target.isNull()) {
    qInfo().noquote() << QStringLiteral("Tutorial: not opened (New Design was cancelled)");
    return false;
  }
  return target->showTutorialPane(component, folder, page, title);
}

bool MainWindow::tutorialOpen() const { return !m_tutorialPageWidget.isNull(); }

void MainWindow::withTutorialComponent(const std::function<bool(const BrowserComponentInfo&)>& then) {
  withBrowserComponent(tr("Tutorials"),
                       tr("Tutorials are shown in MitCad's web browser component (the Chromium Embedded Framework "
                          "%1), a download of %2. Download it now?"),
                       then);
}

bool MainWindow::showTutorialPane(const BrowserComponentInfo& component, const QString& folder, const QString& page,
                                  const QString& title) {
  QString componentFolder;
  QString error;
  bool tooOld = false;
  const CreateTutorialPageFunction create = loadTutorialPageModule(component, &componentFolder, &error, &tooOld);
  if (create == nullptr) {
    if (tooOld) {
      // tutorialMayOpen started its update already; any other caller does
      // so here (mitcad#2842).
      replaceTutorialBrowserComponent(component, error);
    } else {
      sheetWarning(this, tr("Tutorials"), tr("The web browser could not be loaded:\n%1").arg(error));
    }
    return false;
  }
  // One tutorial at a time: another one replaces it.
  if (!m_tutorialPageWidget.isNull()) {
    if (m_guide != nullptr) {
      m_guide->end(QStringLiteral("closed"));
    }
    delete m_tutorialPageWidget.data();
  }
  ensureTutorialPane();
  // A tutorial opens at the left (mitcad#2367); its page places it.
  if (m_tutorialPlace != TutorialPlace::Left) {
    placeTutorialPane(TutorialPlace::Left, false);
  }
  auto* host = new TutorialHost(
      [this](const QString& request, QString* answer, QString* reason) {
        return tutorialBridgeCall(request, answer, reason);
      },
      [this](const QUrl& url) { openTutorialWebLink(url); }, componentFolder);
  TutorialPage* tutorialPage = create(host, folder, m_tutorialPane);
  if (tutorialPage == nullptr) {
    delete host;
    sheetWarning(this, tr("Tutorials"), tr("The web browser could not be started."));
    return false;
  }
  QWidget* widget = tutorialPage->widget();
  host->setParent(widget);
  widget->installEventFilter(host);
  m_tutorialPage = tutorialPage;
  m_tutorialPageWidget = widget;
  m_tutorialFolder = folder;
  // By its course and id (mitcad#2680), as it is installed now.
  m_tutorialKey = tutorialKey(tutorialsDirectory(), folder);
  // The design it reads: this one, until it opens a starting design
  // (mitcad#2615).
  m_tutorialDocumentId = m_mcpDocumentId;
  m_tutorialOpening.clear();
  m_tutorialDesignsOpened = 0;
  // A tutorial left in this design earlier is not continued here any more:
  // this one works in it now (mitcad#2610).
  m_tutorialLeftKey.clear();
  m_tutorialLeftDesign.clear();
  m_tutorialTitle->setText(title);
  // Where it comes from, so that the user knows whose page it is
  // (mitcad#2615): a course from MitCad Cloud by its author and service
  // (told apart by where it is installed, never by a file its package
  // brought), a source's tutorial by its repository or folder.
  QString source;
  m_tutorialTrusted = false;
  const QString store = tutorialsDirectory();
  if (tutorialInCloudStore(store, folder)) {
    source = tr("From MitCad Cloud");
    for (const CloudLesson& lesson : installedCloudLessons(store)) {
      if (QFileInfo(lesson.folder) == QFileInfo(folder)) {
        source = lesson.author.isEmpty()
                     ? tr("From MitCad Cloud at %1").arg(lesson.serviceHost)
                     : tr("By %1, from MitCad Cloud at %2").arg(lesson.author, lesson.serviceHost);
        break;
      }
    }
  } else {
    const std::optional<InstalledTutorial> installed =
        installedTutorial(QFileInfo(folder).absolutePath(), QFileInfo(folder).fileName());
    const QString name = installed ? tutorialSourceName(installed->url) : QString();
    m_tutorialTrusted = installed && tutorialFromPublicSource(installed->url);
    source = name.isEmpty() ? QString() : tr("From %1").arg(name);
  }
  m_tutorialSource->setText(source);
  m_tutorialSource->setVisible(!source.isEmpty());
  // The kind only: the log names no author.
  qInfo().noquote() << QStringLiteral("Tutorial: from %1")
                           .arg(tutorialInCloudStore(store, folder) ? QStringLiteral("MitCad Cloud")
                                : m_tutorialTrusted                 ? QStringLiteral("the public repository")
                                                                    : QStringLiteral("another source"));
  static_cast<QVBoxLayout*>(m_tutorialPane->layout())->addWidget(widget, 1);
  // The guide's events to the page while it lives.
  connect(guide(), &TutorialGuide::guideEvent, widget, [this](const QJsonObject& event) {
    if (m_tutorialPage != nullptr && !m_tutorialPageWidget.isNull()) {
      m_tutorialPage->sendEvent(QString::fromUtf8(QJsonDocument(event).toJson(QJsonDocument::Compact)));
    }
  });
  if (auto* card = qobject_cast<GlassCard*>(m_tutorialContainer.data())) {
    card->setTitle(tr("Tutorial"));
    card->setVisible(true);
    m_floating->requestLayout();
  } else if (!m_tutorialContainer.isNull()) {
    m_tutorialContainer->setVisible(true);
  }
  tutorialPage->open(page);
  qInfo().noquote() << QStringLiteral("Tutorial: opened %1 (%2)").arg(title, QDir::toNativeSeparators(page));
  updateActions();
  return true;
}

void MainWindow::ensureTutorialPane() {
  if (!m_tutorialContainer.isNull()) {
    return;
  }
  m_tutorialPane = new QWidget;
  m_tutorialPane->setObjectName(QStringLiteral("tutorialPane"));
  auto* layout = new QVBoxLayout(m_tutorialPane);
  layout->setContentsMargins(0, 0, 0, 0);
  layout->setSpacing(4);
  auto* header = new QHBoxLayout;
  m_tutorialTitle = new QLabel(m_tutorialPane);
  m_tutorialTitle->setObjectName(QStringLiteral("tutorialTitle"));
  m_tutorialTitle->setTextFormat(Qt::PlainText);
  m_tutorialTitle->setWordWrap(true);
  header->addWidget(m_tutorialTitle, 1);
  auto* leave = new QPushButton(tr("Leave Tutorial"), m_tutorialPane);
  leave->setObjectName(QStringLiteral("tutorialLeave"));
  connect(leave, &QPushButton::clicked, this, [this] { trigger(QString::fromLatin1(kLeaveTutorialCommand)); });
  header->addWidget(leave);
  layout->addLayout(header);
  // The tutorial's source (mitcad#2615): its pages are someone else's.
  m_tutorialSource = new QLabel(m_tutorialPane);
  m_tutorialSource->setObjectName(QStringLiteral("tutorialSource"));
  m_tutorialSource->setTextFormat(Qt::PlainText);
  m_tutorialSource->setWordWrap(true);
  setRoleStyleSheet(m_tutorialSource, quietTextRole());
  layout->addWidget(m_tutorialSource);
  if (m_floating != nullptr) {
    auto* card = new GlassCard;
    card->setObjectName(QStringLiteral("tutorialDock"));
    card->setTitle(tr("Tutorial"));
    card->setContent(m_tutorialPane, QMargins(6, 0, 6, 8));
    // In the left column, as tall as it lets it be.
    m_floating->addCard(card, FloatingLayout::Anchor::TopLeft,
                        sideSizing([this](int viewWidth, int) { return tutorialCardWidth(viewWidth); },
                                   [this] { return tutorialLeastBeside(); }));
    m_tutorialContainer = card;
  } else {
    auto* dock = new QDockWidget(tr("Tutorial"), this);
    dock->setObjectName(QStringLiteral("tutorialDock"));
    // Closed by Leave Tutorial, not by the dock's own button.
    dock->setFeatures(QDockWidget::DockWidgetMovable | QDockWidget::DockWidgetFloatable);
    dock->toggleViewAction()->setVisible(false);
    dock->setWidget(m_tutorialPane);
    addDockWidget(Qt::LeftDockWidgetArea, dock, Qt::Horizontal);
    dock->hide();
    m_tutorialContainer = dock;
    // Its width once it shows (dockTutorialPane).
    QTimer::singleShot(0, this, [this, dock] {
      if (!dock->isFloating()) {
        dockTutorialPane(dock, dockWidgetArea(dock));
      }
    });
  }
}

int MainWindow::tutorialCardWidth(int viewWidth) const {
  // Beside an open drawing (mitcad#7743): narrower in a smaller window, down
  // to the Drawings card over it, so that its column leaves the drawing the
  // half of the view that DrawingWorkspace::place asks for wherever the
  // Drawings card alone does.
  if (!drawingOpen()) {
    return kTutorialCardWidth;
  }
  int room = viewWidth;
  if (const auto* chat = qobject_cast<const GlassCard*>(m_chatContainer.data()); chat != nullptr && chat->isShown()) {
    room -= FloatingLayout::kMargin + chat->slot().width() + FloatingLayout::kGap;
  }
  const int half = room / 2 - FloatingLayout::kMargin - FloatingLayout::kGap;
  return std::clamp(std::min(viewWidth / 3, half), kBrowserCardWidth, kTutorialCardWidth);
}

int MainWindow::tutorialLeastBeside() const {
  return drawingOpen() ? 2 * (FloatingLayout::kMargin + kBrowserCardWidth + FloatingLayout::kGap) : 0;
}

void MainWindow::dockTutorialPane(QDockWidget* dock, Qt::DockWidgetArea area) {
  if (dock->isFloating() || dockWidgetArea(dock) != area) {
    addDockWidget(area, dock, Qt::Horizontal);
  }
  if (dock->isFloating()) {
    // Docked where addDockWidget put it.
    dock->setFloating(false);
  }
  if (layout() != nullptr) {
    layout()->activate();
  }
  // 360 px wide, but never at the cost of the 3D view between the docks:
  // in a 1024 px window the Browser, the tutorial and the command panel
  // left it 100 px, the XY plane under the command panel (mitcad#2248).
  constexpr int kWidth = kTutorialCardWidth;
  constexpr int kViewRoom = 320;
  int width = kWidth;
  if (const QWidget* central = centralWidget(); central != nullptr && dock->isVisible()) {
    width = std::min(width, dock->width() + central->width() - kViewRoom);
  }
  width = std::max(width, dock->minimumSizeHint().width());
  resizeDocks({dock}, {width}, Qt::Horizontal);
  if (layout() != nullptr) {
    layout()->activate();
  }
}

void MainWindow::placeTutorialPane(TutorialPlace place, bool animate) {
  if (m_tutorialContainer.isNull()) {
    return;
  }
  QWidget* pane = m_tutorialContainer.data();
  const int move = ++m_tutorialMoves;
  m_tutorialPlace = place;
  const bool shown = pane->isVisible();
  const int moveMs = animate && shown ? paneMoveMs() : 0;
  const QString how = moveMs > 0 ? QStringLiteral("animated %1 ms").arg(moveMs) : QStringLiteral("at once");
  // The view's picks held while the pane is centred over it, as a step
  // holds them.
  if (place == TutorialPlace::Centre || m_guide != nullptr) {
    guide()->holdView(place == TutorialPlace::Centre && shown, QStringLiteral("the tutorial pane is centred"));
  }
  // Where it ends: logged (the UI tests read it), unless another move was
  // asked for meanwhile.
  const auto placed = [this, move](const QString& words) {
    if (move == m_tutorialMoves) {
      logTutorialPlace(words);
    }
  };
  const QString atOnce = QStringLiteral("at once");
  if (auto* card = qobject_cast<GlassCard*>(pane)) {
    // Floating: the card's anchor; the card moves to its new slot.
    const FloatingLayout::Sizing side =
        sideSizing([this](int viewWidth, int) { return tutorialCardWidth(viewWidth); },
                   [this] { return tutorialLeastBeside(); });
    FloatingLayout::Sizing sizing;
    FloatingLayout::Anchor anchor = FloatingLayout::Anchor::TopLeft;
    switch (place) {
    case TutorialPlace::Left:
      // In the left column, as tall as it lets it be (ensureTutorialPane).
      sizing = side;
      break;
    case TutorialPlace::Right:
      // The right column from the rows to the bottom card; the Browser's
      // column at the left stays free.
      anchor = FloatingLayout::Anchor::Right;
      sizing = side;
      break;
    case TutorialPlace::Centre:
      anchor = FloatingLayout::Anchor::Center;
      sizing = {0, [] { return 4000; }, 1.0, false};
      break;
    }
    m_floating->setCardAnchor(card, anchor, sizing, moveMs);
    if (card->slotMoving()) {
      connect(card, &GlassCard::slotMoveFinished, this, [placed, how] { placed(how); }, Qt::SingleShotConnection);
    } else {
      placed(atOnce);
    }
    return;
  }
  auto* dock = qobject_cast<QDockWidget*>(pane);
  if (dock == nullptr) {
    return;
  }
  // Docked: a move under way stops where it is; this one starts there.
  if (auto* running = qobject_cast<QPropertyAnimation*>(m_tutorialDockMove.data())) {
    running->stop();
  }
  const QRect from(dock->mapToGlobal(QPoint(0, 0)), dock->size());
  const Qt::DockWidgetArea area = place == TutorialPlace::Right ? Qt::RightDockWidgetArea : Qt::LeftDockWidgetArea;
  QRect to;
  if (place == TutorialPlace::Centre) {
    // A floating pane centred over the window, most of it.
    to = centredPaneRect(QRect(mapToGlobal(QPoint(0, 0)), size()));
    if (!dock->isFloating()) {
      dock->setFloating(true);
    }
  } else {
    // Docked there: where it ends.
    dockTutorialPane(dock, area);
    to = QRect(dock->mapToGlobal(QPoint(0, 0)), dock->size());
  }
  if (moveMs <= 0 || from == to || from.isEmpty() || to.isEmpty()) {
    if (place == TutorialPlace::Centre) {
      dock->setGeometry(to);
    }
    QTimer::singleShot(0, this, [placed, atOnce] { placed(atOnce); });
    return;
  }
  // The move: the dock, floating, goes from where it was to where it ends,
  // and is docked there at the end.
  if (!dock->isFloating()) {
    dock->setFloating(true);
  }
  dock->setGeometry(from);
  dock->show();
  auto* motion = new QPropertyAnimation(dock, "geometry", this);
  motion->setDuration(moveMs);
  motion->setEasingCurve(QEasingCurve::OutCubic);
  motion->setStartValue(from);
  motion->setEndValue(to);
  m_tutorialDockMove = motion;
  connect(motion, &QPropertyAnimation::finished, this, [this, dock, place, area, placed, how] {
    if (place != TutorialPlace::Centre) {
      dockTutorialPane(dock, area);
    }
    QTimer::singleShot(0, this, [placed, how] { placed(how); });
  });
  motion->start(QAbstractAnimation::DeleteWhenStopped);
}

void MainWindow::logTutorialPlace(const QString& how) {
  if (m_tutorialContainer.isNull()) {
    return;
  }
  const QWidget* pane = m_tutorialContainer.data();
  const QString place = tutorialPlaceName(m_tutorialPlace);
  if (!pane->isVisible()) {
    qInfo().noquote() << QStringLiteral("Tutorial: pane placed %1 (hidden)").arg(place);
    return;
  }
  // In the window's coordinates, across windows (a floating dock, a card
  // of native glass).
  const QWidget* host = window();
  const QPoint at = host->mapFromGlobal(pane->mapToGlobal(QPoint(0, 0)));
  const QSize size = pane->size();
  const int hostWidth = std::max(1, host->width());
  const long middle = std::lround(100.0 * (at.x() + size.width() / 2.0) / hostWidth);
  const long wide = std::lround(100.0 * size.width() / hostWidth);
  qInfo().noquote() << QStringLiteral("Tutorial: pane placed %1 (%2) at %3,%4 %5x%6 in the window %7x%8")
                               .arg(place, how)
                               .arg(at.x())
                               .arg(at.y())
                               .arg(size.width())
                               .arg(size.height())
                               .arg(host->width())
                               .arg(host->height()) +
                           QStringLiteral(", its middle at %1% of the window's width, %2% of its width wide")
                               .arg(middle)
                               .arg(wide);
}

void MainWindow::closeTutorialPane() {
  if (m_tutorialPageWidget.isNull()) {
    return;
  }
  // The tutorial closed: its step ends and a hold after a step done is
  // released, always (mitcad#2368); after Leave Tutorial nothing is left.
  if (m_guide != nullptr) {
    m_guide->end(QStringLiteral("closed"));
  }
  m_tutorialPage = nullptr;
  m_tutorialPageWidget->deleteLater();
  m_tutorialPageWidget = nullptr;
  // Where it was left (mitcad#2610): its Continue goes on in this design
  // while this window still shows it (tutorialDesignWindow); never in a
  // design that is not the tutorial's own, which closed it (mitcad#2615).
  const bool ownDesign = !m_tutorialDocumentId.isEmpty() && m_tutorialDocumentId == m_mcpDocumentId;
  m_tutorialLeftKey = ownDesign ? m_tutorialKey : QString();
  m_tutorialLeftDesign = ownDesign ? m_mcpDocumentId : QString();
  m_tutorialFolder.clear();
  m_tutorialKey.clear();
  m_tutorialDocumentId.clear();
  m_tutorialOpening.clear();
  if (auto* card = qobject_cast<GlassCard*>(m_tutorialContainer.data())) {
    card->setVisible(false);
    m_floating->requestLayout();
  } else if (!m_tutorialContainer.isNull()) {
    m_tutorialContainer->setVisible(false);
  }
  // Leaving restores the layout as it was (mitcad#2367): the pane, hidden,
  // back at the left, where the next tutorial opens; the view free.
  if (m_tutorialPlace != TutorialPlace::Left || (m_guide != nullptr && m_guide->viewHeld())) {
    placeTutorialPane(TutorialPlace::Left, false);
  }
  qInfo().noquote() << QStringLiteral("Tutorial: pane closed");
  updateActions();
}

QJsonValue MainWindow::tutorialPanel() const {
  const bool ownDesign = !m_tutorialDocumentId.isEmpty() && m_tutorialDocumentId == m_mcpDocumentId;
  if (!ownDesign || !m_session) {
    return QJsonValue();
  }
  return m_session->tutorialState();
}

bool MainWindow::commitHeld(const CommandSession& session) {
  if (m_guide == nullptr || !m_guide->holdsCommit()) {
    return false;
  }
  m_guide->commitHeld(session.def().id);
  return true;
}

bool MainWindow::tutorialBridgeCall(const QString& request, QString* answer, QString* error) {
  const QJsonObject parsed = QJsonDocument::fromJson(request.toUtf8()).object();
  const QString call = parsed.value(QStringLiteral("call")).toString();
  const QJsonObject args = parsed.value(QStringLiteral("args")).toObject();
  qInfo().noquote() << QStringLiteral("Tutorial bridge: %1").arg(loggedCall(call));
  // The design the page may read (mitcad#2615): the tutorial's own, not one
  // opened in its window since.
  const bool ownDesign = !m_tutorialDocumentId.isEmpty() && m_tutorialDocumentId == m_mcpDocumentId;
  QJsonObject result;
  if (call == QLatin1String("start_step")) {
    const QJsonObject stepJson = args.value(QStringLiteral("step")).toObject();
    // A step on an exact entity (mitcad#3254) looks into the design: only
    // the tutorial's own, as the page's queries (mitcad#2615).
    if (!ownDesign) {
      QString ignored;
      if (GuideStep::parse(stepJson, &ignored).entity.isValid()) {
        *error = QStringLiteral("The tutorial's design is not open in its window any more");
        qInfo().noquote() << QStringLiteral("Tutorial bridge: the step was refused: %1").arg(logname::text(*error));
        return false;
      }
    }
    // A tutorial of another source than MitCad's public repository (a
    // course from MitCad Cloud too) shows or allows no command that sends
    // the design or data out, changes MitCad's settings or account, or runs
    // code (mitcad#2615).
    if (!m_tutorialTrusted) {
      QString ignored;
      const GuideStep step = GuideStep::parse(stepJson, &ignored);
      for (const QString& id : step.commands() + step.allowed) {
        if (guideCommandOutward(id)) {
          *error = QStringLiteral("A tutorial of this source cannot show or allow %1: it sends the design or data out "
                                  "of MitCad, changes its settings or runs code")
                       .arg(loggedCall(id));
          qInfo().noquote() << QStringLiteral("Tutorial bridge: the step was refused: %1").arg(logname::text(*error));
          return false;
        }
      }
    }
    if (!startGuideStep(stepJson, error)) {
      qInfo().noquote() << QStringLiteral("Tutorial bridge: the step was refused: %1").arg(logname::text(*error));
      return false;
    }
    result = guide()->state();
  } else if (call == QLatin1String("end_step")) {
    guide()->end(QStringLiteral("ended"));
    result = guide()->state();
  } else if (call == QLatin1String("release_hold")) {
    // The input held after a step with "hold" is free again (mitcad#2368);
    // during a step with holdCommit the open panel's next OK goes through
    // (mitcad#3862); nothing happens when none holds.
    guide()->releaseCommit(QStringLiteral("released"));
    guide()->releaseHold(QStringLiteral("released"));
    result = guide()->state();
  } else if (call == QLatin1String("state")) {
    static const char* const modes[] = {"idle", "pick_plane", "sketch", "command"};
    QJsonArray picked;
    // The picks a step may name as its exact entity (mitcad#3254), as
    // references; of the tutorial's own design only.
    QJsonArray selection;
    for (const SelectionItem& item : m_selection) {
      QString kind = SelectionItem::kindName(item.kind);
      kind.replace(QLatin1Char(' '), QLatin1Char('_'));
      picked.append(kind);
      const GuideEntity entity{kind, item.owner, item.name, item.occurrence};
      QString ignored;
      if (ownDesign && GuideEntity::parse(entity.toJson(), &ignored) == entity) {
        selection.append(entity.toJson());
      }
    }
    result = {{QStringLiteral("guide"), guide()->state()},
              {QStringLiteral("mode"), QLatin1String(modes[static_cast<int>(m_mode)])},
              {QStringLiteral("command"), m_session ? QJsonValue(m_session->def().id) : QJsonValue()},
              // The open panel's inputs (mitcad#3862, GitHub
              // mitcad/Mitcad#1316): the quantities and choices a lesson
              // checks before OK; null without a panel and outside the
              // tutorial's own design.
              {QStringLiteral("panel"), tutorialPanel()},
              // The interactive tool on by its command id, "selection" when
              // none is (mitcad#3253).
              {QStringLiteral("tool"), guideTool()},
              {QStringLiteral("picked"), picked},
              {QStringLiteral("selection"), selection},
              {QStringLiteral("design"),
               ownDesign ? QJsonValue(QFileInfo(m_filePath).completeBaseName()) : QJsonValue()},
              {QStringLiteral("modified"), isWindowModified()},
              {QStringLiteral("version"), QCoreApplication::applicationVersion()},
              // Where the tutorial was left (mitcad#2346): a page continues
              // from it.
              {QStringLiteral("progress"), loadTutorialProgress(m_tutorialKey).toJson()},
              // Where the pane is (mitcad#2367).
              {QStringLiteral("place"), tutorialPlaceName(m_tutorialPlace)},
              // MitCad's appearance as the window shows it now (mitcad#3792,
              // GitHub mitcad/Mitcad#1306): the application's palette, which
              // Preferences › Display › Theme (System, Light, Dark) and
              // MitCad's own palette set, read at each call so that a page
              // already open sees a change; not the 3D view's background.
              {QStringLiteral("theme"), isDarkTheme() ? QStringLiteral("dark") : QStringLiteral("light")}};
  } else if (call == QLatin1String("set_progress")) {
    // The step the user is at, or done (mitcad#2346): the Start page's card
    // shows it, and a page continues from it.
    TutorialProgress progress;
    if (!tutorialProgressFromCall(args, &progress, error)) {
      return false;
    }
    if (m_tutorialKey.isEmpty()) {
      *error = QStringLiteral("set_progress needs an open tutorial");
      return false;
    }
    if (!(loadTutorialProgress(m_tutorialKey) == progress)) {
      saveTutorialProgress(m_tutorialKey, progress);
      const QString id = QFileInfo(m_tutorialFolder).fileName();
      qInfo().noquote() << QStringLiteral("Tutorial: progress %1: %2").arg(id, progress.words());
      TutorialChoice::progressChanged(id);
    }
    result = progress.toJson();
  } else if (call == QLatin1String("open_design")) {
    // A starting design of the package, as a copy of its own: the package
    // stays as it was downloaded.
    const QString relative = args.value(QStringLiteral("path")).toString();
    const QString source = QDir(m_tutorialFolder).filePath(relative);
    if (relative.isEmpty() || QDir::isAbsolutePath(relative) || !inside(m_tutorialFolder, source) ||
        !source.endsWith(QLatin1String(".mitcad"), Qt::CaseInsensitive)) {
      *error = QStringLiteral("open_design takes a .mitcad file of the tutorial's own folder, by its relative path");
      return false;
    }
    // Only a starting design its manifest lists, one at a time, a few times
    // a tutorial, and into this window (mitcad#2615): a page cannot open
    // window after window or fill the disk with copies.
    QFile manifestFile(QDir(m_tutorialFolder).filePath(QStringLiteral("tutorial.json")));
    const QJsonObject manifest = manifestFile.open(QIODevice::ReadOnly)
                                     ? QJsonDocument::fromJson(manifestFile.readAll()).object()
                                     : QJsonObject();
    if (!tutorialListsDesign(manifest, relative)) {
      *error = QStringLiteral("open_design opens only the starting designs that the tutorial's manifest lists in "
                              "\"designs\"");
      return false;
    }
    if (!m_tutorialOpening.isEmpty()) {
      *error = QStringLiteral("A starting design is being opened already");
      return false;
    }
    if (m_tutorialDesignsOpened >= kTutorialDesignOpens) {
      *error = QStringLiteral("The tutorial opened its starting designs %1 times; leave it and start it again to "
                              "open more")
                   .arg(kTutorialDesignOpens);
      return false;
    }
    if (QFileInfo(source).size() > kTutorialDesignBytes) {
      *error = QStringLiteral("The starting design is larger than %1 MB").arg(kTutorialDesignBytes / (1024 * 1024));
      return false;
    }
    const QString work = tutorialDesignsFolder(m_tutorialKey);
    QDir().mkpath(work);
    QString target = QDir(work).filePath(QFileInfo(source).fileName());
    if (QFileInfo::exists(target)) {
      // Each start of the tutorial on a fresh copy; the earlier one stays.
      target = QDir(work).filePath(QStringLiteral("%1-%2.mitcad")
                                       .arg(QFileInfo(source).completeBaseName(),
                                            QDateTime::currentDateTime().toString(QStringLiteral("yyyyMMdd-HHmmss"))));
    }
    if (!QFile::copy(source, target)) {
      *error = QStringLiteral("The starting design could not be copied to the tutorials' folder");
      return false;
    }
    QFile(target).setPermissions(QFile(target).permissions() | QFileDevice::WriteOwner);
    qInfo().noquote() << QStringLiteral("Tutorial: opens %1 as %2")
                             .arg(loggedCall(relative), QDir::toNativeSeparators(target));
    ++m_tutorialDesignsOpened;
    m_tutorialOpening = target;
    // After the answer: the open may ask about unsaved changes.
    QTimer::singleShot(0, this, [this, target] { openTutorialDesign(target); });
    result = {{QStringLiteral("opened"), QFileInfo(target).fileName()}};
  } else if (call == QLatin1String("query")) {
    // What the page reads of this window's design (mitcad#2371): the model's
    // allow-list of read-only queries (core/model-api tutorial_bridge.rs),
    // refused in words for a command, another query or another design; and
    // only while the window holds the tutorial's own design (mitcad#2615).
    if (!ownDesign) {
      *error = QStringLiteral("The tutorial's design is not open in its window any more");
      qInfo().noquote() << QStringLiteral("Tutorial bridge: query refused: %1").arg(logname::text(*error));
      return false;
    }
    if (modelBusy() || !m_import.isNull()) {
      *error = QStringLiteral("The design is computing; ask again in a moment");
      qInfo().noquote() << QStringLiteral("Tutorial bridge: query refused: %1").arg(logname::text(*error));
      return false;
    }
    const QString openSketch = m_sketch != nullptr && m_sketch->isActive() ? m_sketch->uid() : QString();
    try {
      const QJsonDocument read = parseJson(tutorial_query(idleDocument(), rustStr(compactJson(args)),
                                                          rustStr(openSketch.toUtf8()),
                                                          rustStr(QFileInfo(m_filePath).completeBaseName().toUtf8())));
      result = read.object();
    } catch (const std::exception& failure) {
      *error = errorText(failure);
      qInfo().noquote() << QStringLiteral("Tutorial bridge: query refused: %1").arg(logname::text(modelText(failure)));
      return false;
    }
    qInfo().noquote() << QStringLiteral("Tutorial bridge: query %1 answered")
                             .arg(loggedCall(args.value(QStringLiteral("query")).toString()));
  } else if (call == QLatin1String("place")) {
    // Where the pane goes (mitcad#2367): left, right or centre, moved there
    // after the answer; the page goes on meanwhile.
    TutorialPlace place = TutorialPlace::Left;
    if (!parseTutorialPlace(args.value(QStringLiteral("side")).toString(), &place)) {
      *error = QStringLiteral("place takes \"left\", \"right\" or \"centre\"");
      return false;
    }
    qInfo().noquote() << QStringLiteral("Tutorial: the page places the pane %1").arg(tutorialPlaceName(place));
    QTimer::singleShot(0, this, [this, place] {
      if (tutorialOpen()) {
        placeTutorialPane(place, true);
      }
    });
    result = {{QStringLiteral("place"), tutorialPlaceName(place)}};
  } else if (call == QLatin1String("demonstrate")) {
    // The page's input demonstration over the step's target (mitcad#2366):
    // its pictures by their paths in the tutorial's folder or as data:
    // addresses.
    const QString folder = m_tutorialFolder;
    const GuideDemonstration::Loader load = [folder](const QString& path, QByteArray* bytes, QString* reason) {
      const QString file = QDir::cleanPath(QDir(folder).filePath(path));
      const auto refuse = [reason] {
        *reason = QStringLiteral("a picture is a file of the tutorial's own folder, by its relative path, "
                                 "or a data: address");
        return false;
      };
      if (folder.isEmpty() || QDir::isAbsolutePath(path) ||
          !file.startsWith(QDir::cleanPath(folder) + QLatin1Char('/'))) {
        return refuse();
      }
      if (!QFileInfo::exists(file)) {
        *reason = QStringLiteral("the tutorial has no picture %1").arg(path);
        return false;
      }
      if (!inside(folder, file)) {
        return refuse(); // a link out of the folder
      }
      QFile input(file);
      if (input.size() > 2 * 1024 * 1024) {
        *reason = QStringLiteral("the picture is larger than 2 MB");
        return false;
      }
      if (!input.open(QIODevice::ReadOnly)) {
        *reason = QStringLiteral("%1 could not be read").arg(path);
        return false;
      }
      *bytes = input.readAll();
      return true;
    };
    const GuideDemonstration demonstration = GuideDemonstration::parse(args, load, devicePixelRatioF(), error);
    if (demonstration.frames.isEmpty() || !guide()->demonstrate(demonstration, error)) {
      qInfo().noquote() << QStringLiteral("Tutorial bridge: the demonstration was refused: %1")
                               .arg(logname::text(*error));
      return false;
    }
    result = guide()->state();
  } else if (call == QLatin1String("stop_demonstration")) {
    const bool playing = guide()->demonstrating();
    guide()->stopDemonstration(QStringLiteral("stopped"));
    result = {{QStringLiteral("stopped"), playing}};
  } else if (call == QLatin1String("shortcut")) {
    // A command's keys as the learner has them now (mitcad#2366, GitHub
    // mitcad/Mitcad#625; mitcad#2439): an empty list for a command with
    // none; read at each call, so a key changed in Keyboard Shortcuts is in
    // the next answer.
    if (!guideShortcutAnswer(*m_registry, args.value(QStringLiteral("command")).toString(), &result, error)) {
      return false;
    }
  } else if (call == QLatin1String("navigation")) {
    // The view's gestures of the learner's navigation scheme (mitcad#2366),
    // the mouse's and the trackpad's each on its own (mitcad#2439): the
    // view's settings now, so a scheme or gesture changed in Preferences is
    // in the next answer.
    if (m_viewer == nullptr) {
      *error = QStringLiteral("This window has no 3D view");
      return false;
    }
    result = guideNavigationJson(m_viewer->navigation());
  } else if (call == QLatin1String("leave")) {
    // After the answer: the pane and its page go.
    QTimer::singleShot(0, this, [this] { trigger(QString::fromLatin1(kLeaveTutorialCommand)); });
    result = {{QStringLiteral("left"), true}};
  } else if (call == QLatin1String("show_tutorials")) {
    // Back to the tutorials (mitcad#2610, a lesson's end): the tutorial left
    // as Leave Tutorial leaves it, then the Start page's tutorials, where its
    // card shows its progress; after the answer, as the pane and its page go.
    QTimer::singleShot(0, this, [this] {
      if (!leaveDrawingForStart()) {
        return; // the tutorial goes on too (mitcad#6417)
      }
      trigger(QString::fromLatin1(kLeaveTutorialCommand));
      showTutorials();
    });
    result = {{QStringLiteral("shown"), true}};
  } else {
    *error = QStringLiteral("window.mitcad has no call %1").arg(loggedCall(call));
    return false;
  }
  *answer = QString::fromUtf8(QJsonDocument(result).toJson(QJsonDocument::Compact));
  return true;
}

void MainWindow::openTutorialDesign(const QString& target) {
  if (!tutorialOpen() || m_tutorialOpening != target) {
    return;
  }
  if (modelBusy()) {
    whenIdle(this, [this, target] { openTutorialDesign(target); });
    return;
  }
  // The tutorial's design replaced in this window, as File › Open in the
  // current window does: its unsaved changes asked about first.
  const auto notOpened = [this](const QString& why) {
    m_tutorialOpening.clear();
    qInfo().noquote() << QStringLiteral("Tutorial: the starting design was not opened (%1)").arg(why);
  };
  if (!maybeSave()) {
    notOpened(QStringLiteral("the design's changes were kept"));
    return;
  }
  QString failure;
  m_askImportChoices = true;
  const bool opened = m_windowManager != nullptr ? m_windowManager->openFile(this, target, failure, true) == this
                                                 : openFile(target, failure);
  m_askImportChoices = false;
  if (!opened) {
    notOpened(failure.isEmpty() ? QStringLiteral("cancelled") : failure);
    if (!failure.isEmpty()) {
      sheetWarning(this, tr("Tutorials"), tr("The tutorial's starting design could not be opened:\n%1").arg(failure));
    }
  }
}

void MainWindow::tutorialDesignInstalled(const QString& path) {
  if (!tutorialOpen()) {
    return;
  }
  if (!m_tutorialOpening.isEmpty() && !path.isEmpty() &&
      QFileInfo(path).absoluteFilePath() == QFileInfo(m_tutorialOpening).absoluteFilePath()) {
    // Its starting design: the design the page reads from now on.
    m_tutorialOpening.clear();
    m_tutorialDocumentId = m_mcpDocumentId;
    qInfo().noquote() << QStringLiteral("Tutorial: works in its starting design %1")
                             .arg(logname::file(QFileInfo(path).fileName()));
    return;
  }
  // Another design in the tutorial's window (mitcad#2615): the page reads
  // nothing of it, and the tutorial ends once the design is in.
  m_tutorialDocumentId.clear();
  qInfo().noquote() << QStringLiteral("Tutorial: another design was opened in its window; the tutorial closes");
  QTimer::singleShot(0, this, [this] {
    if (tutorialOpen() && m_tutorialDocumentId.isEmpty()) {
      closeTutorialPane();
    }
  });
}

void MainWindow::openTutorialWebLink(const QUrl& url) {
  if (!tutorialOpen() || m_tutorialLinkAsked || !tutorialrules::webLinkAddress(url)) {
    return;
  }
  // The site in its plain (ASCII) form: a look-alike name shows as what it
  // is.
  const QString site = url.host(QUrl::FullyEncoded);
  qInfo().noquote() << QStringLiteral("Tutorial: asks to open a page of %1 in the web browser").arg(site);
  m_tutorialLinkAsked = true;
  const bool open =
      sheetQuestion(this, tr("Tutorials"),
                    tr("The tutorial links to a page on %1, outside MitCad. Open it in your web browser?").arg(site),
                    QMessageBox::Yes | QMessageBox::No, QMessageBox::No) == QMessageBox::Yes;
  m_tutorialLinkAsked = false;
  if (!open) {
    qInfo().noquote() << QStringLiteral("Tutorial: the page of %1 was not opened").arg(site);
    return;
  }
  QDesktopServices::openUrl(url);
  qInfo().noquote() << QStringLiteral("Tutorial: opened a page of %1 in the web browser").arg(site);
}

} // namespace mitcad
