// SPDX-License-Identifier: MIT
#include "StartAddCard.hpp"

#include <algorithm>
#include <memory>
#include <utility>

#include <QAbstractButton>
#include <QAbstractItemView>
#include <QComboBox>
#include <QCompleter>
#include <QStringListModel>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QEvent>
#include <QFileInfo>
#include <QFont>
#include <QFontMetrics>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QLocale>
#include <QPainter>
#include <QPair>
#include <QPen>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QRadioButton>
#include <QRegion>
#include <QSettings>
#include <QSignalBlocker>
#include <QTemporaryDir>
#include <QTimer>
#include <QVBoxLayout>
#include <QtLogging>

#include "../agent/CloudInstructions.hpp"
#include "../cloud/CloudCommunity.hpp"
#include "../cloud/CloudDialogs.hpp"
#include "../cloud/CloudSpaces.hpp"
#include "../cloud/CommunityData.hpp"
#include "../cloud/MoveProject.hpp"
#include "../cloud/PublishSuggest.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Icons.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "CloudAddress.hpp"
#include "Projects.hpp"
#include "PublicationFiles.hpp"
#include "RemoteTask.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The settings key of the location last chosen for a new project or a
// clone.
const QString kLocationKey = QStringLiteral("start/addLocation");

// An add row's text without its "…" (the card's title).
QString plain(const QString& text) {
  QString name = text;
  name.remove(QChar(0x2026));
  return name.trimmed();
}

QColor roleColor(ColorRole role, const QWidget* widget) { return themeColor(role, widget->palette()); }

QFont scaledFont(const QWidget* widget, double scale, bool bold) {
  QFont font = widget->font();
  if (font.pointSizeF() > 0) {
    font.setPointSizeF(font.pointSizeF() * scale);
  } else if (font.pixelSize() > 0) {
    font.setPixelSize(static_cast<int>(font.pixelSize() * scale + 0.5));
  }
  font.setBold(bold);
  return font;
}

// A way of Add Project: its icon, title and a line under it, chosen in the
// accent's outline.
class WayTile : public QAbstractButton {
public:
  WayTile(const QString& icon, const QString& title, const QString& line, QWidget* parent = nullptr)
      : QAbstractButton(parent), m_icon(icon), m_line(line) {
    setText(title);
    setAccessibleName(title);
    setAccessibleDescription(line);
    setCheckable(true);
    setAutoExclusive(true);
    setAttribute(Qt::WA_Hover);
    setCursor(Qt::PointingHandCursor);
    setFocusPolicy(Qt::StrongFocus);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  }

  QSize sizeHint() const override { return QSize(180, 76); }
  QSize minimumSizeHint() const override { return QSize(120, 76); }

protected:
  bool event(QEvent* event) override {
    if (event->type() == QEvent::HoverEnter || event->type() == QEvent::HoverLeave ||
        event->type() == QEvent::FocusIn || event->type() == QEvent::FocusOut) {
      update();
    }
    return QAbstractButton::event(event);
  }

  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    const QRectF box = QRectF(rect()).adjusted(1, 1, -1, -1);
    const bool chosen = isChecked();
    painter.setPen(QPen(chosen || hasFocus() ? accentColor(palette()) : roleColor(ColorRole::Line, this), chosen ? 2 : 1));
    QColor fill = roleColor(ColorRole::Raised, this);
    painter.setBrush(fill);
    painter.drawRoundedRect(box, kCardRadius, kCardRadius);
    if (chosen) {
      QColor tint = accentColor(palette());
      tint.setAlpha(isDarkPalette(palette()) ? 50 : 26);
      painter.setPen(Qt::NoPen);
      painter.setBrush(tint);
      painter.drawRoundedRect(box, kCardRadius, kCardRadius);
    } else if (underMouse()) {
      painter.setPen(Qt::NoPen);
      painter.setBrush(roleColor(ColorRole::HoverFill, this));
      painter.drawRoundedRect(box, kCardRadius, kCardRadius);
    }
    const int glyph = 22;
    themeIcon(m_icon).paint(&painter, QRect(12, 12, glyph, glyph));
    const int left = 12 + glyph + 10;
    const int room = std::max(10, width() - left - 10);
    const QFont title = scaledFont(this, 1.0, true);
    const QFont small = scaledFont(this, 0.85, false);
    painter.setFont(title);
    painter.setPen(roleColor(ColorRole::Text, this));
    const QFontMetrics titleMetrics(title);
    painter.drawText(QRect(left, 10, room, titleMetrics.height() + 4), Qt::AlignLeft | Qt::AlignVCenter,
                     titleMetrics.elidedText(text(), Qt::ElideRight, room));
    painter.setFont(small);
    painter.setPen(roleColor(ColorRole::TextSecondary, this));
    painter.drawText(QRect(left, 14 + titleMetrics.height(), room, height() - 18 - titleMetrics.height()),
                     Qt::AlignLeft | Qt::AlignTop | Qt::TextWordWrap, m_line);
  }

private:
  QString m_icon;
  QString m_line;
};

// A field whose Enter makes the project (Enter is never a shortcut's).
class CardField : public QLineEdit {
public:
  std::function<void()> enter;

protected:
  bool event(QEvent* event) override {
    if (event->type() == QEvent::ShortcutOverride) {
      event->accept();
      return true;
    }
    return QLineEdit::event(event);
  }
  void keyPressEvent(QKeyEvent* event) override {
    // The offers showing: Enter takes the chosen one (the completer's).
    if (completer() != nullptr && completer()->popup() != nullptr && completer()->popup()->isVisible()) {
      QLineEdit::keyPressEvent(event);
      return;
    }
    if ((event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) && enter) {
      event->accept();
      enter();
      return;
    }
    QLineEdit::keyPressEvent(event);
  }
};

// A form row's label in sentence case, above its field.
QLabel* rowLabel(const QString& text) {
  auto* label = new QLabel(text);
  label->setFont(scaledFont(label, 0.92, true));
  return label;
}

QLabel* dimLine(const QString& text = QString()) {
  auto* label = new QLabel(text);
  label->setWordWrap(true);
  label->setTextFormat(Qt::PlainText);
  label->setFont(scaledFont(label, 0.92, false));
  setRoleStyleSheet(label, ColorRole::TextSecondary);
  return label;
}

// A line under a field that keeps one line's room while it is empty, so
// that a check or a refusal appearing in it moves nothing below.
QLabel* slotLine(ColorRole role = ColorRole::TextSecondary) {
  QLabel* label = dimLine();
  setRoleStyleSheet(label, role);
  label->setMinimumHeight(QFontMetrics(label->font()).lineSpacing());
  return label;
}

// A slot line's text: a refusal in the error colour, else a dim line;
// "refusal" tells the card's update() not to write over it.
void setSlot(QLabel* label, const QString& text, bool refusal) {
  setRoleStyleSheet(label, refusal ? ColorRole::ErrorText : ColorRole::TextSecondary);
  label->setText(text);
  label->setProperty("refusal", refusal && !text.isEmpty());
}

// Whether a hidden row still takes its room (the local card keeps its
// rows in place across its ways).
void keepRoom(QWidget* widget, bool keep) {
  QSizePolicy policy = widget->sizePolicy();
  policy.setRetainSizeWhenHidden(keep);
  widget->setSizePolicy(policy);
}

// The control's centre in its window, while some of it is in sight.
void addPlace(QStringList* lines, const QString& name, const QWidget* widget) {
  if (widget == nullptr || !widget->isVisible()) {
    return;
  }
  const QRegion visible = widget->visibleRegion();
  if (visible.isEmpty()) {
    return;
  }
  const QPoint at = widget->mapTo(widget->window(), visible.boundingRect().center());
  *lines << QStringLiteral("Start page add card %1 at %2,%3").arg(name).arg(at.x()).arg(at.y());
}

// The gallery's categories as a Category choice lists them (mitcad#2609).
QVector<publish_suggest::Category> listedCategories(const QComboBox* choice) {
  QVector<publish_suggest::Category> categories;
  for (int i = 0; i < choice->count(); ++i) {
    categories.append(publish_suggest::Category{choice->itemData(i).toString(), choice->itemText(i)});
  }
  return categories;
}

QString wayWord(StartAddCard::Way way) {
  switch (way) {
  case StartAddCard::Way::Open:
    return QStringLiteral("open");
  case StartAddCard::Way::Clone:
    return QStringLiteral("clone");
  case StartAddCard::Way::New:
    break;
  }
  return QStringLiteral("new");
}

} // namespace

StartAddCard::StartAddCard(Host host, QWidget* parent) : QWidget(parent), m_host(std::move(host)) {
  setObjectName(QStringLiteral("startAddCard"));
  build();
}

StartAddCard::~StartAddCard() {
  for (RemoteTask* task : {m_task.data(), m_checking.data()}) {
    if (task != nullptr) {
      task->cancel();
    }
  }
}

