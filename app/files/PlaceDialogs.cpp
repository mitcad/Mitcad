// SPDX-License-Identifier: MIT
#include "PlaceDialogs.hpp"

#include <algorithm>
#include <utility>

#include <QCheckBox>
#include <QCoreApplication>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QFontMetrics>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QPointer>
#include <QPushButton>
#include <QScreen>
#include <QShowEvent>
#include <QStackedWidget>
#include <QStyle>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/PanelTree.hpp"
#include "RecentEntries.hpp"

namespace mitcad {
namespace {

// The file's texts in the context PlaceDialogs, where lupdate records them
// too.
struct Text {
  Q_DECLARE_TR_FUNCTIONS(PlaceDialogs)
};

const QString kComputer = QStringLiteral("computer");
const QString kProjects = QStringLiteral("projects");
const QString kCloud = QStringLiteral("cloud");
const QString kGit = QStringLiteral("git");

// The Projects tree's data: a row's key ("Shop", "Shop/plate.mitcad"), the
// project's folder and the design's path in it ("" a project's row).
constexpr int kKeyRole = Qt::UserRole + 1;
constexpr int kRootRole = Qt::UserRole + 2;
constexpr int kPathRole = Qt::UserRole + 3;

QIcon iconOf(const std::function<QIcon(const QString&)>& icon, const QString& name) {
  return icon ? icon(name) : QIcon();
}

// The list of places on the left: the keys' names, with their icons.
QListWidget* placeList(const QStringList& keys, bool saveAs, const std::function<QIcon(const QString&)>& icon,
                       const char* objectName) {
  auto* list = new QListWidget;
  list->setObjectName(QLatin1String(objectName));
  for (const QString& key : keys) {
    const QString iconName = key == kComputer   ? QStringLiteral("folder")
                             : key == kProjects ? QStringLiteral("project")
                             : key == kCloud    ? QStringLiteral("cloud")
                                                : QStringLiteral("remote-open");
    auto* item = new QListWidgetItem(iconOf(icon, iconName), places::placeName(key, saveAs), list);
    item->setData(kKeyRole, key);
  }
  list->setSelectionMode(QAbstractItemView::SingleSelection);
  // Wide enough for its longest name.
  list->setMaximumWidth(list->sizeHintForColumn(0) + 3 * list->frameWidth() + 24);
  list->setMinimumWidth(list->maximumWidth());
  return list;
}

// A note above a page's controls.
QLabel* note(const QString& text) {
  auto* label = new QLabel(text);
  label->setWordWrap(true);
  return label;
}

QString nativePath(const QString& path) { return QDir::toNativeSeparators(path); }

QString cleanAbsolute(const QString& path) { return QDir::cleanPath(QFileInfo(path).absoluteFilePath()); }

// Enter in the dialog (a path typed, then Enter) presses this button
// (mitcad#3058). Called once the button is inside the dialog: a button made
// default while its button box had no dialog yet is not the dialog's main
// default, and on show the dialog then made the first auto-default button
// in its focus chain the default instead (Cancel), so Enter cancelled.
void makeMainDefault(QPushButton* button) {
  Q_ASSERT(qobject_cast<QDialog*>(button->window()) != nullptr);
  button->setDefault(true);
}

// The width `field` needs to show `text` whole with `room` average
// characters to spare after it (mitcad#5899): the text in the field's own
// font plus what the field draws around it (frame, text margins, the clear
// button), read from the field's own size hint, which holds 17 x's.
int fieldWidthFor(QLineEdit* field, const QString& text, int room) {
  field->ensurePolished();
  const QFontMetrics metrics(field->font());
  const int sample = 17 * metrics.horizontalAdvance(QLatin1Char('x'));
  int around = field->sizeHint().width() - sample;
  if (field->isClearButtonEnabled()) {
    // The clear button counted once, whether or not this Qt's size hint
    // makes room for it: as QLineEdit places it, its icon size plus 6 and
    // its margin.
    field->setClearButtonEnabled(false);
    const int bare = field->sizeHint().width() - sample;
    field->setClearButtonEnabled(true);
    const QStyle* style = field->style();
    const int button = style->pixelMetric(QStyle::PM_LineEditIconSize, nullptr, field) + 6 +
                       style->pixelMetric(QStyle::PM_LineEditIconMargin, nullptr, field);
    around = std::max(around, bare + button);
  }
  const int character = std::max(metrics.averageCharWidth(), metrics.horizontalAdvance(QLatin1Char('x')));
  // The text cursor after the last character, and a pixel for rounding.
  const int cursor = field->style()->pixelMetric(QStyle::PM_TextCursorWidth, nullptr, field) + 2;
  return around + metrics.horizontalAdvance(text) + room * character + cursor;
}

} // namespace

namespace places {

QStringList openPlaces(bool cloudOn) {
  QStringList keys{kComputer, kProjects};
  if (cloudOn) {
    keys << kCloud;
  }
  keys << kGit;
  return keys;
}

QStringList saveAsPlaces(bool cloudOn) {
  QStringList keys{kComputer, kProjects};
  if (cloudOn) {
    keys << kCloud;
  }
  return keys;
}

QString placeName(const QString& key, bool saveAs) {
  if (key == kProjects) {
    return saveAs ? Text::tr("A project") : Text::tr("Projects");
  }
  if (key == kCloud) {
    return Text::tr("MitCad Cloud");
  }
  if (key == kGit) {
    return Text::tr("Git address");
  }
  return Text::tr("This computer");
}

bool readOnlyApplies(const QString& key) { return key == kComputer || key == kProjects; }

QString resolvePath(const QString& text, const QString& folder, const QString& suffix) {
  QString typed = text.trimmed();
  // A path pasted in quotes, as file managers copy them.
  if (typed.size() >= 2 && typed.startsWith(QLatin1Char('"')) && typed.endsWith(QLatin1Char('"'))) {
    typed = typed.mid(1, typed.size() - 2).trimmed();
  }
  if (typed.isEmpty()) {
    return {};
  }
  typed = QDir::fromNativeSeparators(typed);
  QString path = QDir::isAbsolutePath(typed) || folder.isEmpty() ? typed : QDir(folder).filePath(typed);
  if (!suffix.isEmpty() && QFileInfo(path).suffix().isEmpty()) {
    path += QLatin1Char('.') + suffix;
  }
  return QDir::cleanPath(path);
}

QString projectKind(const ProjectRow& row) {
  switch (row.kind) {
  case ProjectRow::Kind::Local:
    return row.noRemoteChosen ? QStringLiteral("git") : QStringLiteral("local");
  case ProjectRow::Kind::Cloud:
    return QStringLiteral("git");
  case ProjectRow::Kind::MitCadCloud:
    return QStringLiteral("mitcad-cloud");
  case ProjectRow::Kind::NoHistory:
    return QStringLiteral("no versions");
  case ProjectRow::Kind::Missing:
  case ProjectRow::Kind::Unreadable:
    break;
  }
  return {};
}

} // namespace places

// ---------------------------------------------------------------------------
// Open

OpenPlacesDialog::OpenPlacesDialog(const OpenPlacesOptions& options, QWidget* parent)
    : QDialog(parent), m_options(options), m_places(places::openPlaces(options.cloudOn)) {
  setWindowTitle(Text::tr("Open"));
  setObjectName(QStringLiteral("openDialog"));
  m_list = placeList(m_places, false, options.icon, "openPlaces");
  m_pages = new QStackedWidget;
  m_pages->setObjectName(QStringLiteral("openPages"));

  // This computer: a path typed, a recent file, or the system's dialog.
  auto* computer = new QWidget;
  auto* computerLayout = new QVBoxLayout(computer);
  computerLayout->setContentsMargins(0, 0, 0, 0);
  computerLayout->addWidget(note(Text::tr("A design, or a file Open imports as a new design:")));
  auto* pathRow = new QHBoxLayout;
  m_path = new QLineEdit;
  m_path->setObjectName(QStringLiteral("openPath"));
  m_path->setPlaceholderText(Text::tr("Type a path, or choose Browse…"));
  m_path->setClearButtonEnabled(true);
  auto* browse = new QPushButton(Text::tr("&Browse…"));
  browse->setObjectName(QStringLiteral("openBrowse"));
  browse->setAutoDefault(false);
  pathRow->addWidget(m_path, 1);
  pathRow->addWidget(browse);
  computerLayout->addLayout(pathRow);
  computerLayout->addWidget(note(Text::tr("Recent on this computer:")));
  m_recent = new QListWidget;
  m_recent->setObjectName(QStringLiteral("openRecent"));
  for (const QString& path : options.recent) {
    auto* item = new QListWidgetItem(iconOf(options.icon, QStringLiteral("design")), QFileInfo(path).fileName(), m_recent);
    item->setData(kPathRole, path);
    item->setToolTip(nativePath(path));
  }
  computerLayout->addWidget(m_recent, 1);
  m_pages->addWidget(computer);

  // Projects: the known projects and their designs.
  auto* projects = new QWidget;
  auto* projectsLayout = new QVBoxLayout(projects);
  projectsLayout->setContentsMargins(0, 0, 0, 0);
  m_projectsNote = note(Text::tr("Reading the projects…"));
  projectsLayout->addWidget(m_projectsNote);
  m_projects = new QTreeWidget;
  m_projects->setObjectName(QStringLiteral("openProjects"));
  m_projects->setHeaderHidden(true);
  m_projects->setColumnCount(1);
  panel::setCompactIndentation(m_projects, panel::Indent::Tree);
  projectsLayout->addWidget(m_projects, 1);
  auto* projectButtons = new QHBoxLayout;
  auto* browseProjects = new QPushButton(Text::tr("Browse and &Search…"));
  browseProjects->setObjectName(QStringLiteral("openBrowseProjects"));
  browseProjects->setAutoDefault(false);
  browseProjects->setToolTip(Text::tr("The projects' folders and designs, with their versions and a search"));
  auto* otherFolder = new QPushButton(Text::tr("A&nother Folder…"));
  otherFolder->setObjectName(QStringLiteral("openProjectFolder"));
  otherFolder->setAutoDefault(false);
  otherFolder->setToolTip(Text::tr("A project's folder not listed, or a folder of designs to make a project"));
  projectButtons->addWidget(browseProjects);
  projectButtons->addWidget(otherFolder);
  projectButtons->addStretch(1);
  projectsLayout->addLayout(projectButtons);
  m_pages->addWidget(projects);

  // MitCad Cloud: what is shared with you, chosen next.
  if (options.cloudOn) {
    auto* cloud = new QWidget;
    auto* cloudLayout = new QVBoxLayout(cloud);
    cloudLayout->setContentsMargins(0, 0, 0, 0);
    cloudLayout->addWidget(note(Text::tr("Your MitCad Cloud projects and the files shared with you. Continue lists "
                                         "them; the one you choose is downloaded to this computer and opens.")));
    cloudLayout->addStretch(1);
    m_pages->addWidget(cloud);
  }

  // Git address: an address pasted; its folder asked next.
  auto* git = new QWidget;
  auto* gitLayout = new QVBoxLayout(git);
  gitLayout->setContentsMargins(0, 0, 0, 0);
  gitLayout->addWidget(note(Text::tr("The address of a project's git repository, as https://… or git@…. Its "
                                     "folder on this computer is asked next.")));
  m_address = new QLineEdit;
  m_address->setObjectName(QStringLiteral("openGitAddress"));
  m_address->setPlaceholderText(QStringLiteral("https://example.com/team/bracket.git"));
  m_address->setClearButtonEnabled(true);
  gitLayout->addWidget(m_address);
  gitLayout->addStretch(1);
  m_pages->addWidget(git);

  auto* middle = new QHBoxLayout;
  middle->addWidget(m_list);
  middle->addWidget(m_pages, 1);

  m_readOnly = new QCheckBox(Text::tr("&Read-only"));
  m_readOnly->setObjectName(QStringLiteral("openReadOnly"));
  m_readOnly->setToolTip(Text::tr("Opens a design without its edit lock, to look at it while someone else edits it"));
  m_readOnly->setChecked(options.readOnly);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
  m_accept = buttons->addButton(Text::tr("&Open"), QDialogButtonBox::AcceptRole);
  m_accept->setObjectName(QStringLiteral("openAccept"));
  auto* bottom = new QHBoxLayout;
  bottom->addWidget(m_readOnly);
  bottom->addStretch(1);
  bottom->addWidget(buttons);

  auto* layout = new QVBoxLayout(this);
  layout->addLayout(middle, 1);
  layout->addLayout(bottom);
  makeMainDefault(m_accept);
  resize(640, 400);

  connect(m_list, &QListWidget::currentRowChanged, this, [this](int row) {
    if (row < 0 || row >= m_places.size()) {
      return;
    }
    m_pages->setCurrentIndex(row);
    qInfo().noquote() << QStringLiteral("Open dialog place: %1").arg(m_places.at(row));
    updateState();
  });
  connect(m_path, &QLineEdit::textChanged, this, [this] { updateState(); });
  connect(m_address, &QLineEdit::textChanged, this, [this] { updateState(); });
  connect(m_recent, &QListWidget::currentItemChanged, this, [this](QListWidgetItem* item) {
    if (item != nullptr) {
      m_path->setText(nativePath(item->data(kPathRole).toString()));
    }
  });
  connect(m_recent, &QListWidget::itemActivated, this, [this](QListWidgetItem* item) {
    if (item != nullptr) {
      m_path->setText(nativePath(item->data(kPathRole).toString()));
      choose();
    }
  });
  connect(m_projects, &QTreeWidget::currentItemChanged, this, [this](QTreeWidgetItem* item) {
    if (item != nullptr) {
      qInfo().noquote() << QStringLiteral("Open dialog selected %1").arg(item->data(0, kKeyRole).toString());
    }
    updateState();
  });
  connect(m_projects, &QTreeWidget::itemActivated, this, [this] { choose(); });
  connect(m_readOnly, &QCheckBox::toggled, this, [](bool on) {
    qInfo().noquote() << QStringLiteral("Open dialog read-only: %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  });
  connect(browse, &QPushButton::clicked, this, [this] {
    OpenPlacesChoice made;
    made.action = OpenPlacesChoice::Action::Browse;
    made.place = kComputer;
    made.readOnly = m_readOnly->isChecked();
    finish(made);
  });
  connect(browseProjects, &QPushButton::clicked, this, [this] {
    OpenPlacesChoice made;
    made.action = OpenPlacesChoice::Action::BrowseProjects;
    made.place = kProjects;
    made.readOnly = m_readOnly->isChecked();
    finish(made);
  });
  connect(otherFolder, &QPushButton::clicked, this, [this] {
    OpenPlacesChoice made;
    made.action = OpenPlacesChoice::Action::ProjectFolder;
    made.place = kProjects;
    finish(made);
  });
  connect(buttons, &QDialogButtonBox::accepted, this, [this] { choose(); });
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);

  showPlace(m_places.contains(options.place) ? options.place : kComputer);
}

QString OpenPlacesDialog::place() const {
  const int row = m_list->currentRow();
  return row >= 0 && row < m_places.size() ? m_places.at(row) : kComputer;
}

void OpenPlacesDialog::showPlace(const QString& key) {
  const int row = static_cast<int>(m_places.indexOf(key));
  m_list->setCurrentRow(row < 0 ? 0 : row);
  // The page's field takes the keys: a path typed at once.
  if (key == kGit) {
    m_address->setFocus(Qt::OtherFocusReason);
  } else if (key == kProjects) {
    m_projects->setFocus(Qt::OtherFocusReason);
  } else if (key == kComputer) {
    m_path->setFocus(Qt::OtherFocusReason);
  }
}

void OpenPlacesDialog::setProjects(const QVector<ProjectRow>& rows) {
  m_projects->clear();
  QStringList logged;
  for (const ProjectRow& row : rows) {
    const QString kind = places::projectKind(row);
    if (kind.isEmpty()) {
      continue;
    }
    // The folder's name, unless two projects have it (then the folder).
    int same = 0;
    for (const ProjectRow& other : rows) {
      same += other.folderName == row.folderName ? 1 : 0;
    }
    const QString key = same > 1 ? row.root : row.folderName;
    const RecentKind recentKind = kind == QLatin1String("git")            ? RecentKind::Git
                                  : kind == QLatin1String("mitcad-cloud") ? RecentKind::MitCadCloud
                                                                           : RecentKind::Local;
    auto* top = new QTreeWidgetItem(m_projects, QStringList{row.name});
    top->setIcon(0, iconOf(m_options.icon, recent::kindIcon(recentKind)));
    top->setToolTip(0, QStringLiteral("%1: %2").arg(recent::kindText(recentKind), nativePath(row.root)));
    top->setData(0, kKeyRole, key);
    top->setData(0, kRootRole, row.root);
    top->setData(0, kPathRole, QString());
    QStringList designs;
    for (const ProjectDesignRow& design : row.designs) {
      auto* child = new QTreeWidgetItem(top, QStringList{design.path});
      child->setIcon(0, iconOf(m_options.icon, QStringLiteral("design")));
      child->setToolTip(0, nativePath(QDir(row.root).filePath(design.path)));
      child->setData(0, kKeyRole, QStringLiteral("%1/%2").arg(key, design.path));
      child->setData(0, kRootRole, row.root);
      child->setData(0, kPathRole, QDir::cleanPath(QDir(row.root).filePath(design.path)));
      designs << design.path;
    }
    top->setExpanded(true);
    logged << QStringLiteral("%1 (%2): %3").arg(row.name, kind, designs.join(QStringLiteral(", ")));
  }
  m_projectsNote->setText(m_projects->topLevelItemCount() == 0
                              ? Text::tr("No projects yet: Another Folder… opens a folder as a project.")
                              : Text::tr("The projects on this computer and their designs:"));
  qInfo().noquote() << QStringLiteral("Open dialog projects: %1")
                           .arg(logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral(" | ")));
  updateState();
}

bool OpenPlacesDialog::selectProjectItem(const QString& key) {
  for (QTreeWidgetItemIterator it(m_projects); *it != nullptr; ++it) {
    if ((*it)->data(0, kKeyRole).toString() == key) {
      m_projects->setCurrentItem(*it);
      return true;
    }
  }
  return false;
}

QString OpenPlacesDialog::selectedKey() const {
  const QTreeWidgetItem* item = m_projects->currentItem();
  return item != nullptr ? item->data(0, kKeyRole).toString() : QString();
}

bool OpenPlacesDialog::readOnlyEnabled() const { return m_readOnly->isEnabled(); }

std::optional<OpenPlacesChoice> OpenPlacesDialog::current() const {
  OpenPlacesChoice made;
  made.place = place();
  if (made.place == kComputer) {
    const QString path = places::resolvePath(m_path->text(), m_options.folder);
    if (path.isEmpty()) {
      return std::nullopt;
    }
    made.action = OpenPlacesChoice::Action::File;
    made.path = path;
    made.readOnly = m_readOnly->isChecked();
    return made;
  }
  if (made.place == kProjects) {
    const QTreeWidgetItem* item = m_projects->currentItem();
    if (item == nullptr) {
      return std::nullopt;
    }
    made.root = item->data(0, kRootRole).toString();
    made.path = item->data(0, kPathRole).toString();
    made.action = made.path.isEmpty() ? OpenPlacesChoice::Action::Project : OpenPlacesChoice::Action::Design;
    made.readOnly = made.action == OpenPlacesChoice::Action::Design && m_readOnly->isChecked();
    return made;
  }
  if (made.place == kCloud) {
    made.action = OpenPlacesChoice::Action::Cloud;
    return made;
  }
  const QString address = m_address->text().trimmed();
  if (address.isEmpty()) {
    return std::nullopt;
  }
  made.action = OpenPlacesChoice::Action::Git;
  made.url = address;
  return made;
}

void OpenPlacesDialog::updateState() {
  const QString key = place();
  const bool designRow = key != kProjects || !m_projects->currentItem() ||
                         !m_projects->currentItem()->data(0, kPathRole).toString().isEmpty();
  m_readOnly->setEnabled(places::readOnlyApplies(key) && designRow);
  m_accept->setText(key == kCloud ? Text::tr("&Continue") : Text::tr("&Open"));
  m_accept->setEnabled(current().has_value());
}

void OpenPlacesDialog::choose() {
  if (m_choice) {
    return; // Enter on a row also presses Open
  }
  if (const std::optional<OpenPlacesChoice> made = current()) {
    finish(*made);
  }
}

void OpenPlacesDialog::finish(const OpenPlacesChoice& made) {
  if (m_choice) {
    return;
  }
  m_choice = made;
  const QString readOnly = made.readOnly ? QStringLiteral(" (read-only)") : QString();
  QString what;
  switch (made.action) {
  case OpenPlacesChoice::Action::File:
    what = QStringLiteral("file %1%2").arg(made.path, readOnly);
    break;
  case OpenPlacesChoice::Action::Browse:
    what = QStringLiteral("browse%1").arg(readOnly);
    break;
  case OpenPlacesChoice::Action::Project:
    what = QStringLiteral("project %1").arg(made.root);
    break;
  case OpenPlacesChoice::Action::Design:
    what = QStringLiteral("design %1%2").arg(made.path, readOnly);
    break;
  case OpenPlacesChoice::Action::BrowseProjects:
    what = QStringLiteral("browse projects%1").arg(readOnly);
    break;
  case OpenPlacesChoice::Action::ProjectFolder:
    what = QStringLiteral("another folder");
    break;
  case OpenPlacesChoice::Action::Cloud:
    what = QStringLiteral("MitCad Cloud");
    break;
  case OpenPlacesChoice::Action::Git:
    what = QStringLiteral("git %1").arg(made.url);
    break;
  }
  qInfo().noquote() << QStringLiteral("Open dialog: chose %1").arg(what);
  accept();
}

std::optional<OpenPlacesChoice> askOpenPlace(QWidget* parent, const OpenPlacesOptions& options) {
  OpenPlacesDialog dialog(options, parent);
  qInfo().noquote() << QStringLiteral("Open dialog places: %1").arg(dialog.places().join(QStringLiteral(", ")));
  // The projects, once read (the dialog may be closed by then).
  const QPointer<OpenPlacesDialog> alive(&dialog);
  if (options.readProjects) {
    options.readProjects([alive](const QVector<ProjectRow>& rows) {
      if (alive) {
        alive->setProjects(rows);
      }
    });
  }
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted || !dialog.choice()) {
    qInfo().noquote() << QStringLiteral("Open dialog: cancelled");
    return std::nullopt;
  }
  return dialog.choice();
}

// ---------------------------------------------------------------------------
// Save As

SaveAsPlacesDialog::SaveAsPlacesDialog(const SaveAsPlacesOptions& options, QWidget* parent)
    : QDialog(parent), m_options(options), m_places(places::saveAsPlaces(options.cloudOn)) {
  setWindowTitle(Text::tr("Save As"));
  setObjectName(QStringLiteral("saveAsDialog"));
  m_list = placeList(m_places, true, options.icon, "saveAsPlaces");
  m_pages = new QStackedWidget;
  m_pages->setObjectName(QStringLiteral("saveAsPages"));

  // This computer: the file typed, or chosen in the system's dialog.
  auto* computer = new QWidget;
  auto* computerLayout = new QVBoxLayout(computer);
  computerLayout->setContentsMargins(0, 0, 0, 0);
  computerLayout->addWidget(note(Text::tr("The file of %1 on this computer:").arg(options.name)));
  auto* pathRow = new QHBoxLayout;
  m_path = new QLineEdit(nativePath(options.path));
  m_path->setObjectName(QStringLiteral("saveAsPath"));
  m_path->setClearButtonEnabled(true);
  // The native presentation keeps the same room after the path, measured
  // in its own font and field (mitcad#5899).
  m_path->setProperty("nativeTextRoom", kPathRoom);
  auto* browse = new QPushButton(Text::tr("&Browse…"));
  browse->setObjectName(QStringLiteral("saveAsBrowse"));
  browse->setAutoDefault(false);
  pathRow->addWidget(m_path, 1);
  pathRow->addWidget(browse);
  computerLayout->addLayout(pathRow);
  computerLayout->addStretch(1);
  m_pages->addWidget(computer);

  // A project: the project picker of Save to Project, next.
  auto* project = new QWidget;
  auto* projectLayout = new QVBoxLayout(project);
  projectLayout->setContentsMargins(0, 0, 0, 0);
  projectLayout->addWidget(note(Text::tr("%1 is saved in a project, which keeps its versions. The project, the "
                                         "folder in it and the name are chosen next, or a new project.")
                                    .arg(options.name)));
  projectLayout->addStretch(1);
  m_pages->addWidget(project);

  // MitCad Cloud: a new project with the design in it, next.
  if (options.cloudOn) {
    auto* cloud = new QWidget;
    auto* cloudLayout = new QVBoxLayout(cloud);
    cloudLayout->setContentsMargins(0, 0, 0, 0);
    cloudLayout->addWidget(note(Text::tr("%1 is saved in MitCad Cloud as a project of its own; every save of it "
                                         "goes there. Its name and place are chosen next.")
                                    .arg(options.name)));
    cloudLayout->addStretch(1);
    m_pages->addWidget(cloud);
  }

  auto* middle = new QHBoxLayout;
  middle->addWidget(m_list);
  middle->addWidget(m_pages, 1);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
  m_accept = buttons->addButton(Text::tr("&Save"), QDialogButtonBox::AcceptRole);
  m_accept->setObjectName(QStringLiteral("saveAsAccept"));
  auto* layout = new QVBoxLayout(this);
  layout->addLayout(middle, 1);
  layout->addWidget(buttons);
  makeMainDefault(m_accept);
  resize(560, 260);

  connect(m_list, &QListWidget::currentRowChanged, this, [this](int row) {
    if (row < 0 || row >= m_places.size()) {
      return;
    }
    m_pages->setCurrentIndex(row);
    qInfo().noquote() << QStringLiteral("Save As dialog place: %1").arg(m_places.at(row));
    if (m_places.at(row) == kComputer) {
      fitPathWidth();
    }
    updateState();
  });
  connect(m_path, &QLineEdit::textChanged, this, [this] { updateState(); });
  connect(browse, &QPushButton::clicked, this, [this] {
    SaveAsPlacesChoice made;
    made.action = SaveAsPlacesChoice::Action::Browse;
    made.place = kComputer;
    finish(made);
  });
  connect(buttons, &QDialogButtonBox::accepted, this, [this] { choose(); });
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);

