// SPDX-License-Identifier: MIT
#include "LibraryDialogs.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <memory>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QBuffer>
#include <QCheckBox>
#include <QClipboard>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QDir>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QFormLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QImageReader>
#include <QInputDialog>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QListView>
#include <QListWidget>
#include <QMenu>
#include <QMessageBox>
#include <QPixmap>
#include <QPointer>
#include <QPlainTextEdit>
#include <QProgressDialog>
#include <QPushButton>
#include <QRegularExpression>
#include <QRadioButton>
#include <QScrollArea>
#include <QScrollBar>
#include <QSet>
#include <QSettings>
#include <QSignalBlocker>
#include <QSlider>
#include <QSplitter>
#include <QStandardItemModel>
#include <QTabWidget>
#include <QTableWidget>
#include <QTimer>
#include <QUrl>
#include <QToolButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "../cloud/CloudClient.hpp"
#include "../cloud/CloudCommunity.hpp"
#include "../cloud/ComponentVotes.hpp"
#include "../cloud/LibraryPreviews.hpp"
#include "../forms/ParameterForm.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FitToScreen.hpp"
#include "../framework/Json.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/TestSync.hpp"
#include "../library/GroupPicker.hpp"
#include "../library/KeptThreads.hpp"
#include "../library/KeptThreadsNote.hpp"
#include "../library/LibraryManager.hpp"
#include "../library/LibrarySending.hpp"
#include "../library/LicenseChoices.hpp"
#include "../library/ModeledThreadsPreview.hpp"
#include "../library/MountFrames.hpp"
#include "../library/PartFavourites.hpp"
#include "../library/PartFilters.hpp"
#include "../library/PartGridLook.hpp"
#include "../library/PartPicker.hpp"
#include "../library/PartSearch.hpp"
#include "../library/RowDetails.hpp"
#include "../library/SelectedDetails.hpp"
#include "../library/SupplierShops.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"
#include "Libraries.hpp"
#include "LibraryAttribution.hpp"
#include "LibraryAutoUpdate.hpp"
#include "LibraryWindowSize.hpp"
#include "RemoteTask.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {
namespace {

QString errorOf(const QJsonObject& answer) {
  return mitcad::modelMessage(answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString());
}

QString shortRev(const QString& rev) { return rev.left(7); }

// "v1.0.0 (3f9a2c1)" for a version of library_show's list.
QString versionText(const QJsonObject& version) { return str(version, "text"); }

// The component `id` of a library_show answer, empty when it lacks it.
QJsonObject shownComponent(const QJsonObject& shown, const QString& id) {
  for (const QJsonValue& value : shown.value(QStringLiteral("components")).toArray()) {
    if (str(value.toObject(), "id") == id) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

// Whether a library_show answer lists the version `rev` of its library.
bool listsVersion(const QJsonObject& shown, const QString& rev) {
  const QJsonArray versions = shown.value(QStringLiteral("versions")).toArray();
  return std::any_of(versions.begin(), versions.end(),
                     [&rev](const QJsonValue& version) { return str(version.toObject(), "rev") == rev; });
}

// The library's suppliers ({id, name, url}) of a library_show answer, else
// those of its component (mitcad#979: the Supplier column's links).
QJsonArray shownSuppliers(const QJsonObject& shown, const QJsonObject& component) {
  const QJsonArray suppliers =
      shown.value(QStringLiteral("manifest")).toObject().value(QStringLiteral("suppliers")).toArray();
  return suppliers.isEmpty() ? component.value(QStringLiteral("suppliers")).toArray() : suppliers;
}

// A row's product page (mitcad#979): its own `supplier_url`, else the
// component's.
QString productPage(const QJsonObject& row, const QJsonObject& component) {
  return str(row, "supplier_url").isEmpty() ? str(component, "supplier_url") : str(row, "supplier_url");
}

// Whether a search text may be an article's or a part number (mitcad#6923):
// at least three characters with a digit among them.
bool mayBeNumber(const QString& text) {
  return text.size() >= 3 && std::any_of(text.cbegin(), text.cend(), [](QChar c) { return c.isDigit(); });
}

QString escaped(const QString& text) { return text.toHtmlEscaped(); }

// A URL compared as written, without a trailing slash, separators of
// folders as '/'.
QString normalUrl(const QString& url) {
  QString out = QDir::fromNativeSeparators(url.trimmed());
  while (out.endsWith(QLatin1Char('/'))) {
    out.chop(1);
  }
  return out;
}

QJsonObject command(const char* name, QJsonObject fields = {}) {
  fields.insert(QStringLiteral("cmd"), QLatin1String(name));
  return libraryCommand(fields);
}

// A selected component's details: its library's answer for it alone
// (componentQuestion). With `threads` (the window chooses its options), a
// library whose index was written before it kept the threads is asked with
// the design itself, as `configured`. Runs on a thread of the pool.
// Logged "Library details asked: <library>/<component>".
QJsonObject readDetails(const QJsonObject& question, bool threads) {
  qInfo().noquote() << QStringLiteral("Library details asked: %1/%2").arg(str(question, "id"), str(question, "component"));
  QJsonObject answer = libraryCommand(question);
  const QJsonObject component = shownComponent(answer, str(question, "component"));
  if (threads && component.value(QStringLiteral("threads")).isNull()) {
    QJsonObject configure = question;
    configure.insert(QStringLiteral("cmd"), QStringLiteral("library_configure"));
    answer.insert(QStringLiteral("configured"), libraryCommand(configure));
  }
  return answer;
}

// A source added (mitcad#1436): a clone its earlier removal left out of
// the pickers is listed again (re-adding brings the components and their
// stars back, not copies).
void sourceAdded(const QString& url) {
  const QJsonObject answer = markLibrarySource(url, {}, false);
  const QJsonArray changed = answer.value(QStringLiteral("changed")).toArray();
  if (!changed.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Library source %1: %2 clone(s) listed in the pickers again")
                             .arg(url)
                             .arg(changed.size());
  }
}

// The columns of Libraries...: On, Auto-update (mitcad#576), the source's
// URL, what was fetched from it.
constexpr int kOnColumn = 0;
constexpr int kAutoColumn = 1;
constexpr int kSourceColumn = 2;
constexpr int kLibraryColumn = 3;
constexpr int kVersionsColumn = 4;
constexpr int kLicenceColumn = 5;

QString autoUpdateTip() { return QObject::tr("Fetch this library when MitCad starts"); }

// The libraries fetchLibraries could not fetch, "<name>: <reason>" each;
// `names` in the order of its URLs. A fetch the user cancelled is no failure,
// and the URLs after it have no answer (mitcad#6204).
QStringList fetchFailures(const QStringList& names, const QList<QJsonObject>& answers) {
  QStringList failures;
  for (int i = 0; i < answers.size(); ++i) {
    const QString error = errorOf(answers[i]);
    const QString errorClass = str(answers[i].value(QStringLiteral("error")).toObject(), "class");
    if (!error.isEmpty() && errorClass != QLatin1String("cancelled")) {
      failures << QStringLiteral("%1: %2").arg(names.value(i), error);
    }
  }
  return failures;
}

// Fetches the sources one after another (Fetch and Fetch All in Library
// Sources), then refreshes the dialog, and reports the failures in one
// warning.
void fetchAndReport(QWidget* parent, const QStringList& urls, const std::function<void()>& refresh) {
  const QStringList failures = fetchFailures(urls, fetchLibraries(parent, urls));
  qInfo().noquote() << QStringLiteral("Library fetch of %1 source(s): %2 failed")
                           .arg(urls.size())
                           .arg(failures.size());
  if (refresh) {
    refresh();
  }
  if (!failures.isEmpty()) {
    sheetWarning(parent, QObject::tr("Fetch Libraries"), failures.join(QStringLiteral("\n\n")));
  }
}

// The one warning of a button of Components in This Design (mitcad#6204):
// `text` with the libraries, "<name>: <reason>" each, in the place of its
// %1. Nothing without any.
void warnOfLibraries(QWidget* parent, const QString& title, const QString& text, const QStringList& libraries) {
  if (libraries.isEmpty()) {
    return;
  }
  for (const QString& library : libraries) {
    qInfo().noquote() << QStringLiteral("Components in This Design: warning: %1").arg(logname::text(library));
  }
  sheetWarning(parent, title, text.arg(libraries.join(QLatin1Char('\n'))));
}

// The texts of a JSON array of strings (tags).
QStringList texts(const QJsonValue& value) {
  QStringList out;
  for (const QJsonValue& entry : value.toArray()) {
    out << entry.toString();
  }
  return out;
}

} // namespace

// ---------------------------------------------------------------------------
// LibrariesDialog

LibrariesDialog::LibrariesDialog(QWidget* parent) : QDialog(parent) {
  setWindowTitle(tr("Library Sources")); // as its command (mitcad#1250)
  resize(820, 420);
  auto* layout = new QVBoxLayout(this);
  auto* intro = new QLabel(tr("Component libraries are git repositories. The components a design "
                              "uses keep the version chosen for them; fetching only brings newer versions to "
                              "choose from. Libraries are fetched when you ask. A source with Auto-update on is "
                              "also fetched in the background when MitCad starts. MitCad fetches https:// "
                              "addresses itself; folders and SSH addresses need the installed git program."));
  intro->setWordWrap(true);
  layout->addWidget(intro);
  m_table = new QTableWidget(0, 6);
  m_table->setObjectName(QStringLiteral("librarySources"));
  m_table->setHorizontalHeaderLabels(
      {tr("On"), tr("Auto-update"), tr("Source"), tr("Library"), tr("Versions"), tr("License")});
  m_table->horizontalHeaderItem(kAutoColumn)->setToolTip(autoUpdateTip());
  m_table->horizontalHeader()->setSectionResizeMode(kSourceColumn, QHeaderView::Stretch);
  m_table->setSelectionBehavior(QAbstractItemView::SelectRows);
  m_table->setEditTriggers(QAbstractItemView::NoEditTriggers);
  mac::styleListTable(m_table);
  layout->addWidget(m_table, 1);
  auto* buttons = new QHBoxLayout;
  auto* addUrlButton = new QAction(tr("&Add URL…"), this);
  auto* addFolder = new QAction(tr("Add F&older…"), this);
  auto* remove = new QPushButton(tr("&Remove"));
  auto* fetchSelected = new QPushButton(tr("Fetch &Selected"));
  auto* fetchAll = new QPushButton(tr("&Fetch All"));
#ifdef MITCAD_MAC_UI
  auto* add = new QPushButton(tr("Add Library"));
  add->setObjectName(QStringLiteral("libraryAddSource"));
  auto* addMenu = new QMenu(add);
  addMenu->addAction(addUrlButton);
  addMenu->addAction(addFolder);
  add->setMenu(addMenu);
  mac::styleListButtons(add, remove);
  mac::auxiliaryButton(add);
  auto* sourceButtons = new QHBoxLayout;
  sourceButtons->setSpacing(0);
  sourceButtons->addWidget(add);
  sourceButtons->addWidget(remove);
  buttons->addLayout(sourceButtons);
#else
  auto* addUrlControl = new QPushButton(addUrlButton->text());
  addUrlControl->setObjectName(QStringLiteral("libraryAddUrl"));
  auto* addFolderControl = new QPushButton(addFolder->text());
  addFolderControl->setObjectName(QStringLiteral("libraryAddFolder"));
  for (QPushButton* button : {addUrlControl, addFolderControl, remove}) {
    mac::auxiliaryButton(button);
    buttons->addWidget(button);
  }
  connect(addUrlControl, &QPushButton::clicked, addUrlButton, &QAction::trigger);
  connect(addFolderControl, &QPushButton::clicked, addFolder, &QAction::trigger);
#endif
  for (QPushButton* button : {remove, fetchSelected, fetchAll}) {
    mac::auxiliaryButton(button);
  }
  buttons->addStretch(1);
  buttons->addWidget(fetchSelected);
  buttons->addWidget(fetchAll);
  layout->addLayout(buttons);
  // Use the installed git program (mitcad#1224), an advanced setting: every
  // fetch through git, for SSH addresses or a sign-in with git's credential
  // helper; off (the default), https:// libraries need no git.
  auto* useGit = new QCheckBox(tr("Use the installed &git program"));
  useGit->setObjectName(QStringLiteral("libraryUseGit"));
  useGit->setChecked(LibrarySettings::load().useGit);
  useGit->setToolTip(tr("Fetch every library with git, for SSH addresses and sign-ins"));
  layout->addWidget(useGit);
  connect(useGit, &QCheckBox::toggled, this, [](bool on) {
    LibrarySettings settings = LibrarySettings::load();
    settings.useGit = on;
    settings.save();
    qInfo().noquote() << QStringLiteral("Libraries: use the installed git program %1")
                             .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  });
  auto* close = new QDialogButtonBox(QDialogButtonBox::Close);
  mac::styleDialogButtons(close);
  layout->addWidget(close);
  connect(addUrlButton, &QAction::triggered, this, [this] {
    bool ok = false;
    const QString url = dialogText(this, tr("Add Library"),
                                              tr("A library's git URL (https:// or ssh://):"),
                                              QString(), &ok);
    if (ok && !url.trimmed().isEmpty()) {
      addUrl(url);
    }
  });
  connect(addFolder, &QAction::triggered, this, [this] {
    const QString dir = dialogDirectory(this, tr("Library Folder"));
    if (!dir.isEmpty()) {
      addUrl(QDir::toNativeSeparators(dir));
    }
  });
  connect(remove, &QPushButton::clicked, this, [this] {
    const int row = m_table->currentRow();
    if (row < 0) {
      return;
    }
    LibrarySettings settings = LibrarySettings::load();
    if (row < settings.sources.size()) {
      const QString url = settings.sources[row].url;
      settings.sources.removeAt(row);
      settings.save();
      // Its clone leaves the pickers and the search (mitcad#1436) unless
      // another listed source names the same repository; designs keep
      // reading their parts' versions from it.
      QStringList remaining;
      for (const LibrarySource& source : settings.sources) {
        remaining << source.url;
      }
      const QJsonObject marked = markLibrarySource(url, remaining, true);
      const QString same = settings.sameRepository(url);
      const int changed = static_cast<int>(marked.value(QStringLiteral("changed")).toArray().size());
      QString what;
      if (!errorOf(marked).isEmpty()) {
        what = QStringLiteral("its clone not left out: %1").arg(errorOf(marked));
      } else if (!same.isEmpty()) {
        what = QStringLiteral("the pickers keep its repository for %1").arg(same);
      } else if (changed > 0) {
        what = QStringLiteral("%1 clone(s) left out of the pickers").arg(changed);
      } else {
        what = QStringLiteral("nothing fetched from it");
      }
      qInfo().noquote() << QStringLiteral("Library source removed: %1; %2").arg(url, what);
    }
    reload();
    if (m_table->rowCount() > 0) {
      m_table->setCurrentCell(std::min(row, m_table->rowCount() - 1), kSourceColumn);
    }
  });
  connect(fetchSelected, &QPushButton::clicked, this, [this] { fetch(false); });
  connect(fetchAll, &QPushButton::clicked, this, [this] { fetch(true); });
  connect(close, &QDialogButtonBox::rejected, this, &QDialog::reject);
  connect(m_table, &QTableWidget::itemChanged, this, [this](QTableWidgetItem* item) {
    if (item->column() == kOnColumn) {
      // A source that is off cannot be fetched at start-up: its
      // Auto-update is greyed out (and kept).
      greyAutoUpdate(item->row());
      save();
    } else if (item->column() == kAutoColumn) {
      save();
    }
  });
  // A background fetch that brought something new while the dialog is open.
  connect(&LibraryAutoUpdate::instance(), &LibraryAutoUpdate::updated, this, [this] { reload(); });
  mac::styleDialog(this);
  reload();
}

void LibrariesDialog::greyAutoUpdate(int row) {
  QTableWidgetItem* on = m_table->item(row, kOnColumn);
  QTableWidgetItem* autoUpdate = m_table->item(row, kAutoColumn);
  if (on == nullptr || autoUpdate == nullptr) {
    return;
  }
  const bool sourceOn = on->checkState() == Qt::Checked;
  const Qt::ItemFlags flags = sourceOn ? (Qt::ItemIsUserCheckable | Qt::ItemIsEnabled | Qt::ItemIsSelectable)
                                       : Qt::ItemFlags(Qt::ItemIsUserCheckable);
  if (autoUpdate->flags() != flags) {
    const QSignalBlocker blocker(m_table); // the flags are no change to save
    autoUpdate->setFlags(flags);
  }
}

void LibrariesDialog::reload() {
  const LibrarySettings settings = LibrarySettings::load();
  const QJsonArray fetched = command("library_list").value(QStringLiteral("libraries")).toArray();
  m_table->blockSignals(true);
  m_table->setRowCount(int(settings.sources.size()));
  QList<int> waiting; // the rows with a sentence under the library's name
  for (int row = 0; row < settings.sources.size(); ++row) {
    const LibrarySource& source = settings.sources[row];
    // Its clone, fetched under this or another form of the repository's URL
    // (mitcad#1436); the URL as written first.
    QJsonObject info;
    for (const QJsonValue& value : fetched) {
      const QString url = str(value.toObject(), "url");
      if (repositoryKey(url) == repositoryKey(source.url) &&
          (info.isEmpty() || normalUrl(url) == normalUrl(source.url))) {
        info = value.toObject();
      }
    }
    auto* on = new QTableWidgetItem;
    on->setFlags(Qt::ItemIsUserCheckable | Qt::ItemIsEnabled | Qt::ItemIsSelectable);
    on->setCheckState(source.enabled ? Qt::Checked : Qt::Unchecked);
    m_table->setItem(row, kOnColumn, on);
    // Auto-update (mitcad#576): greyed out while the source is off, its
    // state kept.
    auto* autoUpdate = new QTableWidgetItem;
    autoUpdate->setFlags(source.enabled ? (Qt::ItemIsUserCheckable | Qt::ItemIsEnabled | Qt::ItemIsSelectable)
                                        : Qt::ItemFlags(Qt::ItemIsUserCheckable));
    autoUpdate->setCheckState(source.autoUpdate ? Qt::Checked : Qt::Unchecked);
    autoUpdate->setToolTip(autoUpdateTip());
    m_table->setItem(row, kAutoColumn, autoUpdate);
    m_table->setItem(row, kSourceColumn, new QTableWidgetItem(source.url));
    QString what = tr("not fetched");
    QString waits; // for a newer MitCad (mitcad#7272)
    QStringList versions;
    if (!info.isEmpty()) {
      what = QStringLiteral("%1 (%2)").arg(str(info, "name"), str(info, "id"));
      for (const QJsonValue& version : info.value(QStringLiteral("versions")).toArray()) {
        versions << cloudlibrary::keptVersionText(version.toObject());
      }
      const QString needs = cloudlibrary::needsMitcadOf(info);
      waits = needs.isEmpty() ? cloudlibrary::newerNeedsMitcadOf(info) : needs;
    }
    m_table->setItem(row, kLibraryColumn,
                     new QTableWidgetItem(waits.isEmpty() ? what : what + QLatin1Char('\n') + waits));
    m_table->setItem(row, kVersionsColumn, new QTableWidgetItem(versions.join(QStringLiteral(", "))));
    m_table->setItem(row, kLicenceColumn, new QTableWidgetItem(info.value(QStringLiteral("license")).toString()));
    qInfo().noquote() << QStringLiteral("Library source %1 (%2): %3; versions %4; auto-update %5")
                             .arg(source.url, source.enabled ? QStringLiteral("on") : QStringLiteral("off"), what,
                                  versions.join(QStringLiteral(", ")),
                                  source.autoUpdate ? QStringLiteral("on") : QStringLiteral("off"));
    if (!waits.isEmpty()) {
      waiting << row;
      qInfo().noquote() << QStringLiteral("Library source %1: %2").arg(source.url, logname::text(waits));
    }
  }
  m_table->blockSignals(false);
  m_table->resizeColumnToContents(kOnColumn);
  m_table->resizeColumnToContents(kAutoColumn);
  m_table->resizeColumnToContents(kLibraryColumn);
  if (!waiting.isEmpty()) {
    // The sentence wraps, so that Source keeps its room.
    constexpr int kSentenceWidth = 260;
    m_table->setColumnWidth(kLibraryColumn, std::min(m_table->columnWidth(kLibraryColumn), kSentenceWidth));
  }
  for (int row = 0; row < m_table->rowCount(); ++row) {
    if (waiting.contains(row)) {
      m_table->resizeRowToContents(row);
    } else {
      m_table->setRowHeight(row, m_table->verticalHeader()->defaultSectionSize());
    }
  }
  if (m_table->rowCount() > 0 && m_table->currentRow() < 0) {
    m_table->setCurrentCell(0, kSourceColumn);
  }
}

void LibrariesDialog::addUrl(const QString& url) {
  // A Community library is no git repository (mitcad#6099).
  if (isCommunityLibraryAddress(url)) {
    qInfo().noquote() << QStringLiteral("Library source not added: %1 is a Community library's address").arg(url.trimmed());
    sheetInformation(this, tr("Add Library"),
                     tr("This is the address of a library in the MitCad Cloud Community library, not of a git "
                        "repository. Get it in Insert from Library, with Community chosen in Source."));
    return;
  }
  LibrarySettings settings = LibrarySettings::load();
  // Another form of a listed source's URL (mitcad#1436: www., .git, a
  // trailing slash, the host's case) is that source: not listed twice, its
  // row selected.
  const QString same = settings.sameRepository(url);
  int row = -1;
  if (settings.add(url)) {
    settings.save();
    qInfo().noquote() << QStringLiteral("Library source added: %1").arg(url.trimmed());
    sourceAdded(url.trimmed());
  } else {
    qInfo().noquote() << QStringLiteral("Library source not added: %1 is the repository of the source %2")
                             .arg(url.trimmed(), same);
    for (int i = 0; i < settings.sources.size(); ++i) {
      if (settings.sources[i].url == same) {
        row = i;
      }
    }
  }
  reload();
  m_table->setCurrentCell(row >= 0 ? row : m_table->rowCount() - 1, kSourceColumn);
}

void LibrariesDialog::save() {
  LibrarySettings settings = LibrarySettings::load();
  for (int row = 0; row < settings.sources.size() && row < m_table->rowCount(); ++row) {
    settings.sources[row].enabled = m_table->item(row, kOnColumn)->checkState() == Qt::Checked;
    const bool autoUpdate = m_table->item(row, kAutoColumn)->checkState() == Qt::Checked;
    if (autoUpdate != settings.sources[row].autoUpdate) {
      qInfo().noquote() << QStringLiteral("Library source %1: auto-update %2")
                               .arg(settings.sources[row].url,
                                    autoUpdate ? QStringLiteral("on") : QStringLiteral("off"));
    }
    settings.sources[row].autoUpdate = autoUpdate;
  }
  settings.save();
}

void LibrariesDialog::fetch(bool all) {
  save();
  const LibrarySettings settings = LibrarySettings::load();
  QStringList urls;
  if (all) {
    urls = settings.enabledUrls();
  } else if (m_table->currentRow() >= 0 && m_table->currentRow() < settings.sources.size()) {
    urls << settings.sources[m_table->currentRow()].url;
  }
  if (urls.isEmpty()) {
    return;
  }
  fetchAndReport(this, urls, [this] { reload(); });
}

// ---------------------------------------------------------------------------
// LibraryBrowser

namespace {
// The Source filter's choices: their data and, for the log, their names.
const char* const kSourceAll = "all";
const char* const kSourceCommunity = "community";

// The grid's current part as the log names it ("library/component").
QString shownPart(const PartGrid* grid) {
  const PickerPart* part = grid->currentPart();
  return part == nullptr ? QStringLiteral("none") : QStringLiteral("%1/%2").arg(part->library, part->component);
}

// The Version drop-down's version of an entry, beside its commit (the
// item's data): a Community library's version, also one not downloaded
// yet, whose commit is "" (mitcad#4192).
constexpr int kVersionRole = Qt::UserRole + 1;

// The question before a sign-in that getting `version` needs: a version for
// subscribers says so (mitcad#6093).
QString signInQuestion(const cloudlibrary::LibraryVersion& version) {
  if (!version.fetchable) {
    return QObject::tr("%1\n\nSign in to an account with a subscription now?")
        .arg(cloudlibrary::subscriptionText(version.access));
  }
  return QObject::tr("Getting a library of the Community library needs a MitCad Cloud account.\n\n"
                     "Sign in now?");
}

// Whether Insert from Library lists the Pro and Enterprise libraries (its
// check box), while MitCad Cloud shows them (mitcad#6093).
const QString kShowSubscriber = QStringLiteral("libraryBrowser/showSubscriberLibraries");

// The size the user gave Insert from Library (mitcad#6923).
const QString kWindowSize = QStringLiteral("libraryBrowser/size");

// Whether a component goes on a pipe. A catalogue's component tells no ends:
// its groups, its tags and its name do.
bool goesOnPipes(const QJsonObject& item) {
  if (const QJsonValue ends = item.value(QStringLiteral("pipe_ends")); ends.isBool()) {
    return ends.toBool();
  }
  QStringList words{str(item, "group"), str(item, "name")};
  for (const char* key : {"other_groups", "tags"}) {
    for (const QJsonValue& value : item.value(QLatin1String(key)).toArray()) {
      words << value.toString();
    }
  }
  static const QRegularExpression pipes(
      QStringLiteral("\\b(pipes?|piping|pipelines?|plumbing|valves?|actuators?|pumps?|strainers?|flow ?meters?)\\b"),
      QRegularExpression::CaseInsensitiveOption);
  return pipes.match(words.join(QLatin1Char('\n'))).hasMatch();
}
} // namespace

LibraryBrowser::LibraryBrowser(LibrarySizes sizes, QWidget* parent, CloudCommunity* cloud, JsonRunner formQuery,
                               const QString& source, const cloudlibrary::LinkedComponent* linked, bool piping)
    : QDialog(parent), m_onCard(sizes == LibrarySizes::OnCard), m_formQuery(std::move(formQuery)) {
  // The Community library's components only while MitCad Cloud is on.
  const bool withCloud = cloud != nullptr && cloud->enabled();
  // One window of library components (mitcad#4070), titled as its command.
  setWindowTitle(piping ? tr("Piping Component") : tr("Insert from Library"));
  // The selected component's details, read outside this thread (mitcad#7269).
  m_reader = new SelectedDetails(
      [threads = !m_onCard](const QJsonObject& question) { return readDetails(question, threads); }, this);
  m_searchReader = new SelectedDetails(libraryCommand, this);
  m_slowDetails.setSingleShot(true);
  m_slowDetails.setInterval(500);
  connect(&m_slowDetails, &QTimer::timeout, this, [this] {
    const int row = currentIndex();
    if (m_reader->waiting() && !m_fetching && row >= 0 && row < m_items.size()) {
      m_details->setText(
          tr("<h3>%1</h3><p>Reading the component…</p>").arg(escaped(str(m_items[row].toObject(), "name"))));
    }
  });
  openAtSize();
  auto* layout = new QVBoxLayout(this);
  // The results are the part picker's grid (mitcad#418): its search runs
  // library_search here.
  m_grid = new PartGrid;
  m_grid->setExternalSearch(true);
  if (!m_onCard) {
    m_grid->dropStandardsKey(); // Supplier Articles, beside the size here, has it
  }
  m_grid->view()->setObjectName(QStringLiteral("libraryResults"));
  m_search = m_grid->searchField();
  m_search->setObjectName(QStringLiteral("librarySearch"));
  // Where the components come from (mitcad#2776): the Community library of
  // MitCad Cloud in the same tree while MitCad Cloud is on.
  m_cloud = cloud;
  m_source = new QComboBox;
  m_source->setObjectName(QStringLiteral("librarySource"));
  m_source->setToolTip(tr("Where the components shown come from"));
  m_source->addItem(tr("All"), QString::fromLatin1(kSourceAll));
  m_source->addItem(tr("Installed"), QStringLiteral("installed"));
  m_source->addItem(tr("My own"), QStringLiteral("own"));
  if (withCloud) {
    m_source->addItem(tr("Community"), QString::fromLatin1(kSourceCommunity));
    m_previews = new LibraryPreviews(this);
    // The account's sign-in with the service's pictures, and those in sight
    // first after a wait (mitcad#7304).
    m_previews->setSignIn({cloud->service(), [cloud](const QString& refused, std::function<void(const QString&)> done) {
                             cloud->pictureSignIn(refused, std::move(done));
                           }});
    m_previews->setEnabled([this] { return communityOn(); });
    m_previews->setShown([this] { return picturesInSight(); });
  }
  m_source->setCurrentIndex(std::max(0, m_source->findData(source)));
  // Beside the grid's own filters (mitcad#7929): what they leave out the
  // grid counts as hidden (listItems).
  PartFilters* filters = m_grid->filters();
  filters->addChoice(tr("S&ource:"), m_source, QString::fromLatin1(kSourceAll), false);
  m_license = new QComboBox;
  m_license->setObjectName(QStringLiteral("libraryLicense"));
  m_license->setToolTip(tr("Only the components with this license"));
  fillLicenses({});
  filters->addChoice(tr("&License:"), m_license, QString(), false);
  // Pro and Enterprise libraries (mitcad#6093): more of them, no filter.
  m_subscribersShown = withCloud && cloud->subscriberLibrariesShown();
  m_subscriber = new QCheckBox(tr("Show Pro and &Enterprise libraries"));
  m_subscriber->setObjectName(QStringLiteral("librarySubscriber"));
  m_subscriber->setToolTip(tr("List MitCad's libraries that need a subscription, also those on this computer"));
  // On in Piping Component, which is there for those libraries.
  m_subscriber->setChecked(piping || QSettings().value(kShowSubscriber, false).toBool());
  filters->addOption(m_subscriber);
  filters->setOffered(m_subscriber, m_subscribersShown);
  if (piping) {
    m_pipes = new QCheckBox(tr("Only components for &pipes"));
    m_pipes->setObjectName(QStringLiteral("libraryPipes"));
    m_pipes->setToolTip(tr("List only pipes, fittings, valves and other components with a pipe end"));
    m_pipes->setChecked(true);
    filters->addSwitch(m_pipes);
    filters->dropWindowKey(m_pipes); // Copy has it in the window
  }
  {
    QStringList sources;
    for (int i = 0; i < m_source->count(); ++i) {
      sources << m_source->itemText(i);
    }
    qInfo().noquote() << QStringLiteral("Library browser sources: %1").arg(sources.join(QStringLiteral(" | ")));
  }
  auto* split = new QSplitter;
  // At least what its search rows and groups need (mitcad#2727): an explicit
  // minimum below them cut the search field and the filters at the window's
  // smallest size.
  keepMinimumWidth(m_grid, 560);
  // The results at least one whole tile high at the dialog's smallest size
  // (mitcad#2691), whatever the tiles' size.
  const auto fitTiles = [this] {
    QListView* tiles = m_grid->view();
    tiles->setMinimumHeight(tiles->gridSize().height() + 2 * tiles->spacing() + 2 * tiles->frameWidth());
  };
  fitTiles();
  if (auto* tileSize = m_grid->findChild<QSlider*>(QStringLiteral("partPickerTileSize")); tileSize != nullptr) {
    connect(tileSize, &QSlider::valueChanged, this, fitTiles);
  }
  split->addWidget(m_grid);
  // The details column scrolls as one page (mitcad#2691): in a low dialog
  // the form's rows go out of sight whole, never cut, and the page's parts
  // stand from the top, the room left after them.
  auto* right = new QWidget;
  right->setObjectName(QStringLiteral("libraryDetailsPage"));
  auto* side = new QVBoxLayout(right);
  m_details = new QLabel;
  m_details->setObjectName(QStringLiteral("libraryDetails"));
  m_details->setWordWrap(true);
  m_details->setTextFormat(Qt::RichText);
  m_details->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  m_details->setTextInteractionFlags(Qt::TextSelectableByMouse);
  m_details->setMinimumWidth(320);
  side->addWidget(m_details);
  m_votes = new ComponentVotes(cloud);
  m_votes->setSizeSource([this] { return m_shown.isEmpty() ? QString() : currentRow(); });
  side->addWidget(m_votes);
  m_version = new QComboBox;
  m_version->setObjectName(QStringLiteral("libraryVersion"));
  m_version->setToolTip(
      tr("The component keeps this version; it changes only with Components in This Design › Update"));
  // The Version row (placeVersion): with the size's rows, or with a form
  // the form's first row (mitcad#2691). Each place is a holder the
  // drop-down moves into, its focus going to the drop-down.
  m_versionRow = new QWidget;
  m_versionRow->setObjectName(QStringLiteral("libraryVersionRow"));
  auto* versionForm = new QFormLayout(m_versionRow);
  versionForm->setContentsMargins(0, 0, 0, 0);
  m_versionHome = new QWidget;
  auto* home = new QHBoxLayout(m_versionHome);
  home->setContentsMargins(0, 0, 0, 0);
  home->addWidget(m_version);
  m_versionHome->setFocusProxy(m_version);
  versionForm->addRow(tr("&Version:"), m_versionHome);
  // Alt+V reaches the drop-down itself: a label's mnemonic gives the focus
  // only to a buddy that takes it, which the holder (its focus proxy aside)
  // does not.
  if (auto* versionLabel = qobject_cast<QLabel*>(versionForm->labelForField(m_versionHome))) {
    versionLabel->setBuddy(m_version);
  }
  // A design of several parts (mitcad#2947): every part, or one alone. The
  // row is shown only for such a design (showParts), also when a design's
  // form holds the Version drop-down (placeVersion).
  m_detailsForm = versionForm;
  m_part = new QComboBox;
  m_part->setObjectName(QStringLiteral("libraryPart"));
  versionForm->addRow(tr("Pa&rt:"), m_part);
  versionForm->setRowVisible(m_part, false);
  side->addWidget(m_versionRow);
  m_size = new SizeChooser;
  // Version, the filters and the size's rows in one label column (mitcad#1007).
  m_size->alignLabelsWith(versionForm);
  side->addWidget(m_size);
  // A library design's form in place of the size (mitcad#2691): its edits
  // are tried in the form, nothing changes until Insert.
  m_form = new ParameterForm([this](const QJsonObject& command) {
    m_formPending.append(command);
    QTimer::singleShot(0, this, &LibraryBrowser::takeFormEdits);
  });
  m_form->setObjectName(QStringLiteral("libraryForm"));
  // Version as the form's first row, in its one label column, written as
  // its labels are.
  m_versionInForm = new QWidget;
  auto* inForm = new QHBoxLayout(m_versionInForm);
  inForm->setContentsMargins(0, 0, 0, 0);
  m_versionInForm->setFocusProxy(m_version);
  m_form->addLeadingRow(tr("Version"), m_versionInForm);
  side->addWidget(m_form);
  showSizes();
  connect(m_form, &ParameterForm::layoutChanged, this, &LibraryBrowser::orderFields);
  connect(m_form, &ParameterForm::layoutChanged, this, &LibraryBrowser::fitDetails);
  // The row's designation (mitcad#949) and its suppliers' articles behind
  // a button that opens their table (mitcad#979).
  m_rowDetails = new QLabel;
  m_rowDetails->setObjectName(QStringLiteral("libraryRowDetails"));
  m_rowDetails->setWordWrap(true);
  m_rowDetails->setTextFormat(Qt::RichText);
  m_rowDetails->setTextInteractionFlags(Qt::TextSelectableByMouse);
  m_rowDetails->hide();
  side->addWidget(m_rowDetails);
  m_supplierButton = makeSupplierPartsButton();
  side->addWidget(m_supplierButton, 0, Qt::AlignLeft);
  connect(m_supplierButton, &QPushButton::clicked, this, [this] {
    m_supplierRequest.firstSupplier = m_size->rowFilter().supplier;
    showSupplierParts(this, m_supplierRequest);
  });
  m_link = new QRadioButton(tr("&Linked"));
  m_link->setObjectName(QStringLiteral("libraryLinked"));
  m_link->setToolTip(tr("Read only; follows the version chosen for it"));
  m_copy = new QRadioButton(tr("Co&py"));
  // The details' last control: the look scrolls to it (mitcad#5688).
  m_copy->setObjectName(QStringLiteral("libraryCopy"));
  m_copy->setToolTip(tr("Editable, with its history"));
  m_link->setChecked(true);
  side->addWidget(m_link);
  side->addWidget(m_copy);
  // Modeled Threads (mitcad#6716), linked or copied.
  m_modeledThreads = new QCheckBox(tr("&Modeled threads"));
  m_modeledThreads->setObjectName(QStringLiteral("libraryModeledThreads"));
  m_modeledThreads->setToolTip(tr("Cuts the grooves of the threads into the body; off, a thread is shown as rings"));
  m_modeledThreads->hide();
  side->addWidget(m_modeledThreads);
  connect(m_modeledThreads, &QCheckBox::clicked, this, [this](bool on) {
    qInfo().noquote() << QStringLiteral("Library browser modeled threads: %1")
                             .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
    showThreadsNote();
  });
  m_threadsNote = new KeptThreadsNote;
  m_threadsNote->setObjectName(QStringLiteral("libraryThreadsKept"));
  side->addWidget(m_threadsNote);
  // A copy takes the whole design: the Part row off while Copy is chosen.
  connect(m_link, &QRadioButton::toggled, this, &LibraryBrowser::partsEnabled);
  side->addStretch(1);
  m_detailsArea = new QScrollArea;
  m_detailsArea->setObjectName(QStringLiteral("libraryDetailsArea"));
  m_detailsArea->setWidgetResizable(true);
  m_detailsArea->setFrameShape(QFrame::NoFrame);
  m_detailsArea->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  m_detailsArea->setWidget(right);
  split->addWidget(m_detailsArea);
  split->setStretchFactor(0, 2);
  split->setStretchFactor(1, 1);
  // The details column grows with the dialog (splitDetails) until the
  // user drags the handle.
  m_split = split;
  connect(split, &QSplitter::splitterMoved, this, [this] { m_splitDragged = true; });
  layout->addWidget(split, 1);
  auto* buttons = new QDialogButtonBox;
  // The same window as Tools › Libraries › Library Sources… (mitcad#1283).
  auto* libraries = new QPushButton(tr("Li&brary Sources…"));
  libraries->setObjectName(QStringLiteral("libraryBrowserSources"));
  libraries->setToolTip(tr("The component libraries to use; fetch them"));
  // Fetches every enabled source, as Fetch All in Library Sources...
  // (mitcad#317).
  auto* update = new QPushButton(tr("&Update"));
  update->setObjectName(QStringLiteral("libraryUpdate"));
  update->setToolTip(withCloud ? tr("Download newer versions of the enabled library sources and of your Community "
                                    "libraries")
                               : tr("Download the newer versions of the enabled library sources"));
  m_primary = new QPushButton(tr("&Insert"));
  m_primary->setObjectName(QStringLiteral("libraryPrimary"));
  auto* close = new QPushButton(tr("Close"));
  buttons->addButton(libraries, QDialogButtonBox::ResetRole);
  buttons->addButton(update, QDialogButtonBox::ResetRole);
  buttons->addButton(m_primary, QDialogButtonBox::AcceptRole);
  buttons->addButton(close, QDialogButtonBox::RejectRole);
  mac::styleDialogButtons(buttons, m_primary, true);
  layout->addWidget(buttons);
  // The window's main default button, told once the button is in the window:
  // set before that, Qt does not know it as the one to go back to, and
  // another button took Return (mitcad#7872).
  m_primary->setDefault(false);
  m_primary->setDefault(true);
  m_primary->setEnabled(false);
  m_sources = libraries;
  m_update = update;
  if (uiPlacesLogged()) {
    new PlaceWatcher(m_grid->view(), [this] { logTilePlace(); });
  }
  connect(m_grid, &PartGrid::searchChanged, this, &LibraryBrowser::search);
  // The empty list's Update and Try Again.
  connect(m_grid, &PartGrid::emptyPressed, this, [this](EmptyAction action) {
    if (action == EmptyAction::Update) {
      updateLibraries();
    } else {
      askCommunity();
      select();
    }
  });
  connect(m_subscriber, &QCheckBox::toggled, this, [this](bool on) {
    if (m_pipes == nullptr) {
      QSettings().setValue(kShowSubscriber, on);
    }
    qInfo().noquote() << QStringLiteral("Library browser: Pro and Enterprise libraries %1")
                             .arg(on ? QStringLiteral("listed") : QStringLiteral("not listed"));
    m_leaveEmptyGroup = !on;
    m_subscriberStale = m_fetching;
    if (!m_fetching) {
      refresh();
    }
  });
  // Source, License and the pipes: the search's answer listed by them anew.
  // The pipes too only here, once Show All has set every filter.
  connect(filters, &PartFilters::changed, this, [this] {
    const QString source = m_source->currentData().toString();
    const QString license = m_license->currentData().toString();
    const bool pipes = onlyPipes();
    if (source == m_sourceShown && license == m_licenseShown && pipes == m_pipesShown) {
      return;
    }
    if (source != m_sourceShown) {
      qInfo().noquote() << QStringLiteral("Library browser source: %1").arg(source);
    }
    if (license != m_licenseShown) {
      qInfo().noquote() << QStringLiteral("Library browser license: %1")
                               .arg(license.isEmpty()        ? QStringLiteral("all")
                                    : license == noLicense() ? QStringLiteral("none")
                                                             : license);
    }
    const bool pipesChanged = pipes != m_pipesShown;
    if (pipesChanged) {
      qInfo().noquote() << QStringLiteral("Library browser: %1")
                               .arg(pipes ? QStringLiteral("only components for pipes")
                                          : QStringLiteral("all components"));
      m_leaveEmptyGroup = pipes;
    }
    m_sourceShown = source;
    m_licenseShown = license;
    m_pipesShown = pipes;
    if (m_fetching) {
      m_subscriberStale = true; // listed anew with the library's answer
    } else if (pipesChanged) {
      refresh();
    } else {
      showFound();
    }
  });
  m_pipesShown = onlyPipes();
  m_sourceShown = m_source->currentData().toString();
  // Opening a group asks the Community catalog for it (mitcad#2776), before
  // the details say what an empty one waits for.
  connect(m_grid, &PartGrid::tilesChanged, this, &LibraryBrowser::followGroup);
  connect(m_grid, &PartGrid::currentChanged, this, [this] {
    followGroup();
    select();
  });
  // Another version than a link's chosen (mitcad#6182): it stays, with its
  // default row. The lists the browser fills itself signal nothing.
  connect(m_version, &QComboBox::currentIndexChanged, this, [this] {
    m_linkedPinned = false;
    rememberVersion();
  });
  connect(m_version, &QComboBox::currentIndexChanged, this, &LibraryBrowser::showVersion);
  connect(m_grid, &PartGrid::activated, this, &LibraryBrowser::insertSelected);
  connect(m_primary, &QPushButton::clicked, this, &LibraryBrowser::primary);
  connect(close, &QPushButton::clicked, this, &QDialog::reject);
  connect(libraries, &QPushButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Library browser: Library Sources opened");
    LibrariesDialog dialog(this);
    prepareModal(&dialog);
    execDialog(&dialog);
    refresh();
  });
  connect(update, &QPushButton::clicked, this, &LibraryBrowser::updateLibraries);
  mac::styleDialog(this);
  connect(m_size, &SizeChooser::rowChanged, this, [this](const QString& row) {
    if (!row.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Library browser size %1").arg(row);
    }
    showRowDetails();
  });
  // The Standard and Supplier filters (mitcad#949): the designation follows
  // the standard; the filters' fields in the tab order.
  connect(m_size, &SizeChooser::filterChanged, this, [this] {
    showRowDetails();
    orderFields();
  });
  // The grid's supplier is the size's to start with.
  connect(m_grid, &PartGrid::supplierChanged, this, [this](const QString& supplier) {
    m_size->setSupplierFilter(supplier);
  });
  // The counts of the groups to come under Units and Standards (mitcad#7833).
  connect(m_grid, &PartGrid::choiceChanged, this, &LibraryBrowser::followChoice);
  connect(m_grid, &PartGrid::choiceChanged, this, &LibraryBrowser::nameByRegion);
  // An option chosen may make other fields (mitcad#810): the tab order again.
  connect(m_size, &SizeChooser::optionsChanged, this, &LibraryBrowser::orderFields);
  // A background fetch at start-up that brought something new while the
  // browser is open (mitcad#576): listed, the selection kept.
  connect(&LibraryAutoUpdate::instance(), &LibraryAutoUpdate::updated, this, [this] {
    qInfo().noquote() << QStringLiteral("Library browser: libraries updated in the background");
    if (!m_fetching) {
      refresh();
    }
  });
  qInfo().noquote() << QStringLiteral("Library browser source: %1").arg(m_source->currentData().toString());
  // Where the browser was left last time: opened there again. The keys of
  // the Installed view (view0) before the views went (mitcad#4070); the
  // other views' are left unread.
  {
    const QSettings settings;
    const QString base = placeKey();
    m_restoreGroup = settings.value(base + QStringLiteral("group")).toString();
    m_restoreKey = settings.value(base + QStringLiteral("component")).toString();
    m_restorePending = !m_restoreGroup.isEmpty() || !m_restoreKey.isEmpty();
  }
  if (linked != nullptr && withCloud) {
    openLinked(*linked);
  }
  search();
  if (withCloud) {
    // Whether the Pro and Enterprise libraries are shown, asked beside the
    // catalogue; the last answer stands until this one comes.
    qInfo().noquote() << QStringLiteral("Library browser: Pro and Enterprise libraries %1")
                             .arg(m_subscribersShown ? QStringLiteral("shown") : QStringLiteral("hidden"));
    connect(cloud, &CloudCommunity::subscriberLibrariesAnswered, this, &LibraryBrowser::followSubscriberLibraries);
    cloud->askSubscriberLibraries();
  }
  qInfo().noquote() << QStringLiteral("Part picker opened: %1 parts for %2").arg(m_items.size()).arg(windowTitle());
  m_search->setFocus();
}

QJsonObject LibraryBrowser::itemToDownload() const {
  const int row = currentIndex();
  if (row < 0 || row >= m_items.size()) {
    return {};
  }
  const QJsonObject item = m_items[row].toObject();
  if (str(item, "item") == QLatin1String("cloudcomponent")) {
    return item;
  }
  // A version of a Community library got once that is not downloaded
  // (mitcad#4192).
  const QString notDownloaded = m_version->currentData(kVersionRole).toString();
  return m_version->currentData().toString().isEmpty() && !notDownloaded.isEmpty() ? cloudItemOf(item, notDownloaded)
                                                                                   : QJsonObject();
}

void LibraryBrowser::setPrimary(bool enabled) {
  m_primaryCan = enabled;
  // For a newer MitCad (mitcad#7272): off, with that as the reason.
  const QString needs = neededMitcad();
  const bool on = enabled && needs.isEmpty() && !busy();
  const QJsonObject wanted = itemToDownload();
  if (wanted.isEmpty()) {
    m_primary->setText(tr("&Insert"));
    m_primary->setToolTip(m_onCard ? tr("Open Place Component to choose its size and options and place it")
                                   : tr("Place the component in the design"));
  } else {
    // What a press downloads (mitcad#6917), its size once it is known.
    const QString library = str(wanted, "library");
    const QString name = str(wanted, "library_name").isEmpty() ? library : str(wanted, "library_name");
    const QString version = chosenCloudVersion(wanted);
    const qint64 size = cloudlibrary::versionNamed(cloudVersions(library), version).sizeBytes;
    m_primary->setText(tr("&Download"));
    m_primary->setToolTip(size > 0 ? tr("Download the library %1 %2 (%3) from MitCad Cloud")
                                         .arg(name, version, cloudlibrary::sizeText(size))
                                   : tr("Download the library %1 %2 from MitCad Cloud").arg(name, version));
  }
  if (!needs.isEmpty()) {
    m_primary->setToolTip(needs);
  }
  m_primary->setEnabled(on);
  QString state = (wanted.isEmpty() ? QStringLiteral("Insert") : QStringLiteral("Download")) +
                  (on ? QString() : QStringLiteral(" (off)"));
  if (!needs.isEmpty()) {
    state += QStringLiteral(": ") + logname::text(needs);
  }
  if (state != m_primaryLogged) {
    m_primaryLogged = state;
    qInfo().noquote() << QStringLiteral("Library browser button: %1").arg(state);
  }
  if (uiPlacesLogged()) {
    TestSync::singleShot(0, this, [this] { logTilePlace(); });
  }
}

QString LibraryBrowser::neededMitcad() const {
  const QJsonObject wanted = itemToDownload();
  if (!wanted.isEmpty()) {
    const QString library = str(wanted, "library");
    const cloudlibrary::LibraryVersion known =
        cloudlibrary::versionNamed(cloudVersions(library), chosenCloudVersion(wanted));
    return known.needsMitcad.isEmpty() ? QString()
                                       : cloudlibrary::needsMitcadText(libraryNameOf(wanted), known.needsMitcad);
  }
  const QString needs = cloudlibrary::needsMitcadOf(m_shown);
  const QString rev = m_version->currentData().toString();
  if (!needs.isEmpty() || rev.isEmpty()) {
    return needs;
  }
  // A version that this MitCad cannot read as a whole: what the list of the
  // versions says.
  for (const QJsonValue& value : m_kept) {
    if (str(value.toObject(), "rev") == rev) {
      return cloudlibrary::needsMitcadOf(value.toObject());
    }
  }
  return {};
}

QString LibraryBrowser::newerWaits(const QJsonObject& item, const QString& version) const {
  const cloudlibrary::LibraryVersion waiting =
      version.isEmpty() ? cloudlibrary::LibraryVersion()
                        : cloudlibrary::waitingVersion(cloudVersions(cloudLibraryOf(item)), version);
  return waiting.version.isEmpty() ? cloudlibrary::newerNeedsMitcadOf(m_shown)
                                   : cloudlibrary::newerNeedsMitcadText(libraryNameOf(item), waiting.needsMitcad);
}

QString LibraryBrowser::libraryNameOf(const QJsonObject& item) {
  return str(item, "library_name").isEmpty() ? str(item, "library") : str(item, "library_name");
}

void LibraryBrowser::keepPrimaryWidth() {
  const QString shown = m_primary->text();
  int width = 0;
  for (const QString& text : {tr("&Download"), tr("&Insert")}) {
    m_primary->setText(text);
    width = std::max(width, m_primary->sizeHint().width());
  }
  m_primary->setText(shown);
  m_primary->setMinimumWidth(width);
}

void LibraryBrowser::busyBegins() {
  QWidget* focused = focusWidget();
  // Also from the details, whose Version row and votes are hidden meanwhile:
  // Qt would put the keyboard on whatever comes next.
  const bool parks = focused == m_primary || focused == m_update ||
                     (focused != nullptr && m_detailsArea->widget()->isAncestorOf(focused));
  m_pressed = parks ? focused : nullptr;
  if (parks) {
    m_grid->view()->setFocus();
  }
  m_update->setEnabled(false);
  setPrimary(m_primaryCan);
}

void LibraryBrowser::busyEnds() {
  m_update->setEnabled(true);
  setPrimary(m_primaryCan);
  const QPointer<QWidget> pressed = m_pressed;
  m_pressed.clear();
  if (pressed != nullptr && pressed->isEnabled() && pressed->isVisibleTo(this) && focusWidget() == m_grid->view()) {
    pressed->setFocus();
  }
}

void LibraryBrowser::logTilePlace() {
  const QListView* tiles = m_grid->view();
  const QRect tile = tiles->visualRect(tiles->currentIndex());
  if (parentWidget() == nullptr || !tiles->isVisible() || !tiles->viewport()->rect().contains(tile.center())) {
    return;
  }
  const QPoint at = parentWidget()->window()->mapFromGlobal(tiles->viewport()->mapToGlobal(tile.center()));
  const QString line = QStringLiteral("Library browser tile %1 at %2,%3").arg(shownPart(m_grid)).arg(at.x()).arg(at.y());
  if (line != m_loggedTile) {
    m_loggedTile = line;
    qDebug().noquote() << line;
  }
}

void LibraryBrowser::primary() {
  // A search that waits for the typing's pause first: the button acts on
  // the tile of the text typed (mitcad#3997).
  m_grid->flushSearch();
  insertSelected();
}

void LibraryBrowser::insertSelected() {
  if (m_searchReader->waiting() && currentIndex() < 0) {
    // The part number typed is still looked for: what it finds.
    m_searchReader->whenShown([this] { insertSelected(); });
    return;
  }
  if (m_primary->isEnabled()) {
    insert();
    return;
  }
  // Its details are still being read (mitcad#7269): as they come, unless
  // another component is selected first.
  if (m_reader->waiting() && !busy()) {
    qInfo().noquote() << QStringLiteral("Library browser: %1 is inserted as its details come").arg(shownPart(m_grid));
    m_reader->whenShown([this] {
      if (m_primary->isEnabled()) {
        insert();
      }
    });
  }
}

void LibraryBrowser::keyPressEvent(QKeyEvent* event) {
  // Enter presses the main button also while it waits for the details.
  const bool enter = event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter;
  if (enter && !(event->modifiers() & ~Qt::KeypadModifier) && m_primary->isDefault() && !m_primary->isEnabled() &&
      (m_reader->waiting() || m_searchReader->waiting())) {
    insertSelected();
    event->accept();
    return;
  }
  QDialog::keyPressEvent(event);
}

void LibraryBrowser::setUsedParts(const QList<UsedPart>& used) { m_grid->setUsedParts(used); }

int LibraryBrowser::currentIndex() const {
  const QString key = m_grid->currentKey();
  return key.isEmpty() ? -1 : static_cast<int>(m_keys.indexOf(key));
}

void LibraryBrowser::readSearch() {
  const QString text = m_search->text().trimmed();
  // Of every license: the License filter is this window's (mitcad#7929).
  QJsonObject query = searchQuestion("library_search", text);
  query.insert(QStringLiteral("unlicensed"), true);
  query.insert(QStringLiteral("correct"), false);
  // The enabled sources (mitcad#949).
  const QStringList sources = LibrarySettings::load().enabledUrls();
  query.insert(QStringLiteral("sources"), QJsonArray::fromStringList(sources));
  // No design is read here (mitcad#7269). What needs them (the user's own
  // part numbers, an article's number) is searched for once more outside
  // this thread while a library without an index has some not read before.
  query.insert(QStringLiteral("read_designs"), false);
  m_searchReader->select();
  m_searchReader->forget();
  const auto unread = [](const QJsonObject& answer) {
    return answer.value(QStringLiteral("designs_unread")).toBool();
  };
  m_searchAnswer = libraryCommand(query);
  m_searchedText = text;
  m_typedCloud = text.isEmpty() ? CloudSearches{} : cloudSearches(m_searchAnswer);
  setCorrection({}, {});
  const bool none = !text.isEmpty() && noneListed(m_searchAnswer);
  bool byItsNumber = false;
  if (none && mayBeNumber(text)) {
    // Words that no component has: an article's or a part number of one
    // (mitcad#6923), whose size the card then starts on.
    QJsonObject number = query;
    number.remove(QStringLiteral("text"));
    number.insert(QStringLiteral("part_number"), text);
    const QJsonObject byNumber = libraryCommand(number);
    byItsNumber = takeByNumber(text, byNumber);
    if (unread(byNumber)) {
      number.remove(QStringLiteral("read_designs"));
      m_searchReader->ask(number, [this, text, found = byItsNumber](const QJsonObject& answer) {
        if (found) {
          takeWhole(answer);
        } else if (takeByNumber(text, answer)) {
          showFound();
        } else if (currentIndex() < 0) {
          select(); // nothing found, said now
        }
      });
    }
  } else if (unread(m_searchAnswer)) {
    QJsonObject whole = query;
    whole.remove(QStringLiteral("read_designs"));
    m_searchReader->ask(whole, [this](const QJsonObject& answer) { takeWhole(answer); });
  }
  // A word that no component has: the nearest known one in its place, until
  // MitCad Cloud finds something by the word typed (askCommunity).
  if (none && !byItsNumber) {
    query.insert(QStringLiteral("correct"), true);
    const QJsonObject answer = libraryCommand(query);
    const QJsonObject corrected = answer.value(QStringLiteral("corrected")).toObject();
    if (!corrected.isEmpty() && !noneListed(answer)) {
      m_typedAnswer = m_searchAnswer;
      m_searchAnswer = answer;
      setCorrection(str(corrected, "text"), cloudSearches(answer));
    }
  }
  // Which clones it read: one per repository, removed sources' left out
  // (mitcad#1436).
  logLibraryClones(m_searchAnswer);
}

void LibraryBrowser::setCorrection(const QString& text, const CloudSearches& cloud) {
  m_correctedText = text;
  m_correctedCloud = cloud;
  m_cloudCorrected = false;
  m_grid->setCorrected(text);
}

const CloudSearches& LibraryBrowser::cloud() const { return m_cloudCorrected ? m_correctedCloud : m_typedCloud; }

bool LibraryBrowser::noneListed(const QJsonObject& answer) {
  const QJsonArray found = answer.value(QStringLiteral("components")).toArray();
  QHash<QString, QString> toGet;
  return std::none_of(found.cbegin(), found.cend(), [this, &toGet](const QJsonValue& value) {
    return subscribers().listsInstalled(accessToInsert(installedItem(value.toObject()), toGet));
  });
}

bool LibraryBrowser::takeByNumber(const QString& text, const QJsonObject& answer) {
  const auto found = answer.value(QStringLiteral("components")).toArray().size();
  if (found == 0) {
    return false;
  }
  if (noneListed(answer)) {
    return false;
  }
  setCorrection({}, {});
  m_searchAnswer = answer;
  qInfo().noquote() << QStringLiteral("Library search '%1' as a part number: %2 components").arg(text).arg(found);
  return true;
}

void LibraryBrowser::takeWhole(const QJsonObject& answer) {
  const QString components = QStringLiteral("components");
  if (!answer.contains(components) || answer.value(components) == m_searchAnswer.value(components) ||
      (!m_correctedText.isEmpty() && noneListed(answer))) {
    return;
  }
  setCorrection({}, {});
  m_searchAnswer = answer;
  listAgain();
}

void LibraryBrowser::search() {
  readSearch();
  showFound();
}

void LibraryBrowser::showFound() {
  listItems();
  listTiles();
  qInfo().noquote() << QStringLiteral("Library search '%1': %2 components, %3 hidden by the licence")
                           .arg(m_search->text())
                           .arg(m_searchAnswer.value(QStringLiteral("components")).toArray().size() - m_byLicense)
                           .arg(m_byLicense);
  if (m_linkedPending) {
    selectLinked();
  } else if (m_restorePending && m_search->text().trimmed().isEmpty()) {
    restorePlace();
  } else {
    m_grid->selectFirst(false);
  }
  // Before the details, which say of an empty group that its components are
  // being read.
  askCommunity();
  select();
  askPreviews();
  askNewerPictures();
}

QJsonObject LibraryBrowser::installedItem(const QJsonObject& found) const {
  QJsonObject item = found;
  item.insert(QStringLiteral("item"), QStringLiteral("component"));
  // A Community library got once (mitcad#4192): its id in MitCad Cloud,
  // whose newer versions its Version row offers.
  if (communityOn()) {
    const QString cloudLibrary = cloudlibrary::libraryOfAddress(m_cloud->service(), str(item, "url"));
    if (!cloudLibrary.isEmpty()) {
      item.insert(QStringLiteral("cloud_library"), cloudLibrary);
    }
  }
  return item;
}

void LibraryBrowser::listItems() {
  QSet<QString> before;
  for (const QJsonValue& value : std::as_const(m_items)) {
    before.insert(itemKey(value.toObject()));
  }
  m_items = {};
  m_hiddenItems = {};
  m_leftOut = {};
  m_byLicense = 0;
  QStringList licenses;
  const QJsonArray components = m_searchAnswer.value(QStringLiteral("components")).toArray();
  // The Source filter (mitcad#2776): the installed libraries, the user's
  // own, the Community library of MitCad Cloud, or all of them.
  const QString source = m_source->currentData().toString();
  {
    const QStringList own = source == QLatin1String("own") ? ownLibraryIds() : QStringList();
    // Community: the Community libraries got already too (their address in
    // MitCad Cloud, mitcad#4070), so that one got stays listed.
    const QString cloudLibraries =
        communityOn() ? repositoryKey(QStringLiteral("%1/libraries").arg(m_cloud->service())) + QLatin1Char('/')
                      : QString();
    const cloudlibrary::SubscriberLibraries closed = subscribers();
    const bool searched = !m_search->text().trimmed().isEmpty();
    QHash<QString, QString> toGet;
    for (const QJsonValue& value : components) {
      QJsonObject item = installedItem(value.toObject());
      if (closed.shown) {
        const QString access = accessToInsert(item, toGet);
        item.insert(QStringLiteral("level"), access);
        // The Pro and Enterprise check box (mitcad#7159). A web page's link
        // shows its component whatever the box says, as addLinkedItem does.
        if (!closed.listsInstalled(access) && (searched || !isLinked(item))) {
          m_hiddenItems.append(item);
          m_leaveEmptyGroup = m_leaveEmptyGroup || before.contains(itemKey(item));
          continue;
        }
      }
      licenses << str(item, "license").trimmed();
      // What this window's filters leave out, for the grid to count.
      // A link's component is there whatever they say.
      const bool linked = !searched && isLinked(item);
      const bool otherLicense = !linked && !licenseListed(item);
      m_byLicense += otherLicense ? 1 : 0;
      const bool elsewhere =
          (source == QLatin1String("own") && !own.contains(str(item, "library"))) ||
          (source == QLatin1String(kSourceCommunity) &&
           (cloudLibraries.isEmpty() || !repositoryKey(str(item, "url")).startsWith(cloudLibraries)));
      const bool shown = linked || (!otherLicense && !elsewhere && (!onlyPipes() || goesOnPipes(item)));
      (shown ? m_items : m_leftOut).append(item);
    }
  }
  // The Community library's components in the same tree, those of a
  // library installed already (by its id or its address in MitCad Cloud)
  // left to their installed tiles.
  if (communityListed()) {
    QSet<QString> installed;
    QSet<QString> installedUrls;
    for (const QJsonValue& value : components) {
      installed.insert(str(value.toObject(), "library"));
      installedUrls.insert(repositoryKey(str(value.toObject(), "url")));
    }
    const QString service = m_cloud->service();
    const QList<cloudlibrary::Component> listed = m_catalogue.listed(subscriberListed());
    QList<QJsonObject> community;
    for (const cloudlibrary::Component& component : listed) {
      if (installed.contains(component.library) ||
          installedUrls.contains(repositoryKey(QStringLiteral("%1/libraries/%2").arg(service, component.library)))) {
        continue;
      }
      community << cloudlibrary::componentItem(component);
    }
    for (const QJsonObject& item : matched(community)) {
      licenses << str(item, "license").trimmed();
      const bool linked = m_searchedText.isEmpty() && isLinked(item);
      const bool kept = linked || (licenseListed(item) && (!onlyPipes() || goesOnPipes(item)));
      (kept ? m_items : m_leftOut).append(item);
    }
    addLinkedItem();
  }
  licenses.removeDuplicates();
  fillLicenses(licenses);
}

QList<QJsonObject> LibraryBrowser::matched(const QList<QJsonObject>& community) const {
  if (m_searchedText.isEmpty() || community.isEmpty()) {
    return community;
  }
  // MitCad Cloud found them by their sizes and descriptions too, which are
  // not known here: they stay, in the order of what is known. Those of the
  // search before, until it answers, only when they match this one.
  const bool found = m_catalogue.text() == cloud().text;
  QJsonArray items;
  for (const QJsonObject& item : community) {
    QStringList groups{str(item, "group")};
    groups << texts(item.value(QStringLiteral("other_groups")));
    items.append(QJsonObject{{QStringLiteral("name"), str(item, "name")},
                             {QStringLiteral("id"), str(item, "id")},
                             {QStringLiteral("standard"), str(item, "standard")},
                             {QStringLiteral("keywords"), item.value(QStringLiteral("tags"))},
                             {QStringLiteral("groups"), QJsonArray::fromStringList(groups)},
                             {QStringLiteral("library"), str(item, "library")},
                             {QStringLiteral("library_name"), str(item, "library_name")},
                             {QStringLiteral("found"), found}});
  }
  QJsonObject question = searchQuestion("library_match", m_correctedText.isEmpty() ? m_searchedText : m_correctedText);
  question.insert(QStringLiteral("correct"), false);
  question.insert(QStringLiteral("items"), items);
  const QJsonObject answer = libraryCommand(question);
  QList<QJsonObject> out;
  for (const QJsonValue& value : answer.value(QStringLiteral("found")).toArray()) {
    const qsizetype at = value.toObject().value(QStringLiteral("at")).toInt(-1);
    if (at >= 0 && at < community.size()) {
      QJsonObject item = community.at(at);
      item.insert(QStringLiteral("match"), value.toObject().value(QStringLiteral("match")));
      out << item;
    }
  }
  return out;
}

bool LibraryBrowser::licenseListed(const QJsonObject& item) const {
  const QString wanted = m_license->currentData().toString();
  // One in the catalogue without a license of its own has its library's.
  if (wanted == noLicense() && str(item, "item") == QLatin1String("cloudcomponent")) {
    return false;
  }
  return licenseShows(wanted, str(item, "license").trimmed());
}

void LibraryBrowser::fillLicenses(const QStringList& found) {
  const QString chosen = m_license->currentData().toString();
  const QStringList ids = licenseChoices(offeredLicenses(), found, chosen);
  QStringList listed;
  for (int i = 0; i < m_license->count(); ++i) {
    listed << m_license->itemData(i).toString();
  }
  // Left alone when they are the same: the list may be open.
  if (listed == ids) {
    return;
  }
  {
    const QSignalBlocker quiet(m_license);
    m_license->clear();
    for (const QString& id : ids) {
      m_license->addItem(id.isEmpty()        ? tr("All")
                         : id == noLicense() ? tr("No license")
                                             : licenseName(id),
                         id);
    }
    m_license->setCurrentIndex(std::max(0, m_license->findData(chosen)));
  }
  m_grid->filters()->follow();
}

void LibraryBrowser::listTiles() {
  const QList<PickerPart> parts = tileParts();
  const QList<PartGroupMore> more = communityToCome(parts);
  logBadges(parts);
  followMovedGroups(parts, more);
  m_grid->setMoreInGroups(more);
  QList<PickerPart> all = parts;
  QHash<QString, QString> toGet;
  for (const QJsonValue& value : std::as_const(m_leftOut)) {
    PickerPart part = tilePart(value.toObject(), toGet);
    part.leftOut = true;
    all.append(part);
  }
  if (std::exchange(m_leaveEmptyGroup, false)) {
    m_grid->setOtherParts(all);
  } else {
    m_grid->setParts(all);
  }
  followChoice();
}

void LibraryBrowser::followChoice() {
  const UnitsShown units = m_grid->unitsShown();
  const StandardsShown standards = m_grid->standardsShown();
  const QString choice = QStringLiteral("%1 %2").arg(unitsName(units), standardsName(standards));
  if (!communityListed() || choice == m_countsOf) {
    return;
  }
  m_countsOf = choice;
  m_shownCounts.clear();
  // The numbers of the choice before are not this one's.
  QList<PartGroupMore> more = m_grid->moreInGroups();
  for (PartGroupMore& one : more) {
    one.shown = -1;
  }
  m_grid->setMoreInGroups(more);
  if (!m_choiceCounted || (units == UnitsShown::Both && standards == StandardsShown::All)) {
    return;
  }
  const QPointer<LibraryBrowser> self = this;
  m_cloud->command(cloudlibrary::groupCountsCommand(
                       m_cloud->service(), units == UnitsShown::Both ? QString() : unitsName(units),
                       standards == StandardsShown::All ? QString() : standardsName(standards)),
                   [self, choice](const QJsonObject& answer) {
                     if (self == nullptr || self->m_countsOf != choice ||
                         answer.contains(QStringLiteral("error"))) {
                       return;
                     }
                     for (const cloudlibrary::Group& group : cloudlibrary::readGroups(answer)) {
                       if (group.shown >= 0) {
                         self->m_shownCounts.insert(group.path, group.shown);
                       }
                     }
                     self->m_choiceCounted = !self->m_shownCounts.isEmpty();
                     if (self->m_choiceCounted && !self->m_fetching) {
                       self->followCounts();
                     }
                   });
}

void LibraryBrowser::followCounts() {
  if (communityToCome(tileParts()) == m_grid->moreInGroups() && movesToFollow().isEmpty()) {
    return;
  }
  // Scrolled as they were, but for the first page (joinCommunity).
  const int scrolled = m_grid->scrolled();
  listTiles();
  if (m_communityListed) {
    m_grid->scrollBack(scrolled);
  }
}

void LibraryBrowser::logBadges(const QList<PickerPart>& parts) const {
  constexpr qsizetype kLogged = 24; // as many as the grid logs tiles
  QStringList badges;
  for (qsizetype i = 0; i < parts.size() && i < m_items.size() && badges.size() < kLogged; ++i) {
    if (str(m_items[i].toObject(), "item") == QLatin1String("cloudcomponent")) {
      const PickerPart& part = parts.at(i);
      badges << QStringLiteral("%1/%2 \"%3\"").arg(part.library, part.component, part.sizes);
    }
  }
  if (!badges.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Library browser tile badges: %1").arg(badges.join(QStringLiteral(", ")));
  }
}

QList<PartGroupMore> LibraryBrowser::communityToCome(const QList<PickerPart>& parts) const {
  // (The service's counts are of all components, not of those for pipes or
  // of one license.)
  if (!communityListed() || onlyPipes() || !m_license->currentData().toString().isEmpty() ||
      (m_subscribersShown && !m_subscriber->isChecked())) {
    return {};
  }
  // The components of the Community libraries on this computer have their
  // tiles, and the service counts them too.
  QList<cloudlibrary::Component> installed;
  for (qsizetype i = 0; i < parts.size() && i < m_items.size(); ++i) {
    const QJsonObject item = m_items[i].toObject();
    if (str(item, "item") == QLatin1String("component") && !cloudLibraryOf(item).isEmpty()) {
      cloudlibrary::Component component;
      component.library = cloudLibraryOf(item);
      component.key = str(item, "id");
      component.access = str(item, "access");
      component.unitSystem = parts.at(i).unitSystem;
      component.standardsRegions = parts.at(i).standardsRegions;
      const QList<PartGroupPath>& groups = parts.at(i).groups;
      component.groupPath = groups.isEmpty() ? QString() : groups.first().names.join(QLatin1Char('/'));
      for (qsizetype at = 1; at < groups.size(); ++at) {
        component.otherGroupPaths << groups.at(at).names.join(QLatin1Char('/'));
      }
      installed << component;
    }
  }
  QList<cloudlibrary::Group> tree = m_cloud->communityGroups();
  for (cloudlibrary::Group& group : tree) {
    group.shown = m_shownCounts.value(group.path, -1);
  }
  return m_catalogue.toCome(tree, cloud().text, subscriberListed(), installed, m_grid->unitsShown(),
                            m_grid->standardsShown());
}

QHash<QString, QString> LibraryBrowser::movesToFollow() {
  QHash<QString, QString> follow;
  if (!communityOn()) {
    return follow;
  }
  const QHash<QString, QString> moved = cloudlibrary::movedGroups(m_cloud->communityGroups());
  if (moved.isEmpty()) {
    return follow;
  }
  QStringList kept = PartFavourites::instance().starredGroups();
  kept << m_grid->groupShown();
  if (m_restorePending) {
    kept << m_restoreGroup;
  }
  for (const QString& group : std::as_const(kept)) {
    if (moved.contains(group)) {
      follow.insert(group, moved.value(group));
    }
  }
  if (follow.isEmpty()) {
    return follow;
  }
  // A library on this computer may have a group at that place still: one of
  // the user's own, or a Community library whose placement is not read yet.
  if (!m_groupsHere) {
    QList<QList<PartGroupPath>> grouped;
    const QJsonObject answer = command("library_search", {{QStringLiteral("unlicensed"), true}});
    for (const QJsonValue& value : answer.value(QStringLiteral("components")).toArray()) {
      grouped << pickerPart(value.toObject()).groups;
    }
    const QStringList here = groupCounts(grouped).keys();
    m_groupsHere = QSet<QString>(here.cbegin(), here.cend());
  }
  for (const QString& group : std::as_const(*m_groupsHere)) {
    follow.remove(group);
  }
  return follow;
}

void LibraryBrowser::followMovedGroups(const QList<PickerPart>& parts, const QList<PartGroupMore>& more) {
  const auto listed = [&parts](const QString& group) {
    return std::any_of(parts.cbegin(), parts.cend(),
                       [&group](const PickerPart& part) { return inGroup(part.groups, group); });
  };
  const auto toCome = [&more](const QString& group) {
    return std::any_of(more.cbegin(), more.cend(), [&group](const PartGroupMore& one) {
      return inGroup(QList<PartGroupPath>{one.group}, group);
    });
  };
  const QHash<QString, QString> moved = movesToFollow();
  for (auto it = moved.cbegin(); it != moved.cend(); ++it) {
    qInfo().noquote() << QStringLiteral("Library browser group %1 moved to %2").arg(it.key(), it.value());
  }
  if (!moved.isEmpty()) {
    PartFavourites::instance().moveGroups(moved);
    if (m_restorePending) {
      m_restoreGroup = moved.value(m_restoreGroup, m_restoreGroup);
    }
  }
  const QString shown = m_grid->groupShown();
  if (const QString now = moved.value(shown); !now.isEmpty() && (listed(now) || toCome(now))) {
    m_grid->setGroupShown(now);
    return;
  }
  // A placement changed and nothing says (yet) where the group went, or it
  // was the library's own: with the component selected. The service's counts
  // may still be those from before the move.
  if (!m_followTile || shown.startsWith(QLatin1Char(':')) || listed(shown)) {
    return;
  }
  const QString tile = m_grid->currentKey();
  const auto selected =
      std::find_if(parts.cbegin(), parts.cend(), [&tile](const PickerPart& part) { return part.key == tile; });
  if (selected != parts.cend() && !selected->groups.isEmpty()) {
    m_grid->setGroupShown(groupKey(selected->groups.first().names));
  }
}

void LibraryBrowser::askPlacements(const QStringList& libraries) {
  if (!communityOn()) {
    return;
  }
  QStringList asked;
  for (const QString& library : libraries) {
    if (!library.isEmpty() && !m_placementsAsked.contains(library)) {
      m_placementsAsked.insert(library);
      asked << library;
    }
  }
  m_placementsPending += static_cast<int>(asked.size());
  const QPointer<LibraryBrowser> self = this;
  for (const QString& library : std::as_const(asked)) {
    m_cloud->command(cloudlibrary::placementCommand(m_cloud->service(), library, librariesDirectory()),
                     [self, library](const QJsonObject& answer) {
                       if (self == nullptr) {
                         return;
                       }
                       const QString error = cloudlibrary::errorText(answer);
                       if (!error.isEmpty()) {
                         qInfo().noquote()
                             << QStringLiteral("Library browser: groups of %1 not read: %2")
                                    .arg(library, logname::text(error));
                       } else if (answer.value(QStringLiteral("changed")).toBool()) {
                         qInfo().noquote() << QStringLiteral("Library browser: the groups of %1 changed").arg(library);
                         self->m_placementsChanged = true;
                       }
                       // The tiles anew once, for all that were asked.
                       if (--self->m_placementsPending == 0 && std::exchange(self->m_placementsChanged, false)) {
                         self->showPlacements();
                       }
                     });
  }
}

void LibraryBrowser::showPlacements() {
  m_groupsHere.reset();
  if (m_fetching) {
    m_subscriberStale = true; // listed anew with the library's answer
    return;
  }
  readSearch();
  listAgain();
}

void LibraryBrowser::listAgain() {
  if (m_fetching) {
    m_subscriberStale = true; // listed anew with the library's answer
    return;
  }
  relist(true);
}

void LibraryBrowser::relist(bool followTile) {
  const QString tile = m_grid->currentKey();
  const int scrolled = m_grid->scrolled();
  listItems();
  m_followTile = followTile;
  listTiles();
  m_followTile = false;
  if (!tile.isEmpty() && m_grid->currentKey() == tile) {
    m_grid->scrollBack(scrolled);
    return;
  }
  if (m_grid->currentKey().isEmpty()) {
    m_grid->selectFirst(false);
  }
  select();
}

QList<PickerPart> LibraryBrowser::tileParts() {
  // The grid's tiles: the components with their pictures (read as they come
  // into sight); a Community component's picture once it is kept here.
  QList<PickerPart> parts;
  QHash<QString, QString> toGet;
  m_keys.clear();
  for (const QJsonValue& value : std::as_const(m_items)) {
    const PickerPart part = tilePart(value.toObject(), toGet);
    m_keys << part.key;
    parts.append(part);
  }
  return parts;
}

PickerPart LibraryBrowser::tilePart(const QJsonObject& item, QHash<QString, QString>& toGet) {
  PickerPart part;
  if (str(item, "item") == QLatin1String("cloudcomponent")) {
    // A Community component (mitcad#2776): in its curated group of the
    // one tree, its badges under its name.
    part.library = str(item, "library");
    part.libraryName = str(item, "library_name");
    part.component = str(item, "id");
    part.name = str(item, "name");
    part.standard = str(item, "standard");
    part.license = str(item, "license");
    part.keywords = texts(item.value(QStringLiteral("tags")));
    part.unitSystem = str(item, "unit_system");
    part.standardsRegions = standardsRegionsOf(item.value(QStringLiteral("standards_regions")));
    const PartGroupPath group = cloudlibrary::groupPathOf(str(item, "group"));
    if (!group.names.isEmpty()) {
      part.groups.append(group);
      part.category = group.category;
      part.categories = {part.category};
    }
    for (const QString& other : texts(item.value(QStringLiteral("other_groups")))) {
      const QString path = cloudlibrary::pathOfKey(m_cloud->communityGroups(), other);
      if (!path.isEmpty()) {
        part.groups.append(cloudlibrary::groupPathOf(path));
      }
    }
    part.sizes = cloudlibrary::badgesText(item);
    part.previewFile = pictureOf(item);
    part.previewGeneration = m_previewGenerations.value(part.previewFile);
    part.preview = !part.previewFile.isEmpty();
  } else {
    part = pickerPart(item);
    // The version Version chooses by itself, not downloaded (mitcad#6793):
    // its catalogue picture once it is kept here, until then the picture
    // of the version on this computer.
    if (const QString version = versionToGet(item, toGet); !version.isEmpty()) {
      const QString file = m_previewFiles.value(pictureKey(cloudLibraryOf(item), str(item, "id"), version));
      if (!file.isEmpty()) {
        part.previewFile = file;
        part.previewGeneration = m_previewGenerations.value(file);
        part.preview = true;
      }
    }
  }
  part.level = levelOf(listedAccess(item));
  part.match = item.value(QStringLiteral("match")).toInt();
  part.key = itemKey(item);
  return part;
}

void LibraryBrowser::askPreviews(bool again) {
  if (m_previews == nullptr || !communityOn()) {
    return;
  }
  int asked = 0;
  for (const QJsonValue& value : std::as_const(m_items)) {
    const QJsonObject item = value.toObject();
    if (str(item, "item") == QLatin1String("cloudcomponent")) {
      askPreview(item, again);
      ++asked;
    }
  }
  if (again) {
    qInfo().noquote() << QStringLiteral("Library browser update: %1 Community picture(s) asked again").arg(asked);
  }
}

void LibraryBrowser::askPreview(const QJsonObject& item, bool again) {
  if (m_previews == nullptr || !communityOn()) {
    return;
  }
  const QString service = m_cloud->service();
  // The catalogue's picture is of the catalogue's version, also while an
  // older one is chosen: kept as that version's (mitcad#6793).
  const QString version = pictureVersion(item);
  const QString key = pictureKey(str(item, "library"), str(item, "id"), version);
  const QString component = itemKey(item);
  const QString address = cloudlibrary::previewAddress(service, str(item, "preview_url"));
  if (address.isEmpty() || (!again && m_previewFiles.contains(key))) {
    return;
  }
  const QPointer<LibraryBrowser> self = this;
  const QString path = cloudlibrary::previewPath(LibraryPreviews::folder(), service, str(item, "library"),
                                                 version, str(item, "id"));
  m_askedPictures.insert(componentKey(str(item, "library"), str(item, "id")), path);
  m_previews->fetch(address, path, QStringLiteral("%1/%2").arg(str(item, "library"), str(item, "id")), again,
                    [self, key, component](const QString& kept, bool written) {
                      if (self == nullptr || kept.isEmpty()) {
                        return;
                      }
                      // A picture written anew (mitcad#4684): its tile and
                      // the details read it again, not the old one.
                      if (written) {
                        ++self->m_previewGenerations[kept];
                        self->m_previewsWritten = true;
                      } else if (self->m_previewFiles.value(key) == kept) {
                        return;
                      }
                      self->m_previewFiles.insert(key, kept);
                      self->m_lastPictures.insert(component, kept);
                      // The tiles' pictures changed once, for those that
                      // came meanwhile. Watched: a UI test's sync waits for
                      // the tiles to have them (mitcad#7667).
                      if (!self->m_previewsPending) {
                        self->m_previewsPending = true;
                        LibraryBrowser* const browser = self.data();
                        TestSync::singleShot(150, browser, [browser] { browser->showPreviews(); });
                      }
                    });
}

QSet<QString> LibraryBrowser::picturesInSight() const {
  QStringList keys = m_grid->keysInSight();
  // The selected one's is in the details.
  keys << m_grid->currentKey();
  QSet<QString> files;
  for (const QJsonValue& value : m_items) {
    const QJsonObject item = value.toObject();
    if (keys.contains(itemKey(item))) {
      files << m_askedPictures.value(componentKey(cloudLibraryOf(item), str(item, "id")));
    }
  }
  files.remove(QString());
  return files;
}

QString LibraryBrowser::componentKey(const QString& library, const QString& component) {
  return library + QLatin1Char('\n') + component;
}

void LibraryBrowser::showPreviews() {
  m_previewsPending = false;
  // A picture file written anew (mitcad#4684): the details' document made
  // anew, as it keeps the pictures it read by their files (a rich-text
  // label keeps its document through setText; clear() ends it).
  if (m_previewsWritten) {
    m_previewsWritten = false;
    const QString text = m_details->text();
    m_details->clear();
    m_details->setText(QString());
    m_details->setText(text);
  }
  // The same tiles, group, filters, selection and scroll position: only the
  // pictures new.
  if (const int changed = m_grid->setPictures(tileParts()); changed > 0) {
    qInfo().noquote() << QStringLiteral("Library browser pictures changed: %1 tile(s); current %2, group %3, scrolled %4")
                             .arg(changed)
                             .arg(shownPart(m_grid), m_grid->groupShown())
                             .arg(m_grid->scrolled());
  }
  const int row = currentIndex();
  if (row >= 0 && row < m_items.size() && !m_fetching) {
    const QJsonObject item = m_items[row].toObject();
    if (str(item, "item") == QLatin1String("cloudcomponent")) {
      showCloudDetails(item);
    } else if (m_version->count() > 0 && m_version->currentData().toString().isEmpty() &&
               !m_version->currentData(kVersionRole).toString().isEmpty()) {
      // An installed library's version not downloaded (mitcad#4192): its
      // catalogue picture came.
      showCloudDetails(cloudItemOf(item, m_version->currentData(kVersionRole).toString()));
    }
  }
}

QString LibraryBrowser::pictureKey(const QString& library, const QString& component, const QString& version) {
  return QStringList{library, component, version}.join(QLatin1Char('\n'));
}

QString LibraryBrowser::pictureVersion(const QJsonObject& cloudItem) {
  const QString version = str(cloudItem, "picture_version");
  return version.isEmpty() ? str(cloudItem, "version") : version;
}

QString LibraryBrowser::pictureOf(const QJsonObject& cloudItem) const {
  const QString file = m_previewFiles.value(
      pictureKey(str(cloudItem, "library"), str(cloudItem, "id"), pictureVersion(cloudItem)));
  // Until a newer version's has come, the one that came last.
  return file.isEmpty() ? m_lastPictures.value(itemKey(cloudItem)) : file;
}

void LibraryBrowser::learnVersions(const QString& library, const QJsonObject& answer) {
  const QList<cloudlibrary::LibraryVersion> versions = cloudlibrary::readVersions(answer);
  logLibraryNotes(answer);
  m_cloudVersions.insert(library, versions);
  m_versionsRead.insert(library, versions);
  if (cloudlibrary::readOfficial(answer)) {
    m_official.insert(library);
  } else {
    m_official.remove(library);
  }
}

QString LibraryBrowser::versionToGet(const QJsonObject& item, QHash<QString, QString>& known) {
  const QString library = cloudLibraryOf(item);
  if (library.isEmpty() || !communityOn() || !m_versionsRead.contains(library)) {
    return {};
  }
  const QString linked = linkedVersionOf(item);
  if (linked.isEmpty() && known.contains(library)) {
    return known.value(library);
  }
  const QString url = str(item, "url");
  if (!m_keptVersions.contains(url)) {
    // The versions alone: no design is read.
    const QJsonObject shown = libraryCommand(componentQuestion(url, str(item, "library"), {}, {}));
    m_keptVersions.insert(url, shown.value(QStringLiteral("versions")).toArray());
  }
  // As fillVersions chooses it for a new insert.
  const QList<cloudlibrary::LibraryVersion> read =
      cloudlibrary::shownVersions(m_versionsRead.value(library), m_subscribersShown);
  const QString version =
      cloudlibrary::versionToGet(cloudlibrary::offeredVersions(m_keptVersions.value(url), read), linked);
  if (linked.isEmpty()) {
    known.insert(library, version);
  }
  return version;
}

QString LibraryBrowser::accessToInsert(const QJsonObject& item, QHash<QString, QString>& known) {
  const QString version = versionToGet(item, known);
  return cloudlibrary::accessToInsert(str(item, "access"), m_versionsRead.value(cloudLibraryOf(item)), version);
}

QString LibraryBrowser::listedAccess(const QJsonObject& item) {
  return str(item, item.contains(QStringLiteral("level")) ? "level" : "access");
}

void LibraryBrowser::followLevels(const QString& library) {
  if (!m_subscribersShown) {
    return;
  }
  QHash<QString, QString> toGet;
  const auto changed = [this, &library, &toGet](const QJsonValue& value) {
    const QJsonObject item = value.toObject();
    return str(item, "cloud_library") == library && accessToInsert(item, toGet) != listedAccess(item);
  };
  if (std::none_of(m_items.cbegin(), m_items.cend(), changed) &&
      std::none_of(m_hiddenItems.cbegin(), m_hiddenItems.cend(), changed)) {
    return;
  }
  if (m_fetching) {
    m_subscriberStale = true; // listed anew with the library's answer
    return;
  }
  qInfo().noquote() << QStringLiteral("Library browser: the level of %1 changed").arg(library);
  relist(false);
}

bool LibraryBrowser::catalogued(const QString& library, const QString& component, const QString& version) const {
  const auto same = [&](const cloudlibrary::Component& one) {
    return one.library == library && one.key == component && one.version == version;
  };
  const QList<cloudlibrary::Component>& listed = m_catalogue.components();
  return std::any_of(listed.cbegin(), listed.cend(), same) ||
         std::any_of(m_catalogued.cbegin(), m_catalogued.cend(), same);
}

void LibraryBrowser::askNewerPictures() {
  if (m_previews == nullptr || !communityOn()) {
    return;
  }
  QHash<QString, QString> toGet;
  const auto askOnce = [this](const QString& library) {
    if (!library.isEmpty() && !m_cloudVersions.contains(library) && !m_tileVersionsAsked.contains(library)) {
      m_tileVersionsAsked.insert(library);
      askVersionsOf(library);
    }
  };
  // Copies: an answer that comes at once must not change what is read here.
  const QJsonArray items = m_items;
  const QJsonArray hidden = m_hiddenItems;
  for (const QJsonValue& value : hidden) {
    askOnce(str(value.toObject(), "cloud_library"));
  }
  for (const QJsonValue& value : items) {
    const QJsonObject item = value.toObject();
    const QString library = str(item, "cloud_library");
    if (library.isEmpty()) {
      continue;
    }
    askOnce(library);
    const QString version = versionToGet(item, toGet);
    if (version.isEmpty()) {
      continue;
    }
    // The catalogue has the pictures of its own version only.
    const QString component = str(item, "id");
    if (!catalogued(library, component, version)) {
      askCatalogueOf(library);
      continue;
    }
    const QString key = pictureKey(library, component, version);
    if (m_picturesAsked.contains(key)) {
      continue;
    }
    m_picturesAsked.insert(key);
    askPreview(cloudItemOf(item, version), m_picturesAgain);
  }
}

void LibraryBrowser::restorePlace() {
  m_restorePending = false;
  if (!m_restoreGroup.isEmpty()) {
    m_grid->showGroup(m_restoreGroup);
  }
  const bool found = !m_restoreKey.isEmpty() && m_grid->shownKeys().contains(m_restoreKey);
  if (found) {
    m_grid->setCurrent(m_restoreKey, false);
  } else {
    m_grid->selectFirst(false);
  }
  qInfo().noquote() << QStringLiteral("Library browser opened where it was left: group %1, component %2")
                           .arg(m_grid->groupShown(), found ? shownPart(m_grid) : QStringLiteral("none (gone)"));
}

void LibraryBrowser::openLinked(const cloudlibrary::LinkedComponent& linked) {
  m_linked = linked;
  m_linkedPinned = true;
  m_linkedPending = true;
  m_restorePending = false;
  const cloudlibrary::Component& component = linked.component;
  // The library's versions as the link's lookup read them: the Version row
  // has them at once.
  m_cloudVersions.insert(component.library, linked.versions);
  m_versionsRead.insert(component.library, linked.versions);
  (linked.copy ? m_copy : m_link)->setChecked(true);
  qInfo().noquote() << QStringLiteral("Library browser opened from a link: %1/%2 version %3, size %4, %5")
                           .arg(component.library, component.key, component.version,
                                linked.row.isEmpty() ? QStringLiteral("-") : linked.row,
                                linked.copy ? QStringLiteral("copy") : QStringLiteral("linked"));
}

bool LibraryBrowser::isLinked(const QJsonObject& item) const {
  return m_linked && cloudLibraryOf(item) == m_linked->component.library && str(item, "id") == m_linked->component.key;
}

QString LibraryBrowser::linkedVersionOf(const QJsonObject& item) const {
  return m_linkedPinned && isLinked(item) ? m_linked->component.version : QString();
}

QString LibraryBrowser::linkedRowOf(const QJsonObject& item) const {
  return m_linkedPinned && isLinked(item) ? m_linked->row : QString();
}

void LibraryBrowser::addLinkedItem() {
  // Beside what the search field finds, only while it is empty.
  if (!m_linked || !m_search->text().trimmed().isEmpty()) {
    return;
  }
  for (const QJsonValue& value : std::as_const(m_items)) {
    if (isLinked(value.toObject())) {
      return;
    }
  }
  const QJsonObject kept = keptLinkedItem();
  // One for subscribers only while MitCad Cloud shows them (mitcad#6093).
  if (kept.isEmpty() && !m_subscribersShown && !cloudlibrary::accessBadge(m_linked->component.access).isEmpty()) {
    return;
  }
  m_items.append(kept.isEmpty() ? cloudlibrary::componentItem(m_linked->component) : kept);
}

QJsonObject LibraryBrowser::keptLinkedItem() const {
  // The search lists the newest version on this computer: an older one's
  // component that it lacks is read from that version itself.
  const cloudlibrary::Component& component = m_linked->component;
  const QString url = QStringLiteral("%1/libraries/%2").arg(m_cloud->service(), component.library);
  // By its address alone: another source's library of the same id is
  // another library.
  const QJsonObject library = libraryCommand(componentQuestion(url, {}, {}, {}));
  QJsonObject version;
  for (const QJsonValue& value : library.value(QStringLiteral("versions")).toArray()) {
    if (cloudlibrary::versionOfLabel(str(value.toObject(), "label")) ==
        cloudlibrary::versionOfLabel(component.version)) {
      version = value.toObject();
    }
  }
  if (version.isEmpty()) {
    return {};
  }
  // Its tile alone: the design is read with its details, not here.
  QJsonObject question = componentQuestion(url, {}, str(version, "rev"), component.key);
  question.insert(QStringLiteral("read_designs"), false);
  const QJsonObject shown = libraryCommand(question);
  QJsonObject item = shownComponent(shown, component.key);
  if (item.isEmpty()) {
    return {};
  }
  // As library_search gives an installed component.
  const QJsonObject manifest = shown.value(QStringLiteral("manifest")).toObject();
  item.insert(QStringLiteral("item"), QStringLiteral("component"));
  item.insert(QStringLiteral("library"), str(manifest, "id"));
  item.insert(QStringLiteral("library_name"), str(manifest, "name"));
  item.insert(QStringLiteral("cloud_library"), component.library);
  item.insert(QStringLiteral("access"), component.access);
  item.insert(QStringLiteral("url"), str(shown, "url"));
  item.insert(QStringLiteral("rev"), str(version, "rev"));
  item.insert(QStringLiteral("version"), str(version, "text"));
  return item;
}

void LibraryBrowser::selectLinked() {
  m_linkedPending = false;
  QString key;
  for (const QJsonValue& value : std::as_const(m_items)) {
    if (isLinked(value.toObject())) {
      key = itemKey(value.toObject());
    }
  }
  // Whichever units and region the grid's filters show (mitcad#7713).
  if (!m_grid->reveal(key, true)) {
    // The grid's Supplier filter, kept from the last time, leaves it out.
    m_grid->setSupplierFilter(QString());
    if (!m_grid->reveal(key, true)) {
      m_grid->selectFirst(false);
    }
  }
  qInfo().noquote() << QStringLiteral("Library browser: the link's component %1")
                           .arg(!key.isEmpty() && m_grid->currentKey() == key ? QStringLiteral("selected")
                                                                              : QStringLiteral("not listed"));
}

bool LibraryBrowser::onlyPipes() const { return m_pipes != nullptr && m_pipes->isChecked(); }

QString LibraryBrowser::placeKey() const {
  return m_pipes != nullptr ? QStringLiteral("libraryBrowser/piping/") : QStringLiteral("libraryBrowser/view0/");
}

void LibraryBrowser::done(int result) {
  // An answer on its way is for nobody now.
  m_reader->select();
  m_searchReader->select();
  QSettings settings;
  const QString base = placeKey();
  settings.setValue(base + QStringLiteral("group"), m_grid->groupShown());
  settings.setValue(base + QStringLiteral("component"), m_grid->currentKey());
  // The size as the user made it (mitcad#6923), not as it opened.
  if (m_openedSize.isValid() && size() != m_openedSize && !isMaximized() && !isFullScreen()) {
    settings.setValue(kWindowSize, size());
    qInfo().noquote() << QStringLiteral("Library browser window size kept: %1x%2").arg(width()).arg(height());
  }
  qInfo().noquote() << QStringLiteral("Library browser left at: group %1, component %2")
                           .arg(m_grid->groupShown(), shownPart(m_grid));
  QDialog::done(result);
}

bool LibraryBrowser::communityOn() const { return m_cloud != nullptr && m_cloud->enabled(); }

bool LibraryBrowser::communityListed() const {
  const QString source = m_source->currentData().toString();
  return communityOn() && (source == QLatin1String(kSourceAll) || source == QLatin1String(kSourceCommunity));
}

cloudlibrary::SubscriberLibraries LibraryBrowser::subscribers() const {
  return {m_subscribersShown, m_subscriber->isChecked()};
}

QList<cloudlibrary::LibraryVersion> LibraryBrowser::cloudVersions(const QString& library) const {
  return cloudlibrary::shownVersions(m_cloudVersions.value(library), m_subscribersShown);
}

QString LibraryBrowser::levelOf(const QString& access) const {
  return m_subscribersShown ? cloudlibrary::accessBadge(access) : QString();
}

void LibraryBrowser::followSubscriberLibraries(bool shown) {
  if (shown == m_subscribersShown) {
    // The same answer has the groups' counts (mitcad#6700) and says which
    // groups moved (mitcad#6930).
    if (!m_fetching) {
      followCounts();
    }
    return;
  }
  m_subscribersShown = shown;
  m_grid->filters()->setOffered(m_subscriber, shown);
  qInfo().noquote() << QStringLiteral("Library browser: Pro and Enterprise libraries %1")
                           .arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
  // The service leaves the closed versions and components out of its answers
  // while they are hidden: asked again.
  m_cloudVersions.clear();
  m_catalogueAsked.clear();
  m_tileVersionsAsked.clear();
  m_countsOf.clear(); // counted with them, or without
  m_subscriberStale = m_fetching;
  if (m_fetching) {
    return; // listed anew with the library's answer
  }
  // A link's component that was left out until now is selected as it comes.
  const bool linkedListed = std::any_of(m_items.cbegin(), m_items.cend(),
                                        [this](const QJsonValue& value) { return isLinked(value.toObject()); });
  if (shown && m_linked && m_linkedPinned && !linkedListed) {
    m_linkedPending = true;
    search();
    return;
  }
  refresh();
}

void LibraryBrowser::followGroup() {
  if (m_grid->groupShown() != m_groupSeen) {
    m_groupSeen = m_grid->groupShown();
    askCommunity();
  }
}

void LibraryBrowser::askCommunity() {
  m_catalogueFailed = false;
  if (!communityListed()) {
    m_catalogue.stop();
    return;
  }
  // With the catalogue, the groups of the Community libraries on this
  // computer.
  QStringList got;
  for (const QJsonArray& items : {m_items, m_hiddenItems, m_leftOut}) {
    for (const QJsonValue& value : items) {
      if (const QString library = str(value.toObject(), "cloud_library"); !got.contains(library)) {
        got << library;
      }
    }
  }
  askPlacements(got);
  // The group shown when it is a group of the tree (its key, a path of
  // names in lower case, which the catalogue takes in any case).
  QString group = m_grid->groupShown();
  if (group == PartGrid::kAll || group == PartGrid::kFavourites || group == PartGrid::kInDesign ||
      group == PartGrid::kOther) {
    group.clear();
  }
  std::optional<cloudlibrary::CommunityCatalogue::Question> next =
      m_catalogue.next(cloud().text, group, subscriberListed(), cloud().english);
  if (!next && !m_correctedText.isEmpty() && !m_cloudCorrected && !m_catalogue.reading() &&
      m_catalogue.text() == cloud().text) {
    // It has nothing by the word typed either: by the one in its place.
    m_cloudCorrected = true;
    next = m_catalogue.next(cloud().text, group, subscriberListed(), cloud().english);
  }
  if (!next) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Library browser: Community catalog \"%1\" in %2%3")
                           .arg(next->asked, next->group.isEmpty() ? QStringLiteral("all groups") : next->group,
                                next->cursor.isEmpty() ? QString() : QStringLiteral(", next page"));
  const QPointer<LibraryBrowser> self = this;
  m_cloud->command(
      cloudlibrary::componentsCommand(m_cloud->service(), next->asked, next->group, next->subscriber, next->cursor),
      [self, question = *next, votes = m_votes->asking()](const QJsonObject& answer) {
        if (self == nullptr) {
          return;
        }
        using Taken = cloudlibrary::CommunityCatalogue::Taken;
        const Taken taken = self->m_catalogue.take(question, answer);
        if (taken == Taken::Dropped) {
          return;
        }
        if (taken == Taken::Failed) {
          qInfo().noquote() << QStringLiteral("Library browser: Community catalog failed: %1")
                                   .arg(logname::text(cloudlibrary::errorText(answer)));
          self->m_catalogueFailed = true;
          // An empty group no longer waits for its components.
          if (self->m_grid->currentKey().isEmpty()) {
            self->select();
          }
          return;
        }
        self->m_votes->learn(cloudlibrary::readComponents(answer), votes);
        qInfo().noquote() << QStringLiteral("Library browser: %1 Community components")
                                 .arg(self->m_catalogue.listed(question.subscriber).size());
        if (!self->m_correctedText.isEmpty() && !self->m_cloudCorrected && question.text == self->cloud().text &&
            !self->m_catalogue.listed(question.subscriber).isEmpty()) {
          // MitCad Cloud knows the word typed: no other in its place.
          self->setCorrection({}, {});
          self->m_searchAnswer = self->m_typedAnswer;
        }
        self->askCommunity();
        // Not while a library is fetched: its answer lists them.
        if (!self->m_fetching) {
          self->joinCommunity();
        }
      });
}

