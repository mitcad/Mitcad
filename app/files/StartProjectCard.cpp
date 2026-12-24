// SPDX-License-Identifier: MIT
#include "StartProjectCard.hpp"

#include <algorithm>
#include <utility>

#include <QComboBox>
#include <QCompleter>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QDirIterator>
#include <QEvent>
#include <QFileInfo>
#include <QFont>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QLocale>
#include <QPainter>
#include <QPen>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QRegion>
#include <QStringListModel>
#include <QTemporaryDir>
#include <QTextCursor>
#include <QThread>
#include <QTimer>
#include <QToolButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "../cloud/CloudCommunity.hpp"
#include "../cloud/CloudSpaces.hpp"
#include "../cloud/CommunityData.hpp"
#include "../cloud/PublishSuggest.hpp"
#include "../cloud/SpaceData.hpp"
#include "../framework/Icons.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../cloud/MoveProject.hpp"
#include "PublicationFiles.hpp"
#include "RecentDesigns.hpp"

namespace mitcad {
namespace {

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

QLabel* dim(const QString& text = QString(), double scale = 0.92) {
  auto* label = new QLabel(text);
  label->setWordWrap(true);
  label->setTextFormat(Qt::PlainText);
  label->setFont(scaledFont(label, scale, false));
  setRoleStyleSheet(label, ColorRole::TextSecondary);
  return label;
}

// A field whose Enter and Escape are its own (never the window's
// shortcuts).
class CardLine : public QLineEdit {
public:
  std::function<void()> enter;
  std::function<void()> escape;

protected:
  bool event(QEvent* event) override {
    if (event->type() == QEvent::ShortcutOverride) {
      event->accept();
      return true;
    }
    return QLineEdit::event(event);
  }
  void keyPressEvent(QKeyEvent* event) override {
    if ((event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) && enter) {
      event->accept();
      enter();
      return;
    }
    if (event->key() == Qt::Key_Escape && escape) {
      event->accept();
      escape();
      return;
    }
    QLineEdit::keyPressEvent(event);
  }
};

// A text field whose Ctrl+Enter keeps and Escape gives up (never the
// window's shortcuts); Enter is a new line.
class CardText : public QPlainTextEdit {
public:
  std::function<void()> keep;
  std::function<void()> escape;

protected:
  bool event(QEvent* event) override {
    if (event->type() == QEvent::ShortcutOverride) {
      event->accept();
      return true;
    }
    return QPlainTextEdit::event(event);
  }
  void keyPressEvent(QKeyEvent* event) override {
    if ((event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) &&
        (event->modifiers() & Qt::ControlModifier) && keep) {
      event->accept();
      keep();
      return;
    }
    if (event->key() == Qt::Key_Escape && escape) {
      event->accept();
      escape();
      return;
    }
    QPlainTextEdit::keyPressEvent(event);
  }
};

// A description or tags for a log line: "none" when empty, one line.
QString logged(const QString& text) {
  const QString line = text.simplified();
  return line.isEmpty() ? QStringLiteral("none") : line;
}

// The gallery's categories as a Category choice lists them (mitcad#2609).
QVector<publish_suggest::Category> listedCategories(const QComboBox* choice) {
  QVector<publish_suggest::Category> categories;
  for (int i = 0; i < choice->count(); ++i) {
    categories.append(publish_suggest::Category{choice->itemData(i).toString(), choice->itemText(i)});
  }
  return categories;
}

void addPlace(QStringList* lines, const QString& name, const QWidget* widget) {
  if (widget == nullptr || !widget->isVisible()) {
    return;
  }
  const QRegion visible = widget->visibleRegion();
  if (visible.isEmpty()) {
    return;
  }
  const QPoint at = widget->mapTo(widget->window(), visible.boundingRect().center());
  *lines << QStringLiteral("Start page project card %1 at %2,%3").arg(name).arg(at.x()).arg(at.y());
}

// The card's surface: the Start page's raised material with its line.
class CardSurface : public QWidget {
public:
  using QWidget::QWidget;

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(QPen(themeColor(ColorRole::Line, palette()), 1));
    painter.setBrush(themeColor(ColorRole::Raised, palette()));
    painter.drawRoundedRect(QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5), kCardRadius, kCardRadius);
  }
};

} // namespace

