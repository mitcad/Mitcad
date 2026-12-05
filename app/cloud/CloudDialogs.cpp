// SPDX-License-Identifier: MIT
#include "CloudDialogs.hpp"

#include <algorithm>
#include <utility>

#include <QAbstractButton>
#include <QButtonGroup>
#include <QComboBox>
#include <QCoreApplication>
#include <QDateTime>
#include <QDialog>
#include <QDialogButtonBox>
#include <QEventLoop>
#include <QFileInfo>
#include <QFormLayout>
#include <QHash>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QLocale>
#include <QPointer>
#include <QProgressBar>
#include <QPushButton>
#include <QRadioButton>
#include <QStackedWidget>
#include <QTimer>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QVector>
#include <QtLogging>

#include "../files/RemoteTask.hpp"
#include "../framework/Icons.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "CloudClient.hpp"
#include "CloudService.hpp"
#include "SpaceData.hpp"

namespace mitcad {
namespace {

// The file's texts in the context CloudDialogs (lupdate records them).
struct Text {
  Q_DECLARE_TR_FUNCTIONS(CloudDialogs)
};

// The data roles of the Open dialog's rows.
constexpr int kIdRole = Qt::UserRole;
constexpr int kKindRole = Qt::UserRole + 1;
constexpr int kAccessRole = Qt::UserRole + 2;
constexpr int kNameRole = Qt::UserRole + 3;

// Logs the visible buttons and rows of `dialog` with their places in the
// main window's coordinates, as the test driver's dialog-click-logged and
// tools/ui-test-lib.sh take them, once the layout has placed them.
void logPlaces(QWidget* dialog, const QString& prefix) {
  TestSync::singleShot(80, dialog, [dialog, prefix] {
    if (!dialog->isVisible()) {
      return;
    }
    QWidget* main = dialog->parentWidget() != nullptr ? dialog->parentWidget()->window() : dialog;
    for (const QAbstractButton* button : dialog->findChildren<QAbstractButton*>()) {
      if (button->isVisible() && !button->text().isEmpty()) {
        const QPoint at = main->mapFromGlobal(button->mapToGlobal(button->rect().center()));
        qDebug().noquote() << QStringLiteral("%1 %2 at %3,%4")
                                  .arg(prefix, QString(button->text()).remove(QLatin1Char('&')))
                                  .arg(at.x())
                                  .arg(at.y());
      }
    }
    for (const QListWidget* list : dialog->findChildren<QListWidget*>()) {
      for (int i = 0; i < list->count(); ++i) {
        const QRect rect = list->visualItemRect(list->item(i));
        if (rect.isValid() && list->viewport()->rect().intersects(rect)) {
          const QPoint at = main->mapFromGlobal(list->viewport()->mapToGlobal(rect.center()));
          qDebug().noquote() << QStringLiteral("%1 row %2 at %3,%4")
                                    .arg(prefix, list->item(i)->data(kNameRole).toString())
                                    .arg(at.x())
                                    .arg(at.y());
        }
      }
    }
  });
}

// Runs a command on a thread of its own while the dialog stays alive;
// its answer.
QJsonObject runCloud(QObject* context, const QJsonObject& command) {
  RemoteTask* task = cloudTask(command, context);
  QEventLoop loop;
  QObject::connect(task, &RemoteTask::finished, &loop, &QEventLoop::quit);
  task->start();
  if (task->isRunning()) {
    loop.exec();
  }
  QJsonObject answer = task->answer();
  task->deleteLater();
  return answer;
}

QLabel* wrapped(const QString& text) {
  auto* label = new QLabel(text);
  label->setWordWrap(true);
  label->setTextFormat(Qt::PlainText);
  return label;
}

QLabel* secondary(const QString& text) {
  QLabel* label = wrapped(text);
  QPalette palette = label->palette();
  palette.setColor(QPalette::WindowText, palette.color(QPalette::PlaceholderText));
  label->setPalette(palette);
  return label;
}

QLabel* title(const QString& text) {
  QLabel* label = wrapped(text);
  QFont font = label->font();
  font.setBold(true);
  font.setPointSizeF(font.pointSizeF() * 1.15);
  label->setFont(font);
  return label;
}

// The service's address under a dialog's title when it is not the default
// (a test build talking to staging, mitcad-cloud#36); nothing when it is.
void addServiceNote(QBoxLayout* layout, const QString& service, const QString& prefix) {
  const QString note = cloudServiceNote(service);
  if (note.isEmpty()) {
    return;
  }
  QLabel* label = secondary(note);
  label->setObjectName(QStringLiteral("cloudServiceNote"));
  label->setTextInteractionFlags(Qt::TextSelectableByMouse);
  layout->addWidget(label);
  qInfo().noquote() << QStringLiteral("%1: %2").arg(prefix, note);
}

// An error line in the theme's error color (hidden while empty).
QLabel* errorLine() {
  QLabel* label = wrapped(QString());
  QPalette palette = label->palette();
  palette.setColor(QPalette::WindowText, errorColor());
  label->setPalette(palette);
  label->hide();
  return label;
}

void showError(QLabel* line, const QString& text, const QString& prefix) {
  line->setText(text);
  line->setVisible(!text.isEmpty());
  if (!text.isEmpty()) {
    qInfo().noquote() << QStringLiteral("%1 error: %2").arg(prefix, text);
  }
}

} // namespace

// ---------------------------------------------------------------------------
// A1 Sign in

std::optional<QJsonObject> askCloudSignIn(QWidget* parent, const QString& service) {
  QDialog dialog(parent);
  dialog.setWindowTitle(Text::tr("Sign In to MitCad Cloud"));
  dialog.setMinimumWidth(uiIconSize(440));
  auto* layout = new QVBoxLayout(&dialog);
  layout->addWidget(title(Text::tr("Sign In to MitCad Cloud")));
  addServiceNote(layout, service, QStringLiteral("Cloud sign-in"));
  layout->addWidget(wrapped(Text::tr("MitCad opens your browser to sign in. Come back here after.")));
  auto* open = new QPushButton(Text::tr("Open Browser to Sign In"));
  open->setDefault(true);
  layout->addWidget(open, 0, Qt::AlignLeft);
  auto* waiting = new QWidget;
  auto* waitingRow = new QHBoxLayout(waiting);
  waitingRow->setContentsMargins(0, 0, 0, 0);
  auto* spinner = new QProgressBar;
  spinner->setRange(0, 0);
  spinner->setMaximumWidth(uiIconSize(80));
  spinner->setTextVisible(false);
  waitingRow->addWidget(spinner);
  waitingRow->addWidget(wrapped(Text::tr("Waiting for the browser…")), 1);
  waiting->hide();
  layout->addWidget(waiting);
  auto* copyRow = new QWidget;
  auto* copyLayout = new QVBoxLayout(copyRow);
  copyLayout->setContentsMargins(0, 0, 0, 0);
  copyLayout->addWidget(secondary(Text::tr("No browser? Copy this address into one:")));
  auto* address = new QLineEdit;
  address->setReadOnly(true);
  address->setAccessibleName(Text::tr("Sign-in address"));
  copyLayout->addWidget(address);
  copyRow->hide();
  layout->addWidget(copyRow);
  QLabel* error = errorLine();
  layout->addWidget(error);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
  layout->addWidget(buttons);

  const QString prefix = QStringLiteral("Cloud sign-in");
  QString pending;
  QPointer<RemoteTask> task;
  std::optional<QJsonObject> result;
  const auto finish = [&] {
    if (task == nullptr) {
      return;
    }
    const QJsonObject answer = task->answer();
    task->deleteLater();
    task = nullptr;
    waiting->hide();
    if (cloudErrorClass(answer).isEmpty()) {
      result = answer;
      qInfo().noquote() << QStringLiteral("%1: signed in as %2")
                               .arg(prefix, answer.value(QStringLiteral("account"))
                                                .toObject()
                                                .value(QStringLiteral("display_name"))
                                                .toString());
      dialog.accept();
      return;
    }
    if (cloudErrorClass(answer) == QLatin1String("cancelled") && dialog.result() == QDialog::Rejected &&
        !dialog.isVisible()) {
      return;
    }
    open->setText(Text::tr("Try Again"));
    open->setEnabled(true);
    showError(error,
              cloudErrorClass(answer) == QLatin1String("cancelled")
                  ? Text::tr("Could not sign in: the sign-in was not finished in the browser.")
                  : (cloudErrorClass(answer) == QLatin1String("timed_out")
                         ? cloudErrorText(answer)
                         : Text::tr("Could not sign in: %1").arg(cloudErrorText(answer))),
              prefix);
    logPlaces(&dialog, prefix);
  };
  QObject::connect(open, &QPushButton::clicked, &dialog, [&] {
    showError(error, QString(), prefix);
    const QJsonObject started = cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("sign_in_start")},
                                                 {QStringLiteral("service"), service}});
    if (!cloudErrorClass(started).isEmpty()) {
      showError(error, Text::tr("Could not sign in: %1").arg(cloudErrorText(started)), prefix);
      return;
    }
    pending = started.value(QStringLiteral("pending")).toString();
    const QString url = started.value(QStringLiteral("url")).toString();
    address->setText(url);
    copyRow->show();
    open->setEnabled(false);
    waiting->show();
    qInfo().noquote() << QStringLiteral("%1: waiting for the browser").arg(prefix);
    if (!openCloudSignInPage(url)) {
      showError(error, Text::tr("MitCad could not open a browser. Copy the address above into one."), prefix);
    }
    task = cloudTask({{QStringLiteral("cmd"), QStringLiteral("sign_in_wait")},
                      {QStringLiteral("service"), service},
                      {QStringLiteral("pending"), pending}},
                     &dialog);
    QObject::connect(task, &RemoteTask::finished, &dialog, finish);
    task->start();
  });
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, [&] {
    if (!pending.isEmpty()) {
      cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("sign_in_cancel")},
                       {QStringLiteral("service"), service},
                       {QStringLiteral("pending"), pending}});
    }
    if (task != nullptr) {
      task->cancel();
    }
    qInfo().noquote() << QStringLiteral("%1: canceled").arg(prefix);
    dialog.reject();
  });
  qInfo().noquote() << QStringLiteral("%1: shown").arg(prefix);
  logPlaces(&dialog, prefix);
  dialog.exec();
  if (task != nullptr) {
    task->cancel();
  }
  return result;
}