void LibraryBrowser::joinCommunity() {
  const auto current = [this] {
    const int row = currentIndex();
    return row >= 0 && row < m_items.size() ? m_items[row].toObject() : QJsonObject();
  };
  const QJsonObject before = current();
  // The window's first page brings the current tile into sight; a later one
  // (also Update's) leaves the tiles scrolled as they were.
  const QString tile = m_grid->currentKey();
  const bool listedBefore = std::exchange(m_communityListed, true);
  const int scrolled = m_grid->scrolled();
  listItems();
  listTiles();
  if (listedBefore && !tile.isEmpty() && m_grid->currentKey() == tile) {
    m_grid->scrollBack(scrolled);
  }
  // The component selected stays as it is, with the version and the size
  // chosen for it, unless the catalogue tells something else of it.
  if (before.isEmpty() || current() != before) {
    if (m_grid->currentKey().isEmpty()) {
      m_grid->selectFirst(false);
    }
    select();
  }
  askPreviews();
  askNewerPictures();
}

void LibraryBrowser::select() {
  // What the component selected before asked is dropped.
  m_reader->select();
  m_slowDetails.stop();
  m_versionsWaited = false;
  showSelected();
  // Nothing to read, or read before.
  m_reader->settle();
}

void LibraryBrowser::showSelected() {
  const int row = currentIndex();
  if (row < 0 || row >= m_items.size() || itemKey(m_items[row].toObject()) != m_chosenVersion.key) {
    m_chosenVersion = {};
  }
  m_version->blockSignals(true);
  m_version->clear();
  m_version->blockSignals(false);
  m_size->setTable({});
  m_startRow.clear();
  m_withForm = false;
  placeVersion();
  showSizes();
  fitDetails();
  m_rowDetails->hide();
  setSupplierPartsCount(m_supplierButton, 0);
  showParts({});
  // Off until the item shows what it can do; logged by setPrimary only
  // when the outcome differs from what it was.
  m_primary->setEnabled(false);
  m_primaryCan = false;
  m_shown = {};
  m_detailsPicture.clear();
  m_detailsBadges.clear();
  showVotesOf(m_fetching || row < 0 || row >= m_items.size() ? QJsonObject() : m_items[row].toObject());
  if (m_fetching) {
    m_grid->clearEmpty();
    return;
  }
  if (row < 0 || row >= m_items.size()) {
    setPrimary(false);
    m_details->clear();
    if (!m_grid->shownKeys().isEmpty()) {
      return;
    }
    // Why the list is empty and what helps, in its place (mitcad#7929,
    // EmptyList.hpp).
    EmptyFacts facts;
    facts.lookingForNumber = m_searchReader->waiting() && m_items.isEmpty();
    // A group whose components are still to come (mitcad#6700).
    facts.toComeHere = m_grid->moreInGroupShown() > 0;
    facts.communityOnly = m_source->currentData().toString() == QLatin1String(kSourceCommunity);
    facts.reading = m_catalogue.reading();
    facts.notReached = m_catalogueFailed;
    // A fresh install: Update fetches the enabled sources (mitcad#317).
    facts.noLibrary = !facts.communityOnly && !anyLibraryFetched();
    qInfo().noquote() << QStringLiteral("Library browser empty: %1").arg(logname::text(m_grid->sayEmpty(facts).log));
    return;
  }
  const QJsonObject item = m_items[row].toObject();
  if (str(item, "item") == QLatin1String("cloudcomponent")) {
    // A Community component (mitcad#2776, mitcad#4070): what the catalogue
    // says, its picture; the Version row once the library's versions are
    // read. Download gets its library.
    m_versionRow->hide();
    showCloudDetails(item);
    setPrimary(true);
    const QString license = str(item, "license");
    qInfo().noquote() << QStringLiteral("Library browser selected %1/%2 of the Community library %3, licence %4")
                             .arg(str(item, "library"), str(item, "id"), str(item, "version"),
                                  license.isEmpty() ? QStringLiteral("the library's") : license);
    askVersions(item);
    return;
  }
  // Its name and version as the tile has them until its details are read
  // (mitcad#7269), never the text of the component selected before.
  m_details->setText(tr("<h3>%1</h3>").arg(escaped(str(item, "name"))));
  m_slowDetails.start();
  if (const QString url = str(item, "url"); m_keptVersions.contains(url)) {
    // Its library's versions are known: only the one shown is asked.
    m_kept = m_keptVersions.value(url);
    fillVersions(item, true);
    showVersion();
  } else {
    // They come with the component at the tile's version, which is nearly
    // always the one shown: another is asked for then.
    m_kept = {};
    {
      const QSignalBlocker quiet(m_version);
      m_version->addItem(str(item, "version"), str(item, "rev"));
    }
    m_versionsWaited = true;
    askDetails(item, str(item, "rev"), [this, url](const QJsonObject& current, const QJsonObject& answer) {
      m_versionsWaited = false;
      m_kept = answer.value(QStringLiteral("versions")).toArray();
      if (!m_kept.isEmpty()) {
        m_keptVersions.insert(url, m_kept);
      }
      fillVersions(current, true);
      if (m_version->count() == 0) {
        showUnread(current);
      } else {
        showVersion();
      }
    });
  }
  // A Community library got once (mitcad#4192): MitCad Cloud's versions
  // asked (once per window; Update asks again), and its catalogue entry.
  if (!cloudLibraryOf(item).isEmpty()) {
    askVersions(item);
    askCatalogueOf(cloudLibraryOf(item));
  }
}

