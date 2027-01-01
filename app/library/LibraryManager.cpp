// SPDX-License-Identifier: MIT
#include "LibraryManager.hpp"

#include <algorithm>
#include <initializer_list>
#include <utility>

#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QFormLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QIcon>
#include <QJsonArray>
#include <QJsonDocument>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QPixmap>
#include <QPlainTextEdit>
#include <QPointer>
#include <QPushButton>
#include <QSettings>
#include <QSplitter>
#include <QTabWidget>
#include <QTimer>
#include <QVBoxLayout>
#include <QtLogging>

#include "../cloud/CloudClient.hpp"
#include "../cloud/CloudCommunity.hpp"
#include "../cloud/CommunityCatalogue.hpp"
#include "../cloud/CommunityData.hpp"
#include "../files/Libraries.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"
#include "GroupPicker.hpp"
#include "LibrarySending.hpp"

namespace mitcad {
namespace {

const QString kOwnKey = QStringLiteral("libraries/own");
const QString kOwnDesignsKey = QStringLiteral("libraries/ownDesigns");
const QChar kSeparator(0x1f);

QString manifestOf(const QString& dir) { return QDir(dir).filePath(QStringLiteral("mitcad-library.json")); }

QString normalDir(const QString& dir) { return QDir::cleanPath(QDir::fromNativeSeparators(dir.trimmed())); }

QString str(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

QStringList stringsOf(const QJsonValue& value) {
  QStringList list;
  for (const QJsonValue& item : value.toArray()) {
    list << item.toString();
  }
  return list;
}

QStringList commaList(const QString& text) {
  QStringList list;
  for (const QString& item : text.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
    if (!item.trimmed().isEmpty()) {
      list << item.trimmed();
    }
  }
  return list;
}

QString errorOf(const QJsonObject& answer) {
  return modelMessage(answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString());
}

// The folders the design was published to.
QStringList foldersOfDesign(const QString& design) {
  QStringList folders;
  if (design.isEmpty()) {
    return folders;
  }
  const QString wanted = QDir::cleanPath(QFileInfo(design).absoluteFilePath());
  for (const QString& entry : QSettings().value(kOwnDesignsKey).toStringList()) {
    const qsizetype at = entry.indexOf(kSeparator);
    if (at > 0 && entry.left(at) == wanted) {
      folders << entry.mid(at + 1);
    }
  }
  return folders;
}

// A library's id from its manifest ("" none).
QString libraryIdOf(const QString& dir) {
  QFile file(manifestOf(dir));
  if (!file.open(QIODevice::ReadOnly)) {
    return {};
  }
  return QJsonDocument::fromJson(file.readAll()).object().value(QStringLiteral("id")).toString();
}

} // namespace

QStringList ownLibraryFolders() {
  QStringList folders;
  for (const QString& dir : QSettings().value(kOwnKey).toStringList()) {
    if (QFileInfo(manifestOf(dir)).isFile() && !folders.contains(dir)) {
      folders << dir;
    }
  }
  return folders;
}

void rememberOwnLibrary(const QString& dir, const QString& design) {
  const QString folder = normalDir(dir);
  if (folder.isEmpty()) {
    return;
  }
  QSettings settings;
  QStringList own = settings.value(kOwnKey).toStringList();
  if (!own.contains(folder)) {
    own << folder;
    settings.setValue(kOwnKey, own);
  }
  if (!design.isEmpty()) {
    const QString entry = QDir::cleanPath(QFileInfo(design).absoluteFilePath()) + kSeparator + folder;
    QStringList designs = settings.value(kOwnDesignsKey).toStringList();
    if (!designs.contains(entry)) {
      designs << entry;
      settings.setValue(kOwnDesignsKey, designs);
    }
  }
}

QStringList ownLibraryFoldersOfDesign(const QString& design) {
  QStringList folders;
  const QStringList own = ownLibraryFolders();
  for (const QString& dir : foldersOfDesign(design)) {
    if (own.contains(dir) && !folders.contains(dir)) {
      folders << dir;
    }
  }
  return folders;
}

QString ownLibraryId(const QString& dir) { return libraryIdOf(dir); }

QStringList ownLibraryIds() {
  QStringList ids;
  for (const QString& dir : ownLibraryFolders()) {
    const QString id = libraryIdOf(dir);
    if (!id.isEmpty() && !ids.contains(id)) {
      ids << id;
    }
  }
  return ids;
}

// ---------------------------------------------------------------------------
// LibraryManagerDialog

LibraryManagerDialog::LibraryManagerDialog(Context context, QWidget* parent)
    : QDialog(parent), m_context(std::move(context)) {
  setWindowTitle(tr("Library Manager"));
  resize(1040, 720);
  auto* layout = new QVBoxLayout(this);
  auto* top = new QHBoxLayout;
  auto* libraryLabel = new QLabel(tr("&Library:"));
  m_libraries = new QComboBox;
  m_libraries->setObjectName(QStringLiteral("libraryManagerLibrary"));
  m_libraries->setAccessibleName(tr("Library"));
  libraryLabel->setBuddy(m_libraries);
  auto* addFolder = new QPushButton(tr("&Add Library Folder…"));
  addFolder->setObjectName(QStringLiteral("libraryManagerAddFolder"));
  addFolder->setToolTip(tr("Adds a folder with a library of your own to this list"));
  mac::auxiliaryButton(addFolder);
  top->addWidget(libraryLabel);
  top->addWidget(m_libraries, 1);
  top->addWidget(addFolder);
  layout->addLayout(top);
  m_intro = new QLabel;
  m_intro->setObjectName(QStringLiteral("libraryManagerIntro"));
  m_intro->setWordWrap(true);
  layout->addWidget(m_intro);

  auto* tabs = new QTabWidget;
  tabs->setObjectName(QStringLiteral("libraryManagerTabs"));
  // Components: the list with previews, the chosen one's details.
  auto* componentsPage = new QSplitter;
  m_components = new QListWidget;
  m_components->setObjectName(QStringLiteral("libraryManagerComponents"));
  m_components->setAccessibleName(tr("Components"));
  m_components->setIconSize(QSize(64, 64));
  componentsPage->addWidget(m_components);
  auto* details = new QWidget;
  auto* form = new QFormLayout(details);
  m_name = new QLineEdit;
  m_name->setObjectName(QStringLiteral("libraryManagerName"));
  m_description = new QPlainTextEdit;
  m_description->setObjectName(QStringLiteral("libraryManagerDescription"));
  m_description->setMaximumHeight(90);
  m_standard = new QLineEdit;
  m_standard->setObjectName(QStringLiteral("libraryManagerStandard"));
  m_sizes = new QLabel;
  m_sizes->setObjectName(QStringLiteral("libraryManagerSizes"));
  m_sizes->setWordWrap(true);
  m_keywords = new QLineEdit;
  m_keywords->setObjectName(QStringLiteral("libraryManagerTags"));
  m_keywords->setPlaceholderText(tr("Tags, separated by commas"));
  m_license = new QComboBox;
  m_license->setObjectName(QStringLiteral("libraryManagerComponentLicense"));
  m_license->addItem(tr("The library's license"), QString());
  for (const QString& id : offeredLicenses()) {
    m_license->addItem(id, id);
  }
  m_places = new QListWidget;
  m_places->setObjectName(QStringLiteral("libraryManagerPlaces"));
  m_places->setAccessibleName(tr("Places in the tree of groups"));
  m_places->setMaximumHeight(110);
  m_addPlace = new QPushButton(tr("Add &Place…"));
  m_addPlace->setObjectName(QStringLiteral("libraryManagerAddPlace"));
  m_addPlace->setToolTip(tr("Lists the component in another group of the tree"));
  m_makeHome = new QPushButton(tr("Make &Home"));
  m_makeHome->setObjectName(QStringLiteral("libraryManagerMakeHome"));
  m_makeHome->setToolTip(tr("The chosen place becomes the component's home group"));
  m_removePlace = new QPushButton(tr("&Remove Place"));
  m_removePlace->setObjectName(QStringLiteral("libraryManagerRemovePlace"));
  m_removePlace->setToolTip(tr("Lists the component no longer in the chosen group"));
  auto* placeButtons = new QHBoxLayout;
  placeButtons->addWidget(m_addPlace);
  placeButtons->addWidget(m_makeHome);
  placeButtons->addWidget(m_removePlace);
  placeButtons->addStretch(1);
  auto* placesBox = new QVBoxLayout;
  placesBox->addWidget(m_places);
  placesBox->addLayout(placeButtons);
  form->addRow(tr("&Name:"), m_name);
  form->addRow(tr("&Description:"), m_description);
  form->addRow(tr("&Standard:"), m_standard);
  form->addRow(tr("Sizes:"), m_sizes);
  form->addRow(tr("&Tags:"), m_keywords);
  form->addRow(tr("Li&cense:"), m_license);
  form->addRow(tr("Places:"), placesBox);
  componentsPage->addWidget(details);
  componentsPage->setStretchFactor(0, 1);
  componentsPage->setStretchFactor(1, 2);
  tabs->addTab(componentsPage, tr("Components"));
  // The library's own details.
  auto* libraryPage = new QWidget;
  auto* libraryForm = new QFormLayout(libraryPage);
  m_libraryName = new QLineEdit;
  m_libraryName->setObjectName(QStringLiteral("libraryManagerLibraryName"));
  m_libraryDescription = new QLineEdit;
  m_libraryDescription->setObjectName(QStringLiteral("libraryManagerLibraryDescription"));
  m_libraryLicense = new QComboBox;
  m_libraryLicense->setObjectName(QStringLiteral("libraryManagerLibraryLicense"));
  m_libraryLicense->addItems(offeredLicenses());
  m_homepage = new QLineEdit;
  m_homepage->setObjectName(QStringLiteral("libraryManagerHomepage"));
  m_homepage->setPlaceholderText(tr("https://… (optional)"));
  m_version = new QLineEdit;
  m_version->setObjectName(QStringLiteral("libraryManagerVersion"));
  m_version->setPlaceholderText(tr("1.0.0"));
  m_authors = new QLineEdit;
  m_authors->setObjectName(QStringLiteral("libraryManagerAuthors"));
  m_authors->setPlaceholderText(tr("Names, separated by commas"));
  m_sources = new QPlainTextEdit;
  m_sources->setObjectName(QStringLiteral("libraryManagerSources"));
  m_sources->setPlaceholderText(tr("Where the data came from, one source per line"));
  libraryForm->addRow(tr("Na&me:"), m_libraryName);
  libraryForm->addRow(tr("Descr&iption:"), m_libraryDescription);
  libraryForm->addRow(tr("Lic&ense:"), m_libraryLicense);
  libraryForm->addRow(tr("Home&page:"), m_homepage);
  libraryForm->addRow(tr("&Version:"), m_version);
  libraryForm->addRow(tr("A&uthors:"), m_authors);
  libraryForm->addRow(tr("S&ources:"), m_sources);
  tabs->addTab(libraryPage, tr("Library"));
  layout->addWidget(tabs, 1);

  // What is missing, in words, after every edit.
  auto* checkBox = new QGroupBox(tr("Check"));
  mac::styleSection(checkBox);
  auto* checkLayout = new QVBoxLayout(checkBox);
  m_check = new QListWidget;
  m_check->setObjectName(QStringLiteral("libraryManagerCheck"));
  m_check->setAccessibleName(tr("What the library still needs"));
  m_check->setMaximumHeight(110);
  checkLayout->addWidget(m_check);
  layout->addWidget(checkBox);
  // The Community side: the last version sent and its review.
  auto* communityBox = new QGroupBox(tr("Community library"));
  mac::styleSection(communityBox);
  auto* communityLayout = new QHBoxLayout(communityBox);
  m_review = new QLabel;
  m_review->setObjectName(QStringLiteral("libraryManagerReview"));
  m_review->setWordWrap(true);
  m_submit = new QPushButton(tr("&Submit to Community Library…"));
  m_submit->setObjectName(QStringLiteral("libraryManagerSubmit"));
  m_submit->setToolTip(tr("Sends the library's new version to the MitCad Cloud Community library for review"));
  communityLayout->addWidget(m_review, 1);
  communityLayout->addWidget(m_submit);
  layout->addWidget(communityBox);
  auto* buttons = new QDialogButtonBox;
  auto* close = new QPushButton(tr("Close"));
  buttons->addButton(close, QDialogButtonBox::RejectRole);
  mac::styleDialogButtons(buttons, close);
  layout->addWidget(buttons);

  connect(close, &QPushButton::clicked, this, &QDialog::reject);
  connect(addFolder, &QPushButton::clicked, this, &LibraryManagerDialog::addFolder);
  connect(m_libraries, &QComboBox::currentIndexChanged, this, &LibraryManagerDialog::showLibrary);
  connect(m_components, &QListWidget::currentRowChanged, this, &LibraryManagerDialog::showComponent);
  connect(m_submit, &QPushButton::clicked, this, &LibraryManagerDialog::submit);
  connect(m_name, &QLineEdit::editingFinished, this, [this] {
    if (m_name->isModified()) {
      m_name->setModified(false);
      editComponent({{QStringLiteral("name"), m_name->text()}}, QStringLiteral("name"));
    }
  });
  connect(m_standard, &QLineEdit::editingFinished, this, [this] {
    if (m_standard->isModified()) {
      m_standard->setModified(false);
      editComponent({{QStringLiteral("standard"), m_standard->text()}}, QStringLiteral("standard"));
    }
  });
  connect(m_keywords, &QLineEdit::editingFinished, this, [this] {
    if (m_keywords->isModified()) {
      m_keywords->setModified(false);
      editComponent({{QStringLiteral("keywords"), QJsonArray::fromStringList(commaList(m_keywords->text()))}},
                    QStringLiteral("tags"));
    }
  });
  connect(m_license, &QComboBox::currentIndexChanged, this, [this] {
    if (!m_loading) {
      editComponent({{QStringLiteral("license"), m_license->currentData().toString()}}, QStringLiteral("license"));
    }
  });
  // The longer texts are written a moment after the typing stops.
  auto* descriptionTimer = new QTimer(this);
  descriptionTimer->setSingleShot(true);
  descriptionTimer->setInterval(700);
  connect(m_description, &QPlainTextEdit::textChanged, this, [this, descriptionTimer] {
    if (!m_loading) {
      descriptionTimer->start();
    }
  });
  connect(descriptionTimer, &QTimer::timeout, this, [this] {
    editComponent({{QStringLiteral("description"), m_description->toPlainText()}}, QStringLiteral("description"));
  });
  const auto libraryField = [this](QLineEdit* field, const char* key) {
    connect(field, &QLineEdit::editingFinished, this, [this, field, key] {
      if (!field->isModified()) {
        return;
      }
      field->setModified(false);
      QJsonObject library;
      if (qstrcmp(key, "authors") == 0) {
        library.insert(QLatin1String(key), QJsonArray::fromStringList(commaList(field->text())));
      } else {
        library.insert(QLatin1String(key), field->text());
      }
      apply({{QStringLiteral("library"), library}}, QStringLiteral("library %1").arg(QLatin1String(key)));
    });
  };
  libraryField(m_libraryName, "name");
  libraryField(m_libraryDescription, "description");
  libraryField(m_homepage, "homepage");
  libraryField(m_version, "library_version");
  libraryField(m_authors, "authors");
  connect(m_libraryLicense, &QComboBox::currentIndexChanged, this, [this] {
    if (!m_loading) {
      apply({{QStringLiteral("library"), QJsonObject{{QStringLiteral("license"), m_libraryLicense->currentText()}}}},
            QStringLiteral("library license"));
    }
  });
  auto* sourcesTimer = new QTimer(this);
  sourcesTimer->setSingleShot(true);
  sourcesTimer->setInterval(700);
  connect(m_sources, &QPlainTextEdit::textChanged, this, [this, sourcesTimer] {
    if (!m_loading) {
      sourcesTimer->start();
    }
  });
  connect(sourcesTimer, &QTimer::timeout, this, [this] {
    QStringList lines;
    for (const QString& line : m_sources->toPlainText().split(QLatin1Char('\n'))) {
      if (!line.trimmed().isEmpty()) {
        lines << line.trimmed();
      }
    }
    apply({{QStringLiteral("library"), QJsonObject{{QStringLiteral("sources"), QJsonArray::fromStringList(lines)}}}},
          QStringLiteral("library sources"));
  });
  connect(m_addPlace, &QPushButton::clicked, this, &LibraryManagerDialog::addPlace);
  connect(m_removePlace, &QPushButton::clicked, this, &LibraryManagerDialog::removePlace);
  connect(m_makeHome, &QPushButton::clicked, this, &LibraryManagerDialog::makeHome);
  connect(m_places, &QListWidget::currentRowChanged, this, [this](int row) {
    m_removePlace->setEnabled(row >= 0);
    m_makeHome->setEnabled(row > 0);
  });
  mac::styleDialog(this);

  // The Community tree, to mark the places it does not have as proposed.
  if (const CommunityGroupsQuery query = communityGroupsQuery(m_context.cloud)) {
    const QPointer<LibraryManagerDialog> self = this;
    query(QString(), [self](const QList<cloudlibrary::Group>& groups, const QString& error) {
      if (self == nullptr || !error.isEmpty()) {
        return;
      }
      self->m_groups = groups;
      self->m_groupsKnown = true;
      self->showComponent();
    });
  }
  fillLibraries();
}

QString LibraryManagerDialog::currentDir() const { return m_libraries->currentData().toString(); }

void LibraryManagerDialog::fillLibraries() {
  const QString keep = currentDir().isEmpty() ? normalDir(m_context.libraryDir) : currentDir();
  QStringList folders = ownLibraryFolders();
  bool designMode = false;
  if (m_context.hasDesign) {
    // The design's libraries: those it was published to and those of its
    // components that are the user's own.
    QStringList ofDesign;
    for (const QString& dir : foldersOfDesign(m_context.designPath)) {
      if (folders.contains(dir) && !ofDesign.contains(dir)) {
        ofDesign << dir;
      }
    }
    for (const QString& dir : folders) {
      if (m_context.designLibraryIds.contains(libraryIdOf(dir)) && !ofDesign.contains(dir)) {
        ofDesign << dir;
      }
    }
    if (!ofDesign.isEmpty()) {
      folders = ofDesign;
      designMode = true;
    }
  }
  // The library asked for is listed whatever the design's are.
  if (!m_context.libraryDir.isEmpty() && !folders.contains(normalDir(m_context.libraryDir)) &&
      QFileInfo(manifestOf(m_context.libraryDir)).isFile()) {
    folders << normalDir(m_context.libraryDir);
  }
  m_loading = true;
  m_libraries->clear();
  for (const QString& dir : folders) {
    QFile file(manifestOf(dir));
    QString name;
    if (file.open(QIODevice::ReadOnly)) {
      name = QJsonDocument::fromJson(file.readAll()).object().value(QStringLiteral("name")).toString();
    }
    m_libraries->addItem(name.isEmpty() ? QDir::toNativeSeparators(dir)
                                        : QStringLiteral("%1 (%2)").arg(name, QDir::toNativeSeparators(dir)),
                         dir);
  }
  m_libraries->setCurrentIndex(std::max(0, m_libraries->findData(keep)));
  m_loading = false;
  QString intro;
  if (folders.isEmpty()) {
    intro = tr("You have no library of your own yet. Publish to Library adds the open design to a new library; Add "
               "Library Folder… lists one you have.");
  } else if (designMode) {
    intro = tr("The libraries of this design: the ones it was published to and those of its components that are "
               "your own.");
  } else if (m_context.hasDesign) {
    intro = tr("This design is in none of your libraries yet; Publish to Library adds it. Your libraries:");
  } else {
    intro = tr("Your own libraries.");
  }
  if (m_context.hasDesign && !m_context.designLibraryNames.isEmpty()) {
    intro += QLatin1Char(' ') + tr("Its other components come from installed libraries: %1.")
                                    .arg(m_context.designLibraryNames.join(QStringLiteral(", ")));
  }
  m_intro->setText(intro);
  qInfo().noquote() << QStringLiteral("Library Manager: %1 libraries (%2)")
                           .arg(folders.size())
                           .arg(designMode ? QStringLiteral("design") : QStringLiteral("all"));
  showLibrary();
}

void LibraryManagerDialog::addFolder() {
  const QString dir = dialogDirectory(this, tr("Library Folder"), currentDir());
  if (dir.isEmpty()) {
    return;
  }
  if (!QFileInfo(manifestOf(dir)).isFile()) {
    sheetWarning(this, tr("Library Manager"),
                tr("Could not add the folder: it has no library. Publish to Library makes one."));
    return;
  }
  rememberOwnLibrary(dir);
  m_context.hasDesign = false;
  fillLibraries();
  m_libraries->setCurrentIndex(std::max(0, m_libraries->findData(normalDir(dir))));
}

void LibraryManagerDialog::showLibrary() {
  if (m_loading) {
    return;
  }
  const QString dir = currentDir();
  const bool any = !dir.isEmpty();
  for (QWidget* widget : std::initializer_list<QWidget*>{m_components, m_name, m_description, m_standard, m_keywords,
                                                         m_license, m_places, m_addPlace, m_libraryName,
                                                         m_libraryDescription, m_libraryLicense, m_homepage,
                                                         m_version, m_authors, m_sources}) {
    widget->setEnabled(any);
  }
  if (!any) {
    m_shown = {};
    m_components->clear();
    m_check->clear();
    showReview({});
    return;
  }
  showAnswer(libraryCommand({{QStringLiteral("cmd"), QStringLiteral("library_manifest")},
                             {QStringLiteral("dir"), dir}}));
  qInfo().noquote() << QStringLiteral("Library Manager: showing %1 with %2 components")
                           .arg(str(m_shown, "id"))
                           .arg(m_shown.value(QStringLiteral("components")).toArray().size());
  refreshReview();
}

void LibraryManagerDialog::showAnswer(const QJsonObject& answer) {
  if (!errorOf(answer).isEmpty()) {
    m_check->clear();
    m_check->addItem(tr("Could not read the library: %1").arg(errorOf(answer)));
    return;
  }
  m_shown = answer;
  m_loading = true;
  const int row = std::max(0, m_components->currentRow());
  m_components->clear();
  for (const QJsonValue& value : m_shown.value(QStringLiteral("components")).toArray()) {
    const QJsonObject component = value.toObject();
    auto* item = new QListWidgetItem(str(component, "name").isEmpty() ? tr("(no name)") : str(component, "name"));
    const QString preview = str(component, "preview");
    if (!preview.isEmpty() && QFileInfo(preview).isFile()) {
      item->setIcon(QIcon(QPixmap(preview).scaled(64, 64, Qt::KeepAspectRatio, Qt::SmoothTransformation)));
    }
    m_components->addItem(item);
  }
  m_components->setCurrentRow(std::min(row, m_components->count() - 1));
  m_libraryName->setText(str(m_shown, "name"));
  m_libraryDescription->setText(str(m_shown, "description"));
  const QString license = str(m_shown, "license");
  if (!license.isEmpty() && m_libraryLicense->findText(license) < 0) {
    m_libraryLicense->addItem(license);
  }
  m_libraryLicense->setCurrentIndex(license.isEmpty() ? -1 : m_libraryLicense->findText(license));
  m_homepage->setText(str(m_shown, "homepage"));
  m_version->setText(str(m_shown, "library_version"));
  m_authors->setText(stringsOf(m_shown.value(QStringLiteral("authors"))).join(QStringLiteral(", ")));
  if (!m_sources->hasFocus()) {
    m_sources->setPlainText(stringsOf(m_shown.value(QStringLiteral("sources"))).join(QLatin1Char('\n')));
  }
  m_loading = false;
  showComponent();
  showCheck();
}

QJsonObject LibraryManagerDialog::currentComponent() const {
  const QJsonArray components = m_shown.value(QStringLiteral("components")).toArray();
  const int row = m_components->currentRow();
  return row >= 0 && row < components.size() ? components.at(row).toObject() : QJsonObject();
}

void LibraryManagerDialog::showComponent() {
  if (m_loading) {
    return;
  }
  const QJsonObject component = currentComponent();
  m_loading = true;
  m_name->setText(str(component, "name"));
  if (!m_description->hasFocus()) {
    m_description->setPlainText(str(component, "description"));
  }
  m_standard->setText(str(component, "standard"));
  const QStringList rows = stringsOf(component.value(QStringLiteral("rows")));
  m_sizes->setText(rows.isEmpty() ? tr("One size (no configuration table)") : rows.join(QStringLiteral(", ")));
  m_keywords->setText(stringsOf(component.value(QStringLiteral("keywords"))).join(QStringLiteral(", ")));
  const int license = m_license->findData(str(component, "license"));
  if (license < 0) {
    m_license->addItem(str(component, "license"), str(component, "license"));
  }
  m_license->setCurrentIndex(std::max(0, m_license->findData(str(component, "license"))));
  m_places->clear();
  const QStringList places = stringsOf(component.value(QStringLiteral("places")));
  for (int i = 0; i < places.size(); ++i) {
    QStringList notes;
    if (i == 0) {
      notes << tr("home");
    }
    if (m_groupsKnown && !cloudlibrary::isCommunityPlace(places[i], m_groups)) {
      notes << tr("proposed");
    }
    m_places->addItem(notes.isEmpty() ? places[i]
                                      : QStringLiteral("%1 (%2)").arg(places[i], notes.join(QStringLiteral(", "))));
    m_places->item(i)->setData(Qt::UserRole, places[i]);
  }
  const bool any = !component.isEmpty();
  for (QWidget* widget :
       std::initializer_list<QWidget*>{m_name, m_description, m_standard, m_keywords, m_license, m_addPlace}) {
    widget->setEnabled(any);
  }
  m_removePlace->setEnabled(m_places->currentRow() >= 0);
  m_makeHome->setEnabled(m_places->currentRow() > 0);
  m_loading = false;
}

void LibraryManagerDialog::showCheck() {
  m_check->clear();
  // A component named by its name in place of its id.
  const QJsonArray components = m_shown.value(QStringLiteral("components")).toArray();
  const auto named = [&components](QString text) {
    for (const QJsonValue& value : components) {
      const QJsonObject component = value.toObject();
      const QString prefix = str(component, "id") + QStringLiteral(": ");
      if (text.startsWith(prefix) && !str(component, "name").isEmpty()) {
        text = str(component, "name") + QStringLiteral(": ") + text.mid(prefix.size());
      }
    }
    return text;
  };
  const QStringList missing = stringsOf(m_shown.value(QStringLiteral("missing")));
  const QJsonObject check = m_shown.value(QStringLiteral("check")).toObject();
  const QStringList errors = stringsOf(check.value(QStringLiteral("errors")));
  const QStringList warnings = stringsOf(check.value(QStringLiteral("warnings")));
  for (const QString& text : missing) {
    m_check->addItem(tr("Needed for the Community library: %1").arg(modelMessage(text)));
  }
  for (const QString& text : errors) {
    m_check->addItem(tr("Error: %1").arg(named(modelMessage(text))));
  }
  for (const QString& text : warnings) {
    m_check->addItem(tr("Warning: %1").arg(named(modelMessage(text))));
  }
  if (m_check->count() == 0) {
    m_check->addItem(tr("Nothing is missing: the library can be sent to the Community library."));
  }
  qInfo().noquote() << QStringLiteral("Library Manager: check %1 missing, %2 errors, %3 warnings")
                           .arg(missing.size())
                           .arg(errors.size())
                           .arg(warnings.size());
}

void LibraryManagerDialog::apply(const QJsonObject& edit, const QString& what) {
  const QString dir = currentDir();
  if (dir.isEmpty()) {
    return;
  }
  QJsonObject command = edit;
  command.insert(QStringLiteral("cmd"), QStringLiteral("library_edit"));
  command.insert(QStringLiteral("dir"), dir);
  const QJsonObject answer = libraryCommand(command);
  if (!errorOf(answer).isEmpty()) {
    m_check->insertItem(0, tr("Could not change the library: %1").arg(errorOf(answer)));
    qInfo().noquote() << QStringLiteral("Library Manager: not edited %1: %2").arg(what, logname::text(errorOf(answer)));
    return;
  }
  qInfo().noquote() << QStringLiteral("Library Manager: edited %1").arg(what);
  showAnswer(answer);
}

void LibraryManagerDialog::editComponent(const QJsonObject& fields, const QString& what) {
  const QJsonObject component = currentComponent();
  if (component.isEmpty() || m_loading) {
    return;
  }
  QJsonObject edit = fields;
  edit.insert(QStringLiteral("id"), str(component, "id"));
  apply({{QStringLiteral("components"), QJsonArray{edit}}}, QStringLiteral("component %1").arg(what));
}

QStringList LibraryManagerDialog::currentPlaces() const {
  return stringsOf(currentComponent().value(QStringLiteral("places")));
}

void LibraryManagerDialog::addPlace() {
  // The picker's tree: this library's groups and the installed ones', with
  // the Community tree.
  QStringList local;
  for (const QJsonValue& value : m_shown.value(QStringLiteral("categories")).toArray()) {
    local << str(value.toObject(), "path");
  }
  local << installedGroupPaths();
  const QStringList places = currentPlaces();
  GroupPicker picker(local, communityGroupsQuery(m_context.cloud), places.isEmpty() ? QString() : places.first(),
                     this);
  prepareModal(&picker);
  if (execDialog(&picker) != QDialog::Accepted || picker.chosen().isEmpty()) {
    return;
  }
  QStringList next = places;
  if (!next.contains(picker.chosen(), Qt::CaseInsensitive)) {
    next << picker.chosen();
  }
  editComponent({{QStringLiteral("places"), QJsonArray::fromStringList(next)}}, QStringLiteral("places"));
}

void LibraryManagerDialog::removePlace() {
  const int row = m_places->currentRow();
  QStringList places = currentPlaces();
  if (row < 0 || row >= places.size()) {
    return;
  }
  places.removeAt(row);
  editComponent({{QStringLiteral("places"), QJsonArray::fromStringList(places)}}, QStringLiteral("places"));
}

void LibraryManagerDialog::makeHome() {
  const int row = m_places->currentRow();
  QStringList places = currentPlaces();
  if (row <= 0 || row >= places.size()) {
    return;
  }
  places.move(row, 0);
  editComponent({{QStringLiteral("places"), QJsonArray::fromStringList(places)}}, QStringLiteral("home"));
}

void LibraryManagerDialog::refreshReview() {
  CloudCommunity* cloud = m_context.cloud;
  const QString id = str(m_shown, "id");
  if (cloud == nullptr || !cloud->enabled()) {
    m_review->setText(tr("Turn on MitCad Cloud in Tools › Preferences to send the library to the Community "
                         "library."));
    m_submit->setEnabled(false);
    return;
  }
  m_submit->setEnabled(!id.isEmpty());
  if (id.isEmpty()) {
    showReview({});
    return;
  }
  m_review->setText(tr("Asking MitCad Cloud for the library's versions…"));
  const QPointer<LibraryManagerDialog> self = this;
  cloud->command(cloudlibrary::infoCommand(cloud->service(), id), [self, id](const QJsonObject& answer) {
    if (self == nullptr || str(self->m_shown, "id") != id) {
      return;
    }
    const QString cls = answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("class")).toString();
    if (cls == QLatin1String("not_found")) {
      self->showReview({});
      return;
    }
    const QString error = cloudlibrary::errorText(answer);
    if (!error.isEmpty()) {
      self->m_review->setText(error);
      return;
    }
    self->showReview(cloudlibrary::readReview(answer.value(QStringLiteral("review")).toObject()));
  });
}

void LibraryManagerDialog::showReview(const cloudlibrary::Review& review) {
  if (review.isEmpty()) {
    m_review->setText(tr("Not sent to the Community library yet. Submit to Community Library… sends it for "
                         "review."));
    return;
  }
  QList<QPair<QString, QString>> names;
  for (const QJsonValue& value : m_shown.value(QStringLiteral("components")).toArray()) {
    names << qMakePair(str(value.toObject(), "id"), str(value.toObject(), "name"));
  }
  QString text = cloudlibrary::reviewText(review);
  const QStringList lines = cloudlibrary::rejectedLines(review, names);
  if (!lines.isEmpty()) {
    text += QLatin1Char('\n') + tr("Components the curator named:") + QLatin1Char('\n') +
            lines.join(QLatin1Char('\n'));
  }
  m_review->setText(text);
  qInfo().noquote() << QStringLiteral("Library Manager: review %1 %2").arg(review.state, review.version);
}

void LibraryManagerDialog::submit() {
  const QString dir = currentDir();
  if (dir.isEmpty() || m_context.cloud == nullptr || !m_context.cloud->enabled()) {
    return;
  }
  // Edits still being typed are written first.
  for (QLineEdit* field : {m_name, m_standard, m_keywords, m_libraryName, m_libraryDescription, m_homepage, m_version,
                           m_authors}) {
    if (field->isModified()) {
      Q_EMIT field->editingFinished();
    }
  }
  SubmitLibraryDialog dialog(dir, m_shown, m_context.cloud, this);
  prepareModal(&dialog);
  const bool sent = execDialog(&dialog) == QDialog::Accepted;
  // The curators' placement may have changed the manifest.
  showAnswer(libraryCommand({{QStringLiteral("cmd"), QStringLiteral("library_manifest")},
                             {QStringLiteral("dir"), dir}}));
  if (sent) {
    showReview(dialog.sent());
  }
}

// ---------------------------------------------------------------------------
// SubmitLibraryDialog

SubmitLibraryDialog::SubmitLibraryDialog(const QString& dir, const QJsonObject& manifest, CloudCommunity* cloud,
                                         QWidget* parent)
    : QDialog(parent), m_dir(dir), m_manifest(manifest), m_cloud(cloud) {
  setWindowTitle(tr("Submit to Community Library"));
  resize(620, 600);
  auto* layout = new QVBoxLayout(this);
  auto* intro = new QLabel(
      tr("<p>Sends <b>%1</b> version %2 to the MitCad Cloud Community library: the whole library, with every "
         "component and its place in the tree of groups.</p>"
         "<p>The version goes to <b>review</b> before it is public: a curator checks its components, their groups and "
         "licenses. Until it is approved only you see it, and the notices bring the curator's answer.</p>"
         "<p>This is not Publish Design to MitCad Cloud, which makes one design a project of its own, public at "
         "once.</p>")
          .arg(str(manifest, "name").toHtmlEscaped(), str(manifest, "library_version").toHtmlEscaped()));
  intro->setObjectName(QStringLiteral("submitLibraryIntro"));
  intro->setWordWrap(true);
  intro->setTextFormat(Qt::RichText);
  layout->addWidget(intro);
  m_changes = new QLabel(tr("Comparing with the last approved version…"));
  m_changes->setObjectName(QStringLiteral("submitLibraryChanges"));
  m_changes->setWordWrap(true);
  layout->addWidget(m_changes);
  m_missing = new QLabel;
  m_missing->setObjectName(QStringLiteral("submitLibraryMissing"));
  m_missing->setWordWrap(true);
  layout->addWidget(m_missing);
  m_usePlacement = new QCheckBox;
  m_usePlacement->setObjectName(QStringLiteral("submitLibraryPlacement"));
  m_usePlacement->hide();
  layout->addWidget(m_usePlacement);
  auto* notesLabel = new QLabel(tr("&What changed, for people:"));
  m_notes = new QPlainTextEdit;
  m_notes->setObjectName(QStringLiteral("submitLibraryNotes"));
  notesLabel->setBuddy(m_notes);
  layout->addWidget(notesLabel);
  layout->addWidget(m_notes, 1);
  m_status = new QLabel;
  m_status->setObjectName(QStringLiteral("submitLibraryStatus"));
  m_status->setWordWrap(true);
  layout->addWidget(m_status);
  auto* buttons = new QDialogButtonBox;
  m_send = new QPushButton(tr("&Send for Review"));
  m_send->setObjectName(QStringLiteral("submitLibrarySend"));
  m_cancel = new QPushButton(tr("Cancel"));
  m_cancel->setObjectName(QStringLiteral("submitLibraryCancel"));
  buttons->addButton(m_send, QDialogButtonBox::AcceptRole);
  buttons->addButton(m_cancel, QDialogButtonBox::RejectRole);
  mac::styleDialogButtons(buttons, m_send);
  layout->addWidget(buttons);
  m_send->setEnabled(false);
  connect(m_send, &QPushButton::clicked, this, &SubmitLibraryDialog::send);
  connect(m_cancel, &QPushButton::clicked, this, &SubmitLibraryDialog::reject);
  mac::styleDialog(this);
  load();
}

QString SubmitLibraryDialog::nameOf(const QString& id) const {
  for (const QJsonValue& value : m_manifest.value(QStringLiteral("components")).toArray()) {
    if (str(value.toObject(), "id") == id && !str(value.toObject(), "name").isEmpty()) {
      return str(value.toObject(), "name");
    }
  }
  return id;
}

void SubmitLibraryDialog::load() {
  if (m_cloud == nullptr) {
    return;
  }
  const QPointer<SubmitLibraryDialog> self = this;
  m_cloud->command(cloudlibrary::changesCommand(m_cloud->service(), m_dir), [self](const QJsonObject& answer) {
    if (self == nullptr) {
      return;
    }
    const QString error = cloudlibrary::errorText(answer);
    if (!error.isEmpty()) {
      self->m_changes->setText(tr("Could not compare with the Community library: %1").arg(error));
      return;
    }
    self->showChanges(cloudlibrary::readChanges(answer));
  });
  // The curators' placement of the last approved version, offered back.
  const QString id = str(m_manifest, "id");
  m_cloud->command(cloudlibrary::placementCommand(m_cloud->service(), id), [self](const QJsonObject& answer) {
    if (self == nullptr || !cloudlibrary::errorText(answer).isEmpty()) {
      return;
    }
    self->m_placement = cloudlibrary::readPlacement(answer);
    if (!cloudlibrary::placementChangesPlaces(self->m_placement)) {
      return;
    }
    int groups = 0;
    QStringList moved;
    for (const cloudlibrary::Placed& placed : self->m_placement) {
      if (placed.path.compare(placed.groupPath, Qt::CaseInsensitive) != 0) {
        ++groups;
        moved << tr("%1 to %2").arg(placed.path, placed.groupPath);
      }
    }
    self->m_usePlacement->setText(tr("Use the curators' groups of the last approved version: %1")
                                      .arg(moved.join(QStringLiteral("; "))));
    self->m_usePlacement->setChecked(true);
    self->m_usePlacement->show();
    qInfo().noquote() << QStringLiteral("Submit to Community Library: placement offered for %1 groups").arg(groups);
  });
}

void SubmitLibraryDialog::showChanges(const cloudlibrary::Changes& changes) {
  QStringList lines;
  if (!changes.published || changes.baseVersion.isEmpty()) {
    lines << tr("A new library in the Community library: every component is new.");
  } else {
    lines << tr("Against the last approved version %1:").arg(changes.baseVersion);
  }
  const auto names = [this](const QStringList& ids) {
    QStringList out;
    for (const QString& id : ids) {
      out << nameOf(id);
    }
    return out.join(QStringLiteral(", "));
  };
  if (!changes.added.isEmpty() && changes.published && !changes.baseVersion.isEmpty()) {
    lines << tr("New: %1").arg(names(changes.added));
  }
  if (!changes.changed.isEmpty()) {
    lines << tr("Changed: %1").arg(names(changes.changed));
  }
  if (!changes.removed.isEmpty()) {
    lines << tr("Removed: %n component(s)", nullptr, int(changes.removed.size()));
  }
  // The ready connections of slot profiles (mitcad#8177).
  if (!changes.connectionsAdded.isEmpty() && changes.published && !changes.baseVersion.isEmpty()) {
    lines << tr("New connections: %1").arg(changes.connectionsAdded.join(QStringLiteral(", ")));
  }
  if (!changes.connectionsChanged.isEmpty()) {
    lines << tr("Changed connections: %1").arg(changes.connectionsChanged.join(QStringLiteral(", ")));
  }
  if (!changes.connectionsRemoved.isEmpty()) {
    lines << tr("Removed connections: %1").arg(changes.connectionsRemoved.join(QStringLiteral(", ")));
  }
  if (!changes.fields.isEmpty()) {
    lines << tr("The library's details changed: %1").arg(changes.fields.join(QStringLiteral(", ")));
  }
  if (changes.published && !changes.baseVersion.isEmpty() && changes.added.isEmpty() && changes.changed.isEmpty() &&
      changes.removed.isEmpty() && changes.connectionsAdded.isEmpty() && changes.connectionsChanged.isEmpty() &&
      changes.connectionsRemoved.isEmpty() && changes.fields.isEmpty()) {
    lines << tr("Nothing changed but the version.");
  }
  if (!changes.review.isEmpty() && changes.review.state != QLatin1String("approved")) {
    lines << cloudlibrary::reviewText(changes.review);
  }
  m_changes->setText(lines.join(QLatin1Char('\n')));
  QStringList missing;
  for (const QString& text : changes.missing) {
    missing << modelMessage(text);
  }
  m_missing->setText(missing.isEmpty()
                         ? QString()
                         : tr("Needed before it can be sent (fill it in the Library Manager):\n%1")
                               .arg(missing.join(QLatin1Char('\n'))));
  m_ready = missing.isEmpty();
  m_send->setEnabled(m_ready);
  qInfo().noquote() << QStringLiteral("Submit to Community Library: %1 %2: added %3, changed %4, removed %5, missing %6")
                           .arg(str(m_manifest, "id"), changes.version)
                           .arg(changes.added.size())
                           .arg(changes.changed.size())
                           .arg(changes.removed.size())
                           .arg(missing.size());
}

void SubmitLibraryDialog::send() {
  if (m_cloud == nullptr || !m_ready) {
    return;
  }
  if (!m_cloud->hasAccount()) {
    m_status->setText(tr("Sending a library needs a MitCad Cloud account: sign in in the browser, then press Send "
                         "for Review again."));
    m_cloud->signIn();
    return;
  }
  // The curators' groups first, so that they are not proposed again.
  if (m_usePlacement->isVisible() && m_usePlacement->isChecked()) {
    const QJsonObject applied = libraryCommand(cloudlibrary::placementApplyCommand(m_dir, m_placement));
    if (!errorOf(applied).isEmpty()) {
      m_status->setText(tr("Could not take the curators' groups: %1").arg(errorOf(applied)));
      return;
    }
  }
  m_send->setEnabled(false);
  auto* sending =
      new LibrarySending(m_cloud, {m_dir, str(m_manifest, "id"), str(m_manifest, "name"), m_notes->toPlainText()}, this);
  m_sending = sending;
  connect(sending, &LibrarySending::progressed, m_status, &QLabel::setText);
  connect(sending, &LibrarySending::finished, this, [this, sending](const QJsonObject& answer) {
    sending->deleteLater();
    m_sending = nullptr;
    showSent(answer);
  });
  sending->start();
}

void SubmitLibraryDialog::showSent(const QJsonObject& answer) {
  if (cloudErrorClass(answer) == QLatin1String("cancelled")) {
    m_status->setText(tr("Canceled: nothing was sent."));
    m_send->setEnabled(true);
    qInfo().noquote() << QStringLiteral("Submit to Community Library: canceled");
    return;
  }
  const QString error = cloudlibrary::errorText(answer);
  if (!error.isEmpty()) {
    m_status->setText(tr("Could not send the library: %1").arg(error));
    m_send->setEnabled(true);
    qInfo().noquote() << QStringLiteral("Submit to Community Library: failed: %1").arg(logname::text(error));
    return;
  }
  m_sent = cloudlibrary::readReview(answer.value(QStringLiteral("review")).toObject());
  qInfo().noquote() << QStringLiteral("Submit to Community Library: sent %1 %2, %3")
                           .arg(str(m_manifest, "id"), m_sent.version, m_sent.state);
  const QString without = cloudlibrary::withoutText(answer);
  if (without.isEmpty()) {
    accept();
    return;
  }
  // What was left out is read before the dialog closes.
  m_status->setText(cloudlibrary::sentText(str(m_manifest, "name"), m_sent) + QLatin1Char('\n') + without);
  m_send->hide();
  m_cancel->setText(tr("Close"));
}

void SubmitLibraryDialog::reject() {
  if (m_sending != nullptr) {
    m_sending->cancel();
    return;
  }
  if (!m_sent.isEmpty()) {
    accept();
    return;
  }
  QDialog::reject();
}

} // namespace mitcad