StartProjectCard::StartProjectCard(Host host, QWidget* parent) : QWidget(parent), m_host(std::move(host)) {
  setObjectName(QStringLiteral("startProjectCard"));
  auto* outer = new QVBoxLayout(this);
  outer->setContentsMargins(0, 0, 0, 0);
  auto* surface = new CardSurface;
  outer->addWidget(surface);
  auto* column = new QVBoxLayout(surface);
  column->setContentsMargins(16, 12, 16, 12);
  column->setSpacing(8);

  // The name, the licence and Public/Private; Publish… at the right.
  auto* head = new QHBoxLayout;
  head->setSpacing(10);
  m_name = new QLabel;
  m_name->setObjectName(QStringLiteral("startProjectCardName"));
  m_name->setFont(scaledFont(m_name, 1.15, true));
  m_name->setTextFormat(Qt::PlainText);
  head->addWidget(m_name, 0, Qt::AlignVCenter);
  m_licence = dim(QString(), 0.85);
  head->addWidget(m_licence, 0, Qt::AlignVCenter);
  m_visibility = dim(QString(), 0.85);
  head->addWidget(m_visibility, 0, Qt::AlignVCenter);
  head->addStretch(1);
  m_publish = new QPushButton(tr("Publish…"));
  m_publish->setObjectName(QStringLiteral("startProjectCardPublish"));
  m_publish->setToolTip(tr("Publishes the project's designs with their pictures to the Community gallery"));
  connect(m_publish, &QPushButton::clicked, this, [this] { showPublish(true); });
  head->addWidget(m_publish, 0, Qt::AlignVCenter);
  column->addLayout(head);

  // The tags as chips, with a pencil; in place while edited.
  m_tagsLine = new QWidget;
  auto* tagsRow = new QHBoxLayout(m_tagsLine);
  tagsRow->setContentsMargins(0, 0, 0, 0);
  tagsRow->setSpacing(6);
  tagsRow->addWidget(dim(tr("Tags"), 0.85), 0, Qt::AlignVCenter);
  m_chips = new QWidget;
  m_chipRow = new QHBoxLayout(m_chips);
  m_chipRow->setContentsMargins(0, 0, 0, 0);
  m_chipRow->setSpacing(4);
  tagsRow->addWidget(m_chips, 0, Qt::AlignVCenter);
  auto* tagsLine = new CardLine;
  m_tagsField = tagsLine;
  m_tagsField->setObjectName(QStringLiteral("startProjectCardTagsField"));
  m_tagsField->setAccessibleName(tr("Tags"));
  m_tagsField->setPlaceholderText(tr("Tags, separated by commas"));
  m_tagsField->setToolTip(tr("Words others find the project by, separated by commas: lower case, spaces become hyphens, at most 12"));
  m_tagsField->hide();
  m_tagsModel = new QStringListModel(this);
  m_tagsCompleter = new QCompleter(m_tagsModel, this);
  m_tagsCompleter->setCaseSensitivity(Qt::CaseInsensitive);
  m_tagsCompleter->setCompletionMode(QCompleter::UnfilteredPopupCompletion);
  m_tagsField->setCompleter(m_tagsCompleter);
  tagsLine->enter = [this] { saveTags(); };
  tagsLine->escape = [this] { editTags(false); };
  connect(m_tagsField, &QLineEdit::textEdited, this, [this] { suggest(m_tagsField, m_tagsModel, m_tagsCompleter); });
  tagsRow->addWidget(m_tagsField, 1);
  m_tagsEdit = new QToolButton;
  m_tagsEdit->setObjectName(QStringLiteral("startProjectCardTagsEdit"));
  m_tagsEdit->setIcon(themeIcon(QStringLiteral("edit")));
  m_tagsEdit->setAutoRaise(true);
  m_tagsEdit->setToolTip(tr("Edit the tags others find the project by"));
  m_tagsEdit->setAccessibleName(tr("Edit tags"));
  connect(m_tagsEdit, &QToolButton::clicked, this, [this] { editTags(!m_tagsField->isVisible()); });
  tagsRow->addWidget(m_tagsEdit, 0, Qt::AlignVCenter);
  tagsRow->addStretch(1);
  column->addWidget(m_tagsLine);

  // The description (mitcad-cloud#55) with a pencil; in place while edited.
  m_descriptionLine = new QWidget;
  auto* descriptionRow = new QHBoxLayout(m_descriptionLine);
  descriptionRow->setContentsMargins(0, 0, 0, 0);
  descriptionRow->setSpacing(6);
  m_descriptionText = dim(QString(), 0.92);
  m_descriptionText->setObjectName(QStringLiteral("startProjectCardDescription"));
  descriptionRow->addWidget(m_descriptionText, 1, Qt::AlignVCenter);
  m_descriptionEdit = new QToolButton;
  m_descriptionEdit->setObjectName(QStringLiteral("startProjectCardDescriptionEdit"));
  m_descriptionEdit->setIcon(themeIcon(QStringLiteral("edit")));
  m_descriptionEdit->setAutoRaise(true);
  m_descriptionEdit->setToolTip(tr("Edit the description shown on the project's page in the Community"));
  m_descriptionEdit->setAccessibleName(tr("Edit description"));
  connect(m_descriptionEdit, &QToolButton::clicked, this,
          [this] { editDescription(!m_descriptionBox->isVisible()); });
  descriptionRow->addWidget(m_descriptionEdit, 0, Qt::AlignTop);
  column->addWidget(m_descriptionLine);
  m_descriptionBox = new QWidget;
  m_descriptionBox->setObjectName(QStringLiteral("startProjectCardDescriptionBox"));
  auto* descriptionColumn = new QVBoxLayout(m_descriptionBox);
  descriptionColumn->setContentsMargins(0, 0, 0, 0);
  descriptionColumn->setSpacing(4);
  auto* descriptionField = new CardText;
  m_descriptionField = descriptionField;
  m_descriptionField->setObjectName(QStringLiteral("startProjectCardDescriptionField"));
  m_descriptionField->setAccessibleName(tr("Description"));
  m_descriptionField->setPlaceholderText(tr("What it is, what it is for, how to make it"));
  m_descriptionField->setToolTip(tr("Shown on the project's page in the Community; Ctrl+Enter saves it"));
  m_descriptionField->setFixedHeight(fontMetrics().lineSpacing() * 4 + 12);
  m_descriptionField->setTabChangesFocus(true);
  descriptionField->keep = [this] { saveDescription(); };
  descriptionField->escape = [this] { editDescription(false); };
  descriptionColumn->addWidget(m_descriptionField);
  m_descriptionProblem = new QLabel;
  m_descriptionProblem->setObjectName(QStringLiteral("startProjectCardDescriptionProblem"));
  m_descriptionProblem->setWordWrap(true);
  setRoleStyleSheet(m_descriptionProblem, ColorRole::ErrorText);
  m_descriptionProblem->hide();
  descriptionColumn->addWidget(m_descriptionProblem);
  auto* descriptionButtons = new QHBoxLayout;
  descriptionButtons->addStretch(1);
  m_descriptionCancel = new QPushButton(tr("Cancel"));
  m_descriptionCancel->setObjectName(QStringLiteral("startProjectCardDescriptionCancel"));
  connect(m_descriptionCancel, &QPushButton::clicked, this, [this] { editDescription(false); });
  descriptionButtons->addWidget(m_descriptionCancel);
  m_descriptionSave = new QPushButton(tr("Save"));
  m_descriptionSave->setObjectName(QStringLiteral("startProjectCardDescriptionSave"));
  connect(m_descriptionSave, &QPushButton::clicked, this, [this] { saveDescription(); });
  descriptionButtons->addWidget(m_descriptionSave);
  descriptionColumn->addLayout(descriptionButtons);
  m_descriptionBox->hide();
  column->addWidget(m_descriptionBox);

  // The publication: when and where, or not yet.
  auto* pubRow = new QHBoxLayout;
  pubRow->setSpacing(8);
  m_published = dim(QString(), 0.92);
  m_published->setObjectName(QStringLiteral("startProjectCardPublished"));
  pubRow->addWidget(m_published, 0, Qt::AlignVCenter);
  m_viewPublished = new QPushButton(tr("View in Community"));
  m_viewPublished->setObjectName(QStringLiteral("startProjectCardView"));
  m_viewPublished->setFlat(true);
  m_viewPublished->setCursor(Qt::PointingHandCursor);
  m_viewPublished->hide();
  connect(m_viewPublished, &QPushButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Start page project card: view published");
    if (m_host.openUrl && !m_publishedUrl.isEmpty()) {
      m_host.openUrl(m_publishedUrl);
    }
  });
  pubRow->addWidget(m_viewPublished, 0, Qt::AlignVCenter);
  pubRow->addStretch(1);
  column->addLayout(pubRow);

  // Publish…'s fields, in the card itself.
  m_publishBox = new QWidget;
  m_publishBox->setObjectName(QStringLiteral("startProjectCardPublishBox"));
  auto* form = new QVBoxLayout(m_publishBox);
  form->setContentsMargins(0, 6, 0, 0);
  form->setSpacing(4);
  const auto label = [](const QString& text) {
    auto* l = new QLabel(text);
    l->setFont(scaledFont(l, 0.92, true));
    return l;
  };
  form->addWidget(label(tr("Title")));
  m_title = new QLineEdit;
  m_title->setObjectName(QStringLiteral("startPublishTitle"));
  m_title->setAccessibleName(tr("Title"));
  m_title->setMaxLength(200);
  form->addWidget(m_title);
  // Suggest with AI beside Description's label (mitcad#2609), shown while
  // the chat's agent takes a message (updateSuggest).
  m_suggest = new QPushButton(themeIcon(QStringLiteral("assistant-chat")), tr("Suggest with AI"));
  m_suggest->setObjectName(QStringLiteral("startProjectSuggest"));
  m_suggest->setToolTip(tr("The chat's AI fills in the fields from a look at the design; you publish"));
  m_suggest->setAutoDefault(false);
  m_suggest->hide();
  connect(m_suggest, &QPushButton::clicked, this, [this] { suggestWithAi(); });
  auto* descriptionHead = new QHBoxLayout;
  descriptionHead->setSpacing(6);
  descriptionHead->addWidget(label(tr("Description")));
  descriptionHead->addStretch(1);
  descriptionHead->addWidget(m_suggest);
  form->addLayout(descriptionHead);
  m_description = new QPlainTextEdit;
  m_description->setObjectName(QStringLiteral("startPublishDescription"));
  m_description->setAccessibleName(tr("Description"));
  m_description->setPlaceholderText(tr("What it is, what it is for, how to make it"));
  m_description->setFixedHeight(fontMetrics().lineSpacing() * 4 + 12);
  m_description->setTabChangesFocus(true);
  form->addWidget(m_description);
  form->addWidget(label(tr("Tags")));
  m_pubTags = new QLineEdit;
  m_pubTags->setObjectName(QStringLiteral("startPublishTags"));
  m_pubTags->setAccessibleName(tr("Tags"));
  m_pubTags->setPlaceholderText(tr("Tags, separated by commas"));
  m_pubTagsModel = new QStringListModel(this);
  m_pubTagsCompleter = new QCompleter(m_pubTagsModel, this);
  m_pubTagsCompleter->setCaseSensitivity(Qt::CaseInsensitive);
  m_pubTagsCompleter->setCompletionMode(QCompleter::UnfilteredPopupCompletion);
  m_pubTags->setCompleter(m_pubTagsCompleter);
  connect(m_pubTags, &QLineEdit::textEdited, this, [this] { suggest(m_pubTags, m_pubTagsModel, m_pubTagsCompleter); });
  form->addWidget(m_pubTags);
  form->addWidget(label(tr("Category")));
  m_category = new QComboBox;
  m_category->setObjectName(QStringLiteral("startPublishCategory"));
  m_category->setAccessibleName(tr("Category"));
  form->addWidget(m_category);
  m_pictures = dim();
  m_pictures->setObjectName(QStringLiteral("startPublishPictures"));
  form->addWidget(m_pictures);
  m_viewerLine = dim();
  m_viewerLine->setObjectName(QStringLiteral("startPublishViewer"));
  form->addWidget(m_viewerLine);
  m_partsNote = dim();
  m_partsNote->setObjectName(QStringLiteral("startPublishParts"));
  m_partsNote->hide();
  form->addWidget(m_partsNote);
  m_status = dim();
  m_status->setObjectName(QStringLiteral("startPublishStatus"));
  m_status->hide();
  form->addWidget(m_status);
  m_problem = new QLabel;
  m_problem->setObjectName(QStringLiteral("startPublishProblem"));
  m_problem->setWordWrap(true);
  setRoleStyleSheet(m_problem, ColorRole::ErrorText);
  m_problem->hide();
  form->addWidget(m_problem);
  // Under the form after the AI filled it (mitcad#2609); an edit of a
  // field it filled takes it away.
  m_suggestNote = dim(tr("Filled in by the AI: check it before you publish."));
  m_suggestNote->setObjectName(QStringLiteral("startProjectSuggestNote"));
  m_suggestNote->hide();
  form->addWidget(m_suggestNote);
  connect(m_title, &QLineEdit::textEdited, this, [this] { showSuggestNote(false); });
  connect(m_pubTags, &QLineEdit::textEdited, this, [this] { showSuggestNote(false); });
  connect(m_category, &QComboBox::activated, this, [this] { showSuggestNote(false); });
  connect(m_description, &QPlainTextEdit::textChanged, this, [this] {
    if (!m_filling) {
      showSuggestNote(false);
    }
  });
  auto* buttons = new QHBoxLayout;
  buttons->addStretch(1);
  m_cancel = new QPushButton(tr("Cancel"));
  m_cancel->setObjectName(QStringLiteral("startPublishCancel"));
  connect(m_cancel, &QPushButton::clicked, this, [this] { showPublish(false); });
  buttons->addWidget(m_cancel);
  m_send = new QPushButton(tr("Publish"));
  m_send->setObjectName(QStringLiteral("startPublishSend"));
  m_send->setDefault(true);
  connect(m_send, &QPushButton::clicked, this, [this] { sendPublication(); });
  buttons->addWidget(m_send);
  form->addLayout(buttons);
  m_publishBox->hide();
  column->addWidget(m_publishBox);
  hide();
}