// ---------------------------------------------------------------------------
// A2 Open from MitCad Cloud

namespace {

class OpenDialog : public QDialog {
public:
  OpenDialog(QWidget* parent, QString service, const QString& account)
      : QDialog(parent), m_service(std::move(service)) {
    setWindowTitle(Text::tr("Open from MitCad Cloud"));
    resize(uiIconSize(720), uiIconSize(440));
    auto* layout = new QVBoxLayout(this);
    addServiceNote(layout, m_service, QStringLiteral("Cloud open"));
    m_search = new QLineEdit;
    m_search->setPlaceholderText(Text::tr("Search this list"));
    m_search->setAccessibleName(Text::tr("Search"));
    m_search->setClearButtonEnabled(true);
    layout->addWidget(m_search);
    auto* columns = new QHBoxLayout;
    m_spaces = new QListWidget;
    m_spaces->setAccessibleName(Text::tr("Spaces"));
    m_spaces->setMaximumWidth(uiIconSize(220));
    columns->addWidget(m_spaces);
    auto* right = new QVBoxLayout;
    m_path = secondary(QString());
    right->addWidget(m_path);
    m_items = new QListWidget;
    m_items->setAccessibleName(Text::tr("Projects and folders"));
    right->addWidget(m_items, 1);
    m_note = wrapped(QString());
    m_note->hide();
    right->addWidget(m_note);
    columns->addLayout(right, 1);
    layout->addLayout(columns, 1);
    m_error = errorLine();
    layout->addWidget(m_error);
    m_buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
    m_open = m_buttons->addButton(Text::tr("Open"), QDialogButtonBox::AcceptRole);
    m_open->setDefault(true);
    m_open->setEnabled(false);
    m_back = m_buttons->addButton(Text::tr("Back"), QDialogButtonBox::ActionRole);
    m_back->setEnabled(false);
    layout->addWidget(m_buttons);
    connect(m_buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    connect(m_open, &QPushButton::clicked, this, [this] { openSelected(); });
    connect(m_back, &QPushButton::clicked, this, [this] { back(); });
    connect(m_spaces, &QListWidget::currentRowChanged, this, [this](int row) { showSpace(row); });
    connect(m_items, &QListWidget::currentItemChanged, this, [this] { updateOpen(); });
    connect(m_items, &QListWidget::itemActivated, this, [this](QListWidgetItem* item) { activate(item); });
    connect(m_search, &QLineEdit::textChanged, this, [this] { filter(); });
    m_account = account;
  }

  bool load() {
    const QJsonObject answer = runCloud(this, {{QStringLiteral("cmd"), QStringLiteral("browse")},
                                               {QStringLiteral("service"), m_service}});
    if (!cloudErrorClass(answer).isEmpty()) {
      showError(m_error, cloudErrorText(answer), m_prefix);
      return false;
    }
    m_spaces->clear();
    for (const QJsonValue& value : answer.value(QStringLiteral("spaces")).toArray()) {
      const QJsonObject space = value.toObject();
      const bool personal = space.value(QStringLiteral("kind")).toString() == QLatin1String("personal");
      auto* item = new QListWidgetItem(themeIcon(personal ? QStringLiteral("project") : QStringLiteral("cloud")),
                                       personal ? Text::tr("My projects") : space.value(QStringLiteral("name")).toString());
      item->setData(kIdRole, space.value(QStringLiteral("root_id")).toString());
      item->setData(kKindRole, QStringLiteral("space"));
      item->setData(kNameRole, item->text());
      item->setData(kAccessRole, space.value(QStringLiteral("name")).toString());
      m_spaces->addItem(item);
    }
    m_shared = answer.value(QStringLiteral("shared")).toArray();
    auto* shared = new QListWidgetItem(themeIcon(QStringLiteral("remote-open")),
                                       Text::tr("Shared with you (%1)").arg(m_shared.size()));
    shared->setData(kKindRole, QStringLiteral("shared"));
    shared->setData(kNameRole, Text::tr("Shared with you"));
    m_spaces->addItem(shared);
    if (m_spaces->count() == 1 && m_shared.isEmpty()) {
      m_note->setText(Text::tr("You are signed in as %1 but have no projects. Make one with New Project, its "
                               "Storage MitCad Cloud, or ask your organization's admin for access.")
                          .arg(m_account));
      m_note->show();
    }
    m_spaces->setCurrentRow(0);
    qInfo().noquote() << QStringLiteral("%1: shown, %2 spaces, %3 shared")
                             .arg(m_prefix)
                             .arg(m_spaces->count() - 1)
                             .arg(m_shared.size());
    return true;
  }

  std::optional<CloudChoice> chosen() const { return m_chosen; }

private:
  struct Level {
    QString id;
    QString name;
  };

  void showSpace(int row) {
    if (row < 0) {
      return;
    }
    QListWidgetItem* space = m_spaces->item(row);
    m_spaceName = space->data(kAccessRole).toString();
    m_trail.clear();
    if (space->data(kKindRole).toString() == QLatin1String("shared")) {
      m_spaceName.clear();
      fill(m_shared, true);
      m_path->setText(Text::tr("Shared with you"));
      return;
    }
    m_trail.push_back({space->data(kIdRole).toString(), space->text()});
    list();
  }

  void list() {
    if (m_trail.isEmpty()) {
      return;
    }
    const QJsonObject answer = runCloud(this, {{QStringLiteral("cmd"), QStringLiteral("children")},
                                               {QStringLiteral("service"), m_service},
                                               {QStringLiteral("id"), m_trail.last().id}});
    if (!cloudErrorClass(answer).isEmpty()) {
      showError(m_error, cloudErrorText(answer), m_prefix);
      return;
    }
    showError(m_error, QString(), m_prefix);
    QStringList names;
    for (const Level& level : std::as_const(m_trail)) {
      names << level.name;
    }
    m_path->setText(names.join(QStringLiteral(" › ")));
    fill(answer.value(QStringLiteral("items")).toArray(), false);
    m_back->setEnabled(m_trail.size() > 1);
  }

  void fill(const QJsonArray& items, bool shared) {
    m_items->clear();
    for (const QJsonValue& value : items) {
      const QJsonObject item = value.toObject();
      const QString kind = item.value(QStringLiteral("kind")).toString();
      const QString name = item.value(QStringLiteral("name")).toString();
      const QString access = item.value(QStringLiteral("access")).toString();
      QString text = name;
      QString icon = kind == QLatin1String("folder") ? QStringLiteral("folder") : QStringLiteral("project");
      if (access.isEmpty()) {
        text = Text::tr("%1 — No access").arg(name);
        icon = QStringLiteral("lock");
      } else if (shared) {
        text = Text::tr("%1 — %2 · in %3")
                   .arg(name, cloudRoleText(access), item.value(QStringLiteral("path")).toString().section(QLatin1Char('/'), 0, -2));
      } else if (kind == QLatin1String("file")) {
        text = Text::tr("%1 — %2").arg(name, cloudRoleText(access));
      }
      auto* row = new QListWidgetItem(themeIcon(icon), text);
      row->setData(kIdRole, item.value(QStringLiteral("id")).toString());
      row->setData(kKindRole, kind);
      row->setData(kAccessRole, access);
      row->setData(kNameRole, name);
      if (access.isEmpty()) {
        row->setToolTip(Text::tr("You cannot open it: ask its owner for access."));
      }
      m_items->addItem(row);
    }
    if (m_items->count() == 0) {
      auto* empty = new QListWidgetItem(shared ? Text::tr("Nothing is shared with you yet.")
                                               : Text::tr("Nothing here yet."));
      empty->setFlags(Qt::NoItemFlags);
      empty->setData(kNameRole, QStringLiteral("(empty)"));
      m_items->addItem(empty);
    }
    filter();
    updateOpen();
    logPlaces(this, m_prefix);
  }

  void filter() {
    const QString text = m_search->text().trimmed();
    for (int i = 0; i < m_items->count(); ++i) {
      QListWidgetItem* item = m_items->item(i);
      item->setHidden(!text.isEmpty() && !item->data(kNameRole).toString().contains(text, Qt::CaseInsensitive));
    }
  }

  void updateOpen() {
    const QListWidgetItem* item = m_items->currentItem();
    const QString kind = item != nullptr ? item->data(kKindRole).toString() : QString();
    const bool readable = item != nullptr && !item->data(kAccessRole).toString().isEmpty() &&
                          item->data(kAccessRole).toString() != QLatin1String("viewer");
    m_open->setEnabled(readable && (kind == QLatin1String("project") || kind == QLatin1String("file") ||
                                    kind == QLatin1String("folder")));
    m_open->setText(kind == QLatin1String("folder") ? Text::tr("Show") : Text::tr("Open"));
  }

  void activate(QListWidgetItem* item) {
    if (item != nullptr && item->data(kKindRole).toString() == QLatin1String("folder") &&
        !item->data(kAccessRole).toString().isEmpty()) {
      m_trail.push_back({item->data(kIdRole).toString(), item->data(kNameRole).toString()});
      list();
      return;
    }
    openSelected();
  }

  void back() {
    if (m_trail.size() > 1) {
      m_trail.removeLast();
      list();
    }
  }

  void openSelected() {
    QListWidgetItem* item = m_items->currentItem();
    if (item == nullptr || !m_open->isEnabled()) {
      return;
    }
    const QString kind = item->data(kKindRole).toString();
    if (kind == QLatin1String("folder")) {
      activate(item);
      return;
    }
    m_chosen = CloudChoice{item->data(kIdRole).toString(), kind, item->data(kNameRole).toString(), m_spaceName};
    qInfo().noquote() << QStringLiteral("%1: chose %2").arg(m_prefix, m_chosen->name);
    accept();
  }

  QString m_service;
  QString m_account;
  QString m_prefix = QStringLiteral("Cloud open");
  QString m_spaceName;
  QJsonArray m_shared;
  QVector<Level> m_trail;
  QLineEdit* m_search = nullptr;
  QListWidget* m_spaces = nullptr;
  QListWidget* m_items = nullptr;
  QLabel* m_path = nullptr;
  QLabel* m_note = nullptr;
  QLabel* m_error = nullptr;
  QDialogButtonBox* m_buttons = nullptr;
  QPushButton* m_open = nullptr;
  QPushButton* m_back = nullptr;
  std::optional<CloudChoice> m_chosen;
};

} // namespace

std::optional<CloudChoice> askCloudOpen(QWidget* parent, const QString& service, const QString& account) {
  OpenDialog dialog(parent, service, account);
  dialog.show();
  if (!dialog.load()) {
    // The failure stays in the dialog: Cancel closes it.
  }
  dialog.exec();
  return dialog.chosen();
}

// ---------------------------------------------------------------------------
// A3 New Project in MitCad Cloud (where the Start page's add card cannot show)

namespace {

// The licenses a free (public) project may take, with what each allows.
struct License {
  const char* id;
  const char* name;
  const char* words;
};

// The licences MitCad Cloud takes (SPDX ids, exact spelling), CC BY 4.0
// first: the service sets no default.
const License kLicenses[] = {
    {"CC-BY-4.0", "CC BY 4.0", QT_TRANSLATE_NOOP("CloudDialogs", "Anyone may use, change and sell it, if they name you.")},
    {"CC-BY-SA-4.0", "CC BY-SA 4.0",
     QT_TRANSLATE_NOOP("CloudDialogs", "Anyone may use, change and sell it, if they name you and share changes alike.")},
    {"CC-BY-NC-4.0", "CC BY-NC 4.0",
     QT_TRANSLATE_NOOP("CloudDialogs", "Anyone may use and change it, not sell it, if they name you.")},
    {"CC-BY-NC-SA-4.0", "CC BY-NC-SA 4.0",
     QT_TRANSLATE_NOOP("CloudDialogs",
                       "Anyone may use and change it, not sell it, if they name you and share changes alike.")},
    {"CC0-1.0", "CC0 1.0", QT_TRANSLATE_NOOP("CloudDialogs", "Anyone may do anything with it; no credit needed.")},
    {"MIT", "MIT", QT_TRANSLATE_NOOP("CloudDialogs", "Anyone may do anything with it if they keep your notice.")},
    {"Apache-2.0", "Apache 2.0",
     QT_TRANSLATE_NOOP("CloudDialogs", "Anyone may do anything with it if they keep your notices; patents granted.")},
    {"CERN-OHL-P-2.0", "CERN-OHL-P 2.0",
     QT_TRANSLATE_NOOP("CloudDialogs", "Open hardware: anyone may make and change it if they keep your notice.")},
    {"CERN-OHL-W-2.0", "CERN-OHL-W 2.0",
     QT_TRANSLATE_NOOP("CloudDialogs", "Open hardware: changes to your design itself are shared alike.")},
    {"CERN-OHL-S-2.0", "CERN-OHL-S 2.0",
     QT_TRANSLATE_NOOP("CloudDialogs", "Open hardware: changed designs and what is built on them are shared alike.")},
};

} // namespace

std::optional<CloudNewProject> askCloudNewProject(QWidget* parent, const QString& service) {
  QDialog dialog(parent);
  const QString heading = Text::tr("New Project in MitCad Cloud");
  const QString prefix = QStringLiteral("Cloud new project");
  dialog.setWindowTitle(heading);
  dialog.setMinimumWidth(uiIconSize(480));
  auto* layout = new QVBoxLayout(&dialog);
  layout->addWidget(title(heading));
  addServiceNote(layout, service, prefix);
  auto* form = new QFormLayout;
  // The Start page's groups (mitcad#2336): My public projects, an
  // organization.
  auto* space = new QComboBox;
  space->setAccessibleName(Text::tr("Group"));
  form->addRow(Text::tr("Group"), space);
  auto* folder = new QComboBox;
  folder->setAccessibleName(Text::tr("Folder"));
  form->addRow(Text::tr("Folder"), folder);
  // New Folder… at the folder list's end (owner 25.11.2026): its name typed
  // here, the folder made in the folder above when the dialog is accepted.
  auto* newFolder = new QLineEdit;
  newFolder->setObjectName(QStringLiteral("cloudNewProjectFolderName"));
  newFolder->setAccessibleName(Text::tr("New folder"));
  newFolder->setPlaceholderText(Text::tr("Name of the new folder"));
  form->addRow(Text::tr("New folder"), newFolder);
  form->setRowVisible(newFolder, false);
  const QString newFolderMark = QStringLiteral("new-folder");
  auto* name = new QLineEdit;
  name->setAccessibleName(Text::tr("Name"));
  form->addRow(Text::tr("Name"), name);
  auto* license = new QComboBox;
  license->setAccessibleName(Text::tr("License"));
  for (const License& entry : kLicenses) {
    license->addItem(QString::fromLatin1(entry.name), QString::fromLatin1(entry.id));
  }
  form->addRow(Text::tr("License"), license);
  layout->addLayout(form);
  QLabel* licenseWords = secondary(QString());
  layout->addWidget(licenseWords);
  QLabel* publicNotice = wrapped(Text::tr("Public from the first save: everyone can see every version you save. "
                                          "Free projects are public; MitCad Cloud Pro keeps projects private."));
  layout->addWidget(publicNotice);
  QLabel* privateNotice = secondary(Text::tr("Projects in an organization's space are private to the organization."));
  layout->addWidget(privateNotice);
  QLabel* error = errorLine();
  layout->addWidget(error);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
  QPushButton* create = buttons->addButton(Text::tr("Create Project"), QDialogButtonBox::AcceptRole);
  create->setDefault(true);
  layout->addWidget(buttons);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);

