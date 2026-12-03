// SPDX-License-Identifier: MIT
#include "LibraryDialogs.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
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
#include <QInputDialog>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QListView>
#include <QListWidget>
#include <QMenu>
#include <QMessageBox>
#include <QPixmap>
#include <QPointer>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QRadioButton>
#include <QScrollArea>
#include <QScrollBar>
#include <QSet>
#include <QSettings>
#include <QSignalBlocker>
#include <QSlider>
#include <QSplitter>
#include <QStandardItemModel>
#include <QStackedWidget>
#include <QTabBar>
#include <QTabWidget>
#include <QTableWidget>
#include <QTimer>
#include <QToolButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "../cloud/CloudCommunity.hpp"
#include "../cloud/CommunityPicker.hpp"
#include "../forms/ParameterForm.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../library/GroupPicker.hpp"
#include "../library/LibraryManager.hpp"
#include "../library/MountFrames.hpp"
#include "../library/PartFavourites.hpp"
#include "../library/PartGridLook.hpp"
#include "../library/PartPicker.hpp"
#include "../library/SupplierShops.hpp"
#include "../platform/MacDialogs.hpp"
#include "Libraries.hpp"
#include "LibraryAutoUpdate.hpp"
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

// Fetches the sources one after another (Fetch All in Libraries..., Update in
// the library browser, mitcad#317), then refreshes the dialog, and reports
// the failures in one warning. True when every source was fetched.
bool fetchAndReport(QWidget* parent, const QStringList& urls, const std::function<void()>& refresh) {
  const QList<QJsonObject> answers = fetchLibraries(parent, urls);
  QStringList failures;
  for (int i = 0; i < answers.size(); ++i) {
    const QString error = errorOf(answers[i]);
    if (!error.isEmpty()) {
      failures << QStringLiteral("%1: %2").arg(urls[i], error);
    }
  }
  qInfo().noquote() << QStringLiteral("Library fetch of %1 source(s): %2 failed")
                           .arg(urls.size())
                           .arg(failures.size());
  if (refresh) {
    refresh();
  }
  if (!failures.isEmpty()) {
    sheetWarning(parent, QObject::tr("Fetch Libraries"), failures.join(QStringLiteral("\n\n")));
  }
  return failures.isEmpty();
}

// The texts of a JSON array of strings (tags).
QStringList texts(const QJsonValue& value) {
  QStringList out;
  for (const QJsonValue& entry : value.toArray()) {
    out << entry.toString();
  }
  return out;
}

// The components a community index lists for a library it names (the
// entry's `components`, mitcad#1283) as the browser's items of kind
// "indexcomponent", each with its library's id, name, URL and licence.
// With `words` (the search's, in lower case) only those whose own name,
// id, standard and tags, with their library's name, id, description and
// tags, have every word (as library_search matches the entry).
QList<QJsonObject> indexComponentItems(const QJsonObject& library, const QStringList& words) {
  const QStringList libraryText = QStringList{str(library, "id"), str(library, "name"), str(library, "description")} +
                                  texts(library.value(QStringLiteral("tags")));
  QList<QJsonObject> items;
  for (const QJsonValue& value : library.value(QStringLiteral("components")).toArray()) {
    const QJsonObject component = value.toObject();
    const QString id = str(component, "id");
    if (id.isEmpty()) {
      continue;
    }
    const QString name = str(component, "name").isEmpty() ? id : str(component, "name");
    const QStringList tags = texts(component.value(QStringLiteral("tags")));
    const QString haystack =
        (libraryText + QStringList{id, name, str(component, "standard")} + tags).join(QLatin1Char(' ')).toLower();
    if (!std::all_of(words.cbegin(), words.cend(),
                     [&haystack](const QString& word) { return haystack.contains(word); })) {
      continue;
    }
    items.append(QJsonObject{{QStringLiteral("item"), QStringLiteral("indexcomponent")},
                             {QStringLiteral("id"), id},
                             {QStringLiteral("name"), name},
                             {QStringLiteral("tags"), QJsonArray::fromStringList(tags)},
                             {QStringLiteral("library"), str(library, "id")},
                             {QStringLiteral("library_name"), str(library, "name")},
                             {QStringLiteral("url"), str(library, "url")},
                             {QStringLiteral("license"), library.value(QStringLiteral("license"))},
                             {QStringLiteral("description"), str(library, "description")},
                             {QStringLiteral("index"), str(library, "index")},
                             {QStringLiteral("fetched"), false}});
  }
  return items;
}

} // namespace

// ---------------------------------------------------------------------------
// LibrariesDialog