  showPlace(m_places.contains(options.place) ? options.place : kComputer);
  if (place() == kComputer) {
    fitPathWidth();
  }
}

void SaveAsPlacesDialog::fitPathWidth() {
  if (m_pathFitted) {
    return;
  }
  m_pathFitted = true;
  ensurePolished();
  // The layouts as they stand, from the window down to the path's row:
  // before the window first shows, nothing has laid them out yet, and a
  // page shown just now has not had its size yet.
  QList<QWidget*> chain;
  for (QWidget* widget = m_path->parentWidget(); widget != nullptr; widget = widget->parentWidget()) {
    chain.prepend(widget);
    if (widget == this) {
      break;
    }
  }
  for (QWidget* widget : chain) {
    if (QLayout* layout = widget->layout()) {
      layout->invalidate();
      layout->activate();
    }
  }
  const int field = m_path->width();
  const int wanted = fieldWidthFor(m_path, m_path->text(), kPathRoom);
  if (wanted <= field) {
    return;
  }
  // The screen's usable width less the window's frame: its own once shown,
  // else its parent window's (the same window manager draws both), on the
  // screen the window shows on (a dialog opens over its parent window).
  const QWidget* parentWindow = parentWidget() != nullptr ? parentWidget()->window() : nullptr;
  const QWidget* framed = isVisible() ? this : parentWindow;
  const int frame = framed != nullptr && framed->isVisible() ? framed->frameGeometry().width() - framed->width() : 0;
  const QScreen* shownOn = isVisible() || parentWindow == nullptr ? screen() : parentWindow->screen();
  const QRect area = shownOn != nullptr ? shownOn->availableGeometry() : QRect();
  int wide = width() + wanted - field;
  if (area.isValid()) {
    // The path before spare room: a path wider than the screen fills it and
    // scrolls in its field.
    wide = std::max(width(), std::min(wide, area.width() - frame));
  }
  if (wide == width()) {
    return;
  }
  if (isVisible()) {
    // Widened about its middle, kept on the screen.
    const QRect before = frameGeometry();
    resize(wide, height());
    int left = before.center().x() - (wide + frame) / 2;
    if (area.isValid()) {
      left = std::clamp(left, area.left(), std::max(area.left(), area.right() + 1 - (wide + frame)));
    }
    move(left, before.top());
  } else {
    resize(wide, height());
    m_fitWidth = wide;
  }
  // The native presentation's window follows (app/platform/macos).
  setProperty("nativeTextRoomFit", wide);
  qInfo().noquote() << QStringLiteral("Save As dialog width: %1 for the path").arg(wide);
}