void StartProjectCard::showProject(const QString& projectId, const QString& root) {
  const bool other = projectId != m_projectId;
  m_projectId = projectId;
  m_root = root;
  if (other) {
    ++m_generation;
    m_publishedUrl.clear();
    m_isPublished = false;
    m_designs.clear();
    m_published->setText(tr("Reading its publications…"));
    m_viewPublished->hide();
    m_tagsField->hide();
    m_descriptionBox->hide();
    m_publishBox->hide();
    m_publish->show();
  }
  fill();
  if (other) {
    readPublished();
  }
}

void StartProjectCard::refresh() {
  if (!m_projectId.isEmpty()) {
    fill();
  }
}

const spaces::Design* StartProjectCard::design(const QString& path) const {
  if (m_root.isEmpty() || m_designs.isEmpty()) {
    return nullptr;
  }
  const QString relative = QDir(m_root).relativeFilePath(path);
  if (relative.startsWith(QLatin1String("..")) || QDir::isAbsolutePath(relative)) {
    return nullptr;
  }
  return spaces::findDesign(m_designs, relative);
}

void StartProjectCard::setDesignTags(const QString& fileId, const QStringList& tags) {
  for (spaces::Design& entry : m_designs) {
    if (entry.fileId == fileId) {
      entry.tags = tags;
    }
  }
}