void LibraryBrowser::askDetails(const QJsonObject& item, const QString& rev,
                                const std::function<void(const QJsonObject&, const QJsonObject&)>& take) {
  // Held arrow keys pass over the tiles between: only the one they stop at
  // is read.
  constexpr int kHeldPause = 150;
  m_reader->ask(
      componentQuestion(str(item, "url"), str(item, "library"), rev, str(item, "id")),
      [this, take, key = itemKey(item)](const QJsonObject& answer) {
        const int row = currentIndex();
        // The item as it is listed now: the lists may have been read again.
        if (!m_fetching && row >= 0 && row < m_items.size() && itemKey(m_items[row].toObject()) == key) {
          take(m_items[row].toObject(), answer);
        }
      },
      m_grid->keyHeld() ? kHeldPause : 0);
}

void LibraryBrowser::showUnread(const QJsonObject& item) {
  m_details->setText(tr("<h3>%1</h3><p>This component could not be read from its library. Press <b>Update</b> to "
                        "download the library again.</p>")
                         .arg(escaped(str(item, "name"))));
  showNoSizes();
}

void LibraryBrowser::showNoSizes() {
  offerThreads({});
  m_size->setTable({});
  m_startRow.clear();
  showParts({});
  m_withForm = false;
  placeVersion();
  showSizes();
  fitDetails();
  setPrimary(false);
}