void StartAddCard::build() {
  auto* column = new QVBoxLayout(this);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(8);
  m_title = new QLabel;
  m_title->setObjectName(QStringLiteral("startAddCardTitle"));
  m_title->setFont(scaledFont(m_title, 1.3, true));
  column->addWidget(m_title);
  m_subtitle = dimLine();
  m_subtitle->setObjectName(QStringLiteral("startAddCardSubtitle"));
  column->addWidget(m_subtitle);
  m_reviewNote = dimLine(moving::publishReviewText());
  m_reviewNote->setObjectName(QStringLiteral("startAddReviewNote"));
  m_reviewNote->hide();
  column->addWidget(m_reviewNote);

  // Add Project's three ways side by side.
  m_ways = new QWidget;
  auto* ways = new QHBoxLayout(m_ways);
  ways->setContentsMargins(0, 4, 0, 4);
  ways->setSpacing(10);
  m_wayNew = new WayTile(QStringLiteral("new-project"), tr("New"), tr("An empty project in a new folder"));
  m_wayNew->setObjectName(QStringLiteral("startAddWayNew"));
  m_wayOpen = new WayTile(QStringLiteral("folder"), tr("Open a Folder"), tr("A project folder on this computer"));
  m_wayOpen->setObjectName(QStringLiteral("startAddWayOpen"));
  m_wayClone =
      new WayTile(QStringLiteral("git-remote"), tr("Clone from a Git Remote"), tr("A copy of a remote, with its versions"));
  m_wayClone->setObjectName(QStringLiteral("startAddWayClone"));
  for (QAbstractButton* tile : {m_wayNew, m_wayOpen, m_wayClone}) {
    ways->addWidget(tile, 1);
  }
  connect(m_wayNew, &QAbstractButton::clicked, this, [this] { setWay(Way::New); });
  connect(m_wayOpen, &QAbstractButton::clicked, this, [this] { setWay(Way::Open); });
  connect(m_wayClone, &QAbstractButton::clicked, this, [this] { setWay(Way::Clone); });
  column->addWidget(m_ways);

  // The move form's list of what goes (mitcad#2486), above its name: the
  // designs with their folders and their count, the other files that stay,
  // a git remote's note.
  m_moveList = new QWidget;
  auto* moveList = new QVBoxLayout(m_moveList);
  moveList->setContentsMargins(0, 0, 0, 0);
  moveList->setSpacing(4);
  m_moveCount = new QLabel;
  m_moveCount->setObjectName(QStringLiteral("startAddMoveCount"));
  m_moveCount->setWordWrap(true);
  m_moveCount->setTextFormat(Qt::PlainText);
  moveList->addWidget(m_moveCount);
  m_moveDesigns = new QListWidget;
  m_moveDesigns->setObjectName(QStringLiteral("startAddMoveDesigns"));
  m_moveDesigns->setAccessibleName(tr("Designs that go to MitCad Cloud"));
  m_moveDesigns->setSelectionMode(QAbstractItemView::NoSelection);
  m_moveDesigns->setFocusPolicy(Qt::NoFocus);
  moveList->addWidget(m_moveDesigns);
  m_moveOthers = dimLine();
  m_moveOthers->setObjectName(QStringLiteral("startAddMoveOthers"));
  moveList->addWidget(m_moveOthers);
  m_moveReleases = dimLine();
  m_moveReleases->setObjectName(QStringLiteral("startAddMoveReleases"));
  moveList->addWidget(m_moveReleases);
  m_moveRemote = new QLabel;
  m_moveRemote->setObjectName(QStringLiteral("startAddMoveRemote"));
  m_moveRemote->setWordWrap(true);
  m_moveRemote->setTextFormat(Qt::PlainText);
  moveList->addWidget(m_moveRemote);
  column->addWidget(m_moveList);
  m_moveList->hide();

  const auto fieldRow = [column](const QString& label, QWidget* field, QWidget* beside, QLabel* under) {
    auto* row = new QWidget;
    auto* rowColumn = new QVBoxLayout(row);
    rowColumn->setContentsMargins(0, 0, 0, 0);
    rowColumn->setSpacing(3);
    rowColumn->addWidget(rowLabel(label));
    auto* line = new QHBoxLayout;
    line->setSpacing(6);
    line->addWidget(field, 1);
    if (beside != nullptr) {
      line->addWidget(beside);
    }
    rowColumn->addLayout(line);
    if (under != nullptr) {
      rowColumn->addWidget(under);
    }
    column->addWidget(row);
    return row;
  };
  // Every field as tall as a field with Browse… beside it, so that the
  // first row is the same height in each way.
  const int fieldHeight = std::max(QLineEdit().sizeHint().height(), QPushButton(tr("Browse…")).sizeHint().height());
  const auto cardField = [this, fieldHeight](const QString& name, const QString& accessible) {
    auto* field = new CardField;
    field->setObjectName(name);
    field->setAccessibleName(accessible);
    field->setMinimumHeight(fieldHeight);
    field->enter = [this] { create(); };
    connect(field, &QLineEdit::textChanged, this, [this] { update(); });
    return field;
  };

  m_name = cardField(QStringLiteral("startAddName"), tr("Name"));
  // Each first field (Name, Address, Folder) has one line under it, kept
  // while empty so that nothing below moves: the name's refusal or the new
  // project's folder, the address's check, the opened folder's check.
  m_nameProblem = slotLine();
  m_nameProblem->setObjectName(QStringLiteral("startAddNameProblem"));
  m_nameRow = fieldRow(tr("Name"), m_name, nullptr, m_nameProblem);

  m_address = cardField(QStringLiteral("startAddAddress"), tr("Address"));
  m_address->setPlaceholderText(QStringLiteral("https://"));
  m_check = slotLine();
  m_check->setObjectName(QStringLiteral("startAddCheck"));
  m_addressRow = fieldRow(tr("Address"), m_address, nullptr, m_check);
  m_checkDelay = new QTimer(this);
  m_checkDelay->setSingleShot(true);
  m_checkDelay->setInterval(600);
  connect(m_checkDelay, &QTimer::timeout, this, [this] { checkAddress(); });
  connect(m_address, &QLineEdit::textEdited, this, [this] {
    m_check->clear();
    m_checkDelay->start();
  });

  m_openFolder = cardField(QStringLiteral("startAddOpenFolder"), tr("Folder"));
  m_openBrowse = new QPushButton(tr("Browse…"));
  m_openBrowse->setObjectName(QStringLiteral("startAddOpenBrowse"));
  connect(m_openBrowse, &QPushButton::clicked, this, [this] { browse(m_openFolder); });
  connect(m_openFolder, &QLineEdit::textChanged, this, [this] { checkFolder(); });
  m_folderCheck = slotLine();
  m_folderCheck->setObjectName(QStringLiteral("startAddFolderCheck"));
  m_openRow = fieldRow(tr("Folder"), m_openFolder, m_openBrowse, m_folderCheck);

  m_location = cardField(QStringLiteral("startAddLocation"), tr("Location"));
  m_browse = new QPushButton(tr("Browse…"));
  m_browse->setObjectName(QStringLiteral("startAddBrowse"));
  connect(m_browse, &QPushButton::clicked, this, [this] { browse(m_location); });
  m_locationRow = fieldRow(tr("Location"), m_location, m_browse, nullptr);

  // The move and publish forms' Group (mitcad#2486), above Folder.
  m_groupChoice = new QComboBox;
  m_groupChoice->setObjectName(QStringLiteral("startAddGroup"));
  m_groupChoice->setAccessibleName(tr("Group"));
  connect(m_groupChoice, &QComboBox::currentIndexChanged, this, [this](int index) { chooseGroup(index); });
  m_groupRow = fieldRow(tr("Group"), m_groupChoice, nullptr, nullptr);

  m_folder = new QComboBox;
  m_folder->setObjectName(QStringLiteral("startAddFolder"));
  m_folder->setAccessibleName(tr("Folder"));
  m_folderRow = fieldRow(tr("Folder"), m_folder, nullptr, nullptr);

  m_licence = new QComboBox;
  m_licence->setObjectName(QStringLiteral("startAddLicense"));
  m_licence->setAccessibleName(tr("License"));
  for (const CloudLicence& entry : cloudLicences()) {
    m_licence->addItem(entry.name, entry.id);
  }
  m_licenceWords = dimLine();
  connect(m_licence, &QComboBox::currentIndexChanged, this, [this] { update(); });
  m_licenceRow = fieldRow(tr("License"), m_licence, nullptr, m_licenceWords);

  // Tags (mitcad-cloud#52): words others find the project by, typed with
  // commas; the service's tags in use offered as they are typed.
  CardField* tagsField = cardField(QStringLiteral("startAddTags"), tr("Tags"));
  // Enter after the tags makes nothing (owner 26.11.2026: it published a
  // design when only the tags were typed); the offers' Enter takes one.
  tagsField->enter = [] {
    qInfo().noquote() << QStringLiteral("Start page add card: Enter in Tags kept the card open");
  };
  m_tagsField = tagsField;
  m_tagsField->setPlaceholderText(tr("e.g. cabinet, storage, 3d-print"));
  m_tagsWords = slotLine();
  m_tagsWords->setObjectName(QStringLiteral("startAddTagsWords"));
  m_tagsRow = fieldRow(tr("Tags"), m_tagsField, nullptr, m_tagsWords);
  m_tagsModel = new QStringListModel(this);
  m_tagsCompleter = new QCompleter(m_tagsModel, this);
  m_tagsCompleter->setCaseSensitivity(Qt::CaseInsensitive);
  m_tagsCompleter->setCompletionMode(QCompleter::UnfilteredPopupCompletion);
  m_tagsField->setCompleter(m_tagsCompleter);
  m_tagsDelay = new QTimer(this);
  m_tagsDelay->setSingleShot(true);
  m_tagsDelay->setInterval(300);
  connect(m_tagsField, &QLineEdit::textChanged, this, [this] {
    const QStringList tags = spaces::tagsFromText(m_tagsField->text());
    m_tagsWords->setText(tags.isEmpty() ? tr("Words others find it by, separated by commas")
                                        : tr("Kept as: %1").arg(tags.join(QStringLiteral(" · "))));
  });
  connect(m_tagsField, &QLineEdit::textEdited, this, [this] { m_tagsDelay->start(); });
  connect(m_tagsDelay, &QTimer::timeout, this, [this] {
    CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
    const QString text = m_tagsField->text();
    const qsizetype comma = text.lastIndexOf(QLatin1Char(','));
    const QString before = comma < 0 ? QString() : text.left(comma + 1) + QLatin1Char(' ');
    const QString typed = text.mid(comma + 1).trimmed();
    if (cloud == nullptr || typed.isEmpty()) {
      return;
    }
    const QPointer<StartAddCard> alive(this);
    cloud->suggestTags(typed, [this, alive, before, text](const QStringList& found) {
      if (!alive || m_tagsField->text() != text || found.isEmpty()) {
        return;
      }
      QStringList offers;
      for (const QString& tag : found) {
        offers << before + tag;
      }
      m_tagsModel->setStringList(offers);
      m_tagsCompleter->complete();
    });
  });

  // The publish form's publication (mitcad#2487): its description and the
  // gallery's category, as the project card's Publish… asks them.
  m_description = new QPlainTextEdit;
  m_description->setObjectName(QStringLiteral("startAddDescription"));
  m_description->setAccessibleName(tr("Description"));
  m_description->setPlaceholderText(tr("What it is, what it is for, how to make it"));
  m_description->setTabChangesFocus(true);
  m_description->setFixedHeight(QFontMetrics(m_description->font()).lineSpacing() * 4 + 12);
  // Suggest with AI beside Description's label (mitcad#2609), shown while
  // the chat's agent takes a message (updateSuggest).
  m_suggest = new QPushButton(themeIcon(QStringLiteral("assistant-chat")), tr("Suggest with AI"));
  m_suggest->setObjectName(QStringLiteral("startAddSuggest"));
  m_suggest->setToolTip(tr("The chat's AI fills in the fields from a look at the design; you publish"));
  m_suggest->setAutoDefault(false);
  m_suggest->hide();
  connect(m_suggest, &QPushButton::clicked, this, [this] { suggest(); });
  m_descriptionRow = new QWidget;
  auto* descriptionColumn = new QVBoxLayout(m_descriptionRow);
  descriptionColumn->setContentsMargins(0, 0, 0, 0);
  descriptionColumn->setSpacing(3);
  auto* descriptionHead = new QHBoxLayout;
  descriptionHead->setSpacing(6);
  descriptionHead->addWidget(rowLabel(tr("Description")));
  descriptionHead->addStretch(1);
  descriptionHead->addWidget(m_suggest);
  descriptionColumn->addLayout(descriptionHead);
  descriptionColumn->addWidget(m_description);
  column->addWidget(m_descriptionRow);
  // An edit of a field the AI filled takes its note away.
  connect(m_description, &QPlainTextEdit::textChanged, this, [this] {
    if (!m_filling) {
      showSuggestNote(false);
    }
  });
  connect(m_name, &QLineEdit::textEdited, this, [this] { showSuggestNote(false); });
  connect(m_tagsField, &QLineEdit::textEdited, this, [this] { showSuggestNote(false); });
  m_category = new QComboBox;
  m_category->setObjectName(QStringLiteral("startAddCategory"));
  m_category->setAccessibleName(tr("Category"));
  m_categoryRow = fieldRow(tr("Category"), m_category, nullptr, nullptr);
  connect(m_category, &QComboBox::activated, this, [this] { showSuggestNote(false); });

  m_publicNote = new QLabel(tr("Public from the first save: everyone can see every version you save."));
  m_publicNote->setObjectName(QStringLiteral("startAddPublicNote"));
  m_publicNote->setWordWrap(true);
  column->addWidget(m_publicNote);
  m_privateNote = dimLine(tr("Projects in an organization's space are private to the organization."));
  m_privateNote->setObjectName(QStringLiteral("startAddPrivateNote"));
  column->addWidget(m_privateNote);
  m_warning = new QLabel;
  m_warning->setObjectName(QStringLiteral("startAddWarning"));
  m_warning->setWordWrap(true);
  setRoleStyleSheet(m_warning, ColorRole::WarningText);
  column->addWidget(m_warning);
  // Publish Design's instructions for AI assistants (mitcad#5776).
  m_instructions = new agent::PublishInstructionsChoice;
  column->addWidget(m_instructions);

  // The move form's choices (mitcad#2486), as Move Project's dialog asked
  // them: what to upload, and one project or a project per folder.
  m_moveChoices = new QWidget;
  auto* choices = new QVBoxLayout(m_moveChoices);
  choices->setContentsMargins(0, 0, 0, 0);
  choices->setSpacing(4);
  auto* upload = new QWidget;
  auto* uploadColumn = new QVBoxLayout(upload);
  uploadColumn->setContentsMargins(0, 0, 0, 0);
  uploadColumn->setSpacing(4);
  uploadColumn->addWidget(rowLabel(tr("What to upload")));
  m_moveNewest = new QRadioButton(moving::newestText());
  m_moveNewest->setObjectName(QStringLiteral("startAddMoveNewest"));
  m_moveHistory = new QRadioButton(moving::historyText());
  m_moveHistory->setObjectName(QStringLiteral("startAddMoveHistory"));
  uploadColumn->addWidget(m_moveNewest);
  uploadColumn->addWidget(m_moveHistory);
  uploadColumn->addWidget(dimLine(moving::staysText()));
  choices->addWidget(upload);
  m_moveSplit = new QWidget;
  auto* split = new QVBoxLayout(m_moveSplit);
  split->setContentsMargins(0, 6, 0, 0);
  split->setSpacing(4);
  split->addWidget(rowLabel(tr("Projects")));
  m_moveOne = new QRadioButton(tr("One project"));
  m_moveOne->setObjectName(QStringLiteral("startAddMoveOne"));
  m_moveOneWords = dimLine();
  m_movePerFolder = new QRadioButton(tr("A project per folder"));
  m_movePerFolder->setObjectName(QStringLiteral("startAddMovePerFolder"));
  m_movePerFolderWords = dimLine();
  m_movePartsLine = dimLine();
  m_movePartsLine->setObjectName(QStringLiteral("startAddMoveParts"));
  split->addWidget(m_moveOne);
  split->addWidget(m_moveOneWords);
  split->addWidget(m_movePerFolder);
  split->addWidget(m_movePerFolderWords);
  split->addWidget(m_movePartsLine);
  split->addWidget(dimLine(tr("Each project takes the versions of its own designs with it.")));
  choices->addWidget(m_moveSplit);
  column->addWidget(m_moveChoices);
  m_moveChoices->hide();

  auto* authorFields = new QWidget;
  auto* authorLine = new QHBoxLayout(authorFields);
  authorLine->setContentsMargins(0, 0, 0, 0);
  authorLine->setSpacing(6);
  m_authorName = cardField(QStringLiteral("startAddAuthorName"), tr("Author's name"));
  m_authorEmail = cardField(QStringLiteral("startAddAuthorEmail"), tr("Author's email"));
  m_authorEmail->setPlaceholderText(QStringLiteral("you@example.com"));
  authorLine->addWidget(m_authorName, 1);
  authorLine->addWidget(m_authorEmail, 1);
  for (QLineEdit* field : {m_authorName, m_authorEmail}) {
    field->setToolTip(tr("Goes into every version, with its name and email"));
  }
  m_authorRow = fieldRow(tr("Author"), authorFields, nullptr, nullptr);

  // What the publish form is doing while it publishes (mitcad#2487).
  m_progress = dimLine();
  m_progress->setObjectName(QStringLiteral("startAddProgress"));
  m_progress->hide();
  column->addWidget(m_progress);
  // Under the form after the AI filled it (mitcad#2609).
  m_suggestNote = dimLine(tr("Filled in by the AI: check it before you publish."));
  m_suggestNote->setObjectName(QStringLiteral("startAddSuggestNote"));
  m_suggestNote->hide();
  column->addWidget(m_suggestNote);

  // The card's own refusal in the buttons' row, between More Options… and
  // Cancel: it takes no row of its own.
  m_problem = new QLabel;
  m_problem->setObjectName(QStringLiteral("startAddProblem"));
  m_problem->setWordWrap(true);
  setRoleStyleSheet(m_problem, ColorRole::ErrorText);

  auto* buttons = new QHBoxLayout;
  buttons->setSpacing(8);
  // The New Project dialog's other choices (a new git remote, a shared
  // folder), for Add Project.
  m_more = new QPushButton(tr("More Options…"));
  m_more->setObjectName(QStringLiteral("startAddMore"));
  m_more->setToolTip(tr("The New Project dialog: Git or MitCad Cloud storage, a shared folder"));
  m_more->setAutoDefault(false);
  connect(m_more, &QPushButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Start page add card: more options");
    if (m_host.closed) {
      m_host.closed();
    }
    if (m_host.moreOptions) {
      m_host.moreOptions();
    }
  });
  buttons->addWidget(m_more);
  buttons->addWidget(m_problem, 1);
  m_cancel = new QPushButton(tr("Cancel"));
  m_cancel->setObjectName(QStringLiteral("startAddCancel"));
  m_create = new QPushButton(tr("Create"));
  m_create->setObjectName(QStringLiteral("startAddCreate"));
  buttons->addWidget(m_cancel);
  buttons->addWidget(m_create);
  column->addLayout(buttons);
  column->addStretch(1);
  connect(m_cancel, &QPushButton::clicked, this, [this] { cancel(); });
  connect(m_create, &QPushButton::clicked, this, [this] { create(); });
}