  const QJsonObject browse = runCloud(&dialog, {{QStringLiteral("cmd"), QStringLiteral("browse")},
                                                {QStringLiteral("service"), service}});
  if (!cloudErrorClass(browse).isEmpty()) {
    showError(error, cloudErrorText(browse), prefix);
    create->setEnabled(false);
  }
  for (const QJsonValue& value : browse.value(QStringLiteral("spaces")).toArray()) {
    const QJsonObject entry = value.toObject();
    const QString role = entry.value(QStringLiteral("role")).toString();
    if (role != QLatin1String("editor") && role != QLatin1String("manager")) {
      continue;
    }
    const bool personal = entry.value(QStringLiteral("kind")).toString() == QLatin1String("personal");
    space->addItem(personal ? Text::tr("My public projects") : entry.value(QStringLiteral("name")).toString(),
                   entry.toVariantMap());
  }
  const auto update = [&] {
    const QVariantMap entry = space->currentData().toMap();
    const bool personal = entry.value(QStringLiteral("kind")).toString() == QLatin1String("personal");
    form->setRowVisible(license, personal);
    licenseWords->setVisible(personal);
    publicNotice->setVisible(personal);
    privateNotice->setVisible(!personal);
    const int at = license->currentIndex();
    if (at >= 0 && at < static_cast<int>(sizeof kLicenses / sizeof kLicenses[0])) {
      licenseWords->setText(QCoreApplication::translate("CloudDialogs", kLicenses[at].words) + QLatin1Char(' ') +
                            Text::tr("(Chosen once; later versions can only move to a license this one allows.)"));
    }
    const bool making = folder->currentData().toString() == newFolderMark;
    form->setRowVisible(newFolder, making);
    create->setEnabled(space->count() > 0 && !name->text().trimmed().isEmpty() &&
                       !name->text().contains(QLatin1Char('/')) &&
                       (!making || spaces::nameProblem(newFolder->text()).isEmpty()));
  };
  const auto fillFolders = [&] {
    folder->clear();
    const QVariantMap entry = space->currentData().toMap();
    const QString root = entry.value(QStringLiteral("root_id")).toString();
    // The space's own top level by the space's name, its folders below.
    folder->addItem(space->currentText(), root);
    // Folders in every space, the personal one too (mitcad#2336).
    if (!root.isEmpty()) {
      const QJsonObject children = runCloud(&dialog, {{QStringLiteral("cmd"), QStringLiteral("children")},
                                                      {QStringLiteral("service"), service},
                                                      {QStringLiteral("id"), root}});
      for (const QJsonValue& value : children.value(QStringLiteral("items")).toArray()) {
        const QJsonObject child = value.toObject();
        const QString role = child.value(QStringLiteral("access")).toString();
        if (child.value(QStringLiteral("kind")).toString() == QLatin1String("folder") &&
            (role == QLatin1String("editor") || role == QLatin1String("manager"))) {
          folder->addItem(child.value(QStringLiteral("name")).toString(), child.value(QStringLiteral("id")).toString());
        }
      }
      if (folder->count() > 1) {
        folder->setCurrentIndex(1);
      }
      // A folder made here, in the space's top level.
      folder->addItem(Text::tr("New Folder…"), newFolderMark);
    }
    update();
  };
  QObject::connect(space, &QComboBox::currentIndexChanged, &dialog, fillFolders);
  QObject::connect(license, &QComboBox::currentIndexChanged, &dialog, update);
  QObject::connect(name, &QLineEdit::textChanged, &dialog, update);
  QObject::connect(newFolder, &QLineEdit::textChanged, &dialog, update);
  QObject::connect(folder, &QComboBox::currentIndexChanged, &dialog, [&] {
    update();
    if (folder->currentData().toString() == newFolderMark) {
      qInfo().noquote() << QStringLiteral("%1: New Folder chosen").arg(prefix);
      newFolder->setFocus();
    }
  });
  fillFolders();
  if (space->count() == 0 && cloudErrorClass(browse).isEmpty()) {
    showError(error, Text::tr("You cannot make projects in any space. Ask your organization's admin for access."),
              prefix);
  }
  std::optional<CloudNewProject> result;
  QObject::connect(create, &QPushButton::clicked, &dialog, [&] {
    const QVariantMap entry = space->currentData().toMap();
    CloudNewProject chosen;
    chosen.spaceKind = entry.value(QStringLiteral("kind")).toString();
    chosen.space = entry.value(QStringLiteral("name")).toString();
    // "My public projects", "My public projects › Garden".
    chosen.where = space->currentText();
    if (folder->currentIndex() > 0) {
      chosen.where += QStringLiteral(" › ") + (folder->currentData().toString() == newFolderMark
                                                    ? newFolder->text().trimmed()
                                                    : folder->currentText());
    }
    chosen.parentId = folder->currentData().toString();
    if (chosen.parentId.isEmpty()) {
      chosen.parentId = entry.value(QStringLiteral("root_id")).toString();
    }
    chosen.name = name->text().trimmed();
    if (chosen.spaceKind == QLatin1String("personal")) {
      chosen.license = license->currentData().toString();
    }
    if (folder->currentData().toString() == newFolderMark) {
      // The folder is made only now, after every question was answered.
      const QString root = entry.value(QStringLiteral("root_id")).toString();
      const QString folderName = newFolder->text().trimmed();
      const QJsonObject made = runCloud(&dialog, spaces::newFolderCommand(service, root, folderName));
      if (spaces::nameTaken(made)) {
        showError(error, spaces::nameTakenText(folderName, space->currentText()), prefix);
        return;
      }
      const QString failure =
          spaces::failureText(made, spaces::Action::NewFolder, folderName, space->currentText());
      if (!failure.isEmpty()) {
        showError(error, failure, prefix);
        return;
      }
      chosen.parentId = made.value(QStringLiteral("resource")).toObject().value(QStringLiteral("id")).toString();
      qInfo().noquote() << QStringLiteral("%1: made the folder %2").arg(prefix, folderName);
      if (chosen.parentId.isEmpty()) {
        chosen.parentId = root;
      }
    }
    qInfo().noquote() << QStringLiteral("%1: %2 in %3").arg(prefix, chosen.name, space->currentText());
    result = chosen;
    dialog.accept();
  });
  qInfo().noquote() << QStringLiteral("%1: shown").arg(prefix);
  logPlaces(&dialog, prefix);
  dialog.exec();
  return result;
}