void StartProjectCard::fill() {
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  const spaces::Item* item = cloud != nullptr ? cloud->item(m_projectId) : nullptr;
  setVisible(item != nullptr && !item->folder());
  if (item == nullptr) {
    return;
  }
  m_name->setText(item->name);
  m_licence->setText(item->licence.isEmpty() ? QString() : item->licence);
  m_visibility->setText(item->isPrivate ? tr("Private") : tr("Public"));
  m_publish->setEnabled(item->manageable() && !item->isPrivate);
  m_publish->setToolTip(item->isPrivate ? tr("A private project is not published")
                        : item->manageable() ? tr("Publishes the project's designs with their pictures to the Community gallery")
                                             : tr("Only a Manager of the project publishes it"));
  m_tagsEdit->setEnabled(item->manageable());
  m_descriptionEdit->setEnabled(item->manageable());
  m_descriptionText->setText(item->description.isEmpty() ? tr("No description yet") : item->description);
  m_descriptionText->setVisible(!m_descriptionBox->isVisible());
  // The chips.
  while (QLayoutItem* old = m_chipRow->takeAt(0)) {
    delete old->widget();
    delete old;
  }
  const QColor tint = themeColor(ColorRole::HoverFill, palette());
  for (const QString& tag : item->tags) {
    auto* chip = new QLabel(tag);
    chip->setObjectName(QStringLiteral("startProjectCardTag"));
    chip->setTextFormat(Qt::PlainText);
    chip->setFont(scaledFont(chip, 0.85, false));
    chip->setStyleSheet(QStringLiteral("QLabel { background: %1; border-radius: 8px; padding: 1px 8px; }")
                            .arg(tint.name(QColor::HexArgb)));
    m_chipRow->addWidget(chip);
  }
  if (item->tags.isEmpty()) {
    m_chipRow->addWidget(dim(tr("None yet"), 0.85));
  }
  m_chips->setVisible(!m_tagsField->isVisible());
  const QString line = QStringLiteral("Start page project card: %1; tags %2; %3")
                           .arg(item->name, item->tags.isEmpty() ? QStringLiteral("none") : item->tags.join(QStringLiteral(" | ")),
                                m_isPublished ? QStringLiteral("published") : QStringLiteral("draft"));
  if (line != m_loggedCard) {
    m_loggedCard = line;
    qInfo().noquote() << line;
  }
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

void StartProjectCard::readPublished() {
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  if (cloud == nullptr || m_projectId.isEmpty()) {
    return;
  }
  const int generation = m_generation;
  const QPointer<StartProjectCard> alive(this);
  cloud->projectPublic(m_projectId, [this, alive, generation](const QJsonObject& project) {
    if (!alive || generation != m_generation) {
      return;
    }
    const QJsonArray list = project.value(QStringLiteral("publications")).toArray();
    // Draft from its first save; Publish makes it published.
    m_isPublished = spaces::publishedProject(project);
    m_designs = spaces::readDesigns(project);
    if (list.isEmpty()) {
      m_publishedUrl.clear();
      m_published->setText(project.isEmpty() ? QString() : tr("Draft"));
      m_published->setToolTip(project.isEmpty() ? QString()
                                                : tr("Public in the Community as a draft: Publish… makes it published"));
      m_viewPublished->hide();
    } else {
      const QJsonObject newest = list.first().toObject();
      const QDateTime when = QDateTime::fromString(newest.value(QStringLiteral("created_at")).toString(), Qt::ISODate);
      // The service's summary carries no address: the page is /m/<short id>.
      m_publishedUrl = newest.value(QStringLiteral("url")).toString();
      const QString shortId = newest.value(QStringLiteral("short_id")).toString();
      if (m_publishedUrl.isEmpty() && !shortId.isEmpty() && m_host.service) {
        m_publishedUrl = m_host.service() + QStringLiteral("/m/") + shortId;
      }
      m_published->setText(tr("Published %1").arg(QLocale().toString(when.toLocalTime().date(), QLocale::ShortFormat)));
      m_published->setToolTip(QString());
      m_viewPublished->setVisible(!m_publishedUrl.isEmpty());
      m_publish->setText(tr("Publish Again…"));
    }
    if (list.isEmpty()) {
      m_publish->setText(tr("Publish…"));
    }
    fill();
    if (m_host.designsChanged) {
      m_host.designsChanged();
    }
  });
}

void StartProjectCard::editTags(bool on) {
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  const spaces::Item* item = cloud != nullptr ? cloud->item(m_projectId) : nullptr;
  if (on && item != nullptr) {
    m_tagsField->setText(spaces::tagsText(item->tags));
  }
  m_tagsField->setVisible(on);
  m_chips->setVisible(!on);
  m_tagsField->setEnabled(true);
  qInfo().noquote() << QStringLiteral("Start page project card tags field: %1").arg(on ? QStringLiteral("shown") : QStringLiteral("closed"));
  if (on) {
    TestSync::singleShot(0, m_tagsField, [field = m_tagsField] {
      if (field->isVisible()) {
        field->setFocus(Qt::OtherFocusReason);
        field->end(false);
      }
    });
  }
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

void StartProjectCard::saveTags() {
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  if (cloud == nullptr) {
    return;
  }
  const QStringList tags = spaces::tagsFromText(m_tagsField->text());
  m_tagsField->setEnabled(false);
  const QPointer<StartProjectCard> alive(this);
  cloud->setTags(m_projectId, tags, [this, alive, tags](const QString& error, bool) {
    if (!alive) {
      return;
    }
    if (!error.isEmpty()) {
      m_tagsField->setEnabled(true);
      m_tagsField->setToolTip(error);
      qInfo().noquote() << QStringLiteral("Start page project card tags refused: %1").arg(error);
      return;
    }
    qInfo().noquote() << QStringLiteral("Start page project card tags: %1")
                             .arg(tags.isEmpty() ? QStringLiteral("none") : tags.join(QStringLiteral(" | ")));
    editTags(false);
    fill();
  });
}

void StartProjectCard::editDescription(bool on) {
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  const spaces::Item* item = cloud != nullptr ? cloud->item(m_projectId) : nullptr;
  if (on && item != nullptr) {
    m_descriptionField->setPlainText(item->description);
  }
  m_descriptionBox->setVisible(on);
  m_descriptionText->setVisible(!on);
  m_descriptionProblem->hide();
  m_descriptionField->setEnabled(true);
  m_descriptionSave->setEnabled(true);
  qInfo().noquote() << QStringLiteral("Start page project card description field: %1")
                           .arg(on ? QStringLiteral("shown") : QStringLiteral("closed"));
  if (on) {
    TestSync::singleShot(0, m_descriptionField, [field = m_descriptionField] {
      if (field->isVisible()) {
        field->setFocus(Qt::OtherFocusReason);
        field->moveCursor(QTextCursor::End);
      }
    });
  }
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

void StartProjectCard::saveDescription() {
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  if (cloud == nullptr) {
    return;
  }
  const QString text = m_descriptionField->toPlainText().trimmed();
  m_descriptionField->setEnabled(false);
  m_descriptionSave->setEnabled(false);
  const QPointer<StartProjectCard> alive(this);
  cloud->setDescription(m_projectId, text, [this, alive, text](const QString& error, bool) {
    if (!alive) {
      return;
    }
    if (!error.isEmpty()) {
      m_descriptionField->setEnabled(true);
      m_descriptionSave->setEnabled(true);
      m_descriptionProblem->setText(error);
      m_descriptionProblem->show();
      qInfo().noquote() << QStringLiteral("Start page project card description refused: %1").arg(error);
      return;
    }
    qInfo().noquote() << QStringLiteral("Start page project card description: %1").arg(logged(text));
    editDescription(false);
    fill();
  });
}

void StartProjectCard::suggest(QLineEdit* field, QStringListModel* model, QCompleter* completer) {
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  const QString text = field->text();
  const qsizetype comma = text.lastIndexOf(QLatin1Char(','));
  const QString before = comma < 0 ? QString() : text.left(comma + 1) + QLatin1Char(' ');
  const QString typed = text.mid(comma + 1).trimmed();
  if (cloud == nullptr || typed.isEmpty()) {
    return;
  }
  const QPointer<QLineEdit> alive(field);
  cloud->suggestTags(typed, [alive, model, completer, before, text](const QStringList& found) {
    if (!alive || alive->text() != text || found.isEmpty()) {
      return;
    }
    QStringList offers;
    for (const QString& tag : found) {
      offers << before + tag;
    }
    model->setStringList(offers);
    completer->complete();
  });
}

QStringList StartProjectCard::designs() const { return publication::projectDesigns(m_root); }

QStringList StartProjectCard::pictures() const { return publication::designPictures(designs()); }

void StartProjectCard::showPublish(bool on) {
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  const spaces::Item* item = cloud != nullptr ? cloud->item(m_projectId) : nullptr;
  if (on && item == nullptr) {
    return;
  }
  // The form's Tags and Description are the only ones while it is open
  // (owner 26.11.2026: the tags were shown twice); publishing keeps them as
  // the project's too.
  if (on && m_tagsField->isVisible()) {
    editTags(false);
  }
  if (on && m_descriptionBox->isVisible()) {
    editDescription(false);
  }
  m_tagsLine->setVisible(!on);
  m_descriptionLine->setVisible(!on);
  if (on) {
    qInfo().noquote() << QStringLiteral("Start page publish: the tags and the description in the form only");
  }
  const bool wasOpen = m_publishBox->isVisible();
  m_publishBox->setVisible(on);
  m_publish->setVisible(!on);
  // A chat its Suggest with AI showed goes with the form.
  if (!on && wasOpen && m_host.aiDone) {
    m_host.aiDone();
  }
  m_problem->hide();
  // An earlier fill's note goes with the form (mitcad#2609).
  m_suggestNote->hide();
  if (on) {
    m_title->setText(item->name);
    // Publish… starts with the project's description (mitcad-cloud#55).
    m_description->setPlainText(item->description);
    m_pubTags->setText(spaces::tagsText(item->tags));
    const QStringList found = pictures();
    m_pictures->setText(found.isEmpty() ? tr("No pictures: save the designs on this computer to make their previews")
                                        : tr("%n picture(s) from the designs' previews", nullptr,
                                             static_cast<int>(found.size())));
    const qsizetype designCount = designs().size();
    m_viewerLine->setText(designCount == 0 ? tr("No 3D view: open the project on this computer to include one")
                                           : tr("A 3D view of %n design(s) for the web, made as it is published",
                                                nullptr, static_cast<int>(designCount)));
    // The designs' parts that keep their own licence (mitcad#6093).
    m_partsNote->hide();
    publication::readLicensedParts(this, designs(), [this, projectId = m_projectId](const QStringList& parts) {
      if (projectId == m_projectId) {
        m_partsNote->setText(moving::licensedPartsText(parts));
        m_partsNote->setVisible(!parts.isEmpty());
      }
    });
    m_status->hide();
    qInfo().noquote() << QStringLiteral("Start page publish description: %1").arg(logged(item->description));
    // The gallery's categories.
    m_category->clear();
    if (CloudCommunity* community = m_host.community ? m_host.community() : nullptr) {
      const QPointer<StartProjectCard> alive(this);
      community->meta([this, alive](const community::Meta& meta, const QString&) {
        if (!alive) {
          return;
        }
        m_category->clear();
        for (const QString& category : meta.categories) {
          m_category->addItem(category, category);
        }
        qInfo().noquote() << QStringLiteral("Start page publish categories: %1")
                                 .arg(meta.categories.isEmpty() ? QStringLiteral("none")
                                                                : meta.categories.join(QStringLiteral(" | ")));
      });
    }
    qInfo().noquote() << QStringLiteral("Start page publish: shown");
    TestSync::singleShot(0, m_title, [field = m_title] {
      if (field->isVisible()) {
        field->setFocus(Qt::OtherFocusReason);
      }
    });
    // The agent looked for once, as the chat panel does when it opens
    // (mitcad#2609).
    if (m_host.aiCheck) {
      m_host.aiCheck();
    }
  } else {
    qInfo().noquote() << QStringLiteral("Start page publish: closed");
  }
  updateSuggest();
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

void StartProjectCard::sendPublication() {
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  const spaces::Item* item = cloud != nullptr ? cloud->item(m_projectId) : nullptr;
  if (m_busy || item == nullptr) {
    return;
  }
  const auto refuse = [this](const QString& text) {
    m_problem->setText(text);
    m_problem->setVisible(!text.isEmpty());
    qInfo().noquote() << QStringLiteral("Start page publish refused: %1").arg(text);
  };
  const QString title = m_title->text().trimmed();
  if (title.isEmpty()) {
    refuse(tr("Give it a title."));
    return;
  }
  if (m_category->currentData().toString().isEmpty()) {
    refuse(tr("Choose a category."));
    return;
  }
  if (item->licence.isEmpty()) {
    refuse(tr("The project has no license: a publication needs one."));
    return;
  }
  QJsonObject fields{{QStringLiteral("title"), title},
                     {QStringLiteral("description"), m_description->toPlainText().trimmed()},
                     {QStringLiteral("tags"), QJsonArray::fromStringList(spaces::tagsFromText(m_pubTags->text()))},
                     {QStringLiteral("category"), m_category->currentData().toString()},
                     {QStringLiteral("licence"), item->licence}};
  m_busy = true;
  m_send->setEnabled(false);
  m_problem->hide();
  const QStringList found = designs();
  // The designs whose library parts the publication names (mitcad#6093).
  fields.insert(QStringLiteral("designs"), QJsonArray::fromStringList(found));
  m_status->setText(found.isEmpty() ? tr("Publishing…") : tr("Making the 3D view…"));
  m_status->show();
  const QPointer<StartProjectCard> alive(this);
  const QString projectId = m_projectId;
  // The 3D view first (off the UI thread), then the upload.
  publication::makeViewer(this, found, [this, alive, projectId, fields](std::shared_ptr<QTemporaryDir> folder,
                                                                        const QStringList& viewer) {
    if (!alive) {
      return;
    }
    CloudSpaces* spaces = m_host.spaces ? m_host.spaces() : nullptr;
    if (spaces == nullptr || projectId != m_projectId) {
      m_busy = false;
      m_send->setEnabled(true);
      m_status->hide();
      return;
    }
    qInfo().noquote() << QStringLiteral("Start page publish: 3D view of %1 designs").arg(viewer.size());
    m_status->setText(tr("Publishing…"));
    spaces->publish(projectId, fields, pictures(), viewer,
                    [this, alive, folder, projectId, fields](const QString& error,
                                                             const QJsonObject& publication) mutable {
                      // The 3D view's files are not needed once it is answered.
                      folder.reset();
                      if (!alive) {
                        return;
                      }
                      m_busy = false;
                      m_send->setEnabled(true);
                      m_status->hide();
                      if (!error.isEmpty()) {
                        m_problem->setText(error);
                        m_problem->show();
                        qInfo().noquote() << QStringLiteral("Start page publish refused: %1").arg(error);
                        return;
                      }
                      qInfo().noquote() << QStringLiteral("Start page publish: made %1")
                                               .arg(publication.value(QStringLiteral("short_id")).toString());
                      keepPublishedWords(projectId, fields);
                      showPublish(false);
                      ++m_generation;
                      readPublished();
                    });
  });
}

void StartProjectCard::keepPublishedWords(const QString& projectId, const QJsonObject& fields) {
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  const spaces::Item* item = cloud != nullptr ? cloud->item(projectId) : nullptr;
  if (item == nullptr) {
    return;
  }
  QStringList tags;
  for (const QJsonValue& tag : fields.value(QStringLiteral("tags")).toArray()) {
    tags << tag.toString();
  }
  const QString description = fields.value(QStringLiteral("description")).toString();
  const auto logged = [](const QString& what) {
    return [what](const QString& error, bool) {
      qInfo().noquote() << (error.isEmpty() ? QStringLiteral("Start page publish: the project's %1 kept").arg(what)
                                            : QStringLiteral("Start page publish: the project's %1 not kept: %2")
                                                  .arg(what, error));
    };
  };
  if (tags != item->tags) {
    cloud->setTags(projectId, tags, logged(QStringLiteral("tags")));
  }
  if (description != item->description) {
    cloud->setDescription(projectId, description, logged(QStringLiteral("description")));
  }
}

bool StartProjectCard::publishOpen() const {
  return !m_projectId.isEmpty() && !isHidden() && !m_publishBox->isHidden();
}

void StartProjectCard::updateSuggest() {
  const bool shown = publishOpen() && m_host.aiReady && m_host.aiReady();
  if (m_suggest->isHidden() != shown) {
    return;
  }
  m_suggest->setVisible(shown);
  qInfo().noquote() << QStringLiteral("Start page project card: Suggest with AI %1")
                           .arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

void StartProjectCard::suggestWithAi() {
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  const spaces::Item* item = cloud != nullptr ? cloud->item(m_projectId) : nullptr;
  if (!publishOpen() || m_busy || item == nullptr || !m_host.aiSuggest) {
    return;
  }
  // The form as it is, the gallery's categories as Category lists them and
  // the project's designs (mitcad#2609).
  publish_suggest::FormState state;
  state.form = publish_suggest::Form::ProjectCard;
  state.design = item->name;
  state.title = m_title->text().trimmed();
  state.description = m_description->toPlainText().trimmed();
  state.tags = spaces::tagsFromText(m_pubTags->text());
  state.category = m_category->currentData().toString();
  state.categories = listedCategories(m_category);
  for (const QString& path : designs()) {
    state.designs << QDir(m_root).relativeFilePath(path);
  }
  const publish_suggest::Message message = publish_suggest::message(state);
  qInfo().noquote() << publish_suggest::askedLine(publish_suggest::Form::ProjectCard);
  m_host.aiSuggest(message.text, message.context);
}

void StartProjectCard::showSuggestNote(bool on) {
  if (m_suggestNote->isHidden() != on) {
    return;
  }
  m_suggestNote->setVisible(on);
  if (!on) {
    qInfo().noquote() << QStringLiteral("Start page project card: AI note gone after an edit");
  }
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

QJsonObject StartProjectCard::fillSuggestion(const QJsonObject& arguments, QString* error) {
  if (!publishOpen()) {
    *error = publish_suggest::noFormText();
    return {};
  }
  if (m_busy) {
    *error = QStringLiteral("The form is publishing now: nothing was changed.");
    return {};
  }
  const publish_suggest::Fill filled =
      publish_suggest::fill(arguments, m_description->toPlainText(), listedCategories(m_category), false);
  if (!filled.error.isEmpty()) {
    *error = filled.error;
    qInfo().noquote() << QStringLiteral("Start page project card: AI suggestion refused: %1").arg(filled.error);
    return {};
  }
  // Only the fields given; none of them is the user's edit.
  m_filling = true;
  if (filled.title) {
    m_title->setText(*filled.title);
  }
  if (filled.description) {
    m_description->setPlainText(*filled.description);
  }
  if (filled.tags) {
    m_pubTags->setText(spaces::tagsText(*filled.tags));
  }
  if (filled.category) {
    m_category->setCurrentIndex(std::max(0, m_category->findData(*filled.category)));
  }
  m_filling = false;
  m_problem->hide();
  qInfo().noquote() << publish_suggest::filledLine(publish_suggest::Form::ProjectCard, filled);
  m_suggestNote->show();
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
  return filled.result(publish_suggest::Form::ProjectCard);
}

void StartProjectCard::addPlaces(QStringList* lines) const {
  if (!isVisible()) {
    return;
  }
  addPlace(lines, QStringLiteral("publish suggest"), m_suggest);
  addPlace(lines, QStringLiteral("tags edit"), m_tagsEdit);
  addPlace(lines, QStringLiteral("tags field"), m_tagsField);
  addPlace(lines, QStringLiteral("description edit"), m_descriptionEdit);
  addPlace(lines, QStringLiteral("description field"), m_descriptionField);
  addPlace(lines, QStringLiteral("description save"), m_descriptionSave);
  addPlace(lines, QStringLiteral("publish"), m_publish);
  addPlace(lines, QStringLiteral("view published"), m_viewPublished);
  addPlace(lines, QStringLiteral("publish title"), m_title);
  addPlace(lines, QStringLiteral("publish category"), m_category);
  addPlace(lines, QStringLiteral("publish send"), m_send);
  addPlace(lines, QStringLiteral("publish cancel"), m_cancel);
}

} // namespace mitcad