void LibraryBrowser::showVotesOf(const QJsonObject& item) {
  m_votes->setComponent(cloudLibraryOf(item), str(item, "id"), str(item, "name"));
}

void LibraryBrowser::fillVersions(const QJsonObject& item, bool newest) {
  const QString library = cloudLibraryOf(item);
  const bool merged = !library.isEmpty() && m_cloudVersions.contains(library);
  const QString before = m_version->currentData().toString();
  const QString beforeVersion = m_version->currentData(kVersionRole).toString();
  QList<cloudlibrary::OfferedVersion> offered;
  if (merged) {
    offered = cloudlibrary::offeredVersions(m_kept, cloudVersions(library));
  }
  QStringList texts;
  {
    const QSignalBlocker quiet(m_version);
    m_version->clear();
    if (merged) {
      for (const cloudlibrary::OfferedVersion& version : std::as_const(offered)) {
        m_version->addItem(version.text, version.rev);
        m_version->setItemData(m_version->count() - 1, version.version, kVersionRole);
        texts << version.text;
      }
    } else {
      for (const QJsonValue& value : std::as_const(m_kept)) {
        const QJsonObject version = value.toObject();
        m_version->addItem(cloudlibrary::keptVersionText(version), str(version, "rev"));
      }
    }
    int at = -1;
    const QString linked = linkedVersionOf(item);
    if (!linked.isEmpty()) {
      // A link's version (mitcad#6182), kept or not downloaded yet.
      for (int i = 0; i < m_version->count(); ++i) {
        if (cloudlibrary::versionOfLabel(m_version->itemData(i, kVersionRole).toString()) ==
            cloudlibrary::versionOfLabel(linked)) {
          at = i;
        }
      }
    }
    if (at < 0 && newest) {
      // The one chosen by hand (mitcad#6917).
      at = chosenVersionIndex(item);
    }
    if (at >= 0) {
      // Found: stays chosen.
    } else if (newest) {
      // The newest for a new insert: the newest of all once MitCad Cloud's
      // versions are read, else the item's (the newest kept); never one
      // that needs a subscription the account does not have (mitcad#6093).
      at = merged ? cloudlibrary::preferredVersion(offered) : m_version->findData(str(item, "rev"));
    } else {
      // The version chosen before stays chosen.
      at = before.isEmpty() ? m_version->findData(beforeVersion, kVersionRole) : m_version->findData(before);
    }
    m_version->setCurrentIndex(std::max(0, at));
  }
  if (merged) {
    qInfo().noquote() << QStringLiteral("Library browser versions of the installed Community library %1: %2; chosen %3")
                             .arg(library, texts.join(QStringLiteral(", ")), m_version->currentText());
  }
}

void LibraryBrowser::rememberVersion() {
  m_chosenVersion = {};
  const int row = currentIndex();
  if (row < 0 || row >= m_items.size() || m_version->count() == 0) {
    return;
  }
  const QJsonObject item = m_items[row].toObject();
  const QString rev = m_version->currentData().toString();
  const QString version = m_version->currentData(kVersionRole).toString();
  // The version Version chooses by itself is no choice of another.
  bool byItself = false;
  if (str(item, "item") == QLatin1String("cloudcomponent")) {
    byItself = version == cloudlibrary::versionShown(cloudVersions(str(item, "library")), str(item, "version"));
  } else if (const QString library = cloudLibraryOf(item); !library.isEmpty() && m_cloudVersions.contains(library)) {
    const QList<cloudlibrary::OfferedVersion> offered = cloudlibrary::offeredVersions(m_kept, cloudVersions(library));
    const int at = cloudlibrary::preferredVersion(offered);
    byItself = at >= 0 && offered.at(at).rev == rev && (!rev.isEmpty() || offered.at(at).version == version);
  } else {
    byItself = rev == str(item, "rev");
  }
  if (!byItself) {
    m_chosenVersion = {itemKey(item), rev, version};
  }
}

int LibraryBrowser::chosenVersionIndex(const QJsonObject& item) const {
  if (m_chosenVersion.key.isEmpty() || m_chosenVersion.key != itemKey(item)) {
    return -1;
  }
  const int kept = m_chosenVersion.rev.isEmpty() ? -1 : m_version->findData(m_chosenVersion.rev);
  // One not downloaded, also once it is.
  return kept >= 0 || m_chosenVersion.version.isEmpty() ? kept
                                                        : m_version->findData(m_chosenVersion.version, kVersionRole);
}

QString LibraryBrowser::cloudLibraryOf(const QJsonObject& item) {
  return str(item, "item") == QLatin1String("cloudcomponent") ? str(item, "library") : str(item, "cloud_library");
}

QString LibraryBrowser::chosenCloudVersion(const QJsonObject& item) const {
  const QString chosen = m_version->count() > 0 ? m_version->currentData(kVersionRole).toString() : QString();
  return chosen.isEmpty() ? str(item, "version") : chosen;
}

QJsonObject LibraryBrowser::cloudItemOf(const QJsonObject& item, const QString& version) const {
  const QString library = cloudLibraryOf(item);
  // The catalogue's entry of that version, else of the one it has.
  const cloudlibrary::Component* entry = nullptr;
  for (const QList<cloudlibrary::Component>* list : {&m_catalogue.components(), &m_catalogued}) {
    for (const cloudlibrary::Component& component : *list) {
      if (component.library == library && component.key == str(item, "id") &&
          (entry == nullptr || (entry->version != version && component.version == version))) {
        entry = &component;
      }
    }
  }
  if (entry != nullptr) {
    QJsonObject found = cloudlibrary::componentItem(*entry);
    found.insert(QStringLiteral("picture_version"), entry->version);
    found.insert(QStringLiteral("version"), version);
    return found;
  }
  // Not in the catalogue's answers (yet): what the installed item says.
  const QList<PartGroupPath> groups = pickerPart(item).groups;
  const QString group = groups.isEmpty() ? QString() : groups.first().names.join(QLatin1Char('/'));
  return QJsonObject{{QStringLiteral("item"), QStringLiteral("cloudcomponent")},
                     {QStringLiteral("library"), library},
                     {QStringLiteral("library_name"), str(item, "library_name")},
                     {QStringLiteral("version"), version},
                     {QStringLiteral("id"), str(item, "id")},
                     {QStringLiteral("name"), str(item, "name")},
                     {QStringLiteral("standard"), str(item, "standard")},
                     {QStringLiteral("group"), group},
                     {QStringLiteral("license"), str(item, "license")},
                     {QStringLiteral("access"), str(item, "access")},
                     {QStringLiteral("official"), m_official.contains(library)},
                     {QStringLiteral("tags"), item.value(QStringLiteral("keywords"))}};
}

void LibraryBrowser::askCatalogueOf(const QString& library) {
  if (library.isEmpty() || !communityOn() || m_catalogueAsked.contains(library)) {
    return;
  }
  m_catalogueAsked.insert(library);
  askCataloguePage(library, m_subscribersShown, QString());
}

void LibraryBrowser::askCataloguePage(const QString& library, bool subscriber, const QString& cursor) {
  const QPointer<LibraryBrowser> self = this;
  m_cloud->command(
      cloudlibrary::libraryComponentsCommand(m_cloud->service(), library, subscriber, cursor),
      [self, library, subscriber, cursor, votes = m_votes->asking()](const QJsonObject& answer) {
        if (self == nullptr) {
          return;
        }
        const QString error = cloudlibrary::errorText(answer);
        if (!error.isEmpty()) {
          // Asked again the next time one of its components is selected.
          self->m_catalogueAsked.remove(library);
          qInfo().noquote() << QStringLiteral("Library browser: catalog of %1 not read: %2")
                                   .arg(library, logname::text(error));
          return;
        }
        const QList<cloudlibrary::Component> found = cloudlibrary::readComponents(answer);
        self->m_votes->learn(found, votes);
        for (const cloudlibrary::Component& component : found) {
          self->m_catalogued.removeIf([&component](const cloudlibrary::Component& had) {
            return had.library == component.library && had.key == component.key;
          });
          self->m_catalogued << component;
        }
        // A library of more components than a page has: the tiles' pictures
        // need them all (mitcad#6793).
        const QString following = cloudlibrary::nextCursor(answer);
        if (!following.isEmpty() && following != cursor && !found.isEmpty()) {
          self->askCataloguePage(library, subscriber, following);
        }
        self->askNewerPictures();
        // A version not downloaded shown now: its details and picture from
        // the catalogue, once the page that has it came.
        const int row = self->currentIndex();
        if (row < 0 || row >= self->m_items.size() || self->m_fetching) {
          return;
        }
        const QJsonObject current = self->m_items[row].toObject();
        const bool came = std::any_of(found.cbegin(), found.cend(), [&current](const cloudlibrary::Component& one) {
          return one.key == str(current, "id");
        });
        if (came && str(current, "item") == QLatin1String("component") && cloudLibraryOf(current) == library &&
            self->m_version->count() > 0 && self->m_version->currentData().toString().isEmpty()) {
          self->showNotDownloaded(current);
        }
      });
}

void LibraryBrowser::showNotDownloaded(const QJsonObject& item) {
  const QString version = m_version->currentData(kVersionRole).toString();
  const QJsonObject cloudItem = cloudItemOf(item, version);
  m_shown = {};
  m_size->setTable({});
  m_startRow.clear();
  showParts({});
  m_withForm = false;
  placeVersion();
  showSizes();
  m_rowDetails->hide();
  setSupplierPartsCount(m_supplierButton, 0);
  showCloudDetails(cloudItem);
  fitDetails();
  // Download gets it (insert, getCommunityLibrary).
  setPrimary(true);
  askPreview(cloudItem);
  qInfo().noquote() << QStringLiteral("Library browser selected %1/%2: version %3 not downloaded")
                           .arg(str(item, "library"), str(item, "id"), version);
}

void LibraryBrowser::showCloudDetails(const QJsonObject& cloudItem) {
  m_details->setText(cloudDetails(cloudItem));
  // The badges and which picture, for the UI tests: each once per selection
  // and change.
  const QString badges = cloudlibrary::badgesText(cloudItem);
  if (badges != m_detailsBadges) {
    m_detailsBadges = badges;
    qInfo().noquote() << QStringLiteral("Library browser details badges of %1/%2: %3")
                             .arg(str(cloudItem, "library"), str(cloudItem, "id"), badges);
  }
  const QString picture = pictureOf(cloudItem);
  const QString shown = QStringList{picture, QString::number(m_previewGenerations.value(picture)),
                                    str(cloudItem, "version")}
                            .join(QLatin1Char('\n'));
  if (picture.isEmpty() || shown == m_detailsPicture) {
    return;
  }
  m_detailsPicture = shown;
  const QSize size = QImageReader(picture).size();
  qInfo().noquote() << QStringLiteral("Library browser details picture of %1/%2: version %3, %4x%5")
                           .arg(str(cloudItem, "library"), str(cloudItem, "id"), str(cloudItem, "version"))
                           .arg(size.width())
                           .arg(size.height());
}

QString LibraryBrowser::cloudDetails(const QJsonObject& item) const {
  const QString license = str(item, "license");
  const QStringList tags = texts(item.value(QStringLiteral("tags")));
  // The version chosen once the library's versions are read, else the
  // catalogue's; its size when library_info gave it.
  const QString version = chosenCloudVersion(item);
  const QList<cloudlibrary::LibraryVersion> versions = cloudVersions(str(item, "library"));
  const cloudlibrary::LibraryVersion known = cloudlibrary::versionNamed(versions, version);
  const qint64 size = known.sizeBytes;
  // The level of that version, the catalogue's until they are read.
  const bool listed = std::any_of(versions.cbegin(), versions.cend(), [&version](const auto& one) {
    return one.version == version;
  });
  const QString level = levelOf(listed ? known.access : str(item, "access"));
  QStringList details{tr("<h3>%1</h3>").arg(escaped(str(item, "name")))};
  if (!known.needsMitcad.isEmpty()) {
    details << QStringLiteral("<p><b>%1</b></p>")
                   .arg(escaped(cloudlibrary::needsMitcadText(libraryNameOf(item), known.needsMitcad)));
  }
  const QString picture = pictureOf(item);
  constexpr int kPictureWidth = 180;
  if (!level.isEmpty()) {
    // For subscribers (mitcad#6093): the tile's badge in the picture's
    // corner, alone until the picture comes.
    const QImage marked = pictureWithLevel(picture.isEmpty() ? QImage() : QImage(picture), kPictureWidth, level,
                                           m_details->font(), m_details->palette(), devicePixelRatioF());
    QByteArray png;
    QBuffer buffer(&png);
    buffer.open(QIODevice::WriteOnly);
    marked.save(&buffer, "PNG");
    details << QStringLiteral("<p><img src=\"data:image/png;base64,%1\" width=\"%2\"></p>")
                   .arg(QString::fromLatin1(png.toBase64()))
                   .arg(qRound(marked.width() / marked.devicePixelRatio()));
  } else if (!picture.isEmpty()) {
    details << QStringLiteral("<p><img src=\"%1\" width=\"%2\"></p>")
                   .arg(QUrl::fromLocalFile(picture).toString().toHtmlEscaped())
                   .arg(kPictureWidth);
  }
  details << QStringLiteral("<p><b>%1</b></p>").arg(escaped(cloudlibrary::badgesText(item)));
  details << tr("<p><b>Library:</b> %1, version %2 in the MitCad Cloud Community library<br><b>Group:</b> %3</p>")
                 .arg(escaped(str(item, "library_name")), escaped(version), escaped(str(item, "group")));
  if (const QString waits = known.needsMitcad.isEmpty() ? newerWaits(item, version) : QString(); !waits.isEmpty()) {
    details << QStringLiteral("<p>%1</p>").arg(escaped(waits));
  }
  const int rows = item.value(QStringLiteral("rows")).toInt();
  if (rows > 0) {
    details << tr("<p><b>Sizes:</b> %n row(s), chosen in Place Component</p>", nullptr, rows);
  }
  details << tr("<p><b>Standard:</b> %1</p><p><b>License:</b> %2 %3</p>")
                 .arg(str(item, "standard").isEmpty() ? tr("none") : escaped(str(item, "standard")),
                      license.isEmpty() ? tr("the library's") : escaped(licenseName(license)),
                      escaped(licenseNote(license)));
  if (!tags.isEmpty()) {
    details << tr("<p><b>Tags:</b> %1</p>").arg(escaped(tags.join(QStringLiteral(", "))));
  }
  // The table comes with the library: Place Component starts on a link's
  // row then.
  if (const QString row = linkedRowOf(item); !row.isEmpty()) {
    details << tr("<p><b>Size from the link:</b> %1</p>").arg(escaped(row));
  }
  if (!known.needsMitcad.isEmpty()) {
    return details.join(QString()); // nothing is downloaded: said above
  }
  if (!known.fetchable) {
    // For subscribers (mitcad#6093): what it needs, in place of what
    // Download would do.
    details << tr("<p>%1</p>").arg(escaped(cloudlibrary::subscriptionText(known.access)));
    return details.join(QString());
  }
  details << (size > 0 ? tr("<p><b>Download</b> gets the library from MitCad Cloud (%1); <b>Insert</b> then opens "
                            "<b>Place Component</b>, where you choose its size and options.</p>")
                             .arg(escaped(cloudlibrary::sizeText(size)))
                       : tr("<p><b>Download</b> gets the library from MitCad Cloud; <b>Insert</b> then opens <b>Place "
                            "Component</b>, where you choose its size and options.</p>"));
  return details.join(QString());
}

void LibraryBrowser::askVersions(const QJsonObject& item) {
  const QString library = cloudLibraryOf(item);
  if (library.isEmpty()) {
    return;
  }
  if (m_cloudVersions.contains(library)) {
    // An installed one's list has them already (fillVersions).
    if (str(item, "item") == QLatin1String("cloudcomponent")) {
      showCloudVersions(item);
    }
    return;
  }
  askVersionsOf(library);
}

void LibraryBrowser::askVersionsOf(const QString& library) {
  if (m_versionsAsked.contains(library) || !communityOn()) {
    return;
  }
  m_versionsAsked.insert(library);
  const QPointer<LibraryBrowser> self = this;
  m_cloud->command(cloudlibrary::infoCommand(m_cloud->service(), library, librariesDirectory()),
                   [self, library](const QJsonObject& answer) {
    if (self == nullptr) {
      return;
    }
    self->m_versionsAsked.remove(library);
    const QString error = cloudlibrary::errorText(answer);
    if (!error.isEmpty()) {
      // Asked again the next time one of its components is selected.
      qInfo().noquote() << QStringLiteral("Library browser: versions of %1 not read: %2")
                               .arg(library, logname::text(error));
      return;
    }
    self->learnVersions(library, answer);
    self->followLevels(library);
    self->askNewerPictures();
    const int row = self->currentIndex();
    if (row >= 0 && row < self->m_items.size() && !self->m_fetching) {
      const QJsonObject current = self->m_items[row].toObject();
      if (cloudLibraryOf(current) != library) {
        return;
      }
      if (str(current, "item") == QLatin1String("cloudcomponent")) {
        self->showCloudVersions(current);
        return;
      }
      if (self->m_versionsWaited) {
        return; // the list is filled with them as those kept here come
      }
      // A Community library got once (mitcad#4192): its newer versions
      // join the list; the newest chosen unless another was chosen here.
      const QString before = self->m_version->currentData().toString();
      const QString beforeVersion = self->m_version->currentData(kVersionRole).toString();
      self->fillVersions(current, before == str(current, "rev"));
      if (self->m_version->currentData().toString() != before ||
          self->m_version->currentData(kVersionRole).toString() != beforeVersion) {
        self->showVersion();
      }
    }
  });
}

void LibraryBrowser::showCloudVersions(const QJsonObject& item) {
  const QList<cloudlibrary::LibraryVersion> versions = cloudVersions(str(item, "library"));
  // Never an empty drop-down: hidden while there is no version to offer.
  if (versions.isEmpty()) {
    m_versionRow->hide();
    return;
  }
  QStringList names;
  {
    const QSignalBlocker quiet(m_version);
    m_version->clear();
    for (const cloudlibrary::LibraryVersion& version : versions) {
      m_version->addItem(cloudlibrary::versionLabel(version), version.version);
      m_version->setItemData(m_version->count() - 1, version.version, kVersionRole);
      names << cloudlibrary::versionLabel(version);
    }
    // A link's version (mitcad#6182), else the one chosen by hand
    // (mitcad#6917), else the catalogue's, or the newest that works here
    // when that one needs a newer MitCad (mitcad#7272).
    const QString linked = linkedVersionOf(item);
    const int chosen = linked.isEmpty() ? chosenVersionIndex(item) : -1;
    m_version->setCurrentIndex(
        chosen >= 0 ? chosen
                    : std::max(0, m_version->findData(
                                      linked.isEmpty() ? cloudlibrary::versionShown(versions, str(item, "version"))
                                                       : linked)));
  }
  placeVersion();
  m_versionRow->show();
  showCloudDetails(item);
  fitDetails();
  // Download's tooltip: the version and its size.
  setPrimary(true);
  qInfo().noquote() << QStringLiteral("Library browser versions of the Community library %1: %2; chosen %3")
                           .arg(str(item, "library"), names.join(QStringLiteral(", ")), m_version->currentText());
  if (const QString waits = neededMitcad().isEmpty() ? newerWaits(item, chosenCloudVersion(item)) : QString();
      !waits.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Library browser: %1").arg(logname::text(waits));
  }
}

void LibraryBrowser::showVersion() {
  // Another version than the one asked for is shown.
  m_reader->drop();
  showChosenVersion();
  m_reader->settle();
}

void LibraryBrowser::showChosenVersion() {
  const int row = currentIndex();
  if (row < 0 || row >= m_items.size()) {
    return;
  }
  const QJsonObject item = m_items[row].toObject();
  // A Community component: the version chosen in its details (its size).
  if (str(item, "item") == QLatin1String("cloudcomponent")) {
    if (!m_fetching) {
      showCloudDetails(item);
      setPrimary(true);
    }
    offerThreads({});
    return;
  }
  if (m_version->count() == 0) {
    offerThreads({});
    setPrimary(false);
    return;
  }
  const QString rev = m_version->currentData().toString();
  // A version of a Community library got once that is not downloaded
  // (mitcad#4192): the catalogue's details until Download gets it.
  if (rev.isEmpty() && !m_version->currentData(kVersionRole).toString().isEmpty()) {
    if (!m_fetching) {
      showNotDownloaded(item);
    }
    offerThreads({});
    return;
  }
  // Nothing is inserted of the version shown before; its size and text stay
  // until the new ones come.
  m_shown = {};
  m_primaryCan = false;
  m_primary->setEnabled(false);
  askDetails(item, rev, [this, rev](const QJsonObject& current, const QJsonObject& answer) {
    showDetails(current, rev, answer);
  });
}

void LibraryBrowser::showDetails(const QJsonObject& item, const QString& rev, const QJsonObject& shown) {
  if (!errorOf(shown).isEmpty()) {
    // A version for a newer MitCad may not be readable as a whole
    // (mitcad#7272): that is why, not a download to repeat.
    if (const QString waits = neededMitcad(); !waits.isEmpty()) {
      m_details->setText(QStringLiteral("<p><b>%1</b></p>").arg(escaped(waits)));
      showNoSizes();
      return;
    }
    showUnread(item);
    return;
  }
  m_shown = shown;
  const QJsonObject component = shownComponent(m_shown, str(item, "id"));
  const QString needs = neededMitcad();
  if (component.isEmpty()) {
    m_details->setText(needs.isEmpty()
                           ? tr("<p>This version of the library has no %1.</p>").arg(escaped(str(item, "name")))
                           : QStringLiteral("<p><b>%1</b></p>").arg(escaped(needs)));
    showNoSizes();
    return;
  }
  // A library whose index was written before it kept the threads answers
  // with the design itself (readDetails).
  const QJsonValue configured = m_shown.value(QStringLiteral("configured"));
  offerThreads(configured.isObject() ? configured.toObject() : component);
  const QJsonObject manifest = m_shown.value(QStringLiteral("manifest")).toObject();
  QStringList authors;
  for (const QJsonValue& a : manifest.value(QStringLiteral("authors")).toArray()) {
    authors << a.toString();
  }
  const QString license = component.value(QStringLiteral("license")).toString();
  QString attribution =
      tr("%1 from %2 by %3, %4")
          .arg(str(component, "name"), str(manifest, "name"),
               authors.isEmpty() ? tr("unknown authors") : authors.join(QStringLiteral(", ")),
               license.isEmpty() ? tr("no license") : licenseName(license));
  // Where it comes from: its homepage, else the address it was got from,
  // never a folder of this computer (mitcad#5612: a library fetched from a
  // folder named the folder's path).
  const QString address = libraryAttributionAddress(str(manifest, "homepage"), str(m_shown, "url"));
  if (!address.isEmpty()) {
    attribution += QStringLiteral(", ") + address;
  }
  QStringList details{tr("<h3>%1</h3>").arg(escaped(str(component, "name")))};
  if (!needs.isEmpty()) {
    details << QStringLiteral("<p><b>%1</b></p>").arg(escaped(needs));
  }
  if (!str(component, "description").isEmpty()) {
    details << tr("<p>%1</p>").arg(escaped(str(component, "description")));
  }
  QStringList metadata;
  if (!str(component, "standard").isEmpty()) {
    metadata << tr("<b>Standard:</b> %1").arg(escaped(str(component, "standard")));
  }
  const QString libraryName = str(manifest, "name");
  const QString libraryId = str(manifest, "id");
  if (!libraryName.isEmpty() || !libraryId.isEmpty()) {
    QString library = libraryName;
    if (library.isEmpty()) {
      library = libraryId;
    } else if (!libraryId.isEmpty()) {
      library = tr("%1 (%2)").arg(libraryName, libraryId);
    }
    metadata << tr("<b>Library:</b> %1").arg(escaped(library));
  }
  if (!metadata.isEmpty()) {
    details << QStringLiteral("<p>%1</p>").arg(metadata.join(QStringLiteral("<br>")));
  }
  if (const QString waits = needs.isEmpty() ? newerWaits(item, m_version->currentData(kVersionRole).toString())
                                            : QString();
      !waits.isEmpty()) {
    details << QStringLiteral("<p>%1</p>").arg(escaped(waits));
    qInfo().noquote() << QStringLiteral("Library browser: %1").arg(logname::text(waits));
  }
  QString licence = tr("<b>License:</b> %1").arg(license.isEmpty() ? tr("none") : escaped(licenseName(license)));
  const QString note = license.isEmpty() ? tr("Its author has not said how it may be used. Ask before you share a "
                                              "design that contains it.")
                                         : licenseNote(license);
  if (!note.isEmpty()) {
    licence += QStringLiteral("<br>") + escaped(note);
  }
  qInfo().noquote() << QStringLiteral("Library browser details license: %1; %2")
                           .arg(license.isEmpty() ? QStringLiteral("none") : licenseName(license),
                                note.isEmpty() ? QStringLiteral("no note") : note);
  details << QStringLiteral("<p>%1</p>").arg(licence);
  // Its library does not allow printing it as a service (mitcad#2214); no
  // other effect on the picker.
  if (component.value(QStringLiteral("non_printable")).toBool()) {
    details << tr("<p><b>Not for print services</b><br>Its library does not allow printing this part as a "
                  "service. Your own export and Send to Slicer are not affected.</p>");
  }
  details << tr("<p><b>Attribution:</b> %1</p>").arg(escaped(attribution));
  // A link's row (mitcad#6182) in place of the default one; a row this
  // version does not have is said, never replaced silently.
  QString linkedRow = linkedRowOf(item);
  if (!linkedRow.isEmpty()) {
    const QJsonArray rows =
        component.value(QStringLiteral("configurations")).toObject().value(QStringLiteral("rows")).toArray();
    const bool there = std::any_of(rows.begin(), rows.end(), [&linkedRow](const QJsonValue& value) {
      return str(value.toObject(), "name") == linkedRow;
    });
    if (!there) {
      details << (m_onCard ? tr("<p><b>The link's size is not in this version of the component.</b> Choose a size in "
                                "Place Component.</p>")
                           : tr("<p><b>The link's size is not in this version of the component.</b> Choose a size "
                                "before you insert it.</p>"));
      linkedRow.clear();
    }
    qInfo().noquote() << QStringLiteral("Library browser: the link's size %1")
                             .arg(there ? QStringLiteral("chosen") : QStringLiteral("not in this version"));
  }
  QJsonObject table = component.value(QStringLiteral("configurations")).toObject();
  if (const QString size = takeStartRow(item, table, linkedRow); !size.isEmpty()) {
    details << size;
  }
  m_details->setText(details.join(QString()));
  if (m_onCard) {
    // Its size, options and threads are Place Component's (mitcad#6923):
    // nothing of its design is read here.
    showParts(component);
    m_withForm = false;
    placeVersion();
    showSizes();
    fitDetails();
    setPrimary(true);
    orderFields();
    qInfo().noquote() << QStringLiteral("Library browser selected %1/%2: version %3, size %4, licence %5")
                             .arg(str(item, "library"), str(item, "id"), m_version->currentText(),
                                  m_startRow.isEmpty() ? QStringLiteral("-") : m_startRow,
                                  license.isEmpty() ? QStringLiteral("none") : license);
    if (component.value(QStringLiteral("non_printable")).toBool()) {
      qInfo().noquote() << QStringLiteral("Library browser: %1/%2 is not for print services")
                               .arg(str(item, "library"), str(item, "id"));
    }
    return;
  }
  // An open table's options, filtered by the rules (mitcad#810): asked of
  // the library's component at the version shown.
  m_size->setOptionsQuery(libraryOptionsQuery(libraryCommand, str(item, "url"), str(item, "library"), rev,
                                              str(item, "id"), [this] { return m_size->standard(); }));
  // A component cut to length (mitcad#1950): its length an option, its
  // stock lengths offered above it.
  const QJsonObject cutLength =
      component.value(QStringLiteral("build")).toObject().value(QStringLiteral("length")).toObject();
  QStringList stockLengths;
  for (const QJsonValue& stock : cutLength.value(QStringLiteral("stock")).toArray()) {
    stockLengths << (stock.isDouble() ? QString::number(stock.toDouble(), 'g', 12) : stock.toString());
  }
  m_size->setStockOption(str(cutLength, "parameter"), stockLengths);
  // The Standard and Supplier filters (mitcad#949): the component's
  // standards in its order, the grid's supplier to start with.
  table.insert(QStringLiteral("standards"), component.value(QStringLiteral("standards")));
  // A link's row is shown whatever supplier the grid's filter names.
  m_size->setSupplierFilter(linkedRow.isEmpty() ? m_grid->supplierFilter() : QString(), false);
  m_size->setTable(table, linkedRow);
  showParts(component);
  // A design with a form (mitcad#2691): the form in place of the size.
  m_withForm = showForm(item, rev, linkedRow);
  placeVersion();
  showSizes();
  fitDetails();
  setPrimary(true);
  showRowDetails();
  orderFields();
  qInfo().noquote() << QStringLiteral("Library browser selected %1/%2: version %3, size %4, licence %5")
                           .arg(str(item, "library"), str(item, "id"), m_version->currentText(),
                                m_size->row().isEmpty() ? QStringLiteral("-") : m_size->row(),
                                license.isEmpty() ? QStringLiteral("none") : license);
  if (component.value(QStringLiteral("non_printable")).toBool()) {
    qInfo().noquote() << QStringLiteral("Library browser: %1/%2 is not for print services")
                             .arg(str(item, "library"), str(item, "id"));
  }
  if (m_size->isOpen() && !m_withForm) {
    qInfo().noquote() << QStringLiteral("Library browser options of %1/%2: %3")
                             .arg(str(item, "library"), str(item, "id"), m_size->summary());
  }
}

void LibraryBrowser::setFormQuery(JsonRunner query) {
  m_formQuery = std::move(query);
  // While the details are read they come with it.
  if (currentIndex() >= 0 && !m_reader->waiting()) {
    showVersion();
  }
}