LibrariesDialog::LibrariesDialog(QWidget* parent) : QDialog(parent) {
  setWindowTitle(tr("Library Sources")); // as its command (mitcad#1250)
  resize(820, 420);
  auto* layout = new QVBoxLayout(this);
  auto* intro = new QLabel(tr("Component libraries and community indexes are git repositories. The components a design "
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
  useGit->setToolTip(tr("Fetch every library with git (SSH addresses, sign-ins)"));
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
                                              tr("A library's or a community index's git URL (https:// or ssh://):"),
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
    QStringList versions;
    if (!info.isEmpty()) {
      what = str(info, "kind") == QLatin1String("index")
                 ? tr("Index: %1 (%2 libraries)").arg(str(info, "name")).arg(info.value(QStringLiteral("entries")).toInt())
                 : QStringLiteral("%1 (%2)").arg(str(info, "name"), str(info, "id"));
      for (const QJsonValue& version : info.value(QStringLiteral("versions")).toArray()) {
        versions << versionText(version.toObject());
      }
    }
    m_table->setItem(row, kLibraryColumn, new QTableWidgetItem(what));
    m_table->setItem(row, kVersionsColumn, new QTableWidgetItem(versions.join(QStringLiteral(", "))));
    m_table->setItem(row, kLicenceColumn, new QTableWidgetItem(info.value(QStringLiteral("license")).toString()));
    qInfo().noquote() << QStringLiteral("Library source %1 (%2): %3; versions %4; auto-update %5")
                             .arg(source.url, source.enabled ? QStringLiteral("on") : QStringLiteral("off"), what,
                                  versions.join(QStringLiteral(", ")),
                                  source.autoUpdate ? QStringLiteral("on") : QStringLiteral("off"));
  }
  m_table->blockSignals(false);
  m_table->resizeColumnToContents(kOnColumn);
  m_table->resizeColumnToContents(kAutoColumn);
  m_table->resizeColumnToContents(kLibraryColumn);
  if (m_table->rowCount() > 0 && m_table->currentRow() < 0) {
    m_table->setCurrentCell(0, kSourceColumn);
  }
}

void LibrariesDialog::addUrl(const QString& url) {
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

QString LibraryBrowser::viewName(View view) {
  switch (view) {
  case View::Installed:
    return tr("Installed");
  case View::Community:
    return tr("Community");
  case View::Favorites:
    return tr("Favorites");
  case View::Cloud:
    return tr("MitCad Cloud");
  }
  return tr("Installed");
}

LibraryBrowser::LibraryBrowser(View view, QWidget* parent, CloudCommunity* cloud, JsonRunner formQuery)
    : QDialog(parent), m_view(view), m_formQuery(std::move(formQuery)) {
  // The MitCad Cloud tab (mitcad#2360) only while MitCad Cloud is on.
  const bool withCloud = cloud != nullptr && cloud->enabled();
  if (m_view == View::Cloud && !withCloud) {
    m_view = View::Installed;
  }
  // One window for every view (mitcad#1283), titled as its command.
  setWindowTitle(tr("Browse Components"));
  resize(1180, 680);
  auto* layout = new QVBoxLayout(this);
  // The views as tabs above the grid; the search, the filters and the
  // selection stay when another is chosen.
  m_views = new QTabBar;
  m_views->setObjectName(QStringLiteral("libraryView"));
  m_views->setAccessibleName(tr("Components to browse"));
  m_views->setExpanding(false);
  m_views->setDrawBase(false);
  m_views->addTab(tr("I&nstalled"));
  m_views->setTabToolTip(0, tr("Components of the libraries you have"));
  m_views->addTab(tr("Co&mmunity"));
  m_views->setTabToolTip(1, tr("Libraries and components the community indexes list; Get Library fetches them"));
  m_views->addTab(tr("&Favorites"));
  m_views->setTabToolTip(2, tr("The components you starred"));
  if (withCloud) {
    m_views->addTab(tr("MitCad Clou&d"));
    m_views->setTabToolTip(3, tr("Parts others published in the MitCad Cloud Community"));
  }
  m_views->setCurrentIndex(static_cast<int>(m_view));
  layout->addWidget(m_views);
  QStringList tabs;
  for (int i = 0; i < m_views->count(); ++i) {
    tabs << m_views->tabText(i).remove(QLatin1Char('&'));
  }
  qInfo().noquote() << QStringLiteral("Library browser views: %1").arg(tabs.join(QStringLiteral(" | ")));
  // The results are the part picker's grid (mitcad#418): its search runs
  // library_search here (the licence filter beside it).
  m_grid = new PartGrid;
  m_grid->setExternalSearch(true);
  m_grid->view()->setObjectName(QStringLiteral("libraryResults"));
  m_search = m_grid->searchField();
  m_search->setObjectName(QStringLiteral("librarySearch"));
  m_search->setPlaceholderText(tr("Search: name, standard, size, tag (e.g. 4762, washer, M5)"));
  mac::styleSearchField(m_search, m_search->placeholderText());
  m_license = new QComboBox;
  m_license->setObjectName(QStringLiteral("libraryLicense"));
  const QStringList accepted = acceptedLicenses();
  m_license->addItem(tr("Accepted licenses"), accepted);
  for (const QString& id : accepted) {
    m_license->addItem(id, QStringList{id});
  }
  m_license->addItem(tr("Any license"), QVariant());
  m_license->setToolTip(tr("The licenses a component may have to be shown"));
  m_unlicensed = new QCheckBox(tr("Show items &without a license"));
  m_grid->addFilter(m_license);
  m_grid->addFilter(m_unlicensed);
  // Where the components come from (mitcad#2776): the Community library of
  // MitCad Cloud in the same tree while MitCad Cloud is on.
  m_cloud = cloud;
  m_source = new QComboBox;
  m_source->setObjectName(QStringLiteral("librarySource"));
  m_source->setAccessibleName(tr("Source"));
  m_source->setToolTip(tr("Where the components shown come from"));
  m_source->addItem(tr("All sources"), QStringLiteral("all"));
  m_source->addItem(tr("Installed"), QStringLiteral("installed"));
  m_source->addItem(tr("My own"), QStringLiteral("own"));
  if (withCloud) {
    m_source->addItem(tr("Community"), QStringLiteral("community"));
  }
  m_grid->addFilter(m_source);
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
  m_details->setWordWrap(true);
  m_details->setTextFormat(Qt::RichText);
  m_details->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  m_details->setTextInteractionFlags(Qt::TextSelectableByMouse);
  m_details->setMinimumWidth(320);
  side->addWidget(m_details);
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
  m_form->hide();
  side->addWidget(m_form);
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
  m_link->setToolTip(tr("Read only; follows the version chosen for it"));
  m_copy = new QRadioButton(tr("Co&py"));
  m_copy->setToolTip(tr("Editable, with its history"));
  m_link->setChecked(true);
  side->addWidget(m_link);
  side->addWidget(m_copy);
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
  // The libraries' page, and the MitCad Cloud tab's (mitcad#2360).
  m_pages = new QStackedWidget;
  m_pages->addWidget(split);
  if (withCloud) {
    m_picker = new CommunityPicker(cloud);
    m_pages->addWidget(m_picker);
  }
  layout->addWidget(m_pages, 1);
  auto* buttons = new QDialogButtonBox;
  // The same window as Tools › Libraries › Library Sources… (mitcad#1283).
  auto* libraries = new QPushButton(tr("Li&brary Sources…"));
  libraries->setObjectName(QStringLiteral("libraryBrowserSources"));
  libraries->setToolTip(tr("The component libraries and community indexes to use; fetch them"));
  // Fetches every enabled source, as Fetch All in Library Sources...
  // (mitcad#317).
  auto* update = new QPushButton(tr("&Update"));
  update->setObjectName(QStringLiteral("libraryUpdate"));
  update->setToolTip(tr("Fetch newer versions of all enabled libraries"));
  // One primary button that follows the selected item (mitcad#1283):
  // Insert while its library is here, Get Library while it is not.
  m_primary = new QPushButton(tr("&Insert"));
  m_primary->setObjectName(QStringLiteral("libraryPrimary"));
  auto* close = new QPushButton(tr("Close"));
  buttons->addButton(libraries, QDialogButtonBox::ResetRole);
  buttons->addButton(update, QDialogButtonBox::ResetRole);
  buttons->addButton(m_primary, QDialogButtonBox::AcceptRole);
  buttons->addButton(close, QDialogButtonBox::RejectRole);
  mac::styleDialogButtons(buttons, m_primary, true);
  layout->addWidget(buttons);
  m_primary->setEnabled(false);
  m_sources = libraries;
  m_update = update;
  connect(m_views, &QTabBar::currentChanged, this, [this](int index) {
    const View last = m_picker != nullptr ? View::Cloud : View::Favorites;
    if (index >= 0 && index <= static_cast<int>(last)) {
      setView(static_cast<View>(index));
    }
  });
  if (m_picker != nullptr) {
    connect(m_picker, &CommunityPicker::actionChanged, this, [this] {
      if (m_view == View::Cloud) {
        setCloudPrimary();
      }
    });
    // A double click on a card inserts, as a tile does.
    connect(m_picker->findChild<QListWidget*>(QStringLiteral("communityResults")), &QListWidget::itemActivated, this,
            [this] {
              if (m_view == View::Cloud && m_primary->isEnabled()) {
                primary();
              }
            });
  }
  connect(m_grid, &PartGrid::searchChanged, this, &LibraryBrowser::search);
  connect(m_license, &QComboBox::currentIndexChanged, this, &LibraryBrowser::search);
  connect(m_unlicensed, &QCheckBox::toggled, this, &LibraryBrowser::search);
  connect(m_source, &QComboBox::currentIndexChanged, this, [this] {
    qInfo().noquote() << QStringLiteral("Library browser source: %1").arg(m_source->currentData().toString());
    search();
  });
  // Opening a group asks the Community catalog for it (mitcad#2776).
  connect(m_grid, &PartGrid::tilesChanged, this, [this] {
    if (m_grid->groupShown() != m_groupSeen) {
      m_groupSeen = m_grid->groupShown();
      askCommunity();
    }
  });
  connect(m_grid, &PartGrid::currentChanged, this, &LibraryBrowser::select);
  connect(m_version, &QComboBox::currentIndexChanged, this, &LibraryBrowser::showVersion);
  connect(m_grid, &PartGrid::activated, this, [this] {
    if (m_primary->isEnabled()) {
      primary();
    }
  });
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
  // An option chosen may make other fields (mitcad#810): the tab order again.
  connect(m_size, &SizeChooser::optionsChanged, this, &LibraryBrowser::orderFields);
  // A background fetch at start-up that brought something new while the
  // browser is open (mitcad#576): listed, the selection kept.
  connect(&LibraryAutoUpdate::instance(), &LibraryAutoUpdate::updated, this, [this] {
    qInfo().noquote() << QStringLiteral("Library browser: libraries updated in the background");
    if (m_view != View::Cloud) {
      refresh();
    }
  });
  // Up and Down in the search field move through the results (the grid's).
  qInfo().noquote() << QStringLiteral("Library browser view: %1").arg(viewName(m_view));
  // Where this view was left last time: opened there again.
  {
    const QSettings settings;
    const QString base = QStringLiteral("libraryBrowser/view%1/").arg(static_cast<int>(m_view));
    m_restoreGroup = settings.value(base + QStringLiteral("group")).toString();
    m_restoreKey = settings.value(base + QStringLiteral("component")).toString();
    m_restorePending = !m_restoreGroup.isEmpty() || !m_restoreKey.isEmpty();
  }
  search();
  qInfo().noquote() << QStringLiteral("Part picker opened: %1 parts for %2").arg(m_items.size()).arg(windowTitle());
  m_search->setFocus();
  if (m_view == View::Cloud) {
    showPage(true);
  }
}

void LibraryBrowser::setView(View view) {
  if (view == m_view) {
    return;
  }
  const bool fromCloud = m_view == View::Cloud;
  m_view = view;
  if (m_views->currentIndex() != static_cast<int>(view)) {
    const QSignalBlocker quiet(m_views);
    m_views->setCurrentIndex(static_cast<int>(view));
  }
  qInfo().noquote() << QStringLiteral("Library browser view: %1").arg(viewName(view));
  if (view == View::Cloud) {
    showPage(true);
    return;
  }
  if (fromCloud) {
    showPage(false);
  }
  // The search again with the same text and filters, the selected item
  // kept when the view lists it too.
  refresh();
}

void LibraryBrowser::showPage(bool cloud) {
  if (cloud && m_picker == nullptr) {
    return;
  }
  m_pages->setCurrentIndex(cloud ? 1 : 0);
  // Library Sources… and Update are the libraries'.
  m_sources->setVisible(!cloud);
  m_update->setVisible(!cloud);
  if (cloud) {
    // Nothing is asked of MitCad Cloud before the tab is first shown.
    m_picker->activate();
    setCloudPrimary();
    if (auto* field = m_picker->findChild<QLineEdit*>(QStringLiteral("communitySearch"))) {
      field->setFocus();
    }
  } else {
    m_search->setFocus();
  }
}

void LibraryBrowser::setCloudPrimary() {
  const CommunityPicker::Action action = m_picker->action();
  m_primaryGets = false;
  m_primary->setText(action == CommunityPicker::Action::SignIn ? tr("&Sign In…") : tr("&Insert"));
  m_primary->setToolTip(action == CommunityPicker::Action::SignIn
                            ? tr("Sign in to MitCad Cloud with your account in the browser")
                            : tr("Copy the part into your MitCad Cloud projects and place it in the design, linked"));
  m_primary->setEnabled(action != CommunityPicker::Action::None);
  const QString state = QStringLiteral("%1%2").arg(
      action == CommunityPicker::Action::SignIn ? QStringLiteral("Sign In") : QStringLiteral("Insert"),
      action == CommunityPicker::Action::None ? QStringLiteral(" (off)") : QString());
  if (state != m_primaryLogged) {
    m_primaryLogged = state;
    qInfo().noquote() << QStringLiteral("Library browser button: %1").arg(state);
  }
}

void LibraryBrowser::setPrimary(bool get, bool enabled) {
  // The MitCad Cloud tab's button is its own (setCloudPrimary).
  if (m_view == View::Cloud) {
    return;
  }
  m_primaryGets = get;
  m_primary->setText(get ? tr("&Get Library") : tr("&Insert"));
  m_primary->setToolTip(get ? tr("Fetch the library of this item; then Insert places its components")
                            : tr("Place the component in the design"));
  m_primary->setEnabled(enabled);
  const QString state = QStringLiteral("%1%2").arg(get ? QStringLiteral("Get Library") : QStringLiteral("Insert"),
                                                  enabled ? QString() : QStringLiteral(" (off)"));
  if (state != m_primaryLogged) {
    m_primaryLogged = state;
    qInfo().noquote() << QStringLiteral("Library browser button: %1").arg(state);
  }
}

void LibraryBrowser::primary() {
  if (!m_primary->isEnabled()) {
    return;
  }
  if (m_view == View::Cloud && m_picker != nullptr) {
    // Insert from Community (mitcad#2360): the window fetches and inserts
    // the part once the browser closes; Sign In… stays here.
    if (m_picker->action() == CommunityPicker::Action::SignIn) {
      m_picker->signIn();
      return;
    }
    if (m_picker->action() != CommunityPicker::Action::Insert) {
      return;
    }
    m_cloudChoice = CloudChoice{m_picker->publication(), m_picker->meta(), m_picker->licence(), m_picker->design()};
    qInfo().noquote() << QStringLiteral("Library browser: insert from the Community %1 (%2)")
                             .arg(m_cloudChoice->publication.shortId,
                                  m_cloudChoice->licence.isEmpty() ? QStringLiteral("its license")
                                                                   : m_cloudChoice->licence);
    accept();
    return;
  }
  if (m_primaryGets) {
    getLibrary();
  } else {
    insert();
  }
}

void LibraryBrowser::setUsedParts(const QList<UsedPart>& used) { m_grid->setUsedParts(used); }

int LibraryBrowser::currentIndex() const {
  const QString key = m_grid->currentKey();
  return key.isEmpty() ? -1 : static_cast<int>(m_keys.indexOf(key));
}

void LibraryBrowser::search() {
  QJsonObject query{{QStringLiteral("text"), m_search->text()},
                    {QStringLiteral("unlicensed"), m_unlicensed->isChecked()}};
  const QVariant licenses = m_license->currentData();
  if (licenses.isValid()) {
    query.insert(QStringLiteral("licenses"), QJsonArray::fromStringList(licenses.toStringList()));
  }
  // The enabled sources (mitcad#949): a library an index offers that one
  // of them has under another id is left out, logged once.
  const QStringList sources = LibrarySettings::load().enabledUrls();
  query.insert(QStringLiteral("sources"), QJsonArray::fromStringList(sources));
  const QJsonObject answer = command("library_search", query);
  // Which clones it read: one per repository, removed sources' left out
  // (mitcad#1436).
  logLibraryClones(answer);
  m_items = {};
  const QJsonArray components = answer.value(QStringLiteral("components")).toArray();
  QStringList leftOut;
  const bool community = m_view == View::Community;
  const QJsonArray libraries = browserLibraries(answer, sources, community, &leftOut);
  logLeftOutLibraries(leftOut);
  const auto addAll = [this](const QJsonArray& list, const char* kind) {
    for (const QJsonValue& value : list) {
      QJsonObject item = value.toObject();
      item.insert(QStringLiteral("item"), QLatin1String(kind));
      m_items.append(item);
    }
  };
  int indexComponents = 0;
  if (m_view == View::Community) {
    // Each library an index names, the components of one not fetched
    // after it (the index's list, mitcad#1283): Get Library fetches them.
    const QStringList words = m_search->text().toLower().split(QLatin1Char(' '), Qt::SkipEmptyParts);
    for (const QJsonValue& value : libraries) {
      QJsonObject library = value.toObject();
      library.insert(QStringLiteral("item"), QLatin1String("library"));
      m_items.append(library);
      if (library.value(QStringLiteral("fetched")).toBool()) {
        continue;
      }
      for (const QJsonObject& item : indexComponentItems(library, words)) {
        m_items.append(item);
        ++indexComponents;
      }
    }
    addAll(components, "component");
  } else if (m_view == View::Favorites) {
    // The starred components (a star of any of a component's rows).
    QSet<QString> starred;
    for (const PartStar& star : PartFavourites::instance().starredParts()) {
      starred.insert(star.library + QLatin1Char('|') + star.component);
    }
    QJsonArray favorites;
    for (const QJsonValue& value : components) {
      const QJsonObject component = value.toObject();
      if (starred.contains(str(component, "library") + QLatin1Char('|') + str(component, "id"))) {
        favorites.append(component);
      }
    }
    addAll(favorites, "component");
    qInfo().noquote() << QStringLiteral("Library browser favorites: %1 of %2 components starred")
                             .arg(favorites.size())
                             .arg(components.size());
  } else {
    addAll(components, "component");
    addAll(libraries, "library");
  }
  // The Source filter (mitcad#2776): the installed libraries, the user's
  // own, the Community library of MitCad Cloud, or all of them.
  const QString source = m_source->currentData().toString();
  if (source == QLatin1String("community")) {
    m_items = {};
  } else if (source == QLatin1String("own")) {
    const QStringList own = ownLibraryIds();
    QJsonArray kept;
    for (const QJsonValue& value : m_items) {
      const QJsonObject item = value.toObject();
      if (str(item, "item") == QLatin1String("component") && own.contains(str(item, "library"))) {
        kept.append(item);
      }
    }
    m_items = kept;
  }
  // The Community library's components in the same tree, those of a
  // library installed already left to their installed tiles.
  if (communityOn() && (source == QLatin1String("all") || source == QLatin1String("community"))) {
    QSet<QString> installed;
    for (const QJsonValue& value : components) {
      installed.insert(str(value.toObject(), "library"));
    }
    for (const cloudlibrary::Component& component : m_community) {
      if (installed.contains(component.library)) {
        continue;
      }
      m_items.append(QJsonObject{{QStringLiteral("item"), QStringLiteral("cloudcomponent")},
                                 {QStringLiteral("library"), component.library},
                                 {QStringLiteral("library_name"), component.libraryName},
                                 {QStringLiteral("version"), component.version},
                                 {QStringLiteral("id"), component.key},
                                 {QStringLiteral("name"), component.name},
                                 {QStringLiteral("standard"), component.standard},
                                 {QStringLiteral("group"), component.groupPath.isEmpty() ? component.category
                                                                                         : component.groupPath},
                                 {QStringLiteral("license"), component.licence},
                                 {QStringLiteral("tags"), QJsonArray::fromStringList(component.tags)},
                                 {QStringLiteral("verified"), component.verified}});
    }
  }
  // The grid's tiles: the components with their pictures (read as they come
  // into sight), an index's libraries and their components in "Libraries
  // to get".
  QList<PickerPart> parts;
  m_keys.clear();
  for (const QJsonValue& value : m_items) {
    const QJsonObject item = value.toObject();
    const QString kind = str(item, "item");
    PickerPart part;
    if (kind == QLatin1String("component")) {
      part = pickerPart(item);
    } else if (kind == QLatin1String("cloudcomponent")) {
      // A Community component (mitcad#2776): in its curated group of the
      // one tree, its badges under its name; no picture until fetched.
      part.library = str(item, "library");
      part.libraryName = str(item, "library_name");
      part.component = str(item, "id");
      part.name = str(item, "name");
      part.standard = str(item, "standard");
      part.license = str(item, "license");
      part.keywords = texts(item.value(QStringLiteral("tags")));
      QStringList names;
      for (const QString& name : str(item, "group").split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
        names << name.trimmed();
      }
      if (!names.isEmpty()) {
        QList<int> order;
        for (qsizetype i = 0; i < names.size(); ++i) {
          order << 100000;
        }
        part.groups.append(PartGroupPath{names.join(QLatin1Char('/')), names, order});
        part.category = names.join(QLatin1Char('/'));
        part.categories = {part.category};
      }
      part.sizes = item.value(QStringLiteral("verified")).toBool() ? tr("Community · Verified") : tr("Community");
      part.preview = false;
    } else if (kind == QLatin1String("indexcomponent")) {
      part.library = str(item, "library");
      part.libraryName = str(item, "library_name");
      part.component = str(item, "id");
      part.name = str(item, "name");
      part.url = str(item, "url");
      part.description = str(item, "description");
      for (const QJsonValue& tag : item.value(QStringLiteral("tags")).toArray()) {
        part.keywords << tag.toString();
      }
      part.license = item.value(QStringLiteral("license")).toString();
      part.preview = false;
      part.libraryEntry = true;
    } else {
      part.library = str(item, "id");
      part.libraryName = str(item, "name");
      part.name = str(item, "name");
      part.url = str(item, "url");
      part.description = str(item, "description");
      part.license = item.value(QStringLiteral("license")).toString();
      part.preview = false;
      part.libraryEntry = true;
    }
    part.key = itemKey(item);
    m_keys << part.key;
    parts.append(part);
  }
  m_grid->setParts(parts);
  qInfo().noquote() << QStringLiteral("Library search '%1': %2 components, %3 libraries, %4 hidden by the licence")
                           .arg(m_search->text())
                           .arg(components.size())
                           .arg(libraries.size())
                           .arg(answer.value(QStringLiteral("hidden")).toInt());
  if (indexComponents > 0) {
    qInfo().noquote() << QStringLiteral("Library browser: %1 components of libraries to get").arg(indexComponents);
  }
  if (m_restorePending && m_search->text().trimmed().isEmpty()) {
    restorePlace();
  } else {
    m_grid->selectFirst(false);
  }
  select();
  askCommunity();
}

namespace {
// The grid's current part as the log names it ("library/component").
QString shownPart(const PartGrid* grid) {
  const PickerPart* part = grid->currentPart();
  return part == nullptr ? QStringLiteral("none") : QStringLiteral("%1/%2").arg(part->library, part->component);
}
} // namespace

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

void LibraryBrowser::done(int result) {
  if (m_view != View::Cloud) {
    QSettings settings;
    const QString base = QStringLiteral("libraryBrowser/view%1/").arg(static_cast<int>(m_view));
    settings.setValue(base + QStringLiteral("group"), m_grid->groupShown());
    settings.setValue(base + QStringLiteral("component"), m_grid->currentKey());
    qInfo().noquote() << QStringLiteral("Library browser left at: group %1, component %2")
                             .arg(m_grid->groupShown(), shownPart(m_grid));
  }
  QDialog::done(result);
}

bool LibraryBrowser::communityOn() const {
  return m_cloud != nullptr && m_cloud->enabled() && m_view != View::Favorites && m_view != View::Cloud;
}

void LibraryBrowser::askCommunity() {
  const QString source = m_source->currentData().toString();
  if (!communityOn() || (source != QLatin1String("all") && source != QLatin1String("community"))) {
    return;
  }
  // The group shown when it is a group of the tree (its key, a path of
  // names in lower case, which the catalogue takes in any case).
  QString group = m_grid->groupShown();
  if (group == PartGrid::kAll || group == PartGrid::kFavourites || group == PartGrid::kInDesign ||
      group == PartGrid::kLibraries || group == PartGrid::kOther) {
    group.clear();
  }
  const QString text = m_search->text().trimmed();
  const QString key = text + QLatin1Char('\n') + group;
  if (key == m_communityAsked) {
    return;
  }
  m_communityAsked = key;
  qInfo().noquote() << QStringLiteral("Library browser: Community catalog \"%1\" in %2")
                           .arg(text, group.isEmpty() ? QStringLiteral("all groups") : group);
  const QPointer<LibraryBrowser> self = this;
  m_cloud->command(cloudlibrary::componentsCommand(m_cloud->service(), text, group),
                   [self, key, text](const QJsonObject& answer) {
                     if (self == nullptr || key != self->m_communityAsked) {
                       return;
                     }
                     const QString error = cloudlibrary::errorText(answer);
                     if (!error.isEmpty()) {
                       qInfo().noquote() << QStringLiteral("Library browser: Community catalog failed: %1").arg(error);
                       return;
                     }
                     // The answer joins those of other groups with the same
                     // search, each component once; another search starts
                     // again.
                     if (text != self->m_communityText) {
                       self->m_community.clear();
                       self->m_communityText = text;
                     }
                     for (const cloudlibrary::Component& component : cloudlibrary::readComponents(answer)) {
                       bool known = false;
                       for (const cloudlibrary::Component& had : self->m_community) {
                         known = known || (had.library == component.library && had.key == component.key);
                       }
                       if (!known) {
                         self->m_community << component;
                       }
                     }
                     qInfo().noquote() << QStringLiteral("Library browser: %1 Community components")
                                              .arg(self->m_community.size());
                     const QString current = self->m_grid->currentKey();
                     self->search();
                     if (!current.isEmpty()) {
                       self->m_grid->setCurrent(current);
                       self->select();
                     }
                   });
}

void LibraryBrowser::select() {
  const int row = currentIndex();
  m_version->blockSignals(true);
  m_version->clear();
  m_version->blockSignals(false);
  m_size->setTable({});
  m_withForm = false;
  placeVersion();
  m_form->hide();
  m_size->show();
  fitDetails();
  m_rowDetails->hide();
  setSupplierPartsCount(m_supplierButton, 0);
  showParts({});
  // Off until the item shows what it can do; logged by setPrimary only
  // when the outcome differs from what it was.
  m_primary->setEnabled(false);
  m_shown = {};
  if (row < 0 || row >= m_items.size()) {
    setPrimary(false, false);
    // Parts found, but none in the group shown under the search and the
    // filters (mitcad#1015): say so, not that nothing is fetched or found.
    const QString reason = m_grid->emptyReason();
    if (!reason.isEmpty()) {
      m_details->setText(tr("<p>%1 Choose another group, or change the search or the filters.</p>")
                             .arg(reason.toHtmlEscaped()));
      qInfo().noquote() << QStringLiteral("Library browser empty: %1").arg(reason);
      return;
    }
    // No enabled source fetched yet (a fresh install): Update fetches them
    // (mitcad#317); Library Sources... adds sources.
    if (!anySourceFetched()) {
      m_details->setText(tr("<p>No library is fetched yet. Press <b>Update</b> to fetch the enabled libraries; "
                            "add sources in <b>Library Sources…</b>.</p>"));
      qInfo().noquote() << QStringLiteral("Library browser empty: nothing fetched yet, press Update");
      return;
    }
    // Favorites without a star that the search leaves (mitcad#1283).
    if (m_view == View::Favorites) {
      m_details->setText(tr("<p>No favorites here. Star a component (the star on its tile, or Ctrl+D) in "
                            "<b>Installed</b> or <b>Community</b> to list it in <b>Favorites</b>.</p>"));
      qInfo().noquote() << QStringLiteral("Library browser empty: no favorites");
      return;
    }
    m_details->setText(tr("<p>Nothing found. Fetch newer versions with <b>Update</b> or add sources in "
                          "<b>Library Sources…</b>; items without an accepted license are hidden unless asked "
                          "for.</p>"));
    qInfo().noquote() << QStringLiteral("Library browser empty: nothing found");
    return;
  }
  const QJsonObject item = m_items[row].toObject();
  if (str(item, "item") == QLatin1String("cloudcomponent")) {
    // A Community component (mitcad#2776): what the catalogue says; its
    // library is fetched from MitCad Cloud when it is inserted.
    const QString license = str(item, "license");
    const QStringList tags = texts(item.value(QStringLiteral("tags")));
    QStringList badges{tr("Community")};
    if (item.value(QStringLiteral("verified")).toBool()) {
      badges << tr("Verified");
    }
    m_details->setText(
        tr("<h3>%1</h3><p><b>%2</b></p><p><b>Library:</b> %3, version %4 in the MitCad Cloud Community library<br>"
           "<b>Group:</b> %5</p><p><b>Standard:</b> %6</p><p><b>License:</b> %7 %8</p>%9"
           "<p><b>Insert</b> gets the library's version from MitCad Cloud and places the component; the design keeps "
           "that version.</p>")
            .arg(escaped(str(item, "name")), escaped(badges.join(QStringLiteral(" · "))),
                 escaped(str(item, "library_name")), escaped(str(item, "version")), escaped(str(item, "group")),
                 str(item, "standard").isEmpty() ? tr("none") : escaped(str(item, "standard")),
                 license.isEmpty() ? tr("the library's") : escaped(license), escaped(licenseNote(license)),
                 tags.isEmpty() ? QString()
                                : tr("<p><b>Tags:</b> %1</p>").arg(escaped(tags.join(QStringLiteral(", "))))));
    setPrimary(false, true);
    qInfo().noquote() << QStringLiteral("Library browser selected %1/%2 of the Community library %3, licence %4")
                             .arg(str(item, "library"), str(item, "id"), str(item, "version"),
                                  license.isEmpty() ? QStringLiteral("the library's") : license);
    return;
  }
  if (str(item, "item") == QLatin1String("indexcomponent")) {
    // A component of a library an index names, not fetched (mitcad#1283):
    // what the index says, and Get Library.
    const QString license = item.value(QStringLiteral("license")).toString();
    const QStringList tags = texts(item.value(QStringLiteral("tags")));
    m_details->setText(tr("<h3>%1</h3><p><b>Library:</b> %2 (%3), not fetched yet<br>%4</p><p><b>License:</b> %5 %6</p>"
                          "%7<p>Press <b>Get Library</b> to fetch the library; then <b>Insert</b> places the "
                          "component.</p>")
                           .arg(escaped(str(item, "name")), escaped(str(item, "library_name")),
                                escaped(str(item, "library")), escaped(str(item, "url")),
                                license.isEmpty() ? tr("none") : escaped(license), escaped(licenseNote(license)),
                                tags.isEmpty() ? QString()
                                               : tr("<p><b>Tags:</b> %1</p>")
                                                     .arg(escaped(tags.join(QStringLiteral(", "))))));
    setPrimary(true, true);
    qInfo().noquote()
        << QStringLiteral("Library browser selected %1/%2 of a library to get (%3), licence %4: Get Library")
               .arg(str(item, "library"), str(item, "id"), str(item, "url"),
                    license.isEmpty() ? QStringLiteral("none") : license);
    return;
  }
  if (str(item, "item") == QLatin1String("library")) {
    QStringList components;
    for (const QJsonValue& c : item.value(QStringLiteral("components")).toArray()) {
      components << escaped(str(c.toObject(), "name"));
    }
    QStringList reviewed;
    for (const QJsonValue& r : item.value(QStringLiteral("reviewed")).toArray()) {
      reviewed << escaped(str(r.toObject(), "label").isEmpty() ? shortRev(str(r.toObject(), "rev"))
                                                                 : str(r.toObject(), "label"));
    }
    const QString license = item.value(QStringLiteral("license")).toString();
    QStringList maintainers;
    for (const QJsonValue& m : item.value(QStringLiteral("maintainers")).toArray()) {
      maintainers << escaped(m.toString());
    }
    m_details->setText(tr("<h3>%1</h3><p>%2</p><p><b>Library</b> in %3<br>%4</p><p><b>License:</b> %5 %6</p>"
                          "<p><b>Maintainers:</b> %7</p><p><b>Components:</b> %8</p><p><b>Reviewed versions:</b> %9</p>")
                           .arg(escaped(str(item, "name")), escaped(str(item, "description")),
                                escaped(str(item, "index")), escaped(str(item, "url")),
                                license.isEmpty() ? tr("none") : escaped(license), escaped(licenseNote(license)),
                                maintainers.join(QStringLiteral(", ")), components.join(QStringLiteral(", ")),
                                reviewed.isEmpty() ? tr("none") : reviewed.join(QStringLiteral(", "))));
    // Get Library while it is not here; a fetched one lists its components
    // (nothing to insert from its own tile).
    const bool fetched = item.value(QStringLiteral("fetched")).toBool();
    setPrimary(!fetched, !fetched);
    qInfo().noquote() << QStringLiteral("Library browser selected library %1 (%2), licence %3, %4")
                             .arg(str(item, "id"), str(item, "url"), license.isEmpty() ? QStringLiteral("none") : license,
                                  item.value(QStringLiteral("fetched")).toBool() ? QStringLiteral("fetched")
                                                                                   : QStringLiteral("not fetched"));
    return;
  }
  const QJsonObject shown = command("library_show", {{QStringLiteral("url"), str(item, "url")},
                                                     {QStringLiteral("id"), str(item, "library")}});
  m_version->blockSignals(true);
  for (const QJsonValue& value : shown.value(QStringLiteral("versions")).toArray()) {
    const QJsonObject version = value.toObject();
    m_version->addItem(versionText(version), str(version, "rev"));
  }
  m_version->setCurrentIndex(std::max(0, m_version->findData(str(item, "rev"))));
  m_version->blockSignals(false);
  showVersion();
}

void LibraryBrowser::showVersion() {
  const int row = currentIndex();
  if (row < 0 || row >= m_items.size()) {
    return;
  }
  if (m_version->count() == 0) {
    setPrimary(false, false);
    return;
  }
  const QJsonObject item = m_items[row].toObject();
  const QString rev = m_version->currentData().toString();
  m_shown = command("library_show", {{QStringLiteral("url"), str(item, "url")},
                                     {QStringLiteral("id"), str(item, "library")},
                                     {QStringLiteral("rev"), rev}});
  QJsonObject component;
  for (const QJsonValue& value : m_shown.value(QStringLiteral("components")).toArray()) {
    if (str(value.toObject(), "id") == str(item, "id")) {
      component = value.toObject();
    }
  }
  if (component.isEmpty()) {
    m_details->setText(tr("<p>This version of the library has no %1.</p>").arg(escaped(str(item, "name"))));
    m_size->setTable({});
    showParts({});
    m_withForm = false;
    placeVersion();
    m_form->hide();
    m_size->show();
    fitDetails();
    setPrimary(false, false);
    return;
  }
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
               license.isEmpty() ? tr("no license") : license);
  if (!str(m_shown, "url").isEmpty()) {
    attribution += QStringLiteral(", ") + str(m_shown, "url");
  }
  QStringList details{tr("<h3>%1</h3>").arg(escaped(str(component, "name")))};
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
  QString licence = tr("<b>License:</b> %1").arg(license.isEmpty() ? tr("none") : escaped(license));
  const QString note = licenseNote(license);
  if (!note.isEmpty()) {
    licence += QStringLiteral("<br>") + escaped(note);
  }
  details << QStringLiteral("<p>%1</p>").arg(licence);
  // Its library does not allow printing it as a service (mitcad#2214); no
  // other effect on the picker.
  if (component.value(QStringLiteral("non_printable")).toBool()) {
    details << tr("<p><b>Not for print services</b><br>Its library does not allow printing this part as a "
                  "service. Your own export and Send to Slicer are not affected.</p>");
  }
  details << tr("<p><b>Attribution:</b> %1</p>").arg(escaped(attribution));
  m_details->setText(details.join(QString()));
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
  QJsonObject table = component.value(QStringLiteral("configurations")).toObject();
  table.insert(QStringLiteral("standards"), component.value(QStringLiteral("standards")));
  m_size->setSupplierFilter(m_grid->supplierFilter(), false);
  m_size->setTable(table);
  showParts(component);
  // A design with a form (mitcad#2691): the form in place of the size.
  m_withForm = showForm(item, rev);
  placeVersion();
  m_size->setVisible(!m_withForm);
  m_form->setVisible(m_withForm);
  fitDetails();
  setPrimary(false, true);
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
  if (currentIndex() >= 0) {
    showVersion();
  }
}

bool LibraryBrowser::showForm(const QJsonObject& item, const QString& rev) {
  m_formPending.clear();
  if (!m_formQuery) {
    return false;
  }
  m_formEdit = componentform::LibraryEdit();
  m_formEdit.library = {{QStringLiteral("id"), str(item, "library")},
                        {QStringLiteral("url"), str(item, "url")},
                        {QStringLiteral("rev"), rev},
                        {QStringLiteral("component"), str(item, "id")}};
  const QJsonObject answer = m_formQuery(componentform::libraryFormQuery(m_formEdit));
  if (componentform::failed(answer)) {
    qInfo().noquote() << QStringLiteral("Library form not read: %1").arg(componentform::failure(answer));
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

void LibraryBrowser::takeFormEdits() {
  while (!m_formPending.isEmpty() && m_withForm) {
    const QJsonObject command = m_formPending.takeFirst();
    const componentform::LibraryEdit before = m_formEdit;
    if (!componentform::take(m_formEdit, command)) {
      continue;
    }
    // The values as the constants of the form's fields: a choice's text
    // quoted (mitcad#2778: the model read `hinged` as a parameter's name).
    const QJsonObject answer = m_formQuery(componentform::libraryFormQuery(m_formEdit, &m_form->form()));
    if (componentform::failed(answer)) {
      // Not taken: the values the form had, the reason in words.
      const QString message = componentform::failure(answer);
      qInfo().noquote() << QStringLiteral("Library form refused: %1").arg(message);
      m_formEdit = before;
      m_form->setForm(m_formAnswer);
      m_form->showRefusal(triedValuesRefused(message));
      continue;
    }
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

QString LibraryBrowser::currentRow() const { return m_withForm ? m_form->form().row : m_size->row(); }

void LibraryBrowser::showRowDetails() {
  const int index = currentIndex();
  const QString row = currentRow();
  if (index < 0 || index >= m_items.size() || m_shown.isEmpty() || row.isEmpty()) {
    m_rowDetails->hide();
    setSupplierPartsCount(m_supplierButton, 0);
    return;
  }
  const QJsonObject item = m_items[index].toObject();
  // The designation as the part would get it: the library's own answer,
  // with the standard of the Standard filter.
  QJsonObject asked{{QStringLiteral("url"), str(item, "url")},
                    {QStringLiteral("id"), str(item, "library")},
                    {QStringLiteral("rev"), m_version->currentData().toString()},
                    {QStringLiteral("component"), str(item, "id")},
                    {QStringLiteral("config"), row}};
  if (!m_size->standard().isEmpty()) {
    asked.insert(QStringLiteral("standard"), m_size->standard());
  }
  if (m_withForm) {
    asked.insert(QStringLiteral("values"), m_formEdit.values);
  } else if (m_size->isOpen()) {
    asked.insert(QStringLiteral("values"), m_size->parameters());
  }
  const QJsonObject configured = command("library_configure", asked);
  const QString designation = str(configured, "designation");
  QJsonArray parts = configured.value(QStringLiteral("supplier_parts")).toArray();
  if (parts.isEmpty()) {
    parts = m_size->filterRow(row).value(QStringLiteral("supplier_parts")).toArray();
  }
  const QString numbers = supplierPartsText(parts);
  if (!designation.isEmpty()) {
    m_rowDetails->setText(tr("<b>Designation:</b> %1").arg(escaped(designation)));
  }
  m_rowDetails->setVisible(!designation.isEmpty());
  // The articles behind a button that opens their table (mitcad#979).
  const QJsonObject component = shownComponent(m_shown, str(item, "id"));
  m_supplierRequest = SupplierPartsRequest();
  m_supplierRequest.row = row;
  m_supplierRequest.title = designation.isEmpty() ? row : designation;
  m_supplierRequest.parts = parts;
  m_supplierRequest.suppliers = shownSuppliers(m_shown, component);
  m_supplierRequest.productPage = productPage(m_size->filterRow(row), component);
  setSupplierPartsCount(m_supplierButton, parts.size());
  qInfo().noquote() << QStringLiteral("Library browser row %1: designation %2; supplier part numbers %3")
                           .arg(row, designation.isEmpty() ? QStringLiteral("-") : designation,
                                numbers.isEmpty() ? QStringLiteral("none") : numbers);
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
}

void LibraryBrowser::orderFields() {
  // Tab order: results, version, sizes or options, linked or copy, the
  // suppliers' articles (mitcad#979; after the choice of linked or copy, so
  // that the size's fields stay just before Linked), the buttons. The
  // Part row (mitcad#2947) follows the version.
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
  setTabOrder(m_copy, m_supplierButton);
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

void LibraryBrowser::getLibrary() {
  const int row = currentIndex();
  if (row < 0 || row >= m_items.size()) {
    return;
  }
  const QJsonObject item = m_items[row].toObject();
  // A component of a library to get (mitcad#1283): its library is fetched,
  // and the component stays selected for Insert.
  const bool component = str(item, "item") == QLatin1String("indexcomponent");
  const QString url = str(item, "url");
  const QString name = component ? str(item, "library_name") : str(item, "name");
  const QString license = item.value(QStringLiteral("license")).toString();
  // The address comes from an index: shown before anything is fetched.
  if (sheetQuestion(this, tr("Get Library"),
                    tr("Fetch the library %1 from\n%2\n\nLicence: %3\n\nIts designs are data from that repository; "
                       "nothing in it is run.")
                        .arg(name, url, license.isEmpty() ? tr("none") : license)) != QMessageBox::Yes) {
    return;
  }
  LibrarySettings settings = LibrarySettings::load();
  if (settings.add(url)) {
    settings.save();
    sourceAdded(url);
  }
  const QList<QJsonObject> answers = fetchLibraries(this, {url});
  const bool failed = !answers.isEmpty() && !errorOf(answers.first()).isEmpty();
  if (failed) {
    sheetWarning(this, tr("Get Library"), errorOf(answers.first()));
  }
  // The same search, filters and view; the item kept when it is still
  // listed (a library's tile in Community), else the fetched component.
  refresh();
  if (component && !failed && !selectFetched(item)) {
    qInfo().noquote() << QStringLiteral("Library browser fetched %1, but %1/%2 is not listed")
                             .arg(str(item, "library"), str(item, "id"));
  }
}

bool LibraryBrowser::selectFetched(const QJsonObject& wanted) {
  // The fetched library's component of the same id: by its key (the same
  // URL), else by its library's id (a source that redirects).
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
  if (key.isEmpty()) {
    return false;
  }
  if (m_grid->shownKeys().contains(key)) {
    if (key != m_grid->currentKey()) {
      m_grid->setCurrent(key, true);
    }
  } else if (m_grid->reveal(key)) {
    // In another group (its category, no longer Libraries to get): All
    // components shows it; reveal signals nothing.
    select();
  } else {
    return false;
  }
  qInfo().noquote() << QStringLiteral("Library browser fetched %1: selected %1/%2")
                           .arg(str(wanted, "library"), str(wanted, "id"));
  return true;
}

void LibraryBrowser::updateLibraries() {
  // Only when asked (the button): fetching brings newer versions to choose
  // from; parts already in a design keep theirs.
  const QStringList urls = LibrarySettings::load().enabledUrls();
  qInfo().noquote() << QStringLiteral("Library browser update: %1 enabled source(s)").arg(urls.size());
  if (urls.isEmpty()) {
    sheetInformation(this, tr("Update"), tr("No library source is enabled. Add or enable sources in Library Sources…"));
    return;
  }
  fetchAndReport(this, urls, [this] { refresh(); });
}

void LibraryBrowser::refresh() {
  // The search again, keeping the selected item when it is still listed.
  QString kept;
  const int row = currentIndex();
  if (row >= 0 && row < m_items.size()) {
    kept = itemKey(m_items[row].toObject());
  }
  search();
  if (kept.isEmpty()) {
    return;
  }
  // Kept when the grid still shows it (its group and filters).
  if (m_grid->shownKeys().contains(kept)) {
    if (kept != m_grid->currentKey()) {
      m_grid->setCurrent(kept, true);
    }
    qInfo().noquote() << QStringLiteral("Library browser kept the selection %1").arg(kept);
  }
}

QString LibraryBrowser::itemKey(const QJsonObject& item) {
  return QStringList{str(item, "item"), normalUrl(str(item, "url")), str(item, "library"), str(item, "id")}.join(
      QLatin1Char('|'));
}

bool LibraryBrowser::anySourceFetched() {
  // By repository (mitcad#1436): a source's clone may have been fetched
  // under another form of its URL.
  QStringList fetched;
  for (const QJsonValue& value : command("library_list").value(QStringLiteral("libraries")).toArray()) {
    fetched << repositoryKey(str(value.toObject(), "url"));
  }
  const QStringList urls = LibrarySettings::load().enabledUrls();
  return std::any_of(urls.cbegin(), urls.cend(),
                     [&fetched](const QString& url) { return fetched.contains(repositoryKey(url)); });
}

void LibraryBrowser::insert() {
  const int row = currentIndex();
  if (row < 0 || row >= m_items.size() || m_primaryGets || !m_primary->isEnabled()) {
    return;
  }
  const QJsonObject item = m_items[row].toObject();
  if (str(item, "item") == QLatin1String("cloudcomponent")) {
    // The window fetches the Community library and inserts (mitcad#2776).
    m_communityChoice = CommunityLibraryChoice{str(item, "library"), str(item, "library_name"),
                                               str(item, "version"),  str(item, "id"),
                                               str(item, "name"),     str(item, "license"),
                                               m_link->isChecked()};
    qInfo().noquote() << QStringLiteral("Library browser: insert %1/%2 from the Community library %3")
                             .arg(m_communityChoice->library, m_communityChoice->component, m_communityChoice->version);
    accept();
    return;
  }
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
  choice.config = m_size->row();
  // An open table: the options chosen (mitcad#810), the row their
  // combination matches as `config`, else none.
  choice.parameters = m_size->parameters();
  choice.license = item.value(QStringLiteral("license")).toString();
  // The designation follows the Standard filter (mitcad#949).
  choice.standard = m_size->standard();
  if (m_withForm) {
    // A form's values (mitcad#2691): as constants of their fields, with the
    // row they match, else the row chosen on it. A field typed in and Insert
    // pressed at once: its edit first.
    if (QWidget* focused = focusWidget(); focused != nullptr && m_form->isAncestorOf(focused)) {
      focused->clearFocus();
    }
    takeFormEdits();
    choice.config = componentform::insertConfig(m_formEdit, m_form->form());
    choice.parameters = componentform::insertParameters(m_formEdit, m_form->form());
    choice.standard.clear();
    // Place Component's card starts from the form as it is (mitcad#2778).
    choice.formConfig = m_formEdit.config;
    choice.formValues = m_formEdit.values;
  }
  choice.link = m_link->isChecked();
  // Its mount frames at the version shown (mitcad#525), and its table for
  // Place Component's card (mitcad#2778).
  const QJsonObject component = shownComponent(m_shown, choice.component);
  choice.mounts = component.value(QStringLiteral("mounts")).toArray();
  choice.table = component.value(QStringLiteral("configurations")).toObject();
  if (!choice.table.isEmpty()) {
    choice.table.insert(QStringLiteral("standards"), component.value(QStringLiteral("standards")));
  }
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
  m_get = new QPushButton(tr("&Get Missing Libraries"));
  auto* show = new QPushButton(tr("&Show Changes"));
  m_update = new QPushButton(tr("&Update"));
  row->addButton(check, QDialogButtonBox::ResetRole);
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
    const QString numbers = str(r, "supplier_parts_text").isEmpty()
                                ? supplierPartsText(r.value(QStringLiteral("supplier_parts")).toArray())
                                : str(r, "supplier_parts_text");
    QStringList cells{QString::number(r.value(QStringLiteral("quantity")).toInt()),
                      str(r, "designation"),
                      str(r, "library"),
                      str(r, "version"),
                      str(r, "license"),
                      numbers};
    const QStringList urls = productUrls(r);
    if (linked) {
      cells << urls.join(QLatin1Char(' '));
    }
    for (int c = 0; c < cells.size(); ++c) {
      auto* item = new QTableWidgetItem(cells[c]);
      if (linked && c == cells.size() - 1 && !urls.isEmpty()) {
        item->setToolTip(tr("%1 (double-click or Return opens it)").arg(urls.join(QLatin1Char('\n'))));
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
                                  cells[2].isEmpty() ? QString()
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

// Reads a part's library (its versions) and shows its row.
void LibraryPartsDialog::load(int index) {
  Part& part = m_parts[index];
  const QJsonObject library = part.part.value(QStringLiteral("library")).toObject();
  part.shown = command("library_show", {{QStringLiteral("url"), str(library, "url")},
                                        {QStringLiteral("id"), str(library, "library")}});
  const bool missing = !errorOf(part.shown).isEmpty();
  QString version = shortRev(part.rev);
  for (const QJsonValue& value : part.shown.value(QStringLiteral("versions")).toArray()) {
    if (str(value.toObject(), "rev") == part.rev) {
      version = versionText(value.toObject());
    }
  }
  const bool changed = part.rev != str(library, "rev") || part.config != str(library, "config");
  const bool linked = part.part.value(QStringLiteral("linked")).toBool();
  QString status;
  if (!linked) {
    status = tr("a copy: does not follow the library");
  } else if (missing) {
    status = tr("library not on this computer (the component keeps its saved bodies)");
  } else if (changed) {
    status = tr("to update");
  } else {
    const QJsonArray versions = part.shown.value(QStringLiteral("versions")).toArray();
    const bool newest = !versions.isEmpty() && str(versions.first().toObject(), "rev") == part.rev;
    status = newest ? tr("newest version") : tr("a newer version is fetched");
  }
  const QStringList cells{str(part.part, "name"), str(library, "library"), version, part.config,
                          str(library, "license"), status};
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
    anyMissing = anyMissing || !errorOf(p.shown).isEmpty();
  }
  m_get->setEnabled(anyMissing);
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
  for (const QJsonValue& value : part.shown.value(QStringLiteral("versions")).toArray()) {
    const QJsonObject version = value.toObject();
    m_version->addItem(versionText(version), str(version, "rev"));
    found = found || str(version, "rev") == part.rev;
  }
  if (!found) {
    m_version->addItem(tr("%1 (recorded)").arg(shortRev(part.rev)), part.rev);
  }
  m_version->setCurrentIndex(m_version->findData(part.rev));
  m_version->setEnabled(linked && errorOf(part.shown).isEmpty());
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
  const QJsonObject library = part.part.value(QStringLiteral("library")).toObject();
  const QJsonObject shown = command("library_show", {{QStringLiteral("url"), str(library, "url")},
                                                     {QStringLiteral("id"), str(library, "library")},
                                                     {QStringLiteral("rev"), rev}});
  const QJsonObject component = shownComponent(shown, str(library, "component"));
  m_loading = true;
  // The Standard and Supplier filters in the component's order (mitcad#949).
  QJsonObject table = component.value(QStringLiteral("configurations")).toObject();
  table.insert(QStringLiteral("standards"), component.value(QStringLiteral("standards")));
  m_size->setTable(table, part.config);
  m_size->setEnabled(part.part.value(QStringLiteral("linked")).toBool() && !component.isEmpty());
  // The suppliers' articles of the row chosen: the library's at this
  // version, else those recorded with the part; behind a button that opens
  // their table (mitcad#979).
  const QString chosenRow = m_size->row().isEmpty() ? part.config : m_size->row();
  const QJsonObject tableRow = m_size->filterRow(chosenRow);
  QJsonArray articles = tableRow.value(QStringLiteral("supplier_parts")).toArray();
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
  if (part.rev != rev || (!m_size->row().isEmpty() && m_size->row() != part.config)) {
    part.rev = rev;
    if (!m_size->row().isEmpty()) {
      part.config = m_size->row();
    }
    load(index);
  }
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

void LibraryPartsDialog::showChanges() {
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
  m_changes->setPlainText(lines.join(QLatin1Char('\n')));
  for (const QString& line : lines) {
    qInfo().noquote() << QStringLiteral("Library changes: %1").arg(line.trimmed());
  }
}

void LibraryPartsDialog::checkNewer() {
  QStringList urls;
  for (const Part& part : m_parts) {
    const QString url = str(part.part.value(QStringLiteral("library")).toObject(), "url");
    if (errorOf(part.shown).isEmpty() && !urls.contains(url)) {
      urls << url;
    }
  }
  if (urls.isEmpty()) {
    return;
  }
  fetchLibraries(this, urls);
  const int current = m_table->currentRow();
  for (int i = 0; i < m_parts.size(); ++i) {
    load(i);
  }
  m_table->setCurrentCell(std::max(0, current), 0);
  selectPart();
}

void LibraryPartsDialog::getMissing() {
  QStringList urls;
  QStringList shown;
  for (const Part& part : m_parts) {
    const QJsonObject library = part.part.value(QStringLiteral("library")).toObject();
    if (!errorOf(part.shown).isEmpty() && !urls.contains(str(library, "url"))) {
      urls << str(library, "url");
      shown << QStringLiteral("%1 (%2, license %3)").arg(str(library, "library"), str(library, "url"),
                                                          str(library, "license"));
    }
  }
  if (urls.isEmpty()) {
    return;
  }
  // The addresses come from the design file: shown before anything is fetched.
  if (sheetQuestion(this, tr("Get Missing Libraries"),
                    tr("The design uses libraries that are not on this computer:\n%1\n\nFetch them?")
                        .arg(shown.join(QLatin1Char('\n')))) != QMessageBox::Yes) {
    return;
  }
  LibrarySettings settings = LibrarySettings::load();
  for (const QString& url : urls) {
    if (settings.add(url)) {
      sourceAdded(url);
    }
  }
  settings.save();
  fetchLibraries(this, urls);
  for (int i = 0; i < m_parts.size(); ++i) {
    load(i);
  }
  selectPart();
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
  m_libraryLicense->addItems(acceptedLicenses());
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
  m_gitToggle->setToolTip(tr("A library folder of your own choosing, pushed to a git host, with an entry for a "
                             "community index"));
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
                                 "history. Push it to a git host; others add its address in Library Sources, and a "
                                 "community index lists it when its maintainers take the entry. A new library there "
                                 "takes the name and license given for New library."));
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
  auto* entry = new QPushButton(tr("Inde&x Entry"));
  entry->setObjectName(QStringLiteral("publishIndexEntry"));
  for (QPushButton* button : {add, push, entry}) {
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
  auto* close = new QPushButton(tr("Close"));
  close->setObjectName(QStringLiteral("publishClose"));
  buttons->addButton(m_publish, QDialogButtonBox::AcceptRole);
  buttons->addButton(m_manager, QDialogButtonBox::ActionRole);
  buttons->addButton(close, QDialogButtonBox::RejectRole);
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
  connect(close, &QPushButton::clicked, this, &QDialog::accept);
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
  connect(entry, &QPushButton::clicked, this, &PublishLibraryDialog::indexEntry);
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
    qInfo().noquote() << QStringLiteral("Publish to Library: failed: %1").arg(text);
  }
}

void PublishLibraryDialog::setBusy(bool busy) {
  m_busy = busy;
  m_publish->setEnabled(!busy);
  m_saveOnly->setEnabled(!busy);
  m_library->setEnabled(!busy);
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
      qInfo().noquote() << QStringLiteral("Publish to Library: not recorded as a version: %1").arg(errorText(e));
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
  showResult(tr("Sending %1 to MitCad Cloud…").arg(name));
  // The version: raised by a patch step when it was sent before, so that
  // publishing again just works.
  const QPointer<PublishLibraryDialog> self = this;
  cloud->command(cloudlibrary::changesCommand(cloud->service(), dir), [self, dir, id, name](const QJsonObject& answer) {
    if (self == nullptr) {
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
  CloudCommunity* cloud = m_cloudCommunity;
  const QPointer<PublishLibraryDialog> self = this;
  cloud->command(
      cloudlibrary::submitCommand(cloud->service(), dir, cloudlibrary::stageFolder(cloud->service(), id),
                                  m_notes->toPlainText()),
      [self, id, name](const QJsonObject& answer) {
        if (self == nullptr) {
          return;
        }
        self->setBusy(false);
        const QString error = cloudlibrary::errorText(answer);
        if (!error.isEmpty()) {
          // What the Community library still needs, in words (the
          // refusal's missing), else the service's refusal.
          QStringList missing;
          for (const QString& text : cloudlibrary::missingOf(answer)) {
            missing << mitcad::modelMessage(text);
          }
          self->showResult(missing.isEmpty()
                               ? tr("%1 is in your library on this computer but was not sent: %2").arg(name, error)
                               : tr("%1 is in your library on this computer. Before it can be sent, the Community "
                                    "library needs this (the Library Manager fills it in):\n%2")
                                     .arg(name, missing.join(QLatin1Char('\n'))),
                           true);
          return;
        }
        const cloudlibrary::Review review =
            cloudlibrary::readReview(answer.value(QStringLiteral("review")).toObject());
        self->showResult(cloudlibrary::sentText(name, review));
        qInfo().noquote() << QStringLiteral("Publish to Library: sent %1 %2, %3")
                                 .arg(id, review.version, review.state);
        // The account's libraries again: this one's review state.
        self->listAccountLibraries();
      });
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
  qInfo().noquote() << QStringLiteral("Publish: %1").arg(text);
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

void PublishLibraryDialog::indexEntry() {
  const QString dir = m_folder->text().trimmed();
  const QString url = m_remote->text().trimmed();
  if (dir.isEmpty() || url.isEmpty()) {
    say(tr("Give the folder and the remote URL where others fetch the library."));
    return;
  }
  const QJsonObject entry = command("index_entry", {{QStringLiteral("dir"), dir}, {QStringLiteral("url"), url}});
  if (!errorOf(entry).isEmpty()) {
    say(tr("No index entry: %1").arg(errorOf(entry)));
    return;
  }
  QApplication::clipboard()->setText(str(entry, "text"));
  say(tr("The index entry %1 (copied; propose it to the index's maintainers):\n%2")
          .arg(str(entry, "path"), str(entry, "text")));
}

} // namespace mitcad