void SaveAsPlacesDialog::showEvent(QShowEvent* event) {
  QDialog::showEvent(event);
  // Widened while hidden, with no shown window's frame to go by: once the
  // window has its own frame (it exists by its first show), the frame stays
  // within the screen's usable width as well, and the window on the screen.
  const int fitted = std::exchange(m_fitWidth, 0);
  const QScreen* shownOn = screen();
  if (fitted == 0 || width() != fitted || shownOn == nullptr) {
    return;
  }
  const QRect area = shownOn->availableGeometry();
  const int frame = frameGeometry().width() - width();
  if (frame <= 0 || width() + frame <= area.width()) {
    return;
  }
  const int wide = std::max(area.width() - frame, minimumWidth());
  const QRect before = frameGeometry();
  resize(wide, height());
  const int left = std::clamp(before.left(), area.left(), std::max(area.left(), area.right() + 1 - (wide + frame)));
  move(left, before.top());
  qInfo().noquote() << QStringLiteral("Save As dialog width: %1 for the path").arg(wide);
}

QString SaveAsPlacesDialog::place() const {
  const int row = m_list->currentRow();
  return row >= 0 && row < m_places.size() ? m_places.at(row) : kComputer;
}

void SaveAsPlacesDialog::showPlace(const QString& key) {
  const int row = static_cast<int>(m_places.indexOf(key));
  m_list->setCurrentRow(row < 0 ? 0 : row);
  if (place() == kComputer) {
    // The name typed over the whole path, or the path edited.
    m_path->setFocus(Qt::OtherFocusReason);
    m_path->selectAll();
  } else {
    m_list->setFocus(Qt::OtherFocusReason);
  }
}

