// SPDX-License-Identifier: MIT
#include "AgentContentDialogs.hpp"

#include <utility>

#include <QCheckBox>
#include <QCryptographicHash>
#include <QDialogButtonBox>
#include <QEvent>
#include <QHBoxLayout>
#include <QHelpEvent>
#include <QIcon>
#include <QImage>
#include <QLabel>
#include <QListWidget>
#include <QPixmap>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QScrollArea>
#include <QSplitter>
#include <QTabWidget>
#include <QTextCharFormat>
#include <QTextCursor>
#include <QTextDocument>
#include <QToolButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "../view/CommentImages.hpp"
#include "AgentContent.hpp"

namespace mitcad::agent {

namespace {

// The number of a comment id: C3 → 3.
QString commentNumber(const QString& id) { return id.startsWith(QLatin1Char('C')) ? id.mid(1) : id; }

// The longer side of an image's thumbnail in the review, and the height of
// the strip that holds them with their names.
constexpr int kReviewThumbnail = 160;
constexpr int kReviewStrip = 220;

} // namespace

SafeMarkdownView::SafeMarkdownView(QWidget* parent) : QTextBrowser(parent) {
  setOpenLinks(false);
  setOpenExternalLinks(false);
  setReadOnly(true);
  setUndoRedoEnabled(false);
  markPrivateFromAgents(this);
}

void SafeMarkdownView::setMarkdownText(const QString& text) {
  // GitHub's Markdown without its HTML: a <script>, an <img> or an
  // <iframe> in the text stays text.
  document()->setMarkdown(text, QTextDocument::MarkdownFeatures(QTextDocument::MarkdownDialectGitHub |
                                                                QTextDocument::MarkdownNoHTML));
}

bool SafeMarkdownView::event(QEvent* event) {
  const bool taken = QTextBrowser::event(event);
  if (event->type() == QEvent::ToolTip) {
    // A link's title in the text, [link](address "title"), is its tooltip:
    // the text's own words (mitcad#6266).
    const QPoint at = viewport()->mapFromGlobal(static_cast<QHelpEvent*>(event)->globalPos());
    markToolTipPrivateFromAgents(cursorForPosition(at).charFormat().toolTip());
  }
  return taken;
}

QVariant SafeMarkdownView::loadResource(int, const QUrl&) {
  // Nothing is fetched or read: no web address, no local file.
  return QVariant();
}

InstructionsEditor::InstructionsEditor(QWidget* parent, const QString& title, const QString& intro,
                                       const QString& text)
    : QDialog(parent) {
  setWindowTitle(title);
  markPrivateFromAgents(this);
  auto* layout = new QVBoxLayout(this);
  auto* introLabel = new QLabel(intro);
  introLabel->setWordWrap(true);
  introLabel->setTextFormat(Qt::PlainText);
  layout->addWidget(introLabel);
  auto* tabs = new QTabWidget;
  auto* editor = new QPlainTextEdit;
  editor->setObjectName(QStringLiteral("instructionsText"));
  editor->setPlainText(text);
  editor->setPlaceholderText(tr("Markdown: conventions, design intent and working practices"));
  editor->setTabChangesFocus(true);
  auto* preview = new SafeMarkdownView;
  tabs->addTab(editor, tr("Write"));
  tabs->addTab(preview, tr("Preview"));
  connect(tabs, &QTabWidget::currentChanged, this, [tabs, editor, preview](int index) {
    if (tabs->widget(index) == preview) {
      preview->setMarkdownText(editor->toPlainText());
    }
  });
  layout->addWidget(tabs, 1);
  auto* note = new QLabel(tr("Instructions guide AI assistants. They never grant an assistant any permission, "
                             "and an assistant reads them only after you approve them on this computer."));
  note->setWordWrap(true);
  note->setTextFormat(Qt::PlainText);
  layout->addWidget(note);
  auto* share = new QCheckBox(tr("Share with AI assistants"));
  share->setObjectName(QStringLiteral("shareWithAssistants"));
  share->setToolTip(tr("Approves the text as you save it, for the AI assistants on this computer"));
  layout->addWidget(share);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Save | QDialogButtonBox::Cancel);
  QPushButton* clear = buttons->addButton(tr("Clear"), QDialogButtonBox::ResetRole);
  connect(clear, &QPushButton::clicked, editor, [editor] { editor->clear(); });
  connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  layout->addWidget(buttons);
  resize(640, 480);
  // The result is read in edit().
  connect(this, &QDialog::accepted, this, [this, editor, share] {
    setProperty("editedText", editor->toPlainText());
    setProperty("shareChosen", share->isChecked());
  });
}