// ---------------------------------------------------------------------------
// A5 Someone saved first (and a file gone or not editable)

std::optional<QString> askCloudChoice(QWidget* parent, const QJsonObject& waiting) {
  const QString path = waiting.value(QStringLiteral("path")).toString();
  const QString file = QFileInfo(path).completeBaseName();
  const QString state = waiting.value(QStringLiteral("state")).toString();
  const QJsonObject newer = waiting.value(QStringLiteral("newer")).toObject();
  const QDateTime first =
      QDateTime::fromSecsSinceEpoch(static_cast<qint64>(waiting.value(QStringLiteral("first_saved")).toDouble()));
  QDialog dialog(parent);
  auto* layout = new QVBoxLayout(&dialog);
  QString heading;
  QString words;
  struct Option {
    QString id;
    QString text;
  };
  QVector<Option> options;
  const QString copyName = QStringLiteral("%1 (mine)").arg(file);
  if (state == QLatin1String("conflict")) {
    const QString who = newer.value(QStringLiteral("author_name")).toString();
    const QDateTime when = QDateTime::fromString(newer.value(QStringLiteral("created_at")).toString(), Qt::ISODate);
    heading = Text::tr("%1 was saved by %2 at %3").arg(file, who, QLocale().toString(when.toLocalTime().time(), QLocale::ShortFormat));
    words = Text::tr("Your changes since %1 are not in that version.").arg(QLocale().toString(first.time(), QLocale::ShortFormat));
    options = {{QStringLiteral("keep_mine"), Text::tr("Keep mine as the newest version (%1's stays in history)").arg(who)},
               {QStringLiteral("take_theirs"), Text::tr("Take %1's version (yours is kept as a copy on this computer)").arg(who)},
               {QStringLiteral("save_copy"), Text::tr("Save mine as a new file “%1”").arg(copyName)}};
  } else if (state == QLatin1String("gone")) {
    heading = Text::tr("%1 is no longer in MitCad Cloud for you").arg(file);
    words = Text::tr("It was deleted, or your access to it was removed. Your copy is not saved there.");
    options = {{QStringLiteral("save_copy"), Text::tr("Save mine as a new file “%1”").arg(copyName)},
               {QStringLiteral("keep_local"), Text::tr("Keep mine on this computer only")}};
  } else {
    heading = Text::tr("You can read %1 but not change it").arg(file);
    words = Text::tr("Your save is kept on this computer. Ask for edit access, or keep your changes as a new file.");
    options = {{QStringLiteral("save_copy"), Text::tr("Save mine as a new file “%1”").arg(copyName)},
               {QStringLiteral("keep_local"), Text::tr("Keep mine on this computer only")}};
  }
  dialog.setWindowTitle(heading);
  layout->addWidget(title(heading));
  layout->addWidget(wrapped(words));
  auto* group = new QButtonGroup(&dialog);
  for (int i = 0; i < options.size(); ++i) {
    auto* radio = new QRadioButton(options[i].text);
    group->addButton(radio, i);
    layout->addWidget(radio);
  }
  group->button(0)->setChecked(true);
  layout->addWidget(secondary(Text::tr("Whole files: MitCad does not merge two versions of a design.")));
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
  QPushButton* go = buttons->addButton(Text::tr("Continue"), QDialogButtonBox::AcceptRole);
  go->setDefault(true);
  // Return continues with the chosen option, wherever the focus is.
  buttons->button(QDialogButtonBox::Cancel)->setAutoDefault(false);
  layout->addWidget(buttons);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  qInfo().noquote() << QStringLiteral("Cloud choice: %1. %2").arg(heading, words);
  logPlaces(&dialog, QStringLiteral("Cloud choice"));
  if (dialog.exec() != QDialog::Accepted) {
    qInfo().noquote() << QStringLiteral("Cloud choice: canceled");
    return std::nullopt;
  }
  const QString id = options[group->checkedId()].id;
  qInfo().noquote() << QStringLiteral("Cloud choice: %1").arg(id);
  return id;
}