std::optional<SaveAsPlacesChoice> SaveAsPlacesDialog::current() const {
  SaveAsPlacesChoice made;
  made.place = place();
  if (made.place == kComputer) {
    const QString folder = QFileInfo(m_options.path).absolutePath();
    const QString path = places::resolvePath(m_path->text(), folder, QStringLiteral("mitcad"));
    if (path.isEmpty()) {
      return std::nullopt;
    }
    made.action = SaveAsPlacesChoice::Action::File;
    made.path = cleanAbsolute(path);
    return made;
  }
  made.action = made.place == kCloud ? SaveAsPlacesChoice::Action::Cloud : SaveAsPlacesChoice::Action::Project;
  return made;
}

void SaveAsPlacesDialog::updateState() {
  m_accept->setText(place() == kComputer ? Text::tr("&Save") : Text::tr("&Continue"));
  m_accept->setEnabled(current().has_value());
}

void SaveAsPlacesDialog::choose() {
  if (m_choice) {
    return;
  }
  if (const std::optional<SaveAsPlacesChoice> made = current()) {
    finish(*made);
  }
}

void SaveAsPlacesDialog::finish(const SaveAsPlacesChoice& made) {
  if (m_choice) {
    return;
  }
  m_choice = made;
  QString what;
  switch (made.action) {
  case SaveAsPlacesChoice::Action::File:
    what = QStringLiteral("file %1").arg(made.path);
    break;
  case SaveAsPlacesChoice::Action::Browse:
    what = QStringLiteral("browse");
    break;
  case SaveAsPlacesChoice::Action::Project:
    what = QStringLiteral("project");
    break;
  case SaveAsPlacesChoice::Action::Cloud:
    what = QStringLiteral("MitCad Cloud");
    break;
  }
  qInfo().noquote() << QStringLiteral("Save As dialog: chose %1").arg(what);
  accept();
}

std::optional<SaveAsPlacesChoice> askSaveAsPlace(QWidget* parent, const SaveAsPlacesOptions& options) {
  SaveAsPlacesDialog dialog(options, parent);
  qInfo().noquote() << QStringLiteral("Save As dialog places: %1").arg(dialog.places().join(QStringLiteral(", ")));
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted || !dialog.choice()) {
    qInfo().noquote() << QStringLiteral("Save As dialog: cancelled");
    return std::nullopt;
  }
  return dialog.choice();
}

} // namespace mitcad