std::optional<InstructionsEdit> InstructionsEditor::edit(QWidget* parent, const QString& title, const QString& intro,
                                                         const QString& text) {
  InstructionsEditor dialog(parent, title, intro, text);
  if (dialog.exec() != QDialog::Accepted) {
    return std::nullopt;
  }
  InstructionsEdit edit;
  edit.text = dialog.property("editedText").toString();
  edit.share = dialog.property("shareChosen").toBool();
  return edit;
}

AgentContentReview::AgentContentReview(QWidget* parent, std::function<State()> state, ImageBytes imageBytes)
    : QDialog(parent), m_state(std::move(state)), m_imageBytes(std::move(imageBytes)) {
  setWindowTitle(tr("Review AI Assistant Content"));
  setAttribute(Qt::WA_DeleteOnClose);
  setModal(false);
  // Not for agents: no picture of it, no click into it (MainWindowMcpInput).
  markPrivateFromAgents(this);
  setObjectName(QStringLiteral("agentContentReview"));
  auto* layout = new QVBoxLayout(this);
  m_summary = new QLabel;
  m_summary->setObjectName(QStringLiteral("agentContentSummary"));
  m_summary->setWordWrap(true);
  m_summary->setTextFormat(Qt::PlainText);
  layout->addWidget(m_summary);
  auto* split = new QSplitter(Qt::Horizontal);
  m_list = new QListWidget;
  m_list->setObjectName(QStringLiteral("agentContentItems"));
  split->addWidget(m_list);
  auto* right = new QWidget;
  auto* column = new QVBoxLayout(right);
  column->setContentsMargins(0, 0, 0, 0);
  m_detail = new QLabel;
  m_detail->setObjectName(QStringLiteral("agentContentDetail"));
  m_detail->setWordWrap(true);
  m_detail->setTextFormat(Qt::PlainText);
  column->addWidget(m_detail);
  m_text = new SafeMarkdownView;
  m_text->setObjectName(QStringLiteral("agentContentText"));
  column->addWidget(m_text, 2);
  // The item's images (mitcad#6100): approving it shares them too.
  m_imageArea = new QScrollArea;
  m_imageArea->setObjectName(QStringLiteral("agentContentImages"));
  m_imageArea->setAccessibleName(tr("Images of the item"));
  m_imageArea->setFixedHeight(kReviewStrip);
  m_imageArea->setWidgetResizable(true);
  m_imageArea->hide();
  column->addWidget(m_imageArea);
  m_beforeLabel = new QLabel(tr("Approved before"));
  column->addWidget(m_beforeLabel);
  m_before = new SafeMarkdownView;
  m_before->setObjectName(QStringLiteral("agentContentBefore"));
  column->addWidget(m_before, 1);
  split->addWidget(right);
  split->setStretchFactor(1, 1);
  layout->addWidget(split, 1);
  auto* note = new QLabel(tr("Approving lets AI assistants on this computer read the item as it is now. It grants no "
                             "permission to act. Revoking stops later reads; an assistant keeps what it already read."));
  note->setWordWrap(true);
  note->setTextFormat(Qt::PlainText);
  layout->addWidget(note);
  m_message = new QLabel;
  m_message->setObjectName(QStringLiteral("agentContentMessage"));
  m_message->setWordWrap(true);
  m_message->setTextFormat(Qt::PlainText);
  m_message->hide();
  layout->addWidget(m_message);
  auto* row = new QHBoxLayout;
  m_approve = new QPushButton(tr("Approve Checked"));
  m_revoke = new QPushButton(tr("Revoke Checked"));
  m_enable = new QPushButton(tr("Enable Instructions"));
  m_enable->setToolTip(tr("Lets the checked instructions, disabled for this design, be reviewed and shared again"));
  row->addWidget(m_approve);
  row->addWidget(m_revoke);
  row->addWidget(m_enable);
  row->addStretch(1);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::close);
  row->addWidget(buttons);
  layout->addLayout(row);
  connect(m_list, &QListWidget::currentRowChanged, this, [this] { showItem(); });
  connect(m_approve, &QPushButton::clicked, this, [this] { approveChecked(); });
  connect(m_revoke, &QPushButton::clicked, this, [this] { revokeChecked(); });
  connect(m_enable, &QPushButton::clicked, this, [this] { enableInstructions(); });
  connect(&AgentContent::instance(), &AgentContent::changed, this, [this] { refresh(); });
  resize(860, 560);
  refresh();
}