bool LibraryBrowser::showForm(const QJsonObject& item, const QString& rev, const QString& row) {
  m_formPending.clear();
  if (!m_formQuery) {
    return false;
  }
  m_formEdit = componentform::LibraryEdit();
  m_formEdit.library = {{QStringLiteral("id"), str(item, "library")},
                        {QStringLiteral("url"), str(item, "url")},
                        {QStringLiteral("rev"), rev},
                        {QStringLiteral("component"), str(item, "id")}};
  m_formEdit.config = row;
  // Read once while the window is open, as the details are (mitcad#7269).
  const QString read = QStringList{str(item, "url"), str(item, "library"), rev, str(item, "id"), row,
                                   standardsName(savedStandards())}
                           .join(QLatin1Char('\n'));
  const auto known = m_formsRead.constFind(read);
  const QJsonObject answer = known != m_formsRead.cend()
                                 ? known.value()
                                 : askForm(nullptr);
  if (!componentform::failed(answer)) {
    m_formsRead.insert(read, answer);
  }
  if (componentform::failed(answer)) {
    qInfo().noquote() << QStringLiteral("Library form not read: %1").arg(logname::text(componentform::failure(answer)));
  }
  if (componentform::failed(answer) || forms::readForm(answer).isEmpty()) {
    m_form->setForm({});
    m_formAnswer = {};
    return false;
  }
  m_formAnswer = answer;
  m_form->clearNotice();
  m_form->setForm(answer);
  qInfo().noquote() << QStringLiteral("Library form of %1/%2").arg(str(item, "library"), str(item, "id"));
  return true;
}

QString LibraryBrowser::regionStandard(const QString& row) const {
  const int index = currentIndex();
  const QString id = index >= 0 && index < m_items.size() ? str(m_items[index].toObject(), "id") : QString();
  return regionStandardOfRow(shownComponent(m_shown, id), row, savedStandards());
}

QJsonObject LibraryBrowser::askForm(const forms::Form* form) {
  return componentform::askForm(m_formEdit, form, m_formQuery,
                                [this](const QString& row) { return regionStandard(row); });
}

void LibraryBrowser::nameByRegion() {
  const int index = currentIndex();
  // Not while the details are read: they come named by the new choice.
  if (m_onCard || index < 0 || index >= m_items.size() ||
      shownComponent(m_shown, str(m_items[index].toObject(), "id")).isEmpty() ||
      regionStandard(currentRow()) == m_regionNamed) {
    return;
  }
  if (m_withForm) {
    const QJsonObject answer = askForm(&m_form->form());
    if (componentform::failed(answer)) {
      qInfo().noquote() << QStringLiteral("Library form not read: %1")
                               .arg(logname::text(componentform::failure(answer)));
      return;
    }
    m_formAnswer = answer;
    m_form->setForm(answer);
  }
  showRowDetails();
}

void LibraryBrowser::takeFormEdits() {
  while (!m_formPending.isEmpty() && m_withForm) {
    const QJsonObject command = m_formPending.takeFirst();
    const componentform::LibraryEdit before = m_formEdit;
    if (!componentform::take(m_formEdit, command)) {
      continue;
    }
    // The values as the constants of the form's fields: a choice's text
    // quoted (mitcad#2778: the model read `hinged` as a parameter's name).
    const QJsonObject answer = askForm(&m_form->form());
    if (componentform::failed(answer)) {
      // Not taken: the values the form had, the reason in words.
      const QString message = componentform::failure(answer);
      qInfo().noquote() << QStringLiteral("Library form refused: %1").arg(logname::text(message));
      m_formEdit = before;
      m_form->setForm(m_formAnswer);
      m_form->showRefusal(triedValuesRefused(message));
      continue;
    }
    componentform::takeMoves(m_formEdit, answer);
    m_formAnswer = answer;
    m_form->setForm(answer);
    m_form->showResult(answer);
    QStringList values;
    for (auto it = m_formEdit.values.begin(); it != m_formEdit.values.end(); ++it) {
      values << QStringLiteral("%1 = %2").arg(
          it.key(), it.value().isString() ? it.value().toString() : forms::numberText(it.value().toDouble()));
    }
    const QString row = m_form->form().row;
    qInfo().noquote() << QStringLiteral("Library form tried: %1 (%2)")
                             .arg(values.isEmpty() ? QStringLiteral("the row's values") : values.join(QStringLiteral(", ")),
                                  row.isEmpty() ? QStringLiteral("no row") : QStringLiteral("row %1").arg(row));
    showRowDetails();
  }
}

QString LibraryBrowser::currentRow() const {
  return m_onCard ? m_startRow : m_withForm ? m_form->form().row : m_size->row();
}

void LibraryBrowser::showSizes() {
  m_size->setVisible(!m_onCard && !m_withForm);
  m_form->setVisible(!m_onCard && m_withForm);
}

QString LibraryBrowser::takeStartRow(const QJsonObject& item, const QJsonObject& table, const QString& linkedRow) {
  m_startRow.clear();
  m_startChosen = false;
  m_startOption.clear();
  if (!m_onCard) {
    return {};
  }
  QString line;
  const char* from = "";
  if (!linkedRow.isEmpty()) {
    m_startRow = linkedRow;
    line = tr("<p><b>Size from the link:</b> %1</p>");
    from = "the link";
  } else if (!linkedRowOf(item).isEmpty()) {
    return {}; // the link's size is not in this version: said, none in its place
  } else if (const PickerPart* tile = m_grid->currentPart(); tile != nullptr && !tile->config.isEmpty()) {
    m_startRow = tile->config;
    line = tr("<p><b>Size:</b> %1</p>");
    from = "the tile";
  } else if (const FoundRow found =
                 startRowOfSearch(table, m_search->text(), texts(item.value(QStringLiteral("found_rows"))));
             !found.row.isEmpty()) {
    m_startRow = found.row;
    line = tr("<p><b>Size from the search:</b> %1</p>");
    from = "the search";
    m_startOption = found.option;
  } else if (const QString starred = starredRow(table, PartFavourites::instance().starredParts(), str(item, "library"),
                                                str(item, "id"));
             !starred.isEmpty()) {
    m_startRow = starred;
    line = tr("<p><b>Size with a star:</b> %1</p>");
    from = "a star";
  } else {
    return {};
  }
  // A star is this person's default size, so a hole clicked still sizes it
  // (mitcad#6920); the others are chosen.
  m_startChosen = qstrcmp(from, "a star") != 0;
  qInfo().noquote() << QStringLiteral("Library browser start size %1 from %2").arg(m_startRow, QLatin1String(from));
  return line.arg(escaped(m_startRow));
}

void LibraryBrowser::showRowDetails() {
  const int index = currentIndex();
  const QString row = currentRow();
  m_regionNamed = regionStandard(row);
  if (m_onCard || index < 0 || index >= m_items.size() || m_shown.isEmpty()) {
    m_rowDetails->hide();
    setSupplierPartsCount(m_supplierButton, 0);
    return;
  }
  const QJsonObject item = m_items[index].toObject();
  const QJsonObject component = shownComponent(m_shown, str(item, "id"));
  RowDetailsRequest request;
  request.library = {{QStringLiteral("url"), str(item, "url")},
                     {QStringLiteral("id"), str(item, "library")},
                     {QStringLiteral("rev"), m_version->currentData().toString()},
                     {QStringLiteral("component"), str(item, "id")}};
  request.name = str(item, "name");
  request.row = row;
  request.standard = m_size->standard().isEmpty() || m_withForm ? m_regionNamed : m_size->standard();
  if (m_withForm) {
    request.values = m_formEdit.values;
  } else if (m_size->isOpen()) {
    request.values = m_size->parameters();
  }
  request.component = component;
  request.suppliers = shownSuppliers(m_shown, component);
  request.tableRow = m_size->filterRow(row);
  const RowDetails details = rowDetails(libraryCommand, request);
  if (details.configured.contains(QStringLiteral("modeled_threads"))) {
    offerThreads(details.configured); // the size's own
  } else {
    showThreadsNote();
  }
  if (!details.designation.isEmpty()) {
    m_rowDetails->setText(tr("<b>Designation:</b> %1").arg(escaped(details.designation)));
  }
  m_rowDetails->setVisible(!details.designation.isEmpty());
  // The articles behind a button that opens their table (mitcad#979).
  m_supplierRequest = details.supplier;
  setSupplierPartsCount(m_supplierButton, details.supplier.parts.size());
  if (!details.log.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Library browser %1").arg(details.log);
  }
}

void LibraryBrowser::placeVersion() {
  // With a form, its first row (ParameterForm::addLeadingRow); else with
  // the size's rows, in their label column (SizeChooser::alignLabelsWith).
  QWidget* holder = m_withForm ? m_versionInForm : m_versionHome;
  if (m_version->parentWidget() != holder) {
    const bool focused = m_version->hasFocus();
    holder->layout()->addWidget(m_version);
    m_version->show();
    if (focused) {
      m_version->setFocus();
    }
  }
  // The Part row (mitcad#2947) stays under it when the form holds Version.
  m_detailsForm->setRowVisible(m_versionHome, !m_withForm);
  m_versionRow->setVisible(!m_withForm || m_detailsForm->isRowVisible(m_part));
  if (m_withForm && m_form != nullptr) {
    // Its versions now: whether the row shows its value whole on its line
    // (mitcad#5566: a longer version was cut).
    m_form->relayout();
  }
}

void LibraryBrowser::fitDetails() {
  if (m_detailsArea == nullptr || m_detailsArea->widget() == nullptr) {
    return;
  }
  // The column never narrower than its page needs: nothing is cut at its
  // side, as its page scrolls only up and down.
  QWidget* page = m_detailsArea->widget();
  m_detailsArea->setMinimumWidth(page->minimumSizeHint().width() +
                                 m_detailsArea->verticalScrollBar()->sizeHint().width() +
                                 2 * m_detailsArea->frameWidth());
  splitDetails();
}

void LibraryBrowser::resizeEvent(QResizeEvent* event) {
  QDialog::resizeEvent(event);
  splitDetails();
}

void LibraryBrowser::showEvent(QShowEvent* event) {
  QDialog::showEvent(event);
  keepPrimaryWidth();
  splitDetails();
  if (!event->spontaneous() && !m_openedSize.isValid() && !testAttribute(Qt::WA_DontShowOnScreen)) {
    // With its real frame, known once the window is on the screen.
    QTimer::singleShot(0, this, &LibraryBrowser::settleOnScreen);
  }
}

void LibraryBrowser::openAtSize() {
  const QSize kept = QSettings().value(kWindowSize).toSize();
  m_sizeKept = kept.isValid() && !kept.isEmpty();
  // On its window's screen, over which QDialog centers it.
  const QRect room = screenRoomOf(parentWidget());
  resize(libraryWindowSize(room.isValid() ? room.size() : QSize(1280, 800), typicalWindowFrame(), kept));
}

void LibraryBrowser::settleOnScreen() {
  capWindowToScreen(this);
  keepWindowOnScreen(this);
  m_openedSize = size();
  qInfo().noquote() << QStringLiteral("Library browser window opened at %1x%2 (%3), %4 on a screen")
                           .arg(width())
                           .arg(height())
                           .arg(m_sizeKept ? QStringLiteral("kept size") : QStringLiteral("default size"),
                                screenRoomOf(this).contains(frameGeometry()) ? QStringLiteral("wholly")
                                                                            : QStringLiteral("not wholly"));
}

void LibraryBrowser::splitDetails() {
  if (m_split == nullptr || m_detailsArea == nullptr || m_splitDragged || m_split->count() < 2) {
    return;
  }
  const int across = m_split->width() - m_split->handleWidth();
  if (across <= 0) {
    return;
  }
  // The column's least (its page's, fitDetails) and what it adds to the
  // form: its scroll bar, its frame and its page's margins.
  const int least = std::max(m_detailsArea->minimumWidth(), m_detailsArea->minimumSizeHint().width());
  int extra = m_detailsArea->verticalScrollBar()->sizeHint().width() + 2 * m_detailsArea->frameWidth();
  if (const QWidget* page = m_detailsArea->widget(); page != nullptr && page->layout() != nullptr) {
    const QMargins margins = page->layout()->contentsMargins();
    extra += margins.left() + margins.right();
  }
  const int besideLeast = std::max(m_grid->minimumWidth(), m_grid->minimumSizeHint().width());
  const int column = m_onCard ? libraryDetailsWidth(across, least, extra, besideLeast)
                              : ParameterForm::columnBeside(across, least, extra, besideLeast);
  const QList<int> sizes{across - column, column};
  if (m_split->sizes() != sizes) {
    m_split->setSizes(sizes);
  }
  if (column != m_loggedSplit) {
    m_loggedSplit = column;
    qInfo().noquote() << QStringLiteral("Library browser details width %1 of %2").arg(column).arg(across);
  }
}

void LibraryBrowser::orderFields() {
  // Tab order: results, version, sizes or options, linked or copy, the
  // suppliers' articles (mitcad#979; after the choice of linked or copy, so
  // that the size's fields stay just before Linked), the buttons. The
  // Part row (mitcad#2947) follows the version; a Community component's
  // votes and Report… (mitcad#1962) come before it.
  QWidget* before = nullptr;
  for (QWidget* field : m_votes->fields()) {
    if (before != nullptr) {
      setTabOrder(before, field);
    }
    before = field;
  }
  setTabOrder(before, m_version);
  setTabOrder(m_version, m_part);
  QWidget* previous = m_part;
  const QList<QWidget*> fields = m_withForm ? m_form->focusOrder() : m_size->fields();
  for (QWidget* field : fields) {
    // The form's Version row is the drop-down itself (placeVersion).
    if (field == m_versionInForm || field == m_version) {
      continue;
    }
    setTabOrder(previous, field);
    previous = field;
  }
  setTabOrder(previous, m_link);
  setTabOrder(m_copy, m_modeledThreads);
  setTabOrder(m_modeledThreads, m_supplierButton);
}

void LibraryBrowser::offerThreads(const QJsonObject& answer) {
  if (m_onCard) {
    return; // Place Component's (mitcad#6923)
  }
  const bool offered = answer.value(QStringLiteral("modeled_threads")).isBool();
  const int index = currentIndex();
  const QJsonObject item = index >= 0 && index < m_items.size() ? m_items[index].toObject() : QJsonObject();
  const QString component = str(item, "id");
  const QString key = QStringLiteral("%1/%2").arg(str(item, "library"), component);
  if (!offered || key != m_threadsOf) {
    m_modeledThreads->setChecked(false);
  }
  m_threadsOf = key;
  m_modeledThreads->setVisible(offered);
  const QString logged =
      offered ? QStringLiteral("offered, %1").arg(m_modeledThreads->isChecked() ? QStringLiteral("on") : QStringLiteral("off"))
              : QStringLiteral("not offered");
  const QString line = QStringLiteral("Library browser modeled threads of %1: %2").arg(component, logged);
  if (line != m_loggedThreads) {
    m_loggedThreads = line;
    qInfo().noquote() << line;
  }
  showThreadsNote();
}

void LibraryBrowser::setThreadsPreview(std::shared_ptr<ModeledThreadsPreview> threads) {
  m_threadsPreview = std::move(threads);
  if (m_threadsPreview) {
    connect(m_threadsPreview.get(), &ModeledThreadsPreview::landed, this, &LibraryBrowser::showThreadsNote);
    connect(m_part, &QComboBox::currentIndexChanged, this, [this] { showThreadsNote(); });
    connect(m_link, &QRadioButton::toggled, this, [this] { showThreadsNote(); });
  }
  showThreadsNote();
}

void LibraryBrowser::showThreadsNote() {
  if (!m_threadsPreview) {
    return;
  }
  const int index = currentIndex();
  // Hidden while not offered (isHidden: also in a dialog not shown yet).
  const bool asked = !m_modeledThreads->isHidden() && m_modeledThreads->isChecked() && index >= 0 &&
                     index < m_items.size();
  if (!asked) {
    m_threadsPreview->stop();
    m_threadsNote->say(QString());
    return;
  }
  const QJsonObject item = m_items[index].toObject();
  QJsonObject library{{QStringLiteral("id"), str(item, "library")},
                      {QStringLiteral("url"), str(item, "url")},
                      {QStringLiteral("rev"), m_version->currentData().toString()},
                      {QStringLiteral("component"), str(item, "id")}};
  // As Insert chooses them.
  const QString row = m_withForm ? componentform::insertConfig(m_formEdit, m_form->form()) : m_size->row();
  const QJsonObject parameters =
      m_withForm ? componentform::insertParameters(m_formEdit, m_form->form()) : m_size->parameters();
  if (!row.isEmpty()) {
    library.insert(QStringLiteral("config"), row);
  }
  // One part alone (mitcad#2947); a copy takes the whole design.
  if (const QString part = m_part->currentData().toString(); m_link->isChecked() && !part.isEmpty()) {
    library.insert(QStringLiteral("part"), part);
  }
  QJsonObject fields{{QStringLiteral("library"), library}};
  if (!parameters.isEmpty()) {
    fields.insert(QStringLiteral("parameters"), parameters);
  }
  const QByteArray key = compactJson(fields);
  const std::shared_ptr<const ModeledThreadsPreview::Made> made = m_threadsPreview->made(key);
  if (!made) {
    m_threadsPreview->ask(key, fields, gp_Trsf(), false);
    return;
  }
  const QString kept = made->error.isEmpty() ? keptThreadsText(made->kept) : modelMessage(made->error);
  if (m_threadsNote->say(kept)) {
    qInfo().noquote() << QStringLiteral("Library browser threads: %1")
                             .arg(kept.isEmpty() ? QStringLiteral("none stays cosmetic") : logname::text(kept));
  }
}

void LibraryBrowser::showParts(const QJsonObject& component) {
  // The part chosen before is kept while this version still has it.
  const QString kept = m_part->currentData().toString();
  const QVector<DesignPartInfo> parts = designPartsOf(component.value(QStringLiteral("parts")));
  {
    const QSignalBlocker blocker(m_part);
    m_part->clear();
    if (!parts.isEmpty()) {
      m_part->addItem(tr("All parts"), QString());
      for (const DesignPartInfo& part : parts) {
        m_part->addItem(part.name, part.id);
      }
      m_part->setCurrentIndex(std::max(0, m_part->findData(kept)));
    }
  }
  m_detailsForm->setRowVisible(m_part, !parts.isEmpty());
  placeVersion();
  partsEnabled();
  if (!parts.isEmpty()) {
    QStringList names;
    for (const DesignPartInfo& part : parts) {
      names << QStringLiteral("%1 (%2)").arg(part.name, part.frames.join(QStringLiteral(", ")));
    }
    qInfo().noquote() << QStringLiteral("Library browser parts of %1: %2; chosen %3")
                             .arg(str(component, "id"), names.join(QStringLiteral(", ")), m_part->currentText());
  }
}

void LibraryBrowser::partsEnabled() {
  const bool linked = m_link->isChecked();
  m_part->setEnabled(linked);
  m_part->setToolTip(linked ? tr("Insert every part of the design, or one part alone")
                            : tr("A copy takes the whole design; choose Linked to insert one part"));
}

void LibraryBrowser::getCommunityLibrary(const QJsonObject& item) {
  if (busy() || !communityOn()) {
    return;
  }
  const QString library = str(item, "library");
  const QString name = str(item, "library_name").isEmpty() ? library : str(item, "library_name");
  // The version chosen in the details, else the catalogue's (its current).
  const QString version = chosenCloudVersion(item);
  const cloudlibrary::LibraryVersion known = cloudlibrary::versionNamed(cloudVersions(library), version);
  const qint64 size = known.sizeBytes;
  // Its files need an account and count against MitCad Cloud's daily
  // downloads (mitcad#2776).
  if (!m_cloud->hasAccount()) {
    qInfo().noquote() << QStringLiteral("Library browser: getting %1 needs a sign-in").arg(library);
    if (sheetQuestion(this, tr("Download Library"), signInQuestion(known)) != QMessageBox::Yes) {
      return;
    }
    m_cloud->signIn();
    if (!m_cloud->hasAccount()) {
      return;
    }
    m_cloud->askSubscriberLibraries();
    if (!known.fetchable) {
      // What the account's subscription opens is asked anew (mitcad#6093).
      m_cloudVersions.remove(library);
      select();
      return;
    }
  }
  const QString what = size > 0 ? tr("%1 %2 (%3)").arg(name, version, cloudlibrary::sizeText(size))
                                : tr("%1 %2").arg(name, version);
  // No question (mitcad#6917): the button says Download and the details name
  // the size. A version that needs a subscription (mitcad#6093): the
  // service, which alone knows the account's, refuses it before anything is
  // downloaded, or gives it when the subscription has started since.
  m_fetching = true;
  busyBegins();
  m_versionRow->hide();
  showVotesOf({});
  m_details->setText(tr("<h3>%1</h3><p>Downloading %2 from MitCad Cloud…</p>")
                         .arg(escaped(str(item, "name")), escaped(what)));
  qInfo().noquote() << QStringLiteral("Library browser: getting %1 %2 from the Community library").arg(library, version);
  const QPointer<LibraryBrowser> self = this;
  m_cloud->command(
      cloudlibrary::fetchCommand(m_cloud->service(), library, version, librariesDirectory()),
      [self, item, library, name](const QJsonObject& answer) {
        if (self == nullptr) {
          return;
        }
        self->m_fetching = false;
        const QString error = cloudlibrary::fetchErrorText(answer, self->m_subscribersShown);
        if (!error.isEmpty()) {
          qInfo().noquote() << QStringLiteral("Library browser: getting %1 failed: %2")
                                   .arg(library, logname::text(error));
          if (cloudlibrary::needsSubscription(answer)) {
            // The list may be from before the subscription ended.
            self->m_cloudVersions.remove(library);
          }
          if (std::exchange(self->m_subscriberStale, false)) {
            self->refresh();
          } else {
            self->select();
          }
          self->busyEnds();
          sheetWarning(self, tr("Download Library"), tr("Could not download %1: %2").arg(name, error));
          return;
        }
        qInfo().noquote() << QStringLiteral("Library browser got %1 %2 from the Community library%3")
                                 .arg(library, str(answer, "version"),
                                      answer.value(QStringLiteral("cached")).toBool() ? QStringLiteral(" (cached)")
                                                                                     : QString());
        // Its groups came with it.
        if (answer.value(QStringLiteral("placed")).toBool()) {
          self->m_placementsAsked.insert(library);
        }
        // Listed now as an installed library: the same search and filters,
        // the component selected as an installed one, at the version got.
        self->refresh();
        const QString fetchedId = str(answer, "library").isEmpty() ? library : str(answer, "library");
        const QJsonObject wanted{{QStringLiteral("library"), fetchedId},
                                 {QStringLiteral("id"), str(item, "id")},
                                 {QStringLiteral("url"), str(answer, "url")}};
        if (!self->selectFetched(wanted)) {
          qInfo().noquote() << QStringLiteral("Library browser fetched %1, but %1/%2 is not listed")
                                   .arg(fetchedId, str(item, "id"));
          self->busyEnds();
          if (str(answer, "version") != str(item, "version")) {
            // An older version than the catalogue's, which lacks it
            // (mitcad#7272).
            sheetInformation(self, tr("Download Library"),
                             tr("%1 %2 does not have %3.").arg(name, str(answer, "version"), str(item, "name")));
          }
          return;
        }
        // Once its versions are read: the one got, and then the button.
        self->m_reader->whenSettled([browser = self.data(), key = self->m_grid->currentKey(), rev = str(answer, "rev")] {
          const int at = browser->m_version->findData(rev);
          if (browser->m_grid->currentKey() == key && at >= 0 && at != browser->m_version->currentIndex()) {
            browser->m_version->setCurrentIndex(at);
          }
          browser->m_reader->whenSettled([browser] { browser->busyEnds(); });
        });
      });
}

bool LibraryBrowser::selectFetched(const QJsonObject& wanted) {
  // The fetched library's component of the same id: by its key (the same
  // URL), else by its library's id (a source that redirects), else by its
  // library's address (a Community library whose manifest names another
  // id, mitcad#4070).
  QJsonObject as = wanted;
  as.insert(QStringLiteral("item"), QStringLiteral("component"));
  QString key = itemKey(as);
  if (!m_keys.contains(key)) {
    key.clear();
    for (const QJsonValue& value : m_items) {
      const QJsonObject item = value.toObject();
      if (str(item, "item") == QLatin1String("component") && str(item, "library") == str(wanted, "library") &&
          str(item, "id") == str(wanted, "id")) {
        key = itemKey(item);
        break;
      }
    }
  }
  if (key.isEmpty() && !str(wanted, "url").isEmpty()) {
    for (const QJsonValue& value : m_items) {
      const QJsonObject item = value.toObject();
      if (str(item, "item") == QLatin1String("component") &&
          repositoryKey(str(item, "url")) == repositoryKey(str(wanted, "url")) && str(item, "id") == str(wanted, "id")) {
        key = itemKey(item);
        break;
      }
    }
  }
  if (key.isEmpty()) {
    return false;
  }
  if (m_grid->shownKeys().contains(key)) {
    if (key != m_grid->currentKey()) {
      m_grid->setCurrent(key, true);
    }
  } else if (m_grid->reveal(key, true)) {
    // In another group: All components shows it; reveal signals nothing.
    // The library fetched may say units or a region that its card did not.
    select();
  } else {
    return false;
  }
  qInfo().noquote() << QStringLiteral("Library browser fetched %1: selected %1/%2")
                           .arg(str(wanted, "library"), str(wanted, "id"));
  return true;
}

// Update while it runs (updateLibraries).
struct LibraryBrowser::LibraryUpdate {
  // A Community library on this computer.
  struct Library {
    QString id;
    QString name;
    QJsonArray kept;     // its versions on this computer
    bool closed = false; // for subscribers (mitcad#6093)
    QList<cloudlibrary::LibraryVersion> versions; // MitCad Cloud's
    QString error;                                // why they were not read
  };
  struct Wanted {
    QString id;
    QString name;
    QString version;
  };
  QList<Library> libraries;
  qsizetype unread = 0; // libraries whose versions are asked for now
  QList<Wanted> wanted;
  qsizetype next = 0; // the one of them downloaded now
  bool signInAsked = false;
  bool canceled = false;
  std::function<void()> cancelDownload;
  QPointer<QProgressDialog> progress;
  cloudlibrary::UpdateReport report;
};

void LibraryBrowser::updateLibraries() {
  if (busy()) {
    return;
  }
  // Only when asked (the button): parts already in a design keep their
  // versions.
  const QStringList urls = LibrarySettings::load().enabledUrls();
  qInfo().noquote() << QStringLiteral("Library browser update: %1 enabled source(s)").arg(urls.size());
  // The listed Community components' pictures asked again (mitcad#4684):
  // only a changed one is downloaded, and shown at once.
  askPreviews(true);
  // The Community libraries on this computer (mitcad#4192) are no sources:
  // MitCad Cloud is asked for their versions (checkCommunityLibraries).
  const auto run = std::make_shared<LibraryUpdate>();
  QHash<QString, QStringList> before; // the versions fetched, by repository
  for (const QJsonValue& value : command("library_list").value(QStringLiteral("libraries")).toArray()) {
    const QJsonObject library = value.toObject();
    const QString url = str(library, "url");
    const QJsonArray versions = library.value(QStringLiteral("versions")).toArray();
    for (const QJsonValue& version : versions) {
      before[repositoryKey(url)] << versionText(version.toObject());
    }
    const QString id = communityOn() ? cloudlibrary::libraryOfAddress(m_cloud->service(), url) : QString();
    if (id.isEmpty() || library.value(QStringLiteral("removed")).toBool()) {
      continue;
    }
    LibraryUpdate::Library got;
    got.id = id;
    got.name = str(library, "name").isEmpty() ? id : str(library, "name");
    got.kept = versions;
    got.closed = !cloudlibrary::accessBadge(str(library, "access")).isEmpty();
    run->libraries.append(got);
  }
  if (urls.isEmpty() && run->libraries.isEmpty()) {
    if (communityOn()) {
      readCatalogueAgain();
    }
    sheetInformation(this, tr("Update"), tr("No library source is enabled. Add or enable sources in Library Sources…"));
    return;
  }
  m_libraryUpdate = run;
  busyBegins();
  if (!urls.isEmpty()) {
    const QPointer<LibraryBrowser> self = this;
    const QList<QJsonObject> answers = fetchLibraries(this, urls, &run->canceled);
    if (self == nullptr) {
      return;
    }
    for (qsizetype i = 0; i < answers.size(); ++i) {
      const QString& url = urls.at(i);
      const QJsonObject& answer = answers.at(i);
      const QString error = errorOf(answer);
      if (!error.isEmpty()) {
        // A fetch the user canceled is no failure.
        if (cloudErrorClass(answer) != QLatin1String("cancelled")) {
          run->report.failed << qMakePair(url, error);
        }
        continue;
      }
      // What a newer version waits for (mitcad#7272): it is not used, so it
      // is no update.
      const QString needs = cloudlibrary::needsMitcadOf(answer);
      const QString waits = needs.isEmpty() ? cloudlibrary::newerNeedsMitcadOf(answer) : needs;
      if (!waits.isEmpty()) {
        run->report.waiting << waits;
      }
      // The newest version that was not here before (they come newest
      // first).
      const QStringList had = before.value(repositoryKey(url));
      for (const QJsonValue& version : answer.value(QStringLiteral("versions")).toArray()) {
        if (!cloudlibrary::needsMitcadOf(version.toObject()).isEmpty()) {
          continue;
        }
        const QString text = versionText(version.toObject());
        if (!text.isEmpty() && !had.contains(text)) {
          run->report.updated << qMakePair(str(answer, "name").isEmpty() ? url : str(answer, "name"),
                                           cloudlibrary::versionOfLabel(text.section(QLatin1Char(' '), 0, 0)));
          break;
        }
      }
    }
    qInfo().noquote() << QStringLiteral("Library fetch of %1 source(s): %2 failed")
                             .arg(urls.size())
                             .arg(run->report.failed.size());
    refresh();
  }
  if (run->canceled || !communityOn()) {
    finishUpdate();
    return;
  }
  readCatalogueAgain();
  checkCommunityLibraries();
}

void LibraryBrowser::readCatalogueAgain() {
  // The catalogue read again: its answer lists the Community components
  // anew (askCommunity), and each library's versions are asked again.
  m_catalogue.clear();
  m_catalogued.clear();
  m_catalogueAsked.clear();
  m_cloudVersions.clear();
  // The tiles keep the pictures they show while the versions are read again
  // (m_versionsRead); then a newer version's are asked, and those shown are
  // asked again as the other Community pictures are (mitcad#6793).
  m_tileVersionsAsked.clear();
  m_picturesAsked.clear();
  m_picturesAgain = true;
  m_votes->forget();
  m_placementsAsked.clear();
  m_countsOf.clear();
  m_choiceCounted = true;
  m_cloud->askSubscriberLibraries();
  followChoice();
  askCommunity();
}

void LibraryBrowser::checkCommunityLibraries() {
  const std::shared_ptr<LibraryUpdate> run = m_libraryUpdate;
  // The groups of the libraries on this computer (mitcad#6930).
  QStringList ids;
  for (const LibraryUpdate::Library& library : std::as_const(run->libraries)) {
    ids << library.id;
  }
  askPlacements(ids);
  qInfo().noquote() << QStringLiteral("Library browser update: Community libraries to check: %1")
                           .arg(run->libraries.size());
  if (run->libraries.isEmpty()) {
    finishUpdate();
    return;
  }
  run->unread = run->libraries.size();
  if (!showUpdateProgress(tr("Looking for newer versions of the Community libraries…"), 0, 0)) {
    return;
  }
  const QPointer<LibraryBrowser> self = this;
  for (qsizetype i = 0; i < run->libraries.size(); ++i) {
    const QString id = run->libraries.at(i).id;
    m_versionsAsked.insert(id);
    m_tileVersionsAsked.insert(id);
    m_cloud->command(cloudlibrary::infoCommand(m_cloud->service(), id, librariesDirectory()),
                     [self, run, i](const QJsonObject& answer) {
      if (self == nullptr) {
        return;
      }
      LibraryUpdate::Library& library = run->libraries[i];
      self->m_versionsAsked.remove(library.id);
      library.error = cloudlibrary::errorText(answer);
      if (library.error.isEmpty() || (library.closed && cloudlibrary::notOffered(answer))) {
        library.error.clear();
        library.versions = cloudlibrary::readVersions(answer);
        self->learnVersions(library.id, answer);
      } else {
        qInfo().noquote() << QStringLiteral("Library browser update: %1 not checked: %2")
                                 .arg(library.id, logname::text(library.error));
      }
      // Every library answered, unless Cancel ended Update meanwhile.
      if (--run->unread == 0 && self->m_libraryUpdate == run) {
        self->planCommunityUpdate();
      }
    });
  }
}

void LibraryBrowser::planCommunityUpdate() {
  const std::shared_ptr<LibraryUpdate> run = m_libraryUpdate;
  if (run->canceled) {
    finishUpdate();
    return;
  }
  run->wanted.clear();
  QList<QPair<QString, QString>> failed;
  QStringList newer;
  QStringList waiting; // for a newer MitCad (mitcad#7272): not asked for
  QString closedAccess;
  for (const LibraryUpdate::Library& library : std::as_const(run->libraries)) {
    if (!library.error.isEmpty()) {
      failed << qMakePair(library.name, library.error);
      continue;
    }
    const cloudlibrary::NewerVersions found = cloudlibrary::newerVersions(
        library.kept, cloudlibrary::shownVersions(library.versions, m_subscribersShown));
    if (!found.get.isEmpty()) {
      run->wanted.append({library.id, library.name, found.get});
      newer << tr("%1 %2").arg(library.name, found.get);
    }
    // One for subscribers is not asked for (mitcad#6093), but named with
    // what it needs.
    if (!found.closed.version.isEmpty()) {
      closedAccess = found.closed.access;
      newer << tr("%1 %2").arg(library.name, cloudlibrary::versionLabel(found.closed));
      failed << qMakePair(tr("%1 %2").arg(library.name, found.closed.version),
                          cloudlibrary::subscriptionText(found.closed.access));
    }
    if (!found.waiting.version.isEmpty()) {
      waiting << cloudlibrary::newerNeedsMitcadText(library.name, found.waiting.needsMitcad);
      qInfo().noquote() << QStringLiteral("Library browser update: %1 %2 needs MitCad %3, not downloaded")
                               .arg(library.id, found.waiting.version, found.waiting.needsMitcad);
    }
    const QString newest = found.closed.version.isEmpty() ? found.get : found.closed.version;
    if (!newest.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Library browser update: %1 has a newer version %2 in the Community library")
                               .arg(library.id, newest);
    }
  }
  qInfo().noquote() << QStringLiteral("Library browser update: Community libraries with a newer version: %1")
                           .arg(newer.isEmpty() ? QStringLiteral("none") : newer.join(QStringLiteral(", ")));
  if (!newer.isEmpty() && !m_cloud->hasAccount()) {
    // Asked once for all of them; what the account may download is read
    // anew then.
    if (!std::exchange(run->signInAsked, true)) {
      qInfo().noquote() << QStringLiteral("Library browser update: a newer version needs a sign-in");
      endUpdateProgress(*run); // not over the question
      cloudlibrary::LibraryVersion wanted;
      if (run->wanted.isEmpty()) {
        wanted.fetchable = false;
        wanted.access = closedAccess;
      }
      const QPointer<LibraryBrowser> self = this;
      const bool yes = sheetQuestion(this, tr("Update"), signInQuestion(wanted)) == QMessageBox::Yes;
      if (self == nullptr) {
        return;
      }
      if (yes) {
        m_cloud->signIn();
        if (self == nullptr) {
          return;
        }
      }
      if (m_cloud->hasAccount()) {
        m_cloud->askSubscriberLibraries();
        checkCommunityLibraries();
        return;
      }
    }
    run->report.signedOut = true;
    run->report.left = newer;
    run->report.waiting << waiting;
    // What needs a subscription is among those not downloaded already.
    for (const LibraryUpdate::Library& library : std::as_const(run->libraries)) {
      if (!library.error.isEmpty()) {
        run->report.failed << qMakePair(library.name, library.error);
      }
    }
    finishUpdate();
    return;
  }
  run->report.failed << failed;
  run->report.waiting << waiting;
  downloadNextLibrary();
}