void StartAddCard::showFor(const spaces::Group& group, const QString& parentId, Way way) {
  m_publish = Publish();
  m_move = Move();
  fill(group, parentId, way);
  const bool local = !group.cloud();
  QString line = QStringLiteral("Start page add card: %1").arg(local ? QStringLiteral("Add Project") : plain(group.addText));
  if (local) {
    line += QStringLiteral(" (%1)").arg(wayWord(m_way));
  } else if (m_parentId != group.rootId) {
    line += QStringLiteral(" in %1").arg(m_folder->currentText());
  }
  qInfo().noquote() << line;
}

void StartAddCard::showPublish(const spaces::Group& group, Publish publish) {
  m_move = Move();
  m_publish = std::move(publish);
  fill(group, group.rootId, Way::New);
  // Publish Design to MitCad Cloud… (mitcad#2480): a copy of the design
  // becomes a project of its own, named after it by default.
  const QString name = moving::designName(m_publish.design);
  m_title->setText(moving::publishTitleText(name));
  m_subtitle->setText(m_publish.untitled ? moving::publishSaveText() : moving::publishCopyText());
  // How it differs from Submit to Community Library (mitcad#2777).
  m_reviewNote->show();
  m_name->setText(name);
  m_name->selectAll();
  m_create->setText(tr("Publish"));
  // Published in one go (mitcad#2487): the publication's description and
  // category with it.
  m_descriptionRow->show();
  m_categoryRow->show();
  // The project's and the design's instructions for AI assistants, when
  // there are some: each goes only when checked (mitcad#5776).
  m_instructions->setDesign(m_publish.design);
  readCategories();
  fillGroups();
  // Suggest with AI while the chat's agent takes a message (mitcad#2609);
  // the agent looked for once, as the chat panel does when it opens.
  updateSuggest();
  if (m_host.aiCheck) {
    m_host.aiCheck();
  }
  // "Start page add card: Publish Bench.mitcad to My public projects" (the
  // file's name only).
  qInfo().noquote() << QStringLiteral("Start page add card: Publish %1 to %2")
                           .arg(logname::file(QFileInfo(m_publish.design).fileName()), group.title);
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

void StartAddCard::showMove(const spaces::Group& group, Move move) {
  m_publish = Publish();
  m_move = std::move(move);
  fill(group, group.rootId, Way::New);
  fillMove();
  fillGroups();
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

void StartAddCard::fillMove() {
  // The new project's name: the project's shown name where it can be one,
  // else its folder's.
  const QString folderName = QFileInfo(m_move.root).fileName();
  const QString shown = m_move.name.trimmed().isEmpty() ? folderName : m_move.name.trimmed();
  m_move.name = shown;
  const QString name =
      spaces::nameProblem(shown).isEmpty() && !shown.contains(QLatin1Char('/')) ? shown : folderName;
  m_title->setText(moving::titleText(shown));
  // The whole project goes: what of it is uploaded (its designs, listed
  // with their folders) and what stays on this computer (mitcad#2467).
  const moving::Listing listing = moving::listProject(m_move.root);
  m_moveDesignPaths = listing.designs;
  m_moveCount->setText(moving::countText(listing));
  m_moveDesigns->clear();
  for (const QString& path : std::as_const(listing.designs)) {
    auto* row = new QListWidgetItem(themeIcon(QStringLiteral("design")), moving::designLine(path));
    row->setData(Qt::UserRole, path);
    m_moveDesigns->addItem(row);
  }
  // A long list scrolls: about six rows shown.
  const int rows = std::max(1, std::min(6, m_moveDesigns->count()));
  m_moveDesigns->setFixedHeight(m_moveDesigns->sizeHintForRow(0) * rows + 2 * m_moveDesigns->frameWidth() + 4);
  m_moveDesigns->setVisible(m_moveDesigns->count() > 0);
  const QString others = moving::othersText(listing);
  m_moveOthers->setText(others);
  // Their names on hover (at most 20).
  QStringList named = listing.others.mid(0, 20);
  if (listing.others.size() > 20) {
    named << tr("and %1 more").arg(listing.others.size() - 20);
  }
  m_moveOthers->setToolTip(named.join(QLatin1Char('\n')));
  m_moveOthers->setVisible(!others.isEmpty());
  // Releases and milestones marked in the project stay in it (mitcad#6480).
  QStringList marks{moving::releasesText(listing), moving::milestonesText(listing)};
  marks.removeAll(QString());
  m_moveReleases->setText(marks.join(QLatin1Char('\n')));
  m_moveReleases->setVisible(!marks.isEmpty());
  const QString remoteHost = spaces::remoteHost(m_move.remoteUrl);
  m_moveRemote->setText(m_move.remoteUrl.isEmpty()
                            ? QString()
                            : moving::remoteText(remoteHost, m_group.kind == spaces::GroupKind::Public));
  m_moveRemote->setVisible(!m_move.remoteUrl.isEmpty());
  // What to upload: All saved history only where the project keeps it.
  m_moveNewest->setChecked(true);
  m_moveHistory->setEnabled(m_move.hasHistory);
  m_moveHistory->setToolTip(m_move.hasHistory ? QString() : moving::noHistoryText());
  // One project, or each top-level folder as its own project in a folder
  // named after it (the default with more than a few folders).
  m_moveParts = spaces::splitParts(m_move.root, name);
  const int folders = moving::topFolders(m_moveParts);
  m_moveSplit->setVisible(folders > 0);
  if (folders > 0) {
    m_moveOneWords->setText(moving::oneProjectText(name, folders));
    m_movePerFolderWords->setText(moving::perFolderText(name, folders));
    m_movePartsLine->setText(moving::partsText(m_moveParts));
    (spaces::splitByDefault(folders) ? m_movePerFolder : m_moveOne)->setChecked(true);
  }
  m_moveList->show();
  m_moveChoices->show();
  m_name->setText(name);
  m_name->selectAll();
  m_create->setText(tr("Move"));
  // "Start page add card: Move Lamp to My public projects", then what goes
  // (the designs' project paths only) for the UI tests.
  qInfo().noquote() << QStringLiteral("Start page add card: Move %1 to %2").arg(logname::project(shown), m_group.title);
  QString remoteNote;
  if (!m_move.remoteUrl.isEmpty()) {
    remoteNote = QStringLiteral(", a git remote at %1").arg(remoteHost.isEmpty() ? QStringLiteral("a folder")
                                                                                 : remoteHost);
  }
  qInfo().noquote() << QStringLiteral("Start page add card move: %1 designs in %2 folders, %3 other files stay%4: %5")
                           .arg(listing.designs.size())
                           .arg(listing.folders().size())
                           .arg(listing.others.size())
                           .arg(remoteNote, logname::file(listing.designs).join(QStringLiteral(" | ")));
  if (folders > 0) {
    qInfo().noquote() << QStringLiteral("Start page add card move: %1 parts, %2 by default")
                             .arg(m_moveParts.size())
                             .arg(m_movePerFolder->isChecked() ? QStringLiteral("a project per folder")
                                                               : QStringLiteral("one project"));
  }
  // Only designs go: a project without one is refused here.
  if (listing.designs.isEmpty()) {
    refuse(moving::noDesignsText(shown), false);
  }
  update();
}

void StartAddCard::fill(const spaces::Group& group, const QString& parentId, Way way) {
  m_group = group;
  m_parentId = parentId.isEmpty() ? group.rootId : parentId;
  // A publish canceled while under way left its fields disabled.
  setBusy(false);
  m_problem->clear();
  setSlot(m_nameProblem, QString(), false);
  m_check->clear();
  m_folderCheck->clear();
  m_name->clear();
  m_address->clear();
  m_openFolder->clear();
  m_tagsField->clear();
  m_tagsWords->setText(tr("Words others find it by, separated by commas"));
  // The publish form's description and category only in it (showPublish
  // shows them), and its progress only while it publishes.
  m_suggestNote->hide();
  m_reviewNote->hide();
  m_description->clear();
  m_descriptionRow->hide();
  m_categoryRow->hide();
  m_progress->hide();
  // Suggest with AI only in the publish form (showPublish, updateSuggest).
  m_suggest->hide();
  // The Group and an organization's note only in the move and publish
  // forms (fillGroups shows them).
  m_groupRow->hide();
  m_privateNote->hide();
  // Instructions for AI assistants only in the publish form, unchecked
  // (showPublish reads the design's, mitcad#5776).
  m_instructions->clear();
  // The move form's list and choices only in it (showMove shows them).
  m_moveList->hide();
  m_moveChoices->hide();
  m_moveDesignPaths.clear();
  m_moveParts.clear();
  const bool local = !group.cloud();
  m_ways->setVisible(local);
  // Add Project's three ways keep Location and Author in their places
  // (Open a Folder leaves them empty), so its buttons never move; the
  // cloud cards have neither.
  keepRoom(m_locationRow, local);
  keepRoom(m_authorRow, local);
  if (local) {
    m_title->setText(tr("Add Project"));
    m_subtitle->setText(tr("On this computer, Local or Git"));
    const QString remembered = QSettings().value(kLocationKey).toString();
    m_location->setText(QDir::toNativeSeparators(remembered.isEmpty() ? projectsDirectory() : remembered));
    // The author as New Project offered it: git's, else MitCad's default.
    const GitIdentity git = gitIdentity();
    const VersionSettings settings = VersionSettings::load();
    m_authorName->setText(!git.name.isEmpty() ? git.name : settings.name);
    m_authorEmail->setText(!git.email.isEmpty() ? git.email : settings.email);
  } else {
    m_title->setText(plain(group.addText));
    m_subtitle->setText(tr("In MitCad Cloud, %1").arg(group.title));
    m_name->setPlaceholderText(tr("Name of the project"));
    fillFolders();
    m_licence->setCurrentIndex(0);
  }
  m_create->setDefault(true);
  setWay(local ? way : Way::New);
}

void StartAddCard::fillFolders() {
  // The group's folders as fetched, the add row's folder chosen.
  m_folder->clear();
  // The group's own top level by the group's name, its folders below.
  m_folder->addItem(themeIcon(QStringLiteral("cloud")), m_group.title, m_group.rootId);
  if (CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr) {
    QVector<QPair<QString, QString>> folders; // path, id
    for (const spaces::Item& item : cloud->items()) {
      if (item.folder() && spaces::inGroup(item, m_group) && item.editable()) {
        folders << qMakePair(cloud->pathText(item.id).section(QStringLiteral(" › "), 1), item.id);
      }
    }
    std::sort(folders.begin(), folders.end(), [](const QPair<QString, QString>& a, const QPair<QString, QString>& b) {
      return a.first.compare(b.first, Qt::CaseInsensitive) < 0;
    });
    for (const auto& folder : std::as_const(folders)) {
      m_folder->addItem(themeIcon(QStringLiteral("cloud-folder")), folder.first, folder.second);
    }
  }
  m_folder->setCurrentIndex(std::max(0, m_folder->findData(m_parentId)));
  const bool full = spaces::nearlyFull(m_group.usage);
  m_warning->setText(full ? tr("Warning: %1").arg(spaces::usageTip(m_group.usage, m_group.title)) + QLatin1Char('.')
                          : QString());
}

void StartAddCard::fillGroups() {
  // As New Project in MitCad Cloud's dialog listed them: My public projects
  // and each organization's space the account can make projects in.
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  m_groups = spaces::targetGroups(cloud != nullptr ? cloud->groups() : QVector<spaces::Group>{});
  {
    const QSignalBlocker blocker(m_groupChoice);
    m_groupChoice->clear();
    for (const spaces::Group& group : std::as_const(m_groups)) {
      m_groupChoice->addItem(themeIcon(group.kind == spaces::GroupKind::Public ? QStringLiteral("cloud")
                                                                               : QStringLiteral("cloud-folder")),
                             group.title, group.key);
    }
    m_groupChoice->setCurrentIndex(std::max(0, m_groupChoice->findData(m_group.key)));
  }
  m_groupRow->setVisible(m_groupChoice->count() > 0);
  QStringList titles;
  for (const spaces::Group& group : std::as_const(m_groups)) {
    titles << group.title;
  }
  qInfo().noquote() << QStringLiteral("Start page add card groups: %1")
                           .arg(titles.isEmpty() ? QStringLiteral("none") : titles.join(QStringLiteral(" | ")));
  showGroupRows();
}

void StartAddCard::chooseGroup(int index) {
  if (index < 0 || index >= m_groups.size() || m_busy) {
    return;
  }
  const spaces::Group group = m_groups.at(index);
  if (group.key == m_group.key) {
    return;
  }
  // Another group: its folders, its rows, its words.
  m_group = group;
  m_parentId = group.rootId;
  fillFolders();
  showGroupRows();
  m_problem->clear();
  QStringList folders;
  for (int i = 1; i < m_folder->count(); ++i) {
    folders << m_folder->itemText(i);
  }
  qInfo().noquote() << QStringLiteral("Start page add card group: %1 (folders: %2)")
                           .arg(group.title,
                                folders.isEmpty() ? QStringLiteral("none")
                                    : logname::project(folders).join(QStringLiteral(" | ")));
  update();
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

void StartAddCard::showGroupRows() {
  // License and the public note only for My public projects; an
  // organization's note otherwise, as the old dialog showed them.
  const bool open = m_group.kind == spaces::GroupKind::Public;
  m_licenceRow->setVisible(open);
  m_publicNote->setVisible(open);
  m_privateNote->setVisible(m_group.kind == spaces::GroupKind::Organisation);
  m_warning->setVisible(!m_warning->text().isEmpty());
  // A publication only from My public projects: an organization's copy is
  // private to it.
  if (publishing()) {
    m_descriptionRow->setVisible(open);
    m_categoryRow->setVisible(open);
  }
  if (movingProject()) {
    m_subtitle->setText(tr("In MitCad Cloud, %1").arg(m_group.title));
    m_moveRemote->setText(m_move.remoteUrl.isEmpty()
                              ? QString()
                              : moving::remoteText(spaces::remoteHost(m_move.remoteUrl), open));
  }
}

void StartAddCard::setWay(Way way) {
  const bool changed = way != m_way;
  m_way = way;
  m_wayNew->setChecked(way == Way::New);
  m_wayOpen->setChecked(way == Way::Open);
  m_wayClone->setChecked(way == Way::Clone);
  const bool local = !m_group.cloud();
  m_nameRow->setVisible(!local || way == Way::New);
  m_addressRow->setVisible(local && way == Way::Clone);
  m_openRow->setVisible(local && way == Way::Open);
  m_locationRow->setVisible(local && way != Way::Open);
  m_authorRow->setVisible(local && way != Way::Open);
  m_folderRow->setVisible(!local);
  m_tagsRow->setVisible(!local);
  m_licenceRow->setVisible(m_group.kind == spaces::GroupKind::Public);
  m_publicNote->setVisible(m_group.kind == spaces::GroupKind::Public);
  m_warning->setVisible(!local && !m_warning->text().isEmpty());
  m_check->clear();
  m_folderCheck->clear();
  m_more->setVisible(local);
  m_create->setText(!local || way == Way::New ? tr("Create") : way == Way::Clone ? tr("Clone") : tr("Open"));
  m_problem->clear();
  setSlot(m_nameProblem, QString(), false);
  if (changed && local) {
    qInfo().noquote() << QStringLiteral("Start page add card: Add Project (%1)").arg(wayWord(way));
  }
  update();
  // The first field has the keyboard.
  QLineEdit* first = !local || way == Way::New ? m_name : way == Way::Clone ? m_address : m_openFolder;
  TestSync::singleShot(0, first, [first] {
    if (first->isVisible()) {
      first->setFocus(Qt::OtherFocusReason);
    }
  });
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

QString StartAddCard::localFolder() const {
  const QString location = QDir::fromNativeSeparators(m_location->text().trimmed());
  if (location.isEmpty()) {
    return {};
  }
  QString name = m_way == Way::Clone ? repositoryNameOf(m_address->text().trimmed()) : m_name->text().trimmed();
  if (name.isEmpty()) {
    return {};
  }
  return QDir::cleanPath(QDir(location).filePath(name));
}

QString StartAddCard::author() const {
  const QString who = m_authorName->text().trimmed();
  const QString address = m_authorEmail->text().trimmed();
  if (who.isEmpty() || !address.contains(QLatin1Char('@'))) {
    return {};
  }
  return QStringLiteral("%1 <%2>").arg(who, address);
}

void StartAddCard::update() {
  if (!m_group.cloud()) {
    const QString folder = localFolder();
    m_location->setToolTip(QDir::toNativeSeparators(folder));
    // New's folder under the name, unless a refusal is there.
    if (m_way == Way::New && !m_nameProblem->property("refusal").toBool()) {
      setSlot(m_nameProblem,
              folder.isEmpty() ? QString() : tr("The project's folder: %1").arg(QDir::toNativeSeparators(folder)), false);
    }
  }
  m_licenceWords->setText(cloudLicences().value(m_licence->currentIndex()).words);
  // A project without a design has nothing to move.
  m_create->setEnabled(!m_busy && (!movingProject() || !m_moveDesignPaths.isEmpty()));
}

void StartAddCard::refuse(const QString& text, bool underName) {
  if (underName) {
    m_problem->clear();
    setSlot(m_nameProblem, text, true);
  } else {
    m_problem->setText(text);
    if (m_nameProblem->property("refusal").toBool()) {
      setSlot(m_nameProblem, QString(), false);
    }
  }
  update();
  if (!text.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Start page add card refused: %1").arg(logname::text(text));
  }
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

void StartAddCard::setBusy(bool busy) {
  m_busy = busy;
  for (QWidget* widget : std::initializer_list<QWidget*>{m_name, m_address, m_openFolder, m_location, m_folder,
                                                         m_licence, m_tagsField, m_authorName, m_authorEmail,
                                                         m_browse, m_openBrowse, m_ways, m_moveNewest, m_moveOne,
                                                         m_movePerFolder, m_description, m_category,
                                                         m_groupChoice, m_suggest}) {
    widget->setEnabled(!busy);
  }
  m_moveHistory->setEnabled(!busy && m_move.hasHistory);
  m_create->setEnabled(!busy && (!movingProject() || !m_moveDesignPaths.isEmpty()));
}

void StartAddCard::create() {
  if (m_busy) {
    return;
  }
  m_problem->clear();
  setSlot(m_nameProblem, QString(), false);
  if (publishing()) {
    publish();
    return;
  }
  if (movingProject()) {
    move();
    return;
  }
  if (m_group.cloud()) {
    const QString name = m_name->text().trimmed();
    const QString problem = spaces::nameProblem(name);
    if (!problem.isEmpty()) {
      refuse(problem, true);
      return;
    }
    CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
    if (cloud == nullptr) {
      refuse(tr("Turn on MitCad Cloud and sign in first."), false);
      return;
    }
    const QString parent = m_folder->currentData().toString();
    const QString licence =
        m_group.kind == spaces::GroupKind::Public ? m_licence->currentData().toString() : QString();
    const QStringList tags = spaces::tagsFromText(m_tagsField->text());
    setBusy(true);
    const QPointer<StartAddCard> alive(this);
    cloud->createProject(parent.isEmpty() ? m_group.rootId : parent, name, licence,
                         m_group.kind == spaces::GroupKind::Private, [this, alive, name](const QString& error, bool taken) {
                           if (!alive) {
                             return;
                           }
                           setBusy(false);
                           if (!error.isEmpty()) {
                             refuse(error, taken);
                             return;
                           }
                           qInfo().noquote() << QStringLiteral("Start page add card: made %1")
                                                    .arg(logname::project(name));
                           if (m_host.closed) {
                             m_host.closed();
                           }
                         },
                         tags);
    return;
  }
  if (m_way == Way::Open) {
    const QString folder = QDir::cleanPath(QDir::fromNativeSeparators(m_openFolder->text().trimmed()));
    if (m_openFolder->text().trimmed().isEmpty() || !QFileInfo(folder).isDir()) {
      refuse(tr("Choose a folder on this computer."), false);
      return;
    }
    qInfo().noquote() << QStringLiteral("Start page add card: open %1")
                             .arg(logname::project(QFileInfo(folder).fileName()));
    if (m_host.closed) {
      m_host.closed();
    }
    if (m_host.openFolder) {
      m_host.openFolder(folder);
    }
    return;
  }
  if (m_way == Way::New) {
    const QString problem = spaces::nameProblem(m_name->text());
    if (!problem.isEmpty()) {
      refuse(problem, true);
      return;
    }
  } else if (m_address->text().trimmed().isEmpty()) {
    refuse(tr("Type the address of the git remote."), false);
    return;
  }
  const QString dir = localFolder();
  if (dir.isEmpty()) {
    refuse(tr("Choose where its folder goes."), false);
    return;
  }
  if (QFileInfo::exists(dir) && !QDir(dir).isEmpty()) {
    refuse(tr("%1 already holds files: choose another name.").arg(QDir::toNativeSeparators(dir)), m_way == Way::New);
    return;
  }
  const QString who = author();
  if (who.isEmpty()) {
    refuse(tr("Versions need an author: a name and an email address."), false);
    return;
  }
  QSettings().setValue(kLocationKey, QDir::fromNativeSeparators(m_location->text().trimmed()));
  const bool clone = m_way == Way::Clone;
  QJsonObject command = clone ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("clone_project")},
                                            {QStringLiteral("url"), m_address->text().trimmed()},
                                            {QStringLiteral("dir"), dir}}
                              : QJsonObject{{QStringLiteral("cmd"), QStringLiteral("create_project")},
                                            {QStringLiteral("dir"), dir},
                                            {QStringLiteral("author"), who},
                                            {QStringLiteral("include_designs"), true}};
  // The author MitCad keeps for versions, as New Project keeps it.
  VersionSettings settings = VersionSettings::load();
  if (!settings.complete()) {
    settings.name = m_authorName->text().trimmed();
    settings.email = m_authorEmail->text().trimmed();
    settings.save();
  }
  setBusy(true);
  RemoteTask* task = RemoteTask::projects(command, this);
  m_task = task;
  connect(task, &RemoteTask::finished, this, [this, task, dir, clone] {
    const QJsonObject answer = task->answer();
    task->deleteLater();
    setBusy(false);
    if (!errorClassOf(answer).isEmpty()) {
      refuse(clone ? tr("Could not clone it: %1").arg(errorMessageOf(answer))
                   : tr("Could not make the project: %1").arg(errorMessageOf(answer)),
             false);
      return;
    }
    qInfo().noquote() << QStringLiteral("Start page add card: made %1")
                             .arg(logname::project(QFileInfo(dir).fileName()));
    if (m_host.closed) {
      m_host.closed();
    }
    if (clone) {
      if (m_host.cloned) {
        m_host.cloned(dir);
      }
    } else if (m_host.made) {
      m_host.made(dir, answer);
    }
  });
  qInfo().noquote() << QStringLiteral("Start page add card: %1 %2")
                           .arg(clone ? QStringLiteral("cloning into") : QStringLiteral("making"),
                                logname::project(QFileInfo(dir).fileName()));
  task->start();
}

void StartAddCard::readCategories() {
  m_category->clear();
  CloudCommunity* gallery = m_host.community ? m_host.community() : nullptr;
  if (gallery == nullptr) {
    return;
  }
  const QPointer<StartAddCard> alive(this);
  const QString design = m_publish.design;
  gallery->meta([this, alive, design](const community::Meta& meta, const QString&) {
    if (!alive || m_publish.design != design) {
      return;
    }
    m_category->clear();
    for (const QString& category : meta.categories) {
      m_category->addItem(category, category);
    }
    qInfo().noquote() << QStringLiteral("Start page add card categories: %1")
                             .arg(meta.categories.isEmpty() ? QStringLiteral("none")
                                                            : meta.categories.join(QStringLiteral(" | ")));
    if (m_host.placesChanged) {
      m_host.placesChanged();
    }
  });
}

void StartAddCard::publish() {
  // As a new project's (create): the name, the folder, the license of a
  // public group and the tags; the project made from the design's copy,
  // then published in the gallery at once (mitcad#2487).
  const QString name = m_name->text().trimmed();
  const QString problem = spaces::nameProblem(name);
  if (!problem.isEmpty()) {
    refuse(problem, true);
    return;
  }
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  if (cloud == nullptr) {
    refuse(tr("Turn on MitCad Cloud and sign in first."), false);
    return;
  }
  if (!QFileInfo(m_publish.design).isFile()) {
    refuse(tr("The design is no longer on this computer: save it again first."), false);
    return;
  }
  const QString parent = m_folder->currentData().toString();
  const bool publicCopy = m_group.kind == spaces::GroupKind::Public;
  const QString licence = publicCopy ? m_licence->currentData().toString() : QString();
  const QStringList tags = spaces::tagsFromText(m_tagsField->text());
  // The publication's category: a public copy is published at once, and a
  // publication needs one of the gallery's.
  const QString category = m_category->currentData().toString();
  if (publicCopy && category.isEmpty()) {
    if (m_category->count() == 0) {
      refuse(tr("The gallery's categories could not be read: try Publish again in a moment."), false);
      readCategories();
    } else {
      refuse(tr("Choose a category."), false);
    }
    return;
  }
  const QJsonObject fields{{QStringLiteral("title"), name},
                           {QStringLiteral("description"), m_description->toPlainText().trimmed()},
                           {QStringLiteral("tags"), QJsonArray::fromStringList(tags)},
                           {QStringLiteral("category"), category},
                           {QStringLiteral("licence"), licence}};
  // "My public projects", "My public projects › Garden".
  const QString where = moving::placeText(m_group.title, m_folder->currentIndex() > 0 ? m_folder->currentText()
                                                                                      : QString());
  // An untitled design's staged file takes the project's name, the name of
  // the design in it (owner 26.11.2026); its preview with it.
  if (m_publish.untitled) {
    const QString named = QDir(QFileInfo(m_publish.design).absolutePath()).filePath(moving::stagedDesignFileName(name));
    if (QDir::cleanPath(named) != QDir::cleanPath(m_publish.design)) {
      QFile::remove(named);
      if (!QFile::rename(m_publish.design, named)) {
        refuse(tr("The design could not be prepared for MitCad Cloud: try Publish again."), false);
        return;
      }
      publication::copyPreview(m_publish.design, named);
      m_publish.design = named;
    }
  }
  setBusy(true);
  m_progress->setText(tr("Making the project…"));
  m_progress->show();
  qInfo().noquote() << QStringLiteral("Start page add card: publishing %1 as %2")
                           .arg(logname::file(QFileInfo(m_publish.design).fileName()), logname::project(name));
  const QPointer<StartAddCard> alive(this);
  // What follows it, kept with the request: the copy is made and published
  // even when the card was canceled or shown again meanwhile.
  const Publish request = m_publish;
  const QJsonObject instructions = m_instructions->fields();
  const bool designs = instructions.contains(QStringLiteral("design_instructions"));
  const bool projects = instructions.contains(QStringLiteral("project_instructions"));
  if (designs || projects) {
    qInfo().noquote() << QStringLiteral("Start page add card: with the %1 instructions for AI assistants")
                             .arg(designs && projects ? QStringLiteral("project's and the design's")
                                  : designs           ? QStringLiteral("design's")
                                                      : QStringLiteral("project's"));
  }
  if (instructions.contains(QStringLiteral("notebook"))) {
    qInfo().noquote() << QStringLiteral("Start page add card: with the design's Notebook");
  }
  cloud->publishDesign(
      parent.isEmpty() ? m_group.rootId : parent, name, licence, m_group.kind == spaces::GroupKind::Private,
      request.design, tags,
      [this, alive, request, name, where, publicCopy, fields](const QString& error, bool taken,
                                                              const QJsonObject& project, const QString& tagsError) {
        if (!error.isEmpty()) {
          if (alive && m_publish.design == request.design) {
            setBusy(false);
            m_progress->hide();
            refuse(error, taken);
          }
          return;
        }
        // Its picture: the design's preview copied to the copy (previews are
        // kept by a design's path), so that the copy has it without being
        // opened and saved first (owner 26.11.2026).
        const QString root = project.value(QStringLiteral("root")).toString();
        if (!root.isEmpty()) {
          publication::copyPreview(request.design, QDir(root).filePath(QFileInfo(request.design).fileName()));
        }
        if (!alive) {
          // The card is gone: the copy stays a draft.
          if (request.published) {
            request.published(name, where, publicCopy, project, tagsError, {}, {});
          }
          return;
        }
        if (!publicCopy) {
          publishEnded(request, name, where, publicCopy, project, tagsError, {}, {});
          return;
        }
        publishMade(request, name, where, publicCopy, project, tagsError, fields);
      },
      instructions);
}

void StartAddCard::publishMade(const Publish& request, const QString& name, const QString& where, bool publicCopy,
                               const QJsonObject& project, const QString& tagsError, const QJsonObject& words) {
  // Its pictures: the copy's preview (copied from the design's); its 3D
  // view made from the copy off the UI thread, as the project card's
  // Publish… makes them.
  const QString root = project.value(QStringLiteral("root")).toString();
  const QStringList designs = publication::projectDesigns(root);
  const QStringList pictures = publication::designPictures(designs);
  // The designs whose library parts the publication names (mitcad#6093).
  QJsonObject fields = words;
  fields.insert(QStringLiteral("designs"), QJsonArray::fromStringList(designs));
  if (m_publish.design == request.design) {
    m_progress->setText(designs.isEmpty() ? tr("Publishing…") : tr("Making the 3D view…"));
  }
  const QString projectId = project.value(QStringLiteral("id")).toString();
  const QPointer<StartAddCard> alive(this);
  publication::makeViewer(
      this, designs,
      [this, alive, request, name, where, publicCopy, project, tagsError, fields, pictures,
       projectId](std::shared_ptr<QTemporaryDir> folder, const QStringList& viewer) {
        CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
        if (cloud == nullptr || projectId.isEmpty()) {
          publishEnded(request, name, where, publicCopy, project, tagsError, {},
                       tr("Turn on MitCad Cloud and sign in first."));
          return;
        }
        qInfo().noquote() << QStringLiteral("Start page add card: %1 pictures and a 3D view of %2 designs")
                                 .arg(pictures.size())
                                 .arg(viewer.size());
        if (m_publish.design == request.design) {
          m_progress->setText(tr("Publishing…"));
        }
        cloud->publish(
            projectId, fields, pictures, viewer,
            [this, alive, folder, request, name, where, publicCopy, project, tagsError, fields,
             projectId](const QString& publishError, const QJsonObject& made) mutable {
              // The 3D view's files are not needed once it is answered.
              folder.reset();
              if (!alive) {
                if (request.published) {
                  request.published(name, where, publicCopy, project, tagsError, made, publishError);
                }
                return;
              }
              // The publication's description kept as the project's too, as
              // the project card's Publish… keeps it.
              const QString description = fields.value(QStringLiteral("description")).toString();
              CloudSpaces* spaces = m_host.spaces ? m_host.spaces() : nullptr;
              if (publishError.isEmpty() && !description.isEmpty() && spaces != nullptr) {
                spaces->setDescription(projectId, description, [](const QString& error, bool) {
                  qInfo().noquote() << (error.isEmpty()
                                            ? QStringLiteral("Start page add card: the project's description kept")
                                            : QStringLiteral("Start page add card: the project's description not "
                                                             "kept: %1")
                                                  .arg(logname::text(error)));
                });
              }
              publishEnded(request, name, where, publicCopy, project, tagsError, made, publishError);
            });
      });
}

void StartAddCard::publishEnded(const Publish& request, const QString& name, const QString& where, bool publicCopy,
                                const QJsonObject& project, const QString& tagsError, const QJsonObject& publication,
                                const QString& publishError) {
  if (!publishError.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Start page add card: %1 not in the gallery: %2")
                             .arg(logname::project(name), logname::text(publishError));
  } else if (!publication.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Start page add card: %1 in the gallery as %2")
                             .arg(logname::project(name), publication.value(QStringLiteral("short_id")).toString());
  }
  qInfo().noquote() << QStringLiteral("Start page add card: published %1").arg(logname::project(name));
  if (m_publish.design == request.design) {
    setBusy(false);
    m_progress->hide();
    m_publish = Publish();
    if (m_host.closed) {
      m_host.closed();
    }
  }
  if (request.published) {
    request.published(name, where, publicCopy, project, tagsError, publication, publishError);
  }
}

void StartAddCard::move() {
  // As a new project's (create): the name, the folder, the license of a
  // public group and the tags; the project moved from its folder, as one
  // project or a project per folder, with the versions chosen.
  if (m_moveDesignPaths.isEmpty()) {
    refuse(moving::noDesignsText(m_move.name), false);
    return;
  }
  const QString name = m_name->text().trimmed();
  const QString problem = spaces::nameProblem(name);
  if (!problem.isEmpty()) {
    refuse(problem, true);
    return;
  }
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  if (cloud == nullptr) {
    refuse(tr("Turn on MitCad Cloud and sign in first."), false);
    return;
  }
  if (!QFileInfo(m_move.root).isDir()) {
    refuse(tr("The project's folder is no longer on this computer."), false);
    return;
  }
  const QString parent = m_folder->currentData().toString();
  const bool publicCopy = m_group.kind == spaces::GroupKind::Public;
  const QString licence = publicCopy ? m_licence->currentData().toString() : QString();
  const QStringList tags = spaces::tagsFromText(m_tagsField->text());
  const bool allHistory = m_move.hasHistory && m_moveHistory->isChecked();
  const bool split = moving::topFolders(m_moveParts) > 0 && m_movePerFolder->isChecked();
  // "My public projects", "My public projects › Garden".
  const QString where = moving::placeText(m_group.title, m_folder->currentIndex() > 0 ? m_folder->currentText()
                                                                                      : QString());
  setBusy(true);
  const QString kind = split ? QStringLiteral("a project per folder") : QStringLiteral("one project");
  const QString versions = allHistory ? QStringLiteral("all saved history") : QStringLiteral("the newest versions");
  qInfo().noquote() << QStringLiteral("Start page add card: moving %1 as %2 (%3, %4)")
                           .arg(logname::project(m_move.name), logname::project(name), kind, versions);
  const QPointer<StartAddCard> alive(this);
  // What follows it, kept with the request: the move goes on even when the
  // card was canceled or shown again meanwhile.
  const Move request = m_move;
  cloud->moveLocal(
      request.root, name, parent.isEmpty() ? m_group.rootId : parent, licence, allHistory,
      split ? m_moveParts : QVector<spaces::Part>(), tags,
      [this, alive, request, name, where, publicCopy](const QString& error, bool taken, int made,
                                                      const QJsonObject& answer, const QString& tagsError) {
        const bool shown = alive && m_move.root == request.root;
        if (shown) {
          setBusy(false);
        }
        if (!error.isEmpty()) {
          if (shown) {
            refuse(error, taken);
          }
          return;
        }
        qInfo().noquote() << QStringLiteral("Start page add card: moved %1").arg(logname::project(name));
        if (shown) {
          m_move = Move();
          if (m_host.closed) {
            m_host.closed();
          }
        }
        if (request.moved) {
          request.moved(name, where, publicCopy, made, answer, tagsError);
        }
      });
}

void StartAddCard::cancel() {
  if (m_task) {
    m_task->cancel();
  }
  qInfo().noquote() << QStringLiteral("Start page add card: canceled");
  const Publish was = m_publish;
  const Move wasMove = m_move;
  m_publish = Publish();
  m_move = Move();
  if (m_host.closed) {
    m_host.closed();
  }
  if (was.canceled) {
    was.canceled();
  }
  if (wasMove.canceled) {
    wasMove.canceled();
  }
}

void StartAddCard::checkAddress() {
  const QString url = m_address->text().trimmed();
  if (url.isEmpty() || url == m_checkedUrl) {
    update();
    return;
  }
  if (m_checking) {
    m_checking->cancel();
  }
  m_checkedUrl = url;
  m_check->setText(tr("Checking the address…"));
  RemoteTask* task =
      RemoteTask::projects({{QStringLiteral("cmd"), QStringLiteral("check_remote")}, {QStringLiteral("url"), url}}, this);
  m_checking = task;
  connect(task, &RemoteTask::finished, this, [this, task, url] {
    const QJsonObject answer = task->answer();
    task->deleteLater();
    if (url != m_address->text().trimmed()) {
      return;
    }
    QString text;
    if (!errorClassOf(answer).isEmpty()) {
      text = tr("Could not check it: %1").arg(errorMessageOf(answer));
    } else if (!answer.value(QStringLiteral("reachable")).toBool(true)) {
      text = tr("The remote cannot be reached.");
    } else if (answer.value(QStringLiteral("has_project")).toBool()) {
      const int versions = answer.value(QStringLiteral("versions")).toInt();
      text = QCoreApplication::translate("StartAddCard", "✓ Project %1: %n versions", nullptr, versions)
                 .arg(repositoryNameOf(url));
      const QJsonObject latest = answer.value(QStringLiteral("latest")).toObject();
      if (!latest.isEmpty()) {
        const QDateTime when = QDateTime::fromSecsSinceEpoch(latest.value(QStringLiteral("time")).toInteger());
        text += tr(", latest %1 by %2")
                    .arg(QLocale().toString(when.toLocalTime().date(), QLocale::LongFormat),
                         latest.value(QStringLiteral("author")).toString());
      }
    } else if (answer.value(QStringLiteral("empty")).toBool()) {
      text = tr("The remote is empty: Clone makes a project folder of it.");
    } else {
      text = tr("The remote has files but no MitCad project: Clone makes it one.");
    }
    m_check->setText(text);
    qInfo().noquote() << QStringLiteral("Start page add card check: %1").arg(logname::text(text));
    update();
  });
  task->start();
}

void StartAddCard::checkFolder() {
  const QString text = m_openFolder->text().trimmed();
  if (text.isEmpty()) {
    m_folderCheck->clear();
    return;
  }
  const QString folder = QDir::cleanPath(QDir::fromNativeSeparators(text));
  const QString name = QFileInfo(folder).fileName();
  if (!QFileInfo(folder).isDir()) {
    m_folderCheck->setText(tr("There is no such folder."));
    return;
  }
  if (!QFileInfo::exists(QDir(folder).filePath(QStringLiteral(".mitcad/project.json")))) {
    m_folderCheck->setText(tr("%1 is not a MitCad project yet: Open makes it one.").arg(name));
    return;
  }
  int designs = 0;
  QDirIterator it(folder, {QStringLiteral("*.mitcad")}, QDir::Files, QDirIterator::Subdirectories);
  while (it.hasNext() && designs < 10000) {
    it.next();
    ++designs;
  }
  m_folderCheck->setText(QCoreApplication::translate("StartAddCard", "✓ %1 is a MitCad project: %n designs", nullptr, designs)
                       .arg(name));
}

void StartAddCard::browse(QLineEdit* field) {
  const QString start = QDir::fromNativeSeparators(field->text().trimmed());
  const QString chosen = dialogDirectory(window(), field == m_openFolder ? tr("Open a Folder") : tr("Location"),
                                         start.isEmpty() ? projectsDirectory() : start);
  if (!chosen.isEmpty()) {
    field->setText(QDir::toNativeSeparators(chosen));
  }
}

void StartAddCard::updateSuggest() {
  const bool shown = publishing() && m_host.aiReady && m_host.aiReady();
  if (m_suggest->isHidden() != shown) {
    return;
  }
  m_suggest->setVisible(shown);
  qInfo().noquote() << QStringLiteral("Start page add card: Suggest with AI %1")
                           .arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

void StartAddCard::suggest() {
  if (!publishing() || m_busy || !m_host.aiSuggest) {
    return;
  }
  // The form as it is, with the gallery's categories as Category lists
  // them (mitcad#2609).
  publish_suggest::FormState state;
  state.form = publish_suggest::Form::AddCard;
  state.design = moving::designName(m_publish.design);
  state.title = m_name->text().trimmed();
  state.description = m_description->toPlainText().trimmed();
  state.tags = spaces::tagsFromText(m_tagsField->text());
  state.category = m_category->currentData().toString();
  state.categories = listedCategories(m_category);
  const publish_suggest::Message message = publish_suggest::message(state);
  qInfo().noquote() << publish_suggest::askedLine(publish_suggest::Form::AddCard);
  m_host.aiSuggest(message.text, message.context);
}

void StartAddCard::showSuggestNote(bool on) {
  if (m_suggestNote->isHidden() != on) {
    return;
  }
  m_suggestNote->setVisible(on);
  if (!on) {
    qInfo().noquote() << QStringLiteral("Start page add card: AI note gone after an edit");
  }
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

QJsonObject StartAddCard::fillSuggestion(const QJsonObject& arguments, QString* error) {
  if (!publishing()) {
    *error = publish_suggest::noFormText();
    return {};
  }
  if (m_busy) {
    *error = QStringLiteral("The form is publishing now: nothing was changed.");
    return {};
  }
  const publish_suggest::Fill filled =
      publish_suggest::fill(arguments, m_description->toPlainText(), listedCategories(m_category), true);
  if (!filled.error.isEmpty()) {
    *error = filled.error;
    qInfo().noquote() << QStringLiteral("Start page add card: AI suggestion refused: %1")
                             .arg(logname::text(filled.error));
    return {};
  }
  // Only the fields given; none of them is the user's edit.
  m_filling = true;
  if (filled.title) {
    m_name->setText(*filled.title);
  }
  if (filled.description) {
    m_description->setPlainText(*filled.description);
  }
  if (filled.tags) {
    m_tagsField->setText(spaces::tagsText(*filled.tags));
  }
  if (filled.category) {
    m_category->setCurrentIndex(std::max(0, m_category->findData(*filled.category)));
  }
  m_filling = false;
  if (m_nameProblem->property("refusal").toBool()) {
    setSlot(m_nameProblem, QString(), false);
  }
  m_problem->clear();
  update();
  qInfo().noquote() << publish_suggest::filledLine(publish_suggest::Form::AddCard, filled);
  m_suggestNote->show();
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
  return filled.result(publish_suggest::Form::AddCard);
}

QWidget* StartAddCard::titleWidget() const { return m_title; }

QWidget* StartAddCard::primaryButton() const { return m_create; }

void StartAddCard::addPlaces(QStringList* lines) const {
  if (!isVisible()) {
    return;
  }
  addPlace(lines, QStringLiteral("way New"), m_wayNew);
  addPlace(lines, QStringLiteral("way Open a Folder"), m_wayOpen);
  addPlace(lines, QStringLiteral("way Clone from a Git Remote"), m_wayClone);
  addPlace(lines, QStringLiteral("name"), m_name);
  addPlace(lines, QStringLiteral("address"), m_address);
  addPlace(lines, QStringLiteral("group"), m_groupChoice);
  addPlace(lines, QStringLiteral("folder"), m_folder);
  addPlace(lines, QStringLiteral("license"), m_licence);
  addPlace(lines, QStringLiteral("tags"), m_tagsField);
  addPlace(lines, QStringLiteral("description"), m_description);
  addPlace(lines, QStringLiteral("suggest"), m_suggest);
  addPlace(lines, QStringLiteral("category"), m_category);
  addPlace(lines, QStringLiteral("browse"), m_browse);
  addPlace(lines, QStringLiteral("create"), m_create);
  addPlace(lines, QStringLiteral("cancel"), m_cancel);
  addPlace(lines, QStringLiteral("more"), m_more);
  // The move form's choices and its designs' rows (mitcad#2486).
  addPlace(lines, QStringLiteral("newest"), m_moveNewest);
  addPlace(lines, QStringLiteral("history"), m_moveHistory);
  addPlace(lines, QStringLiteral("one project"), m_moveOne);
  addPlace(lines, QStringLiteral("per folder"), m_movePerFolder);
  if (m_moveDesigns->isVisible()) {
    const QRect shown = m_moveDesigns->viewport()->rect();
    for (int i = 0; i < m_moveDesigns->count(); ++i) {
      const QListWidgetItem* row = m_moveDesigns->item(i);
      const QRect rect = m_moveDesigns->visualItemRect(row);
      if (!shown.intersects(rect)) {
        continue;
      }
      const QPoint at = m_moveDesigns->viewport()->mapTo(window(), rect.center());
      *lines << QStringLiteral("Start page add card move row %1 at %2,%3")
                    .arg(row->data(Qt::UserRole).toString())
                    .arg(at.x())
                    .arg(at.y());
    }
  }
}

} // namespace mitcad