QString AgentContentReview::statusText(const QString& status) {
  if (status == QStringLiteral("approved")) {
    return tr("Shared with AI assistants");
  }
  if (status == QStringLiteral("changed")) {
    return tr("Changed since approved");
  }
  if (status == QStringLiteral("disabled")) {
    return tr("Disabled for this design");
  }
  if (status == QStringLiteral("none")) {
    return tr("None");
  }
  if (status == QStringLiteral("unavailable")) {
    return tr("Not available");
  }
  return tr("Waiting for review");
}

void AgentContentReview::refresh() {
  // The checks the user made stay on the items that are still there.
  QStringList checked;
  for (int row = 0; row < m_list->count(); ++row) {
    if (m_list->item(row)->checkState() == Qt::Checked) {
      checked << m_list->item(row)->data(Qt::UserRole).toString();
    }
  }
  const QString current =
      m_list->currentItem() != nullptr ? m_list->currentItem()->data(Qt::UserRole).toString() : QString();
  m_current = m_state();
  m_items = AgentContent::instance().reviewItems(m_current.disclosure, m_current.comments, m_current.notebook);
  m_list->clear();
  int pending = 0;
  int shared = 0;
  int select = m_items.isEmpty() ? -1 : 0;
  for (int i = 0; i < m_items.size(); ++i) {
    const QJsonObject item = m_items.at(i).toObject();
    const QString kind = item.value(QStringLiteral("kind")).toString();
    const QString comment = commentNumber(item.value(QStringLiteral("comment")).toString());
    QString name;
    if (kind == QStringLiteral("project_instructions")) {
      name = tr("Project instructions");
    } else if (kind == QStringLiteral("design_instructions")) {
      name = tr("Design instructions");
    } else if (kind == QStringLiteral("reply")) {
      name = tr("Reply %1 to To-do %2").arg(item.value(QStringLiteral("reply")).toInt()).arg(comment);
    } else if (kind == QStringLiteral("resolution")) {
      name = tr("Resolution of To-do %1").arg(comment);
    } else if (kind == QStringLiteral("page")) {
      name = tr("Text on the page %1").arg(item.value(QStringLiteral("page")).toString());
    } else if (kind == QStringLiteral("file")) {
      name = tr("File %1").arg(item.value(QStringLiteral("text")).toString());
    } else {
      name = tr("To-do %1").arg(comment);
    }
    if (const int images = int(item.value(QStringLiteral("images")).toArray().size()); images > 0) {
      name = tr("%1, %n image(s)", nullptr, images).arg(name);
    }
    const QString status = item.value(QStringLiteral("status")).toString();
    if (status == QStringLiteral("approved")) {
      ++shared;
    } else if (status != QStringLiteral("disabled")) {
      ++pending;
    }
    const QString key = item.value(QStringLiteral("source")).toString() + QLatin1Char('\n') +
                        item.value(QStringLiteral("item")).toString();
    auto* row = new QListWidgetItem(QStringLiteral("%1: %2").arg(name, statusText(status)), m_list);
    row->setData(Qt::UserRole, key);
    row->setData(Qt::UserRole + 1, i);
    row->setFlags(row->flags() | Qt::ItemIsUserCheckable);
    row->setCheckState(checked.contains(key) ? Qt::Checked : Qt::Unchecked);
    if (key == current) {
      select = i;
    }
  }
  m_summary->setText(m_items.isEmpty()
                         ? tr("%1 has no instructions, to-dos or pages for AI assistants.").arg(m_current.title)
                         : tr("%1: %2 waiting for review, %3 shared with AI assistants. Nothing is shared until you "
                              "approve it.")
                               .arg(m_current.title)
                               .arg(pending)
                               .arg(shared));
  qInfo().noquote() << QStringLiteral("AI assistant content: review lists %1 waiting, %2 shared, %3 in all")
                           .arg(pending)
                           .arg(shared)
                           .arg(m_items.size());
  m_list->setCurrentRow(select);
  showItem();
}