void LibraryBrowser::downloadNextLibrary() {
  const std::shared_ptr<LibraryUpdate> run = m_libraryUpdate;
  // Those not downloaded when Update stops here.
  const auto leaveRest = [run] {
    for (qsizetype i = run->next; i < run->wanted.size(); ++i) {
      run->report.left << tr("%1 %2").arg(run->wanted.at(i).name, run->wanted.at(i).version);
    }
  };
  if (run->next >= run->wanted.size()) {
    finishUpdate();
    return;
  }
  const LibraryUpdate::Wanted wanted = run->wanted.at(run->next);
  const int total = static_cast<int>(run->wanted.size());
  const int at = static_cast<int>(run->next);
  const QString text = total > 1 ? tr("Downloading %1 %2 from MitCad Cloud (%3 of %4)…")
                                       .arg(wanted.name, wanted.version, QString::number(at + 1), QString::number(total))
                                 : tr("Downloading %1 %2 from MitCad Cloud…").arg(wanted.name, wanted.version);
  // A single one has no steps to show: its bar only moves.
  if (!run->canceled && !showUpdateProgress(text, at, total > 1 ? total : 0)) {
    return;
  }
  if (run->canceled) {
    leaveRest();
    finishUpdate();
    return;
  }
  qInfo().noquote() << QStringLiteral("Library browser update: getting %1 %2 from the Community library")
                           .arg(wanted.id, wanted.version);
  const QPointer<LibraryBrowser> self = this;
  run->cancelDownload = m_cloud->cancellable(
      cloudlibrary::fetchCommand(m_cloud->service(), wanted.id, wanted.version, librariesDirectory()),
      [self, run, wanted, leaveRest](const QJsonObject& answer) {
        if (self == nullptr || self->m_libraryUpdate != run) {
          return;
        }
        run->cancelDownload = {};
        const QString what = tr("%1 %2").arg(wanted.name, wanted.version);
        const QString error = cloudlibrary::fetchErrorText(answer, self->m_subscribersShown);
        if (error.isEmpty()) {
          qInfo().noquote() << QStringLiteral("Library browser update: got %1 %2 from the Community library")
                                   .arg(wanted.id, wanted.version);
          run->report.updated << qMakePair(wanted.name, wanted.version);
          ++run->next;
        } else if (cloudErrorClass(answer) == QLatin1String("cancelled")) {
          run->canceled = true;
        } else {
          qInfo().noquote() << QStringLiteral("Library browser update: getting %1 %2 failed: %3")
                                   .arg(wanted.id, wanted.version, logname::text(error));
          if (cloudlibrary::dailyDownloadsUsedUp(answer)) {
            // The others would be refused too.
            run->report.limit = error;
            leaveRest();
            self->finishUpdate();
            return;
          }
          if (cloudlibrary::needsSubscription(answer)) {
            // The list may be from before the subscription ended.
            self->m_cloudVersions.remove(wanted.id);
          }
          run->report.failed << qMakePair(what, error);
          ++run->next;
        }
        self->downloadNextLibrary();
      });
}

bool LibraryBrowser::showUpdateProgress(const QString& text, int value, int maximum) {
  const std::shared_ptr<LibraryUpdate> run = m_libraryUpdate;
  if (run->progress == nullptr) {
    auto* progress = new QProgressDialog(text, tr("Cancel"), 0, maximum, this);
    progress->setWindowTitle(tr("Update Libraries"));
    // This window waits, as while the sources are fetched (fetchLibraries).
    progress->setWindowModality(Qt::WindowModal);
    prepareProgressDialog(progress);
    progress->setMinimumDuration(300);
    progress->setAutoClose(false);
    progress->setAutoReset(false);
    connect(progress, &QProgressDialog::canceled, this, &LibraryBrowser::cancelUpdate);
    run->progress = progress;
  }
  run->progress->setLabelText(text);
  run->progress->setMaximum(maximum);
  // Handles events once it is shown: Cancel, or an answer, may end Update.
  const QPointer<LibraryBrowser> self = this;
  run->progress->setValue(value);
  return self != nullptr && m_libraryUpdate == run;
}

void LibraryBrowser::endUpdateProgress(LibraryUpdate& run) {
  QProgressDialog* progress = run.progress.data();
  if (progress == nullptr) {
    return;
  }
  run.progress.clear();
  progress->disconnect(this);
  // Stops its timer too, which would show it later. Not deleted at once:
  // this may run in its own setValue.
  progress->reset();
  progress->hide();
  progress->deleteLater();
}

void LibraryBrowser::cancelUpdate() {
  const std::shared_ptr<LibraryUpdate> run = m_libraryUpdate;
  if (run == nullptr || run->canceled) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Library browser update: canceled");
  run->canceled = true;
  if (run->cancelDownload) {
    // Its answer ends Update; what came before stays.
    run->cancelDownload();
    return;
  }
  // Nothing is downloaded yet: the versions still asked for are not waited
  // for. After the progress window's own handling of Cancel.
  QTimer::singleShot(0, this, [this, run] {
    if (m_libraryUpdate == run && !run->cancelDownload) {
      finishUpdate();
    }
  });
}

void LibraryBrowser::finishUpdate() {
  const std::shared_ptr<LibraryUpdate> run = std::exchange(m_libraryUpdate, nullptr);
  if (run == nullptr) {
    return;
  }
  run->report.canceled = run->canceled;
  endUpdateProgress(*run);
  // The versions got and read: the selected component at the newest, unless
  // another was chosen by hand (m_chosenVersion).
  if (communityOn()) {
    refresh();
  }
  busyEnds();
  const QString text = cloudlibrary::updateReportText(run->report);
  qInfo().noquote() << QStringLiteral("Library browser update report: %1").arg(logname::text(text.simplified()));
  if (run->report.fine()) {
    sheetInformation(this, tr("Update"), text);
  } else {
    sheetWarning(this, tr("Update"), text);
  }
}

void LibraryBrowser::refresh() {
  // The search again, keeping the selected item when it is still listed.
  QString kept;
  const int row = currentIndex();
  if (row >= 0 && row < m_items.size()) {
    kept = itemKey(m_items[row].toObject());
  }
  const int scrolled = m_grid->scrolled();
  // The search selects the first tile meanwhile, which forgets it.
  const ChosenVersion chosen = m_chosenVersion;
  // A library got meanwhile has other versions on this computer.
  m_keptVersions.clear();
  m_reader->forget();
  m_formsRead.clear();
  m_groupsHere.reset();
  search();
  if (kept.isEmpty()) {
    return;
  }
  // Kept when the grid still shows it (its group and filters).
  if (m_grid->shownKeys().contains(kept)) {
    m_chosenVersion = chosen;
    if (kept != m_grid->currentKey()) {
      m_grid->setCurrent(kept, true);
    }
    m_grid->scrollBack(scrolled);
    qInfo().noquote() << QStringLiteral("Library browser kept the selection %1").arg(kept);
  }
}

QString LibraryBrowser::itemKey(const QJsonObject& item) {
  return QStringList{str(item, "item"), normalUrl(str(item, "url")), str(item, "library"), str(item, "id")}.join(
      QLatin1Char('|'));
}

void LibraryBrowser::insert() {
  const int row = currentIndex();
  if (row < 0 || row >= m_items.size() || busy() || !m_primary->isEnabled()) {
    return;
  }
  // Download (mitcad#6917): got first, then configured (mitcad#4070), never
  // placed with its defaults; Insert places it.
  if (const QJsonObject wanted = itemToDownload(); !wanted.isEmpty()) {
    getCommunityLibrary(wanted);
    return;
  }
  const QJsonObject item = m_items[row].toObject();
  if (str(item, "item") != QLatin1String("component")) {
    return;
  }
  LibraryChoice choice;
  choice.library = str(item, "library");
  choice.url = str(item, "url");
  choice.rev = m_version->currentData().toString();
  choice.version = m_version->currentText();
  choice.component = str(item, "id");
  choice.name = str(item, "name");
  choice.license = item.value(QStringLiteral("license")).toString();
  choice.link = m_link->isChecked();
  const QJsonObject component = shownComponent(m_shown, choice.component);
  if (component.isEmpty()) {
    return; // not what is shown
  }
  if (m_onCard) {
    // Its size and options are chosen on Place Component's card
    // (mitcad#6923), which starts on the size that came with the choice.
    choice.config = m_startRow;
    if (m_startChosen) {
      // The card leaves it as it is when a hole is clicked (mitcad#6920).
      if (m_startOption.isEmpty()) {
        choice.byHand << QString::fromLatin1(kRowByName)
                      << tableOptions(component.value(QStringLiteral("configurations")).toObject());
      } else {
        // The search named only this one ("M5"): the rest is still open.
        choice.byHand << m_startOption;
      }
    }
    choice.entry = component;
    choice.suppliers = shownSuppliers(m_shown, component);
    // A size that came is shown whatever supplier the grid's filter names.
    choice.supplierFilter = m_startRow.isEmpty() ? m_grid->supplierFilter() : QString();
    // A library whose index was written before it kept the threads answers
    // with the design itself.
    const QJsonObject threads = component.value(QStringLiteral("threads")).isNull()
                                    ? command("library_configure", {{QStringLiteral("url"), choice.url},
                                                                    {QStringLiteral("id"), choice.library},
                                                                    {QStringLiteral("rev"), choice.rev},
                                                                    {QStringLiteral("component"), choice.component}})
                                    : component;
    choice.offersThreads = threads.value(QStringLiteral("modeled_threads")).isBool();
  } else {
    choice.config = m_size->row();
    // An open table: the options chosen (mitcad#810), the row their
    // combination matches as `config`, else none.
    choice.parameters = m_size->parameters();
    // The designation follows the Standard filter (mitcad#949), else the
    // region of the grid's (mitcad#7833).
    choice.standard = m_size->standard().isEmpty() ? regionStandard(m_size->row()) : m_size->standard();
    if (m_withForm) {
      // A form's values (mitcad#2691): as constants of their fields, with the
      // row they match, else the row chosen on it. A field typed in and
      // Insert pressed at once: its edit first.
      if (QWidget* focused = focusWidget(); focused != nullptr && m_form->isAncestorOf(focused)) {
        focused->clearFocus();
      }
      takeFormEdits();
      choice.config = componentform::insertConfig(m_formEdit, m_form->form());
      choice.parameters = componentform::insertParameters(m_formEdit, m_form->form());
      choice.standard = regionStandard(m_form->form().row);
    }
    // Hidden while not offered (isHidden: also in a dialog not shown yet).
    choice.offersThreads = !m_modeledThreads->isHidden();
    choice.modeledThreads = choice.offersThreads && m_modeledThreads->isChecked();
  }
  // Its mount frames at the version shown (mitcad#525).
  choice.mounts = component.value(QStringLiteral("mounts")).toArray();
  // One part alone (mitcad#2947): its id, and only its own frames. A copy
  // takes the whole design.
  const QString part = m_part->currentData().toString();
  if (choice.link && !part.isEmpty()) {
    for (const DesignPartInfo& info : designPartsOf(component.value(QStringLiteral("parts")))) {
      if (info.id == part) {
        choice.part = info.id;
        choice.partName = info.name;
        choice.mounts = partMounts(choice.mounts, info);
      }
    }
  }
  m_choice = choice;
  if (choice.part.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Part picker chose %1/%2").arg(choice.library, choice.component);
  } else {
    qInfo().noquote() << QStringLiteral("Part picker chose %1/%2, the part %3 alone")
                             .arg(choice.library, choice.component, choice.part);
  }
  accept();
}

// ---------------------------------------------------------------------------
// LibraryPartsDialog

LibraryPartsDialog::LibraryPartsDialog(const QJsonArray& parts, const QJsonArray& list, QWidget* parent)
    : QDialog(parent) {
  setWindowTitle(tr("Components in This Design")); // as its command (mitcad#1250)
  resize(900, 560);
  auto* layout = new QVBoxLayout(this);
  auto* tabs = new QTabWidget;
  layout->addWidget(tabs, 1);

  auto* partsPage = new QWidget;
  auto* page = new QVBoxLayout(partsPage);
  auto* intro = new QLabel(tr("Each component keeps the library version chosen for it, also when the library has moved on. "
                              "Choose another version or configuration row and Update; nothing changes on its own."));
  intro->setWordWrap(true);
  page->addWidget(intro);
  m_table = new QTableWidget(0, 6);
  m_table->setObjectName(QStringLiteral("libraryParts"));
  // The component's configuration row (docs/ui-conventions.md,
  // Configurations): one column for components of open tables, whose rows
  // are presets, and of closed ones, whose rows are rows, so the term that
  // names both, Configuration row.
  m_table->setHorizontalHeaderLabels(
      {tr("Component"), tr("Library"), tr("Version"), tr("Configuration Row"), tr("License"), tr("Status")});
  m_table->horizontalHeader()->setSectionResizeMode(5, QHeaderView::Stretch);
  m_table->setSelectionBehavior(QAbstractItemView::SelectRows);
  m_table->setSelectionMode(QAbstractItemView::SingleSelection);
  m_table->setEditTriggers(QAbstractItemView::NoEditTriggers);
  mac::styleListTable(m_table);
  page->addWidget(m_table, 1);
  auto* editor = new QFormLayout;
  m_version = new QComboBox;
  m_version->setObjectName(QStringLiteral("libraryPartVersion"));
  editor->addRow(tr("&Version:"), m_version);
  page->addLayout(editor);
  m_size = new SizeChooser;
  // Version, the filters and the size's rows in one label column (mitcad#1007).
  m_size->alignLabelsWith(editor);
  page->addWidget(m_size);
  // The chosen part's suppliers' articles (mitcad#949) behind a button that
  // opens their table (mitcad#979).
  m_supplierButton = makeSupplierPartsButton();
  page->addWidget(m_supplierButton, 0, Qt::AlignLeft);
  connect(m_supplierButton, &QPushButton::clicked, this, [this] {
    m_supplierRequest.firstSupplier = m_size->rowFilter().supplier;
    showSupplierParts(this, m_supplierRequest);
  });
  m_changes = new QPlainTextEdit;
  m_changes->setReadOnly(true);
  m_changes->setPlaceholderText(tr("Show Changes lists what an update changes."));
  m_changes->setMaximumHeight(140);
  page->addWidget(m_changes);
  auto* row = new QDialogButtonBox;
  auto* check = new QPushButton(tr("Check for &Newer Versions"));
  check->setToolTip(tr("Fetches the libraries these components come from; nothing changes until you update"));
  m_newest = new QPushButton(tr("C&hoose Newest for All"));
  m_newest->setObjectName(QStringLiteral("libraryPartsNewest"));
  m_get = new QPushButton(tr("&Get Missing Libraries"));
  auto* show = new QPushButton(tr("&Show Changes"));
  m_update = new QPushButton(tr("&Update"));
  row->addButton(check, QDialogButtonBox::ResetRole);
  row->addButton(m_newest, QDialogButtonBox::ResetRole);
  row->addButton(m_get, QDialogButtonBox::ActionRole);
  row->addButton(show, QDialogButtonBox::ActionRole);
  row->addButton(m_update, QDialogButtonBox::AcceptRole);
  mac::styleDialogButtons(row, m_update);
  page->addWidget(row);
  tabs->addTab(partsPage, tr("Library Components"));

  auto* listPage = new QWidget;
  auto* listLayout = new QVBoxLayout(listPage);
  // The articles' product links in the region chosen in Preferences
  // (mitcad#950): a column Product Pages when a row has any.
  const QJsonArray rows = rowsWithProductLinks(list);
  const bool linked = std::any_of(rows.cbegin(), rows.cend(),
                                  [](const QJsonValue& row) { return !productUrls(row.toObject()).isEmpty(); });
  QStringList headings{tr("Qty"), tr("Component"), tr("Library"), tr("Version"), tr("License"),
                       tr("Supplier Part Numbers")};
  QString csvHeadings = QStringLiteral("Quantity,Component,Library,Version,License,Supplier Part Numbers");
  if (linked) {
    headings << tr("Product Pages");
    csvHeadings += QStringLiteral(",Product Pages");
  }
  auto* bom = new QTableWidget(0, int(headings.size()));
  bom->setObjectName(QStringLiteral("partsList"));
  bom->setHorizontalHeaderLabels(headings);
  bom->horizontalHeader()->setSectionResizeMode(1, QHeaderView::Stretch);
  bom->setEditTriggers(QAbstractItemView::NoEditTriggers);
  mac::styleListTable(bom);
  bom->setRowCount(int(rows.size()));
  QStringList csv{csvHeadings};
  for (int i = 0; i < rows.size(); ++i) {
    const QJsonObject r = rows[i].toObject();
    // The suppliers' articles of the part's row (mitcad#949).
    const QString numbers = rowSupplierPartsText(r);
    QStringList cells{QString::number(r.value(QStringLiteral("quantity")).toInt()),
                      str(r, "designation"),
                      str(r, "library"),
                      str(r, "version"),
                      licenseName(str(r, "license")),
                      numbers};
    const QStringList urls = productUrls(r);
    if (linked) {
      cells << urls.join(QLatin1Char(' '));
    }
    for (int c = 0; c < cells.size(); ++c) {
      auto* item = new QTableWidgetItem(cells[c]);
      if (linked && c == cells.size() - 1 && !urls.isEmpty()) {
        item->setToolTip(tr("%1 (double-click or Enter opens it)").arg(urls.join(QLatin1Char('\n'))));
        item->setForeground(palette().brush(QPalette::Link));
      }
      bom->setItem(i, c, item);
    }
    if (!urls.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Parts list product pages: %1: %2").arg(cells[1], urls.join(QLatin1Char(' ')));
    }
    QStringList quoted;
    for (const QString& cell : cells) {
      quoted << QStringLiteral("\"%1\"").arg(QString(cell).replace(QLatin1Char('"'), QStringLiteral("\"\"")));
    }
    csv << quoted.join(QLatin1Char(','));
    qInfo().noquote() << QStringLiteral("Parts list row: %1 x %2%3%4")
                             .arg(cells[0], cells[1],
                                  cells[2].isEmpty()   ? QString()
                                  : cells[4].isEmpty() ? QStringLiteral(" (%1 %2)").arg(cells[2], cells[3])
                                                       : QStringLiteral(" (%1 %2, %3)").arg(cells[2], cells[3], cells[4]),
                                  numbers.isEmpty() ? QString() : QStringLiteral("; %1").arg(numbers));
  }
  bom->resizeColumnsToContents();
  // A double click or Return on a row's product pages opens one (a menu of
  // them when there are several).
  if (linked) {
    const int pages = int(headings.size()) - 1;
    connect(bom, &QAbstractItemView::activated, this, [this, bom, pages](const QModelIndex& index) {
      if (index.column() != pages) {
        return;
      }
      openProductLinks(this, bom->viewport()->mapToGlobal(bom->visualRect(index).bottomLeft()),
                       index.data().toString().split(QLatin1Char(' '), Qt::SkipEmptyParts));
    });
  }
  listLayout->addWidget(bom, 1);
  auto* copy = new QPushButton(tr("&Copy as CSV"));
  mac::auxiliaryButton(copy);
  listLayout->addWidget(copy, 0, Qt::AlignRight);
  connect(copy, &QPushButton::clicked, this, [csv] {
    QApplication::clipboard()->setText(csv.join(QLatin1Char('\n')) + QLatin1Char('\n'));
    qInfo().noquote() << QStringLiteral("Parts list copied as CSV: %1 rows").arg(csv.size() - 1);
  });
  tabs->addTab(listPage, tr("Bill of Materials"));

  auto* close = new QDialogButtonBox(QDialogButtonBox::Close);
  mac::styleDialogButtons(close);
  layout->addWidget(close);
  const auto defaultForTab = [tabs, close, this] {
    const bool parts = tabs->currentIndex() == 0;
    QPushButton* closeButton = close->button(QDialogButtonBox::Close);
    closeButton->setAutoDefault(!parts);
    closeButton->setDefault(!parts);
    m_update->setAutoDefault(parts);
    m_update->setDefault(parts);
  };
  connect(tabs, &QTabWidget::currentChanged, this, defaultForTab);
  defaultForTab();
  mac::styleDialog(this);
  connect(close, &QDialogButtonBox::rejected, this, &QDialog::reject);
  connect(m_table, &QTableWidget::currentCellChanged, this, &LibraryPartsDialog::selectPart);
  connect(m_version, &QComboBox::currentIndexChanged, this, &LibraryPartsDialog::versionChosen);
  connect(m_size, &SizeChooser::rowChanged, this, [this](const QString& size) {
    const int index = m_table->currentRow();
    if (m_loading || index < 0 || index >= m_parts.size() || size.isEmpty()) {
      return;
    }
    m_parts[index].config = size;
    load(index);
  });
  connect(check, &QPushButton::clicked, this, &LibraryPartsDialog::checkNewer);
  connect(m_newest, &QPushButton::clicked, this, &LibraryPartsDialog::chooseNewest);
  connect(m_get, &QPushButton::clicked, this, &LibraryPartsDialog::getMissing);
  connect(show, &QPushButton::clicked, this, &LibraryPartsDialog::showChanges);
  connect(m_update, &QPushButton::clicked, this, [this] {
    if (changes().isEmpty()) {
      return;
    }
    showChanges();
    accept();
  });

  for (const QJsonValue& value : parts) {
    Part part;
    part.part = value.toObject();
    const QJsonObject library = part.part.value(QStringLiteral("library")).toObject();
    part.rev = str(library, "rev");
    part.config = str(library, "config");
    m_parts.append(part);
  }
  m_table->setRowCount(int(m_parts.size()));
  for (int i = 0; i < m_parts.size(); ++i) {
    load(i);
  }
  qInfo().noquote() << QStringLiteral("Library parts: %1; parts list: %2 rows").arg(m_parts.size()).arg(list.size());
  if (!m_parts.isEmpty()) {
    m_table->setCurrentCell(0, 0);
    selectPart();
  }
}

void LibraryPartsDialog::setCommunity(CloudCommunity* cloud) {
  m_cloud = cloud;
  if (m_cloud == nullptr) {
    return;
  }
  connect(m_cloud, &CloudCommunity::subscriberLibrariesAnswered, this,
          &LibraryPartsDialog::followSubscriberLibraries);
  followSubscriberLibraries(m_cloud->subscriberLibrariesShown());
}

void LibraryPartsDialog::followSubscriberLibraries(bool shown) {
  if (shown == m_subscribersShown) {
    return;
  }
  m_subscribersShown = shown;
  if (!m_fetching) {
    loadAll();
  }
}

QList<cloudlibrary::LibraryVersion> LibraryPartsDialog::cloudVersions(const QString& library) const {
  return cloudlibrary::shownVersions(m_cloudVersions.value(library), m_subscribersShown);
}

// Reads a part's library (its versions) and shows its row.
void LibraryPartsDialog::load(int index) {
  Part& part = m_parts[index];
  const QJsonObject library = part.part.value(QStringLiteral("library")).toObject();
  part.shown = libraryCommand(componentQuestion(str(library, "url"), str(library, "library"), {}, {}));
  const bool libraryMissing = !errorOf(part.shown).isEmpty();
  // The design's version when it is not listed: a commit without a tag, or
  // one that the library's clone here does not have (an error).
  const QString recorded = str(library, "rev");
  part.recorded = {};
  if (!libraryMissing && part.part.value(QStringLiteral("linked")).toBool() &&
      !isCommunityLibraryAddress(str(library, "url")) && !listsVersion(part.shown, recorded)) {
    part.recorded = libraryCommand(componentQuestion(str(library, "url"), str(library, "library"), recorded, {}));
  }
  QString version = shortRev(part.rev);
  for (const QJsonValue& value : part.shown.value(QStringLiteral("versions")).toArray()) {
    if (str(value.toObject(), "rev") == part.rev) {
      version = versionText(value.toObject());
    }
  }
  const bool changed = part.rev != str(library, "rev") || part.config != str(library, "config");
  const bool follows = part.part.value(QStringLiteral("linked")).toBool() && !libraryMissing;
  const QString kept = keptBecause(part);
  const QString newestKept = newestHere(part);
  part.newer = kept.isEmpty() &&
               ((!newestKept.isEmpty() && newestKept != part.rev) || !newerInCloud(part).get.isEmpty());
  QString status;
  if (follows && changed) {
    status = tr("to update");
  } else if (!kept.isEmpty()) {
    status = kept;
  } else {
    const QJsonArray versions = part.shown.value(QStringLiteral("versions")).toArray();
    const bool newest = newestKept == part.rev;
    // A newer approved version of its Community library that is not
    // downloaded (mitcad#4192, Check for Newer Versions).
    const QString cloudLibrary = cloudLibraryOf(part);
    const QString newer =
        cloudLibrary.isEmpty() ? QString() : cloudlibrary::newerVersion(versions, cloudVersions(cloudLibrary));
    const cloudlibrary::LibraryVersion known = cloudlibrary::versionNamed(cloudVersions(cloudLibrary), newer);
    if (!newer.isEmpty() && !known.fetchable) {
      status = tr("a newer version in the Community library: %1").arg(cloudlibrary::versionLabel(known));
    } else if (!newer.isEmpty()) {
      status = tr("a newer version in the Community library: %1 (not downloaded)").arg(newer);
    } else if (!newest) {
      status = tr("a newer version is fetched");
    } else {
      const QString waits = waitsFor(part);
      status = waits.isEmpty() ? tr("newest version") : waits;
    }
  }
  const QStringList cells{str(part.part, "name"), str(library, "library"), version, part.config,
                          licenseName(str(library, "license")), status};
  for (int c = 0; c < cells.size(); ++c) {
    auto* item = m_table->item(index, c);
    if (item == nullptr) {
      m_table->setItem(index, c, new QTableWidgetItem(cells[c]));
    } else {
      item->setText(cells[c]);
    }
  }
  qInfo().noquote() << QStringLiteral("Library part %1: %2 %3, size %4, %5")
                           .arg(cells[0], cells[1], version, part.config.isEmpty() ? QStringLiteral("-") : part.config,
                                status);
  bool anyMissing = false;
  for (const Part& p : m_parts) {
    anyMissing = anyMissing || missing(p);
  }
  m_get->setEnabled(anyMissing && !m_fetching);
  offerNewest();
  m_update->setEnabled(!changes().isEmpty());
}

void LibraryPartsDialog::selectPart() {
  const int index = m_table->currentRow();
  if (index < 0 || index >= m_parts.size()) {
    return;
  }
  m_loading = true;
  const Part& part = m_parts[index];
  const bool linked = part.part.value(QStringLiteral("linked")).toBool();
  m_version->clear();
  bool found = false;
  const QString cloudLibrary = cloudLibraryOf(part);
  if (!cloudLibrary.isEmpty() && m_cloudVersions.contains(cloudLibrary) && errorOf(part.shown).isEmpty()) {
    // Its Community library's versions (mitcad#4192): the kept ones and
    // those not downloaded, newest first.
    for (const cloudlibrary::OfferedVersion& version : cloudlibrary::offeredVersions(
             part.shown.value(QStringLiteral("versions")).toArray(), cloudVersions(cloudLibrary))) {
      m_version->addItem(version.text, version.rev);
      m_version->setItemData(m_version->count() - 1, version.version, kVersionRole);
      found = found || version.rev == part.rev;
    }
  } else {
    for (const QJsonValue& value : part.shown.value(QStringLiteral("versions")).toArray()) {
      const QJsonObject version = value.toObject();
      m_version->addItem(cloudlibrary::keptVersionText(version), str(version, "rev"));
      found = found || str(version, "rev") == part.rev;
    }
  }
  if (!found) {
    m_version->addItem(tr("%1 (recorded)").arg(shortRev(part.rev)), part.rev);
  }
  m_version->setCurrentIndex(m_version->findData(part.rev));
  m_version->setEnabled(linked && errorOf(part.shown).isEmpty() && !m_fetching);
  m_loading = false;
  versionChosen();
}

void LibraryPartsDialog::versionChosen() {
  const int index = m_table->currentRow();
  if (m_loading || index < 0 || index >= m_parts.size() || m_version->count() == 0) {
    return;
  }
  Part& part = m_parts[index];
  const QString rev = m_version->currentData().toString();
  // A version of its Community library not downloaded (mitcad#4192): got
  // only now that it is chosen.
  if (rev.isEmpty()) {
    const QString version = m_version->currentData(kVersionRole).toString();
    const cloudlibrary::LibraryVersion known =
        cloudlibrary::versionNamed(cloudVersions(cloudLibraryOf(part)), version);
    if (!known.needsMitcad.isEmpty()) {
      keepVersion(cloudlibrary::needsMitcadText(libraryNameOf(part), known.needsMitcad));
    } else if (!version.isEmpty()) {
      getVersion(index, version);
    }
    return;
  }
  const QJsonObject library = part.part.value(QStringLiteral("library")).toObject();
  const QJsonObject shown =
      libraryCommand(componentQuestion(str(library, "url"), str(library, "library"), rev, str(library, "component")));
  // One for a newer MitCad (mitcad#7272) is not taken; a design made with
  // one keeps it.
  QString needs = cloudlibrary::needsMitcadOf(shown);
  if (needs.isEmpty()) {
    needs = neededMitcad(part, rev);
  }
  if (!needs.isEmpty() && rev != part.rev) {
    keepVersion(needs);
    return;
  }
  const QJsonObject component = shownComponent(shown, str(library, "component"));
  m_loading = true;
  // The Standard and Supplier filters in the component's order (mitcad#949).
  QJsonObject table = component.value(QStringLiteral("configurations")).toObject();
  table.insert(QStringLiteral("standards"), component.value(QStringLiteral("standards")));
  m_size->setTable(table, part.config);
  m_size->setEnabled(part.part.value(QStringLiteral("linked")).toBool() && !component.isEmpty() && needs.isEmpty());
  // The suppliers' articles of the row chosen: the library's at this
  // version, else those recorded with the part; behind a button that opens
  // their table (mitcad#979).
  const QString chosenRow = m_size->row().isEmpty() ? part.config : m_size->row();
  const QJsonObject tableRow = m_size->filterRow(chosenRow);
  QJsonArray articles = tableRow.value(QStringLiteral("supplier_parts")).toArray();
  if (articles.isEmpty()) {
    // The user's own numbers of a component without sizes (mitcad#6168).
    articles = component.value(QStringLiteral("supplier_parts")).toArray();
  }
  if (articles.isEmpty()) {
    articles = library.value(QStringLiteral("supplier_parts")).toArray();
  }
  const QString numbers = supplierPartsText(articles);
  m_supplierRequest = SupplierPartsRequest();
  m_supplierRequest.row = chosenRow.isEmpty() ? str(part.part, "name") : chosenRow;
  m_supplierRequest.title = str(part.part, "name");
  m_supplierRequest.parts = articles;
  m_supplierRequest.suppliers = shownSuppliers(shown, component);
  m_supplierRequest.productPage = productPage(tableRow, component);
  if (m_supplierRequest.productPage.isEmpty()) {
    m_supplierRequest.productPage = str(library, "supplier_url");
  }
  setSupplierPartsCount(m_supplierButton, articles.size());
  if (!numbers.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Library part %1 supplier part numbers: %2")
                             .arg(str(part.part, "name"), numbers);
  }
  // Tab order: the version, then the sizes.
  QWidget* previous = m_version;
  for (QComboBox* combo : m_size->combos()) {
    setTabOrder(previous, combo);
    previous = combo;
  }
  setTabOrder(previous, m_supplierButton);
  setTabOrder(m_supplierButton, m_changes);
  m_loading = false;
  // Shown at the default row, a component in no row (its option values its
  // own) stays so until a row is chosen by hand.
  const bool inRow = !part.config.isEmpty() && !m_size->row().isEmpty();
  if (part.rev != rev || (inRow && m_size->row() != part.config)) {
    part.rev = rev;
    if (inRow) {
      part.config = m_size->row();
    }
    load(index);
  }
}

void LibraryPartsDialog::keepVersion(const QString& reason) {
  const int index = m_table->currentRow();
  if (index < 0 || index >= m_parts.size()) {
    return;
  }
  m_loading = true;
  m_version->setCurrentIndex(std::max(0, m_version->findData(m_parts[index].rev)));
  m_loading = false;
  m_changes->setPlainText(reason);
  qInfo().noquote() << QStringLiteral("Library part %1 keeps its version: %2")
                           .arg(str(m_parts[index].part, "name"), logname::text(reason));
}

QString LibraryPartsDialog::libraryNameOf(const Part& part) {
  const QString name = str(part.shown.value(QStringLiteral("manifest")).toObject(), "name");
  return name.isEmpty() ? str(part.part.value(QStringLiteral("library")).toObject(), "library") : name;
}

QString LibraryPartsDialog::neededMitcad(const Part& part, const QString& rev) {
  const QString wanted = rev.isEmpty() ? part.rev : rev;
  for (const QJsonValue& value : part.shown.value(QStringLiteral("versions")).toArray()) {
    if (str(value.toObject(), "rev") == wanted) {
      return cloudlibrary::needsMitcadOf(value.toObject());
    }
  }
  return str(part.recorded, "rev") == wanted ? cloudlibrary::needsMitcadOf(part.recorded) : QString();
}