// ---------------------------------------------------------------------------
// A11 Rights…

namespace {

// Why a person has their role, in words.
QString reasonText(const QJsonObject& entry, const QString& resourceId) {
  QStringList parts;
  for (const QJsonValue& value : entry.value(QStringLiteral("reasons")).toArray()) {
    const QJsonObject reason = value.toObject();
    const QString kind = reason.value(QStringLiteral("kind")).toString();
    const QString where = reason.value(QStringLiteral("resource_name")).toString();
    if (kind == QLatin1String("organisation_admin")) {
      parts << Text::tr("admin of %1").arg(where);
    } else if (kind == QLatin1String("space_owner")) {
      parts << Text::tr("owner of %1").arg(where);
    } else if (reason.value(QStringLiteral("resource_id")).toString() == resourceId) {
      parts << Text::tr("given on this file");
    } else {
      parts << Text::tr("from %1").arg(where);
    }
  }
  parts.removeDuplicates();
  return parts.join(QStringLiteral("; "));
}

} // namespace

void showCloudRights(QWidget* parent, const QString& root, const QString& path) {
  QDialog dialog(parent);
  const QString prefix = QStringLiteral("Cloud rights");
  dialog.setMinimumWidth(uiIconSize(520));
  auto* layout = new QVBoxLayout(&dialog);
  QLabel* heading = title(QString());
  layout->addWidget(heading);
  QLabel* restricted = secondary(QString());
  restricted->hide();
  layout->addWidget(restricted);
  layout->addWidget(secondary(Text::tr("Who has access and why")));
  auto* list = new QTreeWidget;
  list->setColumnCount(3);
  list->setHeaderLabels({Text::tr("Person"), Text::tr("Role"), Text::tr("Why")});
  list->setRootIsDecorated(false);
  panel::setCompactIndentation(list, panel::Indent::Flat);
  list->setAccessibleName(Text::tr("Who has access"));
  layout->addWidget(list, 1);
  auto* add = new QWidget;
  auto* addRow = new QHBoxLayout(add);
  addRow->setContentsMargins(0, 0, 0, 0);
  auto* email = new QLineEdit;
  email->setPlaceholderText(Text::tr("Person's e-mail address"));
  email->setAccessibleName(Text::tr("E-mail address"));
  addRow->addWidget(email, 1);
  auto* role = new QComboBox;
  role->setAccessibleName(Text::tr("Role"));
  for (const char* id : {"reader", "editor", "manager", "viewer"}) {
    role->addItem(cloudRoleText(QString::fromLatin1(id)), QString::fromLatin1(id));
  }
  addRow->addWidget(role);
  auto* addButton = new QPushButton(Text::tr("Add"));
  addRow->addWidget(addButton);
  layout->addWidget(add);
  auto* remove = new QPushButton(Text::tr("Remove Access"));
  layout->addWidget(remove, 0, Qt::AlignLeft);
  QLabel* note = secondary(Text::tr("Only a Manager can change who has access."));
  layout->addWidget(note);
  QLabel* error = errorLine();
  layout->addWidget(error);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close);
  layout->addWidget(buttons);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);

  QString resourceId;
  const auto reload = [&] {
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("access")}, {QStringLiteral("root"), root}};
    if (!path.isEmpty()) {
      command.insert(QStringLiteral("path"), path);
    }
    const QJsonObject answer = runCloud(&dialog, command);
    if (!cloudErrorClass(answer).isEmpty()) {
      showError(error, cloudErrorText(answer), prefix);
      return;
    }
    const QJsonObject resource = answer.value(QStringLiteral("resource")).toObject();
    resourceId = resource.value(QStringLiteral("id")).toString();
    const QString name = resource.value(QStringLiteral("name")).toString();
    dialog.setWindowTitle(Text::tr("Rights of %1").arg(name));
    heading->setText(Text::tr("Rights of %1").arg(name));
    const QJsonObject access = answer.value(QStringLiteral("access")).toObject();
    restricted->setVisible(!access.value(QStringLiteral("restricted_at")).isNull() &&
                           access.value(QStringLiteral("restricted_at")).isString());
    restricted->setText(Text::tr("Restricted: only the people listed here and the organization's admins have access."));
    const bool manage = answer.value(QStringLiteral("can_manage")).toBool();
    add->setVisible(manage);
    remove->setVisible(manage);
    note->setVisible(!manage);
    QHash<QString, QString> grantOf; // a person's grant on this resource
    for (const QJsonValue& value : answer.value(QStringLiteral("grants")).toArray()) {
      const QJsonObject grant = value.toObject();
      grantOf.insert(grant.value(QStringLiteral("subject_id")).toString(), grant.value(QStringLiteral("id")).toString());
    }
    list->clear();
    QStringList logged;
    for (const QJsonValue& value : access.value(QStringLiteral("entries")).toArray()) {
      const QJsonObject entry = value.toObject();
      const QString person = entry.value(QStringLiteral("subject_kind")).toString() == QLatin1String("public")
                                 ? Text::tr("Everyone")
                                 : entry.value(QStringLiteral("subject_name")).toString();
      auto* row = new QTreeWidgetItem(
          {person, cloudRoleText(entry.value(QStringLiteral("role")).toString()), reasonText(entry, resourceId)});
      row->setData(0, Qt::UserRole, grantOf.value(entry.value(QStringLiteral("subject_id")).toString()));
      list->addTopLevelItem(row);
      logged << QStringLiteral("%1 %2 (%3)").arg(person, row->text(1), row->text(2));
    }
    list->resizeColumnToContents(0);
    list->resizeColumnToContents(1);
    qInfo().noquote() << QStringLiteral("%1: %2: %3").arg(prefix, name, logged.join(QStringLiteral(", ")));
    logPlaces(&dialog, prefix);
  };
  QObject::connect(addButton, &QPushButton::clicked, &dialog, [&] {
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("grant_add")},
                        {QStringLiteral("root"), root},
                        {QStringLiteral("email"), email->text().trimmed()},
                        {QStringLiteral("role"), role->currentData().toString()}};
    if (!path.isEmpty()) {
      command.insert(QStringLiteral("path"), path);
    }
    const QJsonObject answer = runCloud(&dialog, command);
    if (!cloudErrorClass(answer).isEmpty()) {
      showError(error, cloudErrorText(answer), prefix);
      return;
    }
    showError(error, QString(), prefix);
    qInfo().noquote() << QStringLiteral("%1: added %2 as %3").arg(prefix, email->text().trimmed(), role->currentText());
    email->clear();
    reload();
  });
  QObject::connect(remove, &QPushButton::clicked, &dialog, [&] {
    const QTreeWidgetItem* row = list->currentItem();
    const QString grant = row != nullptr ? row->data(0, Qt::UserRole).toString() : QString();
    if (grant.isEmpty()) {
      showError(error, Text::tr("Choose a person whose access was given on this file or project."), prefix);
      return;
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("grant_remove")},
                        {QStringLiteral("root"), root},
                        {QStringLiteral("grant_id"), grant}};
    if (!path.isEmpty()) {
      command.insert(QStringLiteral("path"), path);
    }
    const QJsonObject answer = runCloud(&dialog, command);
    if (!cloudErrorClass(answer).isEmpty()) {
      showError(error, cloudErrorText(answer), prefix);
      return;
    }
    qInfo().noquote() << QStringLiteral("%1: removed %2's access").arg(prefix, row->text(0));
    reload();
  });
  // Modal before it shows: exec() of a dialog already shown leaves it
  // modeless, and over Project Settings' Rights… (mitcad#2628) that one
  // would stay the modal one.
  dialog.setWindowModality(Qt::ApplicationModal);
  dialog.show();
  reload();
  dialog.exec();
}