void AgentContentReview::showItem() {
  const int row = m_list->currentRow();
  const QJsonObject item =
      row >= 0 ? m_items.at(m_list->item(row)->data(Qt::UserRole + 1).toInt()).toObject() : QJsonObject();
  if (item.isEmpty()) {
    m_detail->clear();
    m_text->setMarkdownText(QString());
    m_imageArea->hide();
    m_beforeLabel->hide();
    m_before->hide();
    return;
  }
  QStringList lines;
  const QString author = item.value(QStringLiteral("author")).toString();
  if (!author.isEmpty()) {
    // The author is what the design says: it never vouches for the text.
    lines << tr("Written as: %1 (as the design records it)").arg(author);
  }
  lines << statusText(item.value(QStringLiteral("status")).toString());
  m_detail->setText(lines.join(QLatin1Char('\n')));
  m_text->setMarkdownText(item.value(QStringLiteral("text")).toString());
  if (showImages(item)) {
    m_seen.insert(item.value(QStringLiteral("sha256")).toString());
  }
  const QString before = item.value(QStringLiteral("approved_text")).toString();
  const bool changed = item.value(QStringLiteral("status")).toString() == QStringLiteral("changed");
  m_beforeLabel->setVisible(changed);
  m_before->setVisible(changed);
  m_before->setMarkdownText(changed ? before : QString());
}

QByteArray AgentContentReview::checkedImage(const QString& comment, const QJsonObject& image) {
  const QString digest = image.value(QStringLiteral("sha256")).toString();
  if (const auto known = m_images.constFind(digest); known != m_images.constEnd()) {
    return known.value();
  }
  const QByteArray bytes =
      m_imageBytes ? m_imageBytes(comment, image.value(QStringLiteral("id")).toString()) : QByteArray();
  // Exactly the picture the approval names, or none.
  if (bytes.isEmpty() ||
      QString::fromLatin1(QCryptographicHash::hash(bytes, QCryptographicHash::Sha256).toHex()) != digest) {
    return {};
  }
  m_images.insert(digest, bytes);
  return bytes;
}

bool AgentContentReview::showImages(const QJsonObject& item) {
  const QJsonArray images = item.value(QStringLiteral("images")).toArray();
  m_imageArea->setVisible(!images.isEmpty());
  auto* strip = new QWidget;
  auto* row = new QHBoxLayout(strip);
  int shown = 0;
  for (const QJsonValue& value : images) {
    const QJsonObject image = value.toObject();
    const QString name = image.value(QStringLiteral("name")).toString();
    const QByteArray bytes = checkedImage(item.value(QStringLiteral("comment")).toString(), image);
    const QImage thumbnail = commentThumbnail(bytes, QSize(kReviewThumbnail, kReviewThumbnail));
    if (thumbnail.isNull()) {
      auto* missing = new QLabel(tr("%1 cannot be shown").arg(name));
      missing->setTextFormat(Qt::PlainText);
      row->addWidget(missing);
      continue;
    }
    ++shown;
    auto* button = new QToolButton;
    button->setObjectName(QStringLiteral("agentContentImage"));
    button->setToolButtonStyle(Qt::ToolButtonTextUnderIcon);
    button->setIcon(QIcon(QPixmap::fromImage(thumbnail)));
    button->setIconSize(thumbnail.size());
    // The name as it is: an & in it makes no shortcut.
    button->setText(QString(name).replace(QLatin1Char('&'), QStringLiteral("&&")));
    button->setAccessibleName(tr("Image %1").arg(name));
    button->setToolTip(tr("Shows the whole image"));
    // The viewer belongs to this window: kept from agents with it.
    connect(button, &QToolButton::clicked, this,
            [this, bytes, name] { showCommentImage(this, bytes, tr("Image %1").arg(name), name); });
    row->addWidget(button);
  }
  row->addStretch(1);
  m_imageArea->setWidget(strip);
  if (!images.isEmpty()) {
    qInfo().noquote() << QStringLiteral("AI assistant content: review shows %1 of %2 image(s) of %3")
                             .arg(shown)
                             .arg(images.size())
                             .arg(item.value(QStringLiteral("item")).toString());
  }
  return shown == images.size();
}

QJsonArray AgentContentReview::checkedItems() const {
  QJsonArray items;
  for (int row = 0; row < m_list->count(); ++row) {
    if (m_list->item(row)->checkState() == Qt::Checked) {
      items.append(m_items.at(m_list->item(row)->data(Qt::UserRole + 1).toInt()));
    }
  }
  return items;
}