QList<LibraryPartChange> LibraryPartsDialog::changes() const {
  QList<LibraryPartChange> out;
  for (const Part& part : m_parts) {
    const QJsonObject library = part.part.value(QStringLiteral("library")).toObject();
    const bool rev = part.rev != str(library, "rev");
    const bool config = part.config != str(library, "config");
    if (rev || config) {
      out.append({str(part.part, "component"), rev ? part.rev : QString(), config ? part.config : QString()});
    }
  }
  return out;
}

void LibraryPartsDialog::showChanges() { listChanges({}); }

void LibraryPartsDialog::listChanges(const QStringList& left) {
  QStringList lines;
  for (const Part& part : m_parts) {
    const QJsonObject library = part.part.value(QStringLiteral("library")).toObject();
    const QString from = str(library, "rev");
    if (part.rev == from && part.config == str(library, "config")) {
      continue;
    }
    const QString name = str(part.part, "name");
    if (part.config != str(library, "config")) {
      lines << tr("%1: configuration row %2 -> %3").arg(name, str(library, "config"), part.config);
    }
    if (part.rev != from) {
      const QJsonObject diff =
          command("library_diff", {{QStringLiteral("id"), str(library, "library")},
                                   {QStringLiteral("url"), str(library, "url")},
                                   {QStringLiteral("from"), from},
                                   {QStringLiteral("to"), part.rev},
                                   {QStringLiteral("parts"),
                                    QJsonArray{QJsonObject{{QStringLiteral("component"), str(library, "component")},
                                                           {QStringLiteral("config"), part.config}}}}});
      if (!errorOf(diff).isEmpty()) {
        lines << tr("%1: %2").arg(name, errorOf(diff));
        continue;
      }
      const QString to = diff.value(QStringLiteral("to_labels")).toArray().isEmpty()
                             ? shortRev(part.rev)
                             : diff.value(QStringLiteral("to_labels")).toArray().first().toString();
      const QString was = diff.value(QStringLiteral("from_labels")).toArray().isEmpty()
                              ? shortRev(from)
                              : diff.value(QStringLiteral("from_labels")).toArray().first().toString();
      lines << tr("%1: version %2 -> %3").arg(name, was, to);
      for (const QJsonValue& line : diff.value(QStringLiteral("library")).toArray()) {
        lines << QStringLiteral("  ") + line.toString();
      }
      for (const QJsonValue& value : diff.value(QStringLiteral("parts")).toArray()) {
        lines << QStringLiteral("  ") + str(value.toObject(), "text");
      }
    }
  }
  if (lines.isEmpty()) {
    lines << tr("No changes chosen.");
  }
  lines << left;
  m_changes->setPlainText(lines.join(QLatin1Char('\n')));
  for (const QString& line : lines) {
    qInfo().noquote() << QStringLiteral("Library changes: %1").arg(line.trimmed());
  }
}

void LibraryPartsDialog::checkNewer() {
  QStringList urls;
  QStringList names; // of the libraries of `urls`
  // The Community libraries (mitcad#4192) are no git sources: MitCad Cloud
  // is asked for their versions, nothing is downloaded.
  QStringList community;
  QHash<QString, QString> communityNames;
  QSet<QString> closed; // those for subscribers (mitcad#6093)
  // The libraries not checked, each with the reason (mitcad#6204).
  QStringList notAsked;
  const auto skip = [&notAsked](const QString& line) {
    if (!notAsked.contains(line)) {
      notAsked << line;
    }
  };
  for (const Part& part : std::as_const(m_parts)) {
    const QJsonObject library = part.part.value(QStringLiteral("library")).toObject();
    const QString url = str(library, "url");
    // By its manifest's name; of a library that is not here only the id is
    // known.
    QString name = str(part.shown.value(QStringLiteral("manifest")).toObject(), "name");
    if (name.isEmpty()) {
      name = str(library, "library");
    }
    if (!errorOf(part.shown).isEmpty()) {
      // Its address comes from the design file: Get Missing Libraries shows
      // it before anything is fetched.
      skip(tr("%1: it is not on this computer. Get Missing Libraries gets it.").arg(name));
      continue;
    }
    const QString cloudLibrary = cloudLibraryOf(part);
    if (!cloudLibrary.isEmpty()) {
      if (!community.contains(cloudLibrary)) {
        community << cloudLibrary;
        communityNames.insert(cloudLibrary, name);
      }
      if (isPartLibraryLicense(str(library, "license"))) {
        closed.insert(cloudLibrary);
      }
    } else if (isCommunityLibraryAddress(url)) {
      // Not asked, and never fetched as a git repository (mitcad#6099).
      if (cloudlibrary::libraryOfAddress(cloudServiceAddress(), url).isEmpty()) {
        skip(tr("%1: it is in another MitCad Cloud than the one MitCad uses now").arg(name));
      } else if (m_cloud == nullptr) {
        skip(tr("%1: MitCad Cloud is not available").arg(name));
      } else {
        skip(tr("%1: MitCad Cloud is off. To check this library, select Turn on MitCad Cloud… in the account "
                "indicator's menu.")
                 .arg(name));
      }
    } else if (!urls.contains(url)) {
      urls << url;
      names << name;
    }
  }
  QStringList failures;
  if (!urls.isEmpty()) {
    failures = fetchFailures(names, fetchLibraries(this, urls));
    const int current = m_table->currentRow();
    for (int i = 0; i < m_parts.size(); ++i) {
      load(i);
    }
    m_table->setCurrentCell(std::max(0, current), 0);
    selectPart();
  }
  failures << notAsked;
  if (community.isEmpty()) {
    warnNotChecked(failures);
    return;
  }
  // One warning, after MitCad Cloud's last answer.
  struct Asked {
    qsizetype waiting = 0;
    QStringList failures;
  };
  m_cloud->askSubscriberLibraries();
  const auto asked = std::make_shared<Asked>();
  asked->waiting = community.size();
  asked->failures = failures;
  const QPointer<LibraryPartsDialog> self = this;
  for (const QString& library : std::as_const(community)) {
    qInfo().noquote() << QStringLiteral("Components in This Design: asking for the versions of %1").arg(library);
    const QString name = communityNames.value(library);
    const bool subscriber = closed.contains(library);
    const auto answered = [self, library, name, asked, subscriber](const QJsonObject& answer) {
      if (self == nullptr) {
        return;
      }
      --asked->waiting;
      const QString error = cloudlibrary::errorText(answer);
      if (!error.isEmpty() && !(subscriber && cloudlibrary::notOffered(answer))) {
        qInfo().noquote() << QStringLiteral("Components in This Design: versions of %1 not read: %2")
                                 .arg(library, logname::text(error));
        asked->failures << QStringLiteral("%1: %2").arg(name, error);
        if (asked->waiting == 0) {
          self->warnNotChecked(asked->failures);
        }
        return;
      }
      logLibraryNotes(answer);
      self->m_cloudVersions.insert(library, cloudlibrary::readVersions(answer));
      const QList<cloudlibrary::LibraryVersion> versions = self->cloudVersions(library);
      // Named per part: each keeps its version until Update.
      for (const Part& part : std::as_const(self->m_parts)) {
        if (self->cloudLibraryOf(part) != library) {
          continue;
        }
        const QString newer =
            cloudlibrary::newerVersion(part.shown.value(QStringLiteral("versions")).toArray(), versions);
        qInfo().noquote() << (newer.isEmpty()
                                  ? QStringLiteral("Components in This Design: %1 of %2: no newer version in the "
                                                   "Community library")
                                        .arg(str(part.part, "name"), library)
                                  : QStringLiteral("Components in This Design: %1 of %2: newer version %3 in the "
                                                   "Community library, not downloaded")
                                        .arg(str(part.part, "name"), library, newer));
      }
      if (!self->m_fetching) {
        const int current = self->m_table->currentRow();
        for (int i = 0; i < self->m_parts.size(); ++i) {
          self->load(i);
        }
        self->m_table->setCurrentCell(std::max(0, current), 0);
        self->selectPart();
      }
      if (asked->waiting == 0) {
        self->warnNotChecked(asked->failures);
      }
    };
    m_cloud->command(cloudlibrary::infoCommand(m_cloud->service(), library, librariesDirectory()), answered);
  }
}

void LibraryPartsDialog::warnNotChecked(const QStringList& libraries) {
  warnOfLibraries(this, tr("Check for Newer Versions"),
                  tr("Could not check these libraries for newer versions:\n%1"), libraries);
}

QString LibraryPartsDialog::cloudLibraryOf(const Part& part) const {
  if (m_cloud == nullptr || !m_cloud->enabled()) {
    return {};
  }
  return cloudlibrary::libraryOfAddress(m_cloud->service(),
                                        str(part.part.value(QStringLiteral("library")).toObject(), "url"));
}

bool LibraryPartsDialog::signInFor(const QString& library, const cloudlibrary::LibraryVersion& version) {
  qInfo().noquote() << QStringLiteral("Components in This Design: getting %1 needs a sign-in").arg(library);
  if (sheetQuestion(this, tr("Get Library"), signInQuestion(version)) == QMessageBox::Yes) {
    m_cloud->signIn();
    m_cloud->askSubscriberLibraries();
  }
  return m_cloud->hasAccount();
}

void LibraryPartsDialog::getVersion(int index, const QString& version) {
  // Back to the part's version when nothing is got.
  const auto back = [this, index] {
    m_loading = true;
    m_version->setCurrentIndex(std::max(0, m_version->findData(m_parts[index].rev)));
    m_loading = false;
  };
  const QString library = cloudLibraryOf(m_parts[index]);
  if (m_fetching || library.isEmpty()) {
    back();
    return;
  }
  const cloudlibrary::LibraryVersion known = cloudlibrary::versionNamed(cloudVersions(library), version);
  const qint64 size = known.sizeBytes;
  // Its files need an account, as Insert from Library's Get Library.
  if (!m_cloud->hasAccount()) {
    signInFor(library, known);
    back();
    return;
  }
  // The library by its name (its manifest's), else its id.
  QString name = str(m_parts[index].shown.value(QStringLiteral("manifest")).toObject(), "name");
  if (name.isEmpty()) {
    name = library;
  }
  const QString what = size > 0 ? tr("%1 %2 (%3)").arg(name, version, cloudlibrary::sizeText(size))
                                : tr("%1 %2").arg(name, version);
  // Not asked for one that needs a subscription: the service refuses it, as
  // in Insert from Library (mitcad#6093).
  if (known.fetchable &&
      sheetQuestion(this, tr("Get Library"),
                    tr("Get the library %1 from the MitCad Cloud Community library?\n\nThe component changes to "
                       "it only with Update.")
                        .arg(what)) != QMessageBox::Yes) {
    qInfo().noquote() << QStringLiteral("Components in This Design: getting %1 %2 not asked").arg(library, version);
    back();
    return;
  }
  m_fetching = true;
  m_version->setEnabled(false);
  m_newest->setEnabled(false);
  m_changes->setPlainText(tr("Getting %1 from MitCad Cloud…").arg(what));
  qInfo().noquote() << QStringLiteral("Components in This Design: getting %1 %2 from the Community library")
                           .arg(library, version);
  const QPointer<LibraryPartsDialog> self = this;
  m_cloud->command(
      cloudlibrary::fetchCommand(m_cloud->service(), library, version, librariesDirectory()),
      [self, index, library, version, what](const QJsonObject& answer) {
        if (self == nullptr) {
          return;
        }
        self->m_fetching = false;
        self->m_changes->clear();
        const QString error = cloudlibrary::fetchErrorText(answer, self->m_subscribersShown);
        if (error.isEmpty() && !str(answer, "rev").isEmpty() && index < self->m_parts.size()) {
          qInfo().noquote() << QStringLiteral("Components in This Design: got %1 %2 from the Community library")
                                   .arg(library, str(answer, "version"));
          // The part changes to it with Update (changes()).
          self->m_parts[index].rev = str(answer, "rev");
        } else {
          qInfo().noquote() << QStringLiteral("Components in This Design: getting %1 %2 failed: %3")
                                   .arg(library, version, logname::text(error));
        }
        for (int i = 0; i < self->m_parts.size(); ++i) {
          self->load(i);
        }
        self->m_table->setCurrentCell(std::max(0, std::min(index, static_cast<int>(self->m_parts.size()) - 1)), 0);
        self->selectPart();
        if (!error.isEmpty()) {
          sheetWarning(self, tr("Get Library"), tr("Could not get %1: %2").arg(what, error));
        }
      });
}

bool LibraryPartsDialog::missing(const Part& part) {
  if (!errorOf(part.shown).isEmpty()) {
    return true;
  }
  const QJsonObject library = part.part.value(QStringLiteral("library")).toObject();
  if (!part.part.value(QStringLiteral("linked")).toBool() || listsVersion(part.shown, str(library, "rev"))) {
    return false;
  }
  // A git library may have it without a tag (load()).
  return isCommunityLibraryAddress(str(library, "url")) || !errorOf(part.recorded).isEmpty();
}

void LibraryPartsDialog::loadAll() {
  for (int i = 0; i < m_parts.size(); ++i) {
    load(i);
  }
  selectPart();
}

void LibraryPartsDialog::getMissing() {
  if (m_fetching) {
    return;
  }
  // The git libraries by their addresses; the Community libraries are no
  // git repositories (mitcad#6099): the versions the design uses, from
  // MitCad Cloud.
  QStringList urls;
  QStringList names; // of the libraries of `urls`
  QList<CommunityVersion> community;
  QStringList failures;
  QStringList shown;
  for (const Part& part : std::as_const(m_parts)) {
    if (!missing(part)) {
      continue;
    }
    const QJsonObject library = part.part.value(QStringLiteral("library")).toObject();
    const QString url = str(library, "url");
    if (!isCommunityLibraryAddress(url)) {
      if (!urls.contains(url)) {
        urls << url;
        names << str(library, "library");
        shown << QStringLiteral("%1 (%2, license %3)").arg(str(library, "library"), url, str(library, "license"));
      }
      continue;
    }
    const CommunityVersion wanted{cloudlibrary::libraryOfAddress(cloudServiceAddress(), url),
                                  cloudlibrary::versionOfLabel(str(library, "label")), str(library, "rev")};
    const QString what = QStringLiteral("%1 %2").arg(str(library, "library"), wanted.version).trimmed();
    const QString line =
        tr("%1 (MitCad Cloud Community library, license %2)").arg(what, licenseName(str(library, "license")));
    if (wanted.library.isEmpty()) {
      const QString failure = tr("%1: it is in another MitCad Cloud than the one MitCad uses now").arg(what);
      if (!failures.contains(failure)) {
        failures << failure;
        shown << line;
      }
    } else if (std::none_of(community.cbegin(), community.cend(), [&wanted](const CommunityVersion& known) {
                 return known.library == wanted.library && known.rev == wanted.rev;
               })) {
      community << wanted;
      shown << line;
    }
  }
  if (shown.isEmpty()) {
    return;
  }
  // The addresses come from the design file: shown before anything is fetched.
  if (sheetQuestion(this, tr("Get Missing Libraries"),
                    tr("The design uses libraries that are not on this computer:\n%1\n\nFetch them?")
                        .arg(shown.join(QLatin1Char('\n')))) != QMessageBox::Yes) {
    return;
  }
  // The git libraries first, whatever is answered about the sign-in.
  if (!urls.isEmpty()) {
    LibrarySettings settings = LibrarySettings::load();
    for (const QString& url : std::as_const(urls)) {
      if (settings.add(url)) {
        sourceAdded(url);
      }
    }
    settings.save();
    // Named together with the Community libraries not got (mitcad#6204).
    const QList<QJsonObject> answers = fetchLibraries(this, urls);
    failures = fetchFailures(names, answers) + failures;
    loadAll();
    // Fetched, and still without the design's version.
    for (const Part& part : std::as_const(m_parts)) {
      const QJsonObject library = part.part.value(QStringLiteral("library")).toObject();
      const qsizetype at = urls.indexOf(str(library, "url"));
      if (at < 0 || at >= answers.size() || !errorOf(answers[at]).isEmpty() || !errorOf(part.shown).isEmpty() ||
          !missing(part)) {
        continue;
      }
      const QString failure = tr("%1: the library does not have the version this design uses").arg(names[at]);
      if (!failures.contains(failure)) {
        failures << failure;
      }
    }
  }
  if (!community.isEmpty()) {
    if (m_cloud == nullptr) {
      for (const CommunityVersion& wanted : std::as_const(community)) {
        failures << tr("%1: MitCad Cloud is not available")
                        .arg(QStringLiteral("%1 %2").arg(wanted.library, wanted.version).trimmed());
      }
      community.clear();
    } else if (!m_cloud->hasAccount() && !signInFor(community.constFirst().library, {})) {
      qInfo().noquote() << QStringLiteral("Components in This Design: Community libraries not got: not signed in");
      community.clear();
    }
  }
  if (!community.isEmpty() || !failures.isEmpty()) {
    getCommunity(community, failures, [this](const QStringList& failed) {
      warnOfLibraries(this, tr("Get Missing Libraries"), tr("Could not get these libraries:\n%1"), failed);
    });
  }
}

void LibraryPartsDialog::getCommunity(QList<CommunityVersion> wanted, QStringList failures,
                                      std::function<void(const QStringList& failures)> done) {
  if (wanted.isEmpty()) {
    m_fetching = false;
    m_changes->clear();
    loadAll();
    done(failures);
    return;
  }
  const CommunityVersion next = wanted.takeFirst();
  const QString what = QStringLiteral("%1 %2").arg(next.library, next.version).trimmed();
  m_fetching = true;
  m_get->setEnabled(false);
  m_newest->setEnabled(false);
  m_version->setEnabled(false);
  m_changes->setPlainText(tr("Getting %1 from MitCad Cloud…").arg(what));
  qInfo().noquote() << QStringLiteral("Components in This Design: getting %1 from the Community library").arg(what);
  const QPointer<LibraryPartsDialog> self = this;
  m_cloud->command(cloudlibrary::fetchCommand(m_cloud->service(), next.library, next.version, librariesDirectory()),
                   [self, next, what, wanted, failures, done](const QJsonObject& answer) {
                     if (self == nullptr) {
                       return;
                     }
                     QString error = cloudlibrary::fetchErrorText(answer, self->m_subscribersShown);
                     // The same version is the same commit on every computer.
                     if (error.isEmpty() && !next.rev.isEmpty() && str(answer, "rev") != next.rev) {
                       error = tr("MitCad Cloud does not have the version this design uses");
                     }
                     QStringList failed = failures;
                     if (error.isEmpty()) {
                       qInfo().noquote()
                           << QStringLiteral("Components in This Design: got %1 from the Community library").arg(what);
                     } else {
                       qInfo().noquote()
                           << QStringLiteral("Components in This Design: getting %1 failed: %2")
                                  .arg(what, logname::text(error));
                       failed << tr("%1: %2").arg(what, error);
                     }
                     self->getCommunity(wanted, failed, done);
                   });
}

QString LibraryPartsDialog::keptBecause(const Part& part) const {
  const QJsonObject library = part.part.value(QStringLiteral("library")).toObject();
  if (!part.part.value(QStringLiteral("linked")).toBool()) {
    return tr("a copy: does not follow the library");
  }
  if (!errorOf(part.shown).isEmpty()) {
    // A library for subscribers (mitcad#6093): what getting it takes.
    return m_subscribersShown && isPartLibraryLicense(str(library, "license"))
               ? tr("library not on this computer, getting it needs a subscription (the component keeps its saved "
                    "bodies)")
               : tr("library not on this computer (the component keeps its saved bodies)");
  }
  // Another version chosen meanwhile is on this computer.
  if (part.rev == str(library, "rev") && missing(part)) {
    return tr("its version is not on this computer (the component keeps its saved bodies)");
  }
  // Made with a newer MitCad (mitcad#7272).
  const QString needs = neededMitcad(part);
  return needs.isEmpty() ? QString() : tr("%1 The component keeps its saved bodies.").arg(needs);
}

QString LibraryPartsDialog::newestHere(const Part& part) {
  const QJsonArray versions = part.shown.value(QStringLiteral("versions")).toArray();
  // The newest that this MitCad can use (mitcad#7272).
  const auto usable = std::find_if(versions.begin(), versions.end(), [](const QJsonValue& value) {
    return cloudlibrary::needsMitcadOf(value.toObject()).isEmpty();
  });
  if (usable == versions.end()) {
    return {};
  }
  const QJsonObject newest = (*usable).toObject();
  // The library's work that is not released: the latest is listed last, an
  // earlier one is not listed (load()). A component that uses it does not go
  // back to the version released before it.
  const auto listed = std::find_if(versions.begin(), versions.end(), [&part](const QJsonValue& value) {
    return str(value.toObject(), "rev") == part.rev;
  });
  const QJsonObject used = listed == versions.end() ? part.recorded : (*listed).toObject();
  if (str(used, "label").isEmpty() &&
      used.value(QStringLiteral("time")).toDouble() > newest.value(QStringLiteral("time")).toDouble()) {
    return part.rev;
  }
  return str(newest, "rev");
}

cloudlibrary::NewerVersions LibraryPartsDialog::newerInCloud(const Part& part) const {
  const QString library = cloudLibraryOf(part);
  return library.isEmpty() ? cloudlibrary::NewerVersions()
                           : cloudlibrary::newerVersions(part.shown.value(QStringLiteral("versions")).toArray(),
                                                         cloudVersions(library));
}

QString LibraryPartsDialog::waitsFor(const Part& part) const {
  // In MitCad Cloud or fetched already.
  const cloudlibrary::LibraryVersion waiting = newerInCloud(part).waiting;
  return waiting.version.isEmpty() ? cloudlibrary::newerNeedsMitcadOf(part.shown)
                                   : cloudlibrary::newerNeedsMitcadText(libraryNameOf(part), waiting.needsMitcad);
}

void LibraryPartsDialog::offerNewest() {
  const bool any = std::any_of(m_parts.cbegin(), m_parts.cend(), [](const Part& part) { return part.newer; });
  m_newest->setEnabled(any && !m_fetching);
  m_newest->setToolTip(any ? tr("Chooses the newest version for every component; nothing changes until you update")
                           : tr("No newer version to choose; Check for Newer Versions looks for them"));
}

void LibraryPartsDialog::chooseNewest() {
  if (m_fetching) {
    return;
  }
  // Those of the Community library that are not downloaded: one question.
  QList<CommunityVersion> wanted;
  QStringList shown;
  cloudlibrary::LibraryVersion first;
  for (const Part& part : std::as_const(m_parts)) {
    const QString version = keptBecause(part).isEmpty() ? newerInCloud(part).get : QString();
    const QString library = cloudLibraryOf(part);
    if (version.isEmpty() || std::any_of(wanted.cbegin(), wanted.cend(), [&library](const CommunityVersion& known) {
          return known.library == library;
        })) {
      continue;
    }
    const cloudlibrary::LibraryVersion known = cloudlibrary::versionNamed(cloudVersions(library), version);
    if (wanted.isEmpty()) {
      first = known;
    }
    wanted << CommunityVersion{library, version, QString()};
    const QString name = libraryNameOf(part);
    shown << (known.sizeBytes > 0
                  ? tr("%1 %2 (%3)").arg(name, version, cloudlibrary::sizeText(known.sizeBytes))
                  : tr("%1 %2").arg(name, version));
  }
  if (!wanted.isEmpty()) {
    if (sheetQuestion(this, tr("Choose Newest for All"),
                      tr("Newer versions of these libraries are in the MitCad Cloud Community library:\n%1\n\nGet "
                         "them? The components change to them only with Update.")
                          .arg(shown.join(QLatin1Char('\n')))) != QMessageBox::Yes) {
      qInfo().noquote() << QStringLiteral("Components in This Design: getting the newest versions canceled");
    } else if (m_cloud->hasAccount() || signInFor(wanted.constFirst().library, first)) {
      getCommunity(wanted, {}, [this](const QStringList& failures) {
        chooseNewestHere();
        warnOfLibraries(this, tr("Choose Newest for All"), tr("Could not get these libraries:\n%1"), failures);
      });
      return;
    }
  }
  chooseNewestHere();
}

void LibraryPartsDialog::chooseNewestHere() {
  QStringList left;
  for (int i = 0; i < m_parts.size(); ++i) {
    Part& part = m_parts[i];
    const QString name = str(part.part, "name");
    const auto leave = [&left, &name](const QString& why) { left << tr("%1: %2").arg(name, why); };
    if (const QString kept = keptBecause(part); !kept.isEmpty()) {
      leave(kept);
      continue;
    }
    const cloudlibrary::NewerVersions cloud = newerInCloud(part);
    if (!cloud.get.isEmpty()) {
      leave(tr("a newer version in the Community library: %1 (not downloaded)").arg(cloud.get));
      continue;
    }
    if (const QString newest = newestHere(part); !newest.isEmpty() && newest != part.rev) {
      if (const QString lacks = lacking(part, newest); !lacks.isEmpty()) {
        leave(lacks);
        continue;
      }
      part.rev = newest;
      load(i);
    }
    // One newer still that cannot be used here.
    if (!cloud.closed.version.isEmpty()) {
      leave(tr("a newer version in the Community library: %1").arg(cloudlibrary::versionLabel(cloud.closed)));
    } else if (const QString waits = waitsFor(part); !waits.isEmpty()) {
      leave(waits);
    }
  }
  selectPart();
  listChanges(left);
}

QString LibraryPartsDialog::lacking(const Part& part, const QString& rev) {
  const QJsonObject library = part.part.value(QStringLiteral("library")).toObject();
  const QJsonObject shown =
      libraryCommand(componentQuestion(str(library, "url"), str(library, "library"), rev, str(library, "component")));
  if (const QString error = errorOf(shown); !error.isEmpty()) {
    return error;
  }
  const QJsonObject component = shownComponent(shown, str(library, "component"));
  // One part of a design of several (mitcad#2947).
  const QString own = str(library.value(QStringLiteral("part")).toObject(), "id");
  const QVector<DesignPartInfo> parts = designPartsOf(component.value(QStringLiteral("parts")));
  if (component.isEmpty() || (!own.isEmpty() && std::none_of(parts.cbegin(), parts.cend(), [&own](const auto& info) {
                                return info.id == own;
                              }))) {
    return tr("the newest version of its library does not have this component");
  }
  const QJsonArray rows =
      component.value(QStringLiteral("configurations")).toObject().value(QStringLiteral("rows")).toArray();
  if (!part.config.isEmpty() && std::none_of(rows.begin(), rows.end(), [&part](const QJsonValue& row) {
        return str(row.toObject(), "name") == part.config;
      })) {
    return tr("the newest version of its library does not have the configuration row %1. To update the component, "
              "select the version and another row.")
        .arg(part.config);
  }
  return {};
}

// ---------------------------------------------------------------------------
// PublishLibraryDialog (mitcad#2907: MitCad Cloud first, git behind Git
// library (advanced))

namespace {

// The Library list's data: the folder ("" none), the kind ("new", "own",
// "cloud" for an account's library that is not on this computer) and the
// library's id.
constexpr int kLibraryDirRole = Qt::UserRole;
constexpr int kLibraryKindRole = Qt::UserRole + 1;
constexpr int kLibraryIdRole = Qt::UserRole + 2;

QString libraryManifestOf(const QString& dir) { return QDir(dir).filePath(QStringLiteral("mitcad-library.json")); }

bool isLibraryFolder(const QString& dir) { return !dir.isEmpty() && QFileInfo(libraryManifestOf(dir)).isFile(); }

// A library's manifest as library_manifest reads it ({} when it cannot).
QJsonObject libraryManifest(const QString& dir) {
  if (!isLibraryFolder(dir)) {
    return {};
  }
  const QJsonObject shown = command("library_manifest", {{QStringLiteral("dir"), dir}});
  return errorOf(shown).isEmpty() ? shown : QJsonObject();
}

// Where Publish to Library makes the user's new libraries: Libraries/ in the
// Mitcad documents folder ("" none).
QString newLibrariesFolder() {
  const QString projects = projectsDirectory();
  return projects.isEmpty() ? QString() : QDir(projects).filePath(QStringLiteral("Libraries"));
}

// The name of "Name <email>" (an author's name, never the address).
QString authorNameOf(const QString& author) {
  const qsizetype at = author.indexOf(QLatin1Char('<'));
  return (at < 0 ? author : author.left(at)).trimmed();
}

QString folderKey(const QString& dir) {
  return dir.trimmed().isEmpty() ? QString() : QDir::cleanPath(QDir::fromNativeSeparators(dir.trimmed()));
}

} // namespace