// ---------------------------------------------------------------------------
// The licenses and Make Public… (mitcad#2336)

QVector<CloudLicence> cloudLicences() {
  QVector<CloudLicence> list;
  for (const License& entry : kLicenses) {
    list << CloudLicence{QString::fromLatin1(entry.id), QString::fromLatin1(entry.name),
                         QCoreApplication::translate("CloudDialogs", entry.words)};
  }
  return list;
}

std::optional<QString> askCloudMakePublic(QWidget* parent, const QString& name) {
  QDialog dialog(parent);
  const QString prefix = QStringLiteral("Cloud make public");
  dialog.setWindowTitle(Text::tr("Make Public"));
  dialog.setMinimumWidth(uiIconSize(440));
  auto* layout = new QVBoxLayout(&dialog);
  layout->addWidget(title(Text::tr("Make %1 a public project?").arg(name)));
  auto* form = new QFormLayout;
  auto* license = new QComboBox;
  license->setObjectName(QStringLiteral("cloudMakePublicLicense"));
  license->setAccessibleName(Text::tr("License"));
  for (const CloudLicence& entry : cloudLicences()) {
    license->addItem(entry.name, entry.id);
  }
  form->addRow(Text::tr("License"), license);
  layout->addLayout(form);
  QLabel* words = secondary(QString());
  layout->addWidget(words);
  QLabel* notice = wrapped(QString());
  layout->addWidget(notice);
  layout->addWidget(secondary(Text::tr("Versions you save keep this license even if you choose another one later "
                                       "for new versions. It is not in the Community gallery until you publish it.")));
  const auto update = [&] {
    words->setText(cloudLicences().value(license->currentIndex()).words);
    notice->setText(Text::tr("Everyone will be able to see and download %1 under the license %2. It moves to My "
                             "public projects, in the same folder.")
                        .arg(name, license->currentText()));
  };
  QObject::connect(license, &QComboBox::currentIndexChanged, &dialog, update);
  update();
  auto* buttons = new QDialogButtonBox;
  QPushButton* keep = buttons->addButton(Text::tr("Keep It Private"), QDialogButtonBox::RejectRole);
  QPushButton* make = buttons->addButton(Text::tr("Make Public"), QDialogButtonBox::AcceptRole);
  make->setDefault(true);
  keep->setAutoDefault(false);
  layout->addWidget(buttons);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  qInfo().noquote() << QStringLiteral("%1: shown for %2").arg(prefix, name);
  logPlaces(&dialog, prefix);
  if (dialog.exec() != QDialog::Accepted) {
    qInfo().noquote() << QStringLiteral("%1: kept private").arg(prefix);
    return std::nullopt;
  }
  qInfo().noquote() << QStringLiteral("%1: %2").arg(prefix, license->currentData().toString());
  return license->currentData().toString();
}

} // namespace mitcad