void AgentContentReview::approveChecked() {
  QString error;
  int approved = 0;
  QString unseen; // the first item left because its images were not shown yet
  for (const QJsonValue& value : checkedItems()) {
    const QJsonObject item = value.toObject();
    const QString status = item.value(QStringLiteral("status")).toString();
    if (status != QStringLiteral("pending") && status != QStringLiteral("changed")) {
      continue;
    }
    // Images are shared with their text: none before the user saw them.
    if (!item.value(QStringLiteral("images")).toArray().isEmpty() &&
        !m_seen.contains(item.value(QStringLiteral("sha256")).toString())) {
      if (unseen.isEmpty()) {
        unseen = item.value(QStringLiteral("item")).toString();
      }
      continue;
    }
    // The content as it was shown: a change made since is new content and
    // stays waiting for review.
    if (!AgentContent::instance().approve(item.value(QStringLiteral("source")).toString(),
                                          item.value(QStringLiteral("item")).toString(),
                                          item.value(QStringLiteral("sha256")).toString(),
                                          item.value(QStringLiteral("text")).toString(), &error)) {
      break;
    }
    ++approved;
  }
  m_message->setVisible(!error.isEmpty());
  m_message->setText(error.isEmpty() ? QString() : tr("Could not save the approvals: %1").arg(error));
  if (approved == 0 && error.isEmpty() && unseen.isEmpty()) {
    m_message->setText(tr("Check the items waiting for review to approve them."));
    m_message->show();
  }
  refresh();
  if (unseen.isEmpty() || !error.isEmpty()) {
    return;
  }
  // Shown now, so that the next Approve Checked takes it.
  for (int row = 0; row < m_list->count(); ++row) {
    const QJsonObject item = m_items.at(m_list->item(row)->data(Qt::UserRole + 1).toInt()).toObject();
    if (item.value(QStringLiteral("item")).toString() != unseen) {
      continue;
    }
    m_list->setCurrentRow(row);
    const bool seen = m_seen.contains(item.value(QStringLiteral("sha256")).toString());
    m_message->setText(seen ? tr("Images are shared with their text. Look at the images shown now, then choose "
                                 "Approve Checked again.")
                            : tr("An image of this item cannot be shown, so the item was not approved."));
    m_message->show();
    qInfo().noquote() << QStringLiteral("AI assistant content: %1 not approved, its images %2")
                             .arg(unseen, seen ? QStringLiteral("are shown first") : QStringLiteral("cannot be shown"));
    break;
  }
}

void AgentContentReview::revokeChecked() {
  QString error;
  for (const QJsonValue& value : checkedItems()) {
    const QJsonObject item = value.toObject();
    const QString status = item.value(QStringLiteral("status")).toString();
    if (status != QStringLiteral("approved") && status != QStringLiteral("changed")) {
      continue;
    }
    if (AgentContent::instance().revoke(item.value(QStringLiteral("source")).toString(),
                                        item.value(QStringLiteral("item")).toString(), &error) < 0) {
      break;
    }
  }
  m_message->setVisible(!error.isEmpty());
  m_message->setText(error.isEmpty() ? QString() : tr("Could not save the approvals: %1").arg(error));
  refresh();
}

void AgentContentReview::enableInstructions() {
  QString error;
  // Disabled for the document, or for its whole project (as a MitCad Cloud
  // project opened without AI instructions was kept before mitcad#6100):
  // enabled in both.
  QStringList sources{m_current.disclosure.value(QStringLiteral("design_source")).toString()};
  const QString project = m_current.disclosure.value(QStringLiteral("project_source")).toString();
  if (!project.isEmpty()) {
    sources << project;
  }
  for (const QJsonValue& value : checkedItems()) {
    const QJsonObject item = value.toObject();
    if (item.value(QStringLiteral("status")).toString() != QStringLiteral("disabled")) {
      continue;
    }
    for (const QString& source : sources) {
      if (!AgentContent::instance().setDisabled(source, item.value(QStringLiteral("scope")).toString(), false,
                                                &error)) {
        break;
      }
    }
    if (!error.isEmpty()) {
      break;
    }
  }
  m_message->setVisible(!error.isEmpty());
  m_message->setText(error.isEmpty() ? QString() : tr("Could not save the approvals: %1").arg(error));
  refresh();
}

} // namespace mitcad::agent