PublishLibraryDialog::PublishLibraryDialog(std::function<QString()> design, std::function<QImage()> preview,
                                           QString author, QWidget* parent)
    : QDialog(parent), m_design(std::move(design)), m_preview(std::move(preview)), m_author(std::move(author)) {
  setWindowTitle(tr("Publish to Library"));
  resize(600, 660);
  auto* layout = new QVBoxLayout(this);
  auto* intro = new QLabel(tr("Adds this design to a library of your own and sends the library to the Community "
                              "library of MitCad Cloud, where a curator reviews it before it is public."));
  intro->setObjectName(QStringLiteral("publishIntro"));
  intro->setWordWrap(true);
  layout->addWidget(intro);

  // The library: one of the user's own, or a new one (its name and
  // licence; its id made from the name; its folder made by MitCad).
  auto* library = new QGroupBox(tr("Library"));
  mac::styleSection(library);
  auto* libraryForm = new QFormLayout(library);
  m_library = new QComboBox;
  m_library->setObjectName(QStringLiteral("publishLibrary"));
  m_library->setAccessibleName(tr("Library"));
  auto* libraryLabel = new QLabel(tr("&Library:"));
  libraryLabel->setBuddy(m_library);
  libraryForm->addRow(libraryLabel, m_library);
  m_newLibrary = new QWidget;
  m_newLibrary->setObjectName(QStringLiteral("publishNewLibrary"));
  auto* newForm = new QFormLayout(m_newLibrary);
  newForm->setContentsMargins(0, 0, 0, 0);
  m_libraryName = new QLineEdit;
  m_libraryName->setObjectName(QStringLiteral("publishLibraryName"));
  m_libraryName->setPlaceholderText(tr("My parts"));
  m_libraryId = new QLabel;
  m_libraryId->setObjectName(QStringLiteral("publishLibraryId"));
  m_libraryId->setTextInteractionFlags(Qt::TextSelectableByMouse);
  m_libraryLicense = new QComboBox;
  m_libraryLicense->setObjectName(QStringLiteral("publishLibraryLicense"));
  m_libraryLicense->addItems(offeredLicenses());
  auto* libraryNameLabel = new QLabel(tr("Library &name:"));
  libraryNameLabel->setBuddy(m_libraryName);
  auto* licenseLabel = new QLabel(tr("Licen&ce:"));
  licenseLabel->setBuddy(m_libraryLicense);
  newForm->addRow(libraryNameLabel, m_libraryName);
  newForm->addRow(QString(), m_libraryId);
  newForm->addRow(licenseLabel, m_libraryLicense);
  libraryForm->addRow(m_newLibrary);
  m_libraryStatus = new QLabel;
  m_libraryStatus->setObjectName(QStringLiteral("publishLibraryStatus"));
  m_libraryStatus->setWordWrap(true);
  libraryForm->addRow(QString(), m_libraryStatus);
  layout->addWidget(library);

  // The component: its name (the id made from it), group, standard, tags
  // and preview.
  auto* item = new QGroupBox(tr("Component"));
  mac::styleSection(item);
  auto* itemForm = new QFormLayout(item);
  m_name = new QLineEdit;
  m_name->setObjectName(QStringLiteral("publishName"));
  m_id = new QLabel;
  m_id->setObjectName(QStringLiteral("publishComponentId"));
  m_id->setTextInteractionFlags(Qt::TextSelectableByMouse);
  // The component's place in the tree of groups: typed as a path of names
  // or chosen with the group picker (mitcad#2776).
  m_category = new QLineEdit;
  m_category->setObjectName(QStringLiteral("publishGroup"));
  m_category->setPlaceholderText(tr("Fasteners/Screws"));
  auto* choosePlace = new QPushButton(tr("C&hoose…"));
  choosePlace->setObjectName(QStringLiteral("publishChooseGroup"));
  choosePlace->setToolTip(tr("Chooses the group in the tree of groups, or proposes a new one"));
  mac::auxiliaryButton(choosePlace);
  auto* placeRow = new QHBoxLayout;
  placeRow->addWidget(m_category, 1);
  placeRow->addWidget(choosePlace);
  connect(choosePlace, &QPushButton::clicked, this, &PublishLibraryDialog::choosePlace);
  m_standard = new QLineEdit;
  m_standard->setObjectName(QStringLiteral("publishStandard"));
  m_keywords = new QLineEdit;
  m_keywords->setObjectName(QStringLiteral("publishTags"));
  m_keywords->setPlaceholderText(tr("tags, separated by commas"));
  m_withPreview = new QCheckBox(tr("With an image of the &view as its preview"));
  m_withPreview->setObjectName(QStringLiteral("publishPreview"));
  m_withPreview->setChecked(true);
  auto* nameLabel = new QLabel(tr("Na&me:"));
  nameLabel->setBuddy(m_name);
  itemForm->addRow(nameLabel, m_name);
  itemForm->addRow(QString(), m_id);
  auto* placeLabel = new QLabel(tr("&Group:"));
  placeLabel->setBuddy(m_category);
  itemForm->addRow(placeLabel, placeRow);
  itemForm->addRow(tr("&Standard:"), m_standard);
  itemForm->addRow(tr("&Tags:"), m_keywords);
  itemForm->addRow(QString(), m_withPreview);
  layout->addWidget(item);

  // Notes for the reviewers: the submit's notes.
  auto* notesLabel = new QLabel(tr("N&otes for the reviewers (optional):"));
  m_notes = new QPlainTextEdit;
  m_notes->setObjectName(QStringLiteral("publishNotes"));
  m_notes->setTabChangesFocus(true);
  m_notes->setMaximumHeight(72);
  m_notes->setPlaceholderText(tr("What the component is for, where its data came from"));
  notesLabel->setBuddy(m_notes);
  layout->addWidget(notesLabel);
  layout->addWidget(m_notes);

  // The result in words, and the way to keep the component without an
  // account.
  m_result = new QLabel;
  m_result->setObjectName(QStringLiteral("publishResult"));
  m_result->setWordWrap(true);
  m_result->setTextInteractionFlags(Qt::TextSelectableByMouse);
  layout->addWidget(m_result);
  m_saveOnly = new QPushButton(tr("Save to Li&brary Only"));
  m_saveOnly->setObjectName(QStringLiteral("publishSaveOnly"));
  m_saveOnly->setToolTip(tr("Adds the design to the library on this computer and sends nothing; Publish sends it "
                            "later"));
  m_saveOnly->setCursor(Qt::PointingHandCursor);
  m_saveOnly->setStyleSheet(QStringLiteral(
      "QPushButton { border: none; background: transparent; color: palette(link); padding: 0 2px; }"
      "QPushButton:hover { text-decoration: underline; }"));
  mac::auxiliaryButton(m_saveOnly);
  auto* saveRow = new QHBoxLayout;
  saveRow->addWidget(m_saveOnly);
  saveRow->addStretch(1);
  layout->addLayout(saveRow);

  // Git library (advanced): closed each time the dialog opens; its fields
  // are hidden, so out of the tab order, until it is opened.
  m_gitToggle = new QToolButton;
  m_gitToggle->setObjectName(QStringLiteral("publishGitToggle"));
  m_gitToggle->setText(tr("Git library (a&dvanced)"));
  m_gitToggle->setToolTip(tr("A library folder of your own choosing, pushed to a git host"));
  m_gitToggle->setCheckable(true);
  m_gitToggle->setChecked(false);
  m_gitToggle->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  m_gitToggle->setArrowType(Qt::RightArrow);
  m_gitToggle->setAutoRaise(true);
  layout->addWidget(m_gitToggle);
  m_git = new QWidget;
  m_git->setObjectName(QStringLiteral("publishGitSection"));
  auto* gitLayout = new QVBoxLayout(m_git);
  gitLayout->setContentsMargins(0, 0, 0, 0);
  auto* gitIntro = new QLabel(tr("Adds the design to a library folder you choose: a MitCad project with version "
                                 "history. Push it to a git host; others add its address in Library Sources. A new "
                                 "library there takes the name and license given for New library."));
  gitIntro->setWordWrap(true);
  gitLayout->addWidget(gitIntro);
  auto* gitForm = new QFormLayout;
  m_folder = new QLineEdit;
  m_folder->setObjectName(QStringLiteral("publishFolder"));
  auto* browse = new QPushButton(tr("Bro&wse…"));
  browse->setObjectName(QStringLiteral("publishBrowse"));
  mac::auxiliaryButton(browse);
  auto* folderRow = new QHBoxLayout;
  folderRow->addWidget(m_folder, 1);
  folderRow->addWidget(browse);
  auto* folderLabel = new QLabel(tr("Library &folder:"));
  folderLabel->setBuddy(m_folder);
  gitForm->addRow(folderLabel, folderRow);
  m_status = new QLabel;
  m_status->setObjectName(QStringLiteral("publishFolderStatus"));
  m_status->setWordWrap(true);
  gitForm->addRow(QString(), m_status);
  m_remote = new QLineEdit;
  m_remote->setObjectName(QStringLiteral("publishRemote"));
  m_remote->setPlaceholderText(tr("https://host/you/my-parts.git (optional)"));
  auto* remoteLabel = new QLabel(tr("&Remote:"));
  remoteLabel->setBuddy(m_remote);
  gitForm->addRow(remoteLabel, m_remote);
  gitLayout->addLayout(gitForm);
  auto* gitButtons = new QHBoxLayout;
  auto* add = new QPushButton(tr("Add to Fold&er"));
  add->setObjectName(QStringLiteral("publishGitAdd"));
  auto* push = new QPushButton(tr("P&ush"));
  push->setObjectName(QStringLiteral("publishPush"));
  for (QPushButton* button : {add, push}) {
    mac::auxiliaryButton(button);
    gitButtons->addWidget(button);
  }
  gitButtons->addStretch(1);
  gitLayout->addLayout(gitButtons);
  m_log = new QPlainTextEdit;
  m_log->setObjectName(QStringLiteral("publishGitLog"));
  m_log->setReadOnly(true);
  m_log->setMaximumHeight(110);
  gitLayout->addWidget(m_log);
  m_git->hide();
  layout->addWidget(m_git);
  layout->addStretch(1);

  auto* buttons = new QDialogButtonBox;
  m_publish = new QPushButton(tr("&Publish"));
  m_publish->setObjectName(QStringLiteral("publishPublish"));
  m_publish->setToolTip(tr("Adds the design to the library and sends the library to MitCad Cloud for review"));
  m_manager = new QPushButton(tr("Librar&y Manager"));
  m_manager->setObjectName(QStringLiteral("publishManager"));
  m_manager->setToolTip(tr("Opens the Library Manager on this library: its components, groups and details"));
  mac::auxiliaryButton(m_manager);
  m_close = new QPushButton(tr("Close"));
  m_close->setObjectName(QStringLiteral("publishClose"));
  buttons->addButton(m_publish, QDialogButtonBox::AcceptRole);
  buttons->addButton(m_manager, QDialogButtonBox::ActionRole);
  buttons->addButton(m_close, QDialogButtonBox::RejectRole);
  mac::styleDialogButtons(buttons, m_publish);
  layout->addWidget(buttons);

  connect(m_library, &QComboBox::currentIndexChanged, this, &PublishLibraryDialog::libraryChanged);
  connect(m_libraryName, &QLineEdit::textChanged, this, &PublishLibraryDialog::updateIds);
  connect(m_name, &QLineEdit::textChanged, this, &PublishLibraryDialog::updateIds);
  connect(m_publish, &QPushButton::clicked, this, &PublishLibraryDialog::publish);
  connect(m_saveOnly, &QPushButton::clicked, this, &PublishLibraryDialog::saveOnly);
  connect(m_manager, &QPushButton::clicked, this, [this] {
    const QString dir = m_library->currentData(kLibraryDirRole).toString();
    if (m_openManager && isLibraryFolder(dir)) {
      qInfo().noquote() << QStringLiteral("Publish to Library: Library Manager on %1").arg(ownLibraryId(dir));
      m_openManager(dir);
      // The manager may have changed the library's name or added one.
      fillLibraries(dir);
    }
  });
  connect(m_close, &QPushButton::clicked, this, [this] {
    if (m_busy) {
      cancelSending();
    } else {
      accept();
    }
  });
  connect(m_gitToggle, &QToolButton::toggled, this, &PublishLibraryDialog::setGitOpen);
  connect(browse, &QPushButton::clicked, this, [this] {
    const QString dir = dialogDirectory(this, tr("Library Folder"), m_folder->text());
    if (!dir.isEmpty()) {
      m_folder->setText(QDir::toNativeSeparators(dir));
    }
  });
  connect(m_folder, &QLineEdit::textChanged, this, &PublishLibraryDialog::folderChanged);
  connect(add, &QPushButton::clicked, this, &PublishLibraryDialog::add);
  connect(push, &QPushButton::clicked, this, &PublishLibraryDialog::push);
  mac::styleDialog(this);
  fillLibraries();
  folderChanged();
  if (m_library->currentData(kLibraryKindRole).toString() == QLatin1String("new")) {
    m_libraryName->setFocus();
  } else {
    m_name->setFocus();
  }
}

void PublishLibraryDialog::setCommunity(CloudCommunity* cloud) {
  m_cloudCommunity = cloud;
  listAccountLibraries();
}

void PublishLibraryDialog::hideCloud() {
  m_cloudCommunity = nullptr;
  m_publish->hide();
  m_manager->hide();
  m_publish->setDefault(false);
  m_saveOnly->setDefault(true);
  qInfo().noquote() << QStringLiteral("Publish to Library: MitCad Cloud not available, Save to Library Only");
}

void PublishLibraryDialog::setDesignPath(const QString& path) {
  m_designPath = path;
  // The library this design was published to last, when it has one.
  if (!path.isEmpty() && m_lastDir.isEmpty()) {
    const QStringList folders = ownLibraryFoldersOfDesign(path);
    if (!folders.isEmpty()) {
      fillLibraries(folders.last());
      m_name->setFocus();
    }
  }
}

void PublishLibraryDialog::setDesignName(const QString& name) {
  m_designName = name.trimmed();
  if (m_name->text().trimmed().isEmpty()) {
    m_name->setText(m_designName);
  }
}

void PublishLibraryDialog::fillLibraries(const QString& select) {
  QString wanted = folderKey(select);
  if (wanted.isEmpty()) {
    wanted = m_lastDir.isEmpty() ? folderKey(m_library->currentData(kLibraryDirRole).toString()) : m_lastDir;
  }
  // New library… stays chosen while it was (a name being typed).
  const bool keepNew = select.isEmpty() && m_lastDir.isEmpty() &&
                       m_library->currentData(kLibraryKindRole).toString() == QLatin1String("new");
  struct Entry {
    QString dir;
    QString id;
    QString name;
  };
  QList<Entry> own;
  QStringList localIds;
  QStringList names;
  for (const QString& dir : ownLibraryFolders()) {
    const QString id = ownLibraryId(dir);
    QFile file(libraryManifestOf(dir));
    QString name;
    if (file.open(QIODevice::ReadOnly)) {
      name = QJsonDocument::fromJson(file.readAll()).object().value(QStringLiteral("name")).toString().trimmed();
    }
    own.append(Entry{dir, id, name.isEmpty() ? id : name});
    localIds << id;
    names << (name.isEmpty() ? id : name);
  }
  {
    const QSignalBlocker blocker(m_library);
    m_library->clear();
    for (const Entry& entry : own) {
      // A name two libraries share is told apart by the id.
      m_library->addItem(names.count(entry.name) > 1 ? QStringLiteral("%1 (%2)").arg(entry.name, entry.id)
                                                     : entry.name);
      const int row = m_library->count() - 1;
      m_library->setItemData(row, entry.dir, kLibraryDirRole);
      m_library->setItemData(row, QStringLiteral("own"), kLibraryKindRole);
      m_library->setItemData(row, entry.id, kLibraryIdRole);
    }
    // The account's libraries that are not on this computer: listed, not
    // chosen (their files are on the computer they were made on).
    for (const cloudlibrary::AccountLibrary& account : m_accountLibraries) {
      if (localIds.contains(account.key)) {
        continue;
      }
      m_library->addItem(tr("%1 (in MitCad Cloud, not on this computer)")
                             .arg(account.name.isEmpty() ? account.key : account.name));
      const int row = m_library->count() - 1;
      m_library->setItemData(row, QString(), kLibraryDirRole);
      m_library->setItemData(row, QStringLiteral("cloud"), kLibraryKindRole);
      m_library->setItemData(row, account.key, kLibraryIdRole);
      if (auto* model = qobject_cast<QStandardItemModel*>(m_library->model())) {
        if (QStandardItem* entry = model->item(row)) {
          entry->setEnabled(false);
        }
      }
    }
    // New library…: first when there are none of the user's own, else last.
    const int newRow = own.isEmpty() ? 0 : m_library->count();
    m_library->insertItem(newRow, tr("New library…"));
    m_library->setItemData(newRow, QStringLiteral("new"), kLibraryKindRole);
    int current = own.isEmpty() || keepNew ? newRow : 0;
    for (int row = 0; row < m_library->count() && !keepNew; ++row) {
      if (!wanted.isEmpty() && folderKey(m_library->itemData(row, kLibraryDirRole).toString()) == wanted) {
        current = row;
      }
    }
    m_library->setCurrentIndex(current);
  }
  libraryChanged();
}

void PublishLibraryDialog::listAccountLibraries() {
  if (m_cloudCommunity == nullptr || !m_cloudCommunity->hasAccount()) {
    return;
  }
  const QPointer<PublishLibraryDialog> self = this;
  m_cloudCommunity->command(cloudlibrary::myLibrariesCommand(m_cloudCommunity->service()),
                            [self](const QJsonObject& answer) {
                              if (self == nullptr || !cloudlibrary::errorText(answer).isEmpty()) {
                                return;
                              }
                              self->m_accountLibraries = cloudlibrary::readMyLibraries(answer);
                              qInfo().noquote() << QStringLiteral("Publish to Library: %1 libraries in MitCad Cloud")
                                                       .arg(self->m_accountLibraries.size());
                              if (!self->m_busy) {
                                self->fillLibraries();
                              }
                            });
}

void PublishLibraryDialog::libraryChanged() {
  const QString kind = m_library->currentData(kLibraryKindRole).toString();
  const QString dir = m_library->currentData(kLibraryDirRole).toString();
  const bool isNew = kind == QLatin1String("new");
  m_newLibrary->setVisible(isNew);
  m_manager->setEnabled(isLibraryFolder(dir));
  QString status;
  if (isNew) {
    status = tr("MitCad makes the library's folder in your MitCad documents folder.");
  } else if (kind == QLatin1String("own")) {
    const QJsonObject shown = libraryManifest(dir);
    const int count = int(shown.value(QStringLiteral("components")).toArray().size());
    status = tr("%n component(s); its id is %1.", nullptr, count).arg(str(shown, "id"));
    for (const cloudlibrary::AccountLibrary& account : m_accountLibraries) {
      if (account.key == str(shown, "id") && !account.newestVersion.isEmpty()) {
        cloudlibrary::Review review;
        review.version = account.newestVersion;
        review.state = account.newestState;
        review.reason = account.newestReason;
        status += QLatin1Char(' ') + cloudlibrary::reviewText(review);
      }
    }
  }
  m_libraryStatus->setText(status);
  m_libraryStatus->setVisible(!status.isEmpty());
  updateIds();
}

QString PublishLibraryDialog::newLibraryId() const {
  // Unique among the user's own libraries, the account's and the folders
  // under Libraries/.
  QStringList taken = ownLibraryIds();
  for (const cloudlibrary::AccountLibrary& account : m_accountLibraries) {
    taken << account.key;
  }
  const QString home = newLibrariesFolder();
  if (!home.isEmpty()) {
    taken << QDir(home).entryList(QDir::Dirs | QDir::NoDotAndDotDot);
  }
  return cloudlibrary::idFromName(m_libraryName->text(), taken, QStringLiteral("library"));
}

QString PublishLibraryDialog::componentId(const QString& dir) const {
  QStringList taken;
  for (const QJsonValue& value : libraryManifest(dir).value(QStringLiteral("components")).toArray()) {
    taken << str(value.toObject(), "id");
  }
  return cloudlibrary::idFromName(m_name->text(), taken, QStringLiteral("component"));
}

void PublishLibraryDialog::updateIds() {
  const bool isNew = m_library->currentData(kLibraryKindRole).toString() == QLatin1String("new");
  m_libraryId->setText(m_libraryName->text().trimmed().isEmpty() ? QString() : tr("Id: %1").arg(newLibraryId()));
  const QString dir = isNew ? QString() : m_library->currentData(kLibraryDirRole).toString();
  m_id->setText(m_name->text().trimmed().isEmpty() ? QString() : tr("Id: %1").arg(componentId(dir)));
}

void PublishLibraryDialog::showResult(const QString& text, bool failed) {
  m_result->setText(text);
  if (failed) {
    qInfo().noquote() << QStringLiteral("Publish to Library: failed: %1").arg(logname::text(text));
  }
}

void PublishLibraryDialog::setBusy(bool busy) {
  m_busy = busy;
  m_publish->setEnabled(!busy);
  m_saveOnly->setEnabled(!busy);
  m_library->setEnabled(!busy);
  // The Library Manager would change the library under way.
  m_manager->setEnabled(!busy);
  m_close->setText(busy ? tr("Cancel") : tr("Close"));
}

QJsonObject PublishLibraryDialog::componentFields(const QString& dir, const QString& id) const {
  const QString name = m_name->text().trimmed();
  QJsonObject fields{{QStringLiteral("dir"), dir},
                     {QStringLiteral("text"), m_design()},
                     {QStringLiteral("id"), id},
                     {QStringLiteral("name"), name.isEmpty() ? id : name},
                     // A path of group names (mitcad#2776): the category that
                     // has it, else a new one.
                     {QStringLiteral("place"), m_category->text().trimmed()},
                     {QStringLiteral("standard"), m_standard->text().trimmed()}};
  QJsonArray keywords;
  for (const QString& keyword : m_keywords->text().split(QLatin1Char(','), Qt::SkipEmptyParts)) {
    if (!keyword.trimmed().isEmpty()) {
      keywords.append(keyword.trimmed());
    }
  }
  fields.insert(QStringLiteral("keywords"), keywords);
  if (m_withPreview->isChecked()) {
    QImage image = m_preview();
    if (!image.isNull()) {
      image = image.scaled(256, 256, Qt::KeepAspectRatio, Qt::SmoothTransformation);
      QByteArray png;
      QBuffer buffer(&png);
      buffer.open(QIODevice::WriteOnly);
      image.save(&buffer, "PNG");
      fields.insert(QStringLiteral("preview"), QString::fromLatin1(png.toBase64()));
    }
  }
  return fields;
}

QJsonObject PublishLibraryDialog::addComponent(const QString& dir, const QString& id, QStringList& paths) {
  QJsonObject fields = componentFields(dir, id);
  fields.insert(QStringLiteral("cmd"), QStringLiteral("library_add"));
  const QJsonObject added = libraryCommand(fields);
  if (!errorOf(added).isEmpty()) {
    return added;
  }
  for (const QJsonValue& path : added.value(QStringLiteral("written")).toArray()) {
    if (!paths.contains(path.toString())) {
      paths << path.toString();
    }
  }
  // A library of the user's own, with this design in it (the Library
  // Manager's list, mitcad#2776).
  rememberOwnLibrary(dir, m_designPath);
  return added;
}

void PublishLibraryDialog::recordVersion(const QString& dir, const QStringList& paths, const QString& id,
                                         bool sayIt) {
  // Recorded as a version of the library's project.
  QJsonArray files;
  for (const QString& path : paths) {
    files.append(QDir(dir).filePath(path));
  }
  try {
    const rust::Box<Project> project = open_project(rustStr(dir.toUtf8()));
    QJsonObject commit{{QStringLiteral("cmd"), QStringLiteral("commit")},
                       {QStringLiteral("paths"), files},
                       {QStringLiteral("message"), tr("Add %1").arg(id)}};
    if (!m_author.isEmpty()) {
      commit.insert(QStringLiteral("fallback_author"), m_author);
    }
    const QJsonObject answer = parseObject(project->command(rustStr(compactJson(commit))));
    if (sayIt) {
      say(tr("Added %1 to the library, recorded as version %2")
              .arg(id, shortRev(answer.value(QStringLiteral("commit")).toString())));
    }
  } catch (const std::exception& e) {
    if (sayIt) {
      say(tr("Added %1 to the library; not recorded as a version: %2").arg(id, errorText(e)));
    } else {
      qInfo().noquote() << QStringLiteral("Publish to Library: not recorded as a version: %1")
                               .arg(logname::text(errorText(e)));
    }
  }
}

QString PublishLibraryDialog::addToChosenLibrary() {
  const QString kind = m_library->currentData(kLibraryKindRole).toString();
  if (m_name->text().trimmed().isEmpty()) {
    showResult(tr("Give the component a name."), true);
    m_name->setFocus();
    return {};
  }
  QString dir = m_library->currentData(kLibraryDirRole).toString();
  QString id = m_library->currentData(kLibraryIdRole).toString();
  QStringList paths;
  if (kind == QLatin1String("new")) {
    const QString name = m_libraryName->text().trimmed();
    if (name.isEmpty()) {
      showResult(tr("Give the new library a name."), true);
      m_libraryName->setFocus();
      return {};
    }
    const QString home = newLibrariesFolder();
    if (home.isEmpty()) {
      showResult(tr("This computer has no documents folder for MitCad's libraries."), true);
      return {};
    }
    id = newLibraryId();
    dir = QDir(home).filePath(id);
    if (!QDir().mkpath(dir)) {
      showResult(tr("The library's folder could not be made in your MitCad documents folder."), true);
      return {};
    }
    const QString author = m_authorName ? m_authorName().trimmed() : authorNameOf(m_author);
    const QJsonObject made = command(
        "library_init", {{QStringLiteral("dir"), dir},
                         {QStringLiteral("id"), id},
                         {QStringLiteral("name"), name},
                         {QStringLiteral("license"), m_libraryLicense->currentText()},
                         {QStringLiteral("authors"), author.isEmpty() ? QJsonArray() : QJsonArray{author}}});
    if (!errorOf(made).isEmpty()) {
      showResult(tr("The library could not be made: %1").arg(errorOf(made)), true);
      return {};
    }
    for (const QJsonValue& path : made.value(QStringLiteral("written")).toArray()) {
      paths << path.toString();
    }
    rememberOwnLibrary(dir);
    qInfo().noquote() << QStringLiteral("Publish to Library: library %1 (new)").arg(id);
  } else if (kind == QLatin1String("own") && isLibraryFolder(dir)) {
    bool sent = false;
    for (const cloudlibrary::AccountLibrary& account : m_accountLibraries) {
      sent = sent || account.key == id;
    }
    qInfo().noquote() << QStringLiteral("Publish to Library: library %1 (%2)")
                             .arg(id, sent ? QStringLiteral("account") : QStringLiteral("own"));
  } else {
    showResult(tr("Choose one of your libraries on this computer, or New library…."), true);
    return {};
  }
  const QString component = componentId(dir);
  const QJsonObject added = addComponent(dir, component, paths);
  m_lastDir = folderKey(dir);
  if (!errorOf(added).isEmpty()) {
    showResult(tr("The design could not be added: %1").arg(errorOf(added)), true);
    fillLibraries(dir);
    return {};
  }
  recordVersion(dir, paths, component, false);
  qInfo().noquote() << QStringLiteral("Publish to Library: added %1 to %2").arg(component, id);
  // The library made or added to is the one chosen from now on.
  fillLibraries(dir);
  return dir;
}

bool PublishLibraryDialog::readyForCloud() {
  if (m_cloudCommunity == nullptr) {
    showResult(tr("MitCad Cloud is not available in this window. Save to Library Only keeps the component in "
                  "your library on this computer."),
               true);
    return false;
  }
  // Off or signed out: turned on and signed in first, as Publish Design to
  // MitCad Cloud does (the sign-in in the browser accepts the terms).
  if (!m_cloudCommunity->enabled() || !m_cloudCommunity->hasAccount()) {
    qInfo().noquote() << QStringLiteral("Publish to Library: signing in to MitCad Cloud");
    m_cloudCommunity->signIn();
  }
  if (!m_cloudCommunity->enabled() || !m_cloudCommunity->hasAccount()) {
    showResult(tr("Nothing was sent: publishing needs you signed in to MitCad Cloud. Save to Library Only keeps "
                  "the component in your library on this computer."),
               true);
    return false;
  }
  return true;
}

void PublishLibraryDialog::publish() {
  if (m_busy) {
    return;
  }
  if (m_name->text().trimmed().isEmpty()) {
    showResult(tr("Give the component a name."), true);
    m_name->setFocus();
    return;
  }
  // The Community library lists each component in a group.
  if (m_category->text().trimmed().isEmpty()) {
    showResult(tr("Choose the component's group: the Community library lists every component in one."), true);
    m_category->setFocus();
    return;
  }
  if (m_library->currentData(kLibraryKindRole).toString() == QLatin1String("new") &&
      m_libraryName->text().trimmed().isEmpty()) {
    showResult(tr("Give the new library a name."), true);
    m_libraryName->setFocus();
    return;
  }
  if (!readyForCloud()) {
    return;
  }
  const QString dir = addToChosenLibrary();
  if (!dir.isEmpty()) {
    send(dir);
  }
}

void PublishLibraryDialog::saveOnly() {
  if (m_busy) {
    return;
  }
  const QString dir = addToChosenLibrary();
  if (dir.isEmpty()) {
    return;
  }
  const QJsonObject shown = libraryManifest(dir);
  showResult(tr("Added %1 to %2 on this computer. Publish sends the library to MitCad Cloud when you are ready.")
                 .arg(m_name->text().trimmed(), str(shown, "name")));
  qInfo().noquote() << QStringLiteral("Publish to Library: saved to %1 only").arg(str(shown, "id"));
}

void PublishLibraryDialog::send(const QString& dir) {
  CloudCommunity* cloud = m_cloudCommunity;
  const QJsonObject shown = libraryManifest(dir);
  const QString id = str(shown, "id");
  const QString name = str(shown, "name").isEmpty() ? id : str(shown, "name");
  setBusy(true);
  m_sendingName = name;
  const int turn = ++m_turn;
  showResult(tr("Sending %1 to MitCad Cloud…").arg(name));
  // The version: raised by a patch step when it was sent before, so that
  // publishing again just works.
  const QPointer<PublishLibraryDialog> self = this;
  cloud->command(cloudlibrary::changesCommand(cloud->service(), dir), [self, dir, id, name, turn](const QJsonObject& answer) {
    if (self == nullptr || self->m_turn != turn) {
      return;
    }
    // A library MitCad Cloud does not have yet, or one it would refuse as
    // it is (said by the submit in words), is sent as it is.
    const QString cls = answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("class")).toString();
    const QString error = cloudlibrary::errorText(answer);
    if (!error.isEmpty() && cls != QLatin1String("not_found") && cls != QLatin1String("invalid")) {
      self->setBusy(false);
      self->showResult(tr("%1 is in your library on this computer but was not sent: %2").arg(name, error), true);
      return;
    }
    const QString current = str(libraryManifest(dir), "library_version");
    const QString wanted =
        cloudlibrary::versionToSend(current, cloudlibrary::readChanges(answer).review.version);
    if (!wanted.isEmpty() && wanted != current) {
      const QJsonObject edited = command(
          "library_edit", {{QStringLiteral("dir"), dir},
                           {QStringLiteral("library"), QJsonObject{{QStringLiteral("library_version"), wanted}}}});
      if (!errorOf(edited).isEmpty()) {
        self->setBusy(false);
        self->showResult(tr("The library's version could not be raised: %1").arg(errorOf(edited)), true);
        return;
      }
      qInfo().noquote() << QStringLiteral("Publish to Library: version %1 raised to %2").arg(current, wanted);
    }
    self->submit(dir, id, name);
  });
}

void PublishLibraryDialog::submit(const QString& dir, const QString& id, const QString& name) {
  // The components' 3D views first, then the library with them (mitcad#8141).
  auto* sending = new LibrarySending(m_cloudCommunity, {dir, id, name, m_notes->toPlainText()}, this);
  m_sending = sending;
  connect(sending, &LibrarySending::progressed, this, [this](const QString& text) { showResult(text); });
  connect(sending, &LibrarySending::finished, this, [this, sending, id, name](const QJsonObject& answer) {
    sending->deleteLater();
    m_sending = nullptr;
    showSent(id, name, answer);
  });
  sending->start();
}

void PublishLibraryDialog::showSent(const QString& id, const QString& name, const QJsonObject& answer) {
  setBusy(false);
  if (cloudErrorClass(answer) == QLatin1String("cancelled")) {
    showCanceled(name);
    return;
  }
  const QString error = cloudlibrary::errorText(answer);
  if (!error.isEmpty()) {
    // What the Community library still needs, in words (the refusal's
    // missing), else the service's refusal.
    QStringList missing;
    for (const QString& text : cloudlibrary::missingOf(answer)) {
      missing << mitcad::modelMessage(text);
    }
    showResult(missing.isEmpty() ? tr("%1 is in your library on this computer but was not sent: %2").arg(name, error)
                                 : tr("%1 is in your library on this computer. Before it can be sent, the Community "
                                      "library needs this (the Library Manager fills it in):\n%2")
                                       .arg(name, missing.join(QLatin1Char('\n'))),
               true);
    return;
  }
  const cloudlibrary::Review review = cloudlibrary::readReview(answer.value(QStringLiteral("review")).toObject());
  QStringList said{cloudlibrary::sentText(name, review)};
  if (const QString without = cloudlibrary::withoutText(answer); !without.isEmpty()) {
    said << without;
  }
  showResult(said.join(QLatin1Char('\n')));
  qInfo().noquote() << QStringLiteral("Publish to Library: sent %1 %2, %3").arg(id, review.version, review.state);
  // The account's libraries again: this one's review state.
  listAccountLibraries();
}

void PublishLibraryDialog::showCanceled(const QString& name) {
  showResult(tr("Canceled: nothing was sent. %1 is in your library on this computer; the Library Manager can send it.")
                 .arg(name));
  qInfo().noquote() << QStringLiteral("Publish to Library: canceled");
}

void PublishLibraryDialog::cancelSending() {
  if (m_sending != nullptr) {
    m_sending->cancel(); // its end says it
    return;
  }
  // Still asking what was sent before: the answer comes too late now.
  ++m_turn;
  setBusy(false);
  showCanceled(m_sendingName);
}

void PublishLibraryDialog::reject() {
  if (m_busy) {
    cancelSending();
    return;
  }
  QDialog::reject();
}

void PublishLibraryDialog::setGitOpen(bool open) {
  m_gitToggle->setArrowType(open ? Qt::DownArrow : Qt::RightArrow);
  m_git->setVisible(open);
  if (open) {
    qInfo().noquote() << QStringLiteral("Publish to Library: git section opened");
    m_folder->setFocus();
  }
}

void PublishLibraryDialog::say(const QString& text) {
  m_log->appendPlainText(text);
  qInfo().noquote() << QStringLiteral("Publish: %1").arg(logname::text(text));
}

void PublishLibraryDialog::folderChanged() {
  const QString dir = m_folder->text().trimmed();
  if (dir.isEmpty()) {
    m_status->setText(tr("A folder for a new library, or one of yours."));
  } else if (isLibraryFolder(dir)) {
    const QJsonObject checked = command("library_check", {{QStringLiteral("dir"), dir}});
    m_status->setText(tr("Library %1 with %2 components")
                          .arg(str(checked, "id"))
                          .arg(checked.value(QStringLiteral("components")).toInt()));
  } else {
    m_status->setText(tr("A new library is made there, with the name and license given for New library."));
  }
}

void PublishLibraryDialog::add() {
  const QString dir = m_folder->text().trimmed();
  if (dir.isEmpty() || m_name->text().trimmed().isEmpty()) {
    say(tr("Give the library folder and the component's name."));
    return;
  }
  QStringList paths;
  if (!isLibraryFolder(dir)) {
    // A new library there: the name and licence given for New library.
    if (m_library->currentData(kLibraryKindRole).toString() != QLatin1String("new") ||
        m_libraryName->text().trimmed().isEmpty()) {
      say(tr("Choose New library… under Library and give its name: the new library in the folder takes it."));
      return;
    }
    const QString libraryId =
        cloudlibrary::idFromName(m_libraryName->text(), ownLibraryIds(), QStringLiteral("library"));
    const QString author = m_authorName ? m_authorName().trimmed() : authorNameOf(m_author);
    const QJsonObject made = command(
        "library_init", {{QStringLiteral("dir"), dir},
                         {QStringLiteral("id"), libraryId},
                         {QStringLiteral("name"), m_libraryName->text().trimmed()},
                         {QStringLiteral("license"), m_libraryLicense->currentText()},
                         {QStringLiteral("authors"), author.isEmpty() ? QJsonArray() : QJsonArray{author}}});
    if (!errorOf(made).isEmpty()) {
      say(tr("The library could not be made: %1").arg(errorOf(made)));
      return;
    }
    for (const QJsonValue& path : made.value(QStringLiteral("written")).toArray()) {
      paths << path.toString();
    }
    say(tr("Made the library %1 in %2").arg(str(made, "id"), dir));
  }
  const QString component = componentId(dir);
  const QJsonObject added = addComponent(dir, component, paths);
  if (!errorOf(added).isEmpty()) {
    say(tr("The design could not be added: %1").arg(errorOf(added)));
    return;
  }
  for (const QJsonValue& error : added.value(QStringLiteral("errors")).toArray()) {
    say(tr("Error: %1").arg(error.toString()));
  }
  for (const QJsonValue& warning : added.value(QStringLiteral("warnings")).toArray()) {
    say(tr("Warning: %1").arg(mitcad::modelMessage(warning.toString())));
  }
  recordVersion(dir, paths, component, true);
  folderChanged();
  fillLibraries();
}

void PublishLibraryDialog::choosePlace() {
  // The picker's tree: the chosen library's own groups (or the git
  // folder's), the installed libraries' and the Community tree.
  QStringList local;
  QString dir = m_library->currentData(kLibraryDirRole).toString();
  if (m_git->isVisible() && isLibraryFolder(m_folder->text().trimmed())) {
    dir = m_folder->text().trimmed();
  }
  for (const QJsonValue& category : libraryManifest(dir).value(QStringLiteral("categories")).toArray()) {
    local << str(category.toObject(), "path");
  }
  local << installedGroupPaths();
  GroupPicker picker(local, communityGroupsQuery(m_cloudCommunity), m_category->text().trimmed(), this);
  prepareModal(&picker);
  if (execDialog(&picker) == QDialog::Accepted && !picker.chosen().isEmpty()) {
    m_category->setText(picker.chosen());
    if (picker.proposed()) {
      showResult(tr("%1 is a new group: it is proposed to the curators when the library goes to the Community "
                    "library.")
                     .arg(picker.chosen()));
    }
  }
}

void PublishLibraryDialog::push() {
  const QString dir = m_folder->text().trimmed();
  if (dir.isEmpty()) {
    return;
  }
  const QString url = m_remote->text().trimmed();
  QJsonObject remoteCommand{{QStringLiteral("cmd"), QStringLiteral("push")}};
  if (!url.isEmpty()) {
    remoteCommand = {{QStringLiteral("cmd"), QStringLiteral("connect")}, {QStringLiteral("url"), url}};
    if (!m_author.isEmpty()) {
      remoteCommand.insert(QStringLiteral("fallback_author"), m_author);
    }
  }
  RemoteTask* task = RemoteTask::command(dir, remoteCommand, nullptr);
  QObject waiting;
  bool finished = false;
  const QPointer<RemoteTask> pending = task;
  const QPointer<PublishLibraryDialog> presenter = this;
  connect(task, &RemoteTask::finished, &waiting, [&finished] { finished = true; });
  connect(this, &QObject::destroyed, task, &RemoteTask::cancel);
  say(tr("Pushing %1…").arg(dir));
  task->start();
  waitDialogUntil([&] { return finished || pending == nullptr; });
  if (pending == nullptr) { return; }
  const QJsonObject answer = task->answer();
  delete task;
  if (presenter == nullptr) { return; }
  const QString error = errorOf(answer);
  say(error.isEmpty() ? tr("Pushed the library.") : tr("The push failed: %1").arg(error));
}

} // namespace mitcad
