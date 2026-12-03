// SPDX-License-Identifier: MIT
#include "CommunityPicker.hpp"

#include <QCheckBox>
#include <QComboBox>
#include <QEvent>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QIcon>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QPixmap>
#include <QPushButton>
#include <QSignalBlocker>
#include <QSplitter>
#include <QTimer>
#include <QVBoxLayout>
#include <QtLogging>

#include "../platform/MacDialogs.hpp"
#include "CloudCommunity.hpp"

namespace mitcad {
namespace {

constexpr int kShortId = Qt::UserRole + 1;
const QSize kThumbnail(128, 96);

QString escaped(const QString& text) { return text.toHtmlEscaped(); }

} // namespace

CommunityPicker::CommunityPicker(CloudCommunity* cloud, QWidget* parent) : QWidget(parent), m_cloud(cloud) {
  setObjectName(QStringLiteral("communityPicker"));
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(0, 0, 0, 0);
  auto* filters = new QHBoxLayout;
  m_search = new QLineEdit;
  m_search->setObjectName(QStringLiteral("communitySearch"));
  m_search->setPlaceholderText(tr("Search the Community: title, tag, category"));
  m_search->setAccessibleName(tr("Search the Community"));
  m_search->setClearButtonEnabled(true);
  mac::styleSearchField(m_search, m_search->placeholderText());
  filters->addWidget(m_search, 1);
  m_category = new QComboBox;
  m_category->setObjectName(QStringLiteral("communityCategory"));
  m_category->setAccessibleName(tr("Category"));
  m_category->addItem(tr("All categories"), QString());
  filters->addWidget(m_category);
  m_drafts = new QCheckBox(tr("Show d&rafts"));
  m_drafts->setObjectName(QStringLiteral("communityDrafts"));
  m_drafts->setToolTip(tr("Also list projects their makers have not published yet"));
  filters->addWidget(m_drafts);
  layout->addLayout(filters);

  auto* split = new QSplitter;
  auto* left = new QWidget;
  auto* leftLayout = new QVBoxLayout(left);
  leftLayout->setContentsMargins(0, 0, 0, 0);
  m_cards = new QListWidget;
  m_cards->setObjectName(QStringLiteral("communityResults"));
  m_cards->setAccessibleName(tr("Parts in the Community"));
  m_cards->setViewMode(QListView::IconMode);
  m_cards->setIconSize(kThumbnail);
  m_cards->setGridSize(QSize(kThumbnail.width() + 32, kThumbnail.height() + 48));
  m_cards->setResizeMode(QListView::Adjust);
  m_cards->setMovement(QListView::Static);
  m_cards->setWordWrap(true);
  m_cards->setUniformItemSizes(true);
  m_cards->setMinimumWidth(560);
  leftLayout->addWidget(m_cards, 1);
  auto* below = new QHBoxLayout;
  m_status = new QLabel;
  m_status->setObjectName(QStringLiteral("communityStatus"));
  m_status->setWordWrap(true);
  m_status->setEnabled(false); // dim
  below->addWidget(m_status, 1);
  m_more = new QPushButton(tr("Show &More"));
  m_more->setObjectName(QStringLiteral("communityMore"));
  m_more->hide();
  below->addWidget(m_more);
  leftLayout->addLayout(below);
  split->addWidget(left);

  auto* right = new QWidget;
  auto* side = new QVBoxLayout(right);
  side->setContentsMargins(0, 0, 0, 0);
  m_details = new QLabel;
  m_details->setObjectName(QStringLiteral("communityDetails"));
  m_details->setWordWrap(true);
  m_details->setTextFormat(Qt::RichText);
  m_details->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  m_details->setTextInteractionFlags(Qt::TextSelectableByMouse);
  m_details->setMinimumWidth(320);
  side->addWidget(m_details, 1);
  auto* form = new QFormLayout;
  m_design = new QComboBox;
  m_design->setObjectName(QStringLiteral("communityDesign"));
  m_design->setToolTip(tr("The design of the publication to insert"));
  m_designLabel = new QLabel(tr("Desi&gn:"));
  m_designLabel->setBuddy(m_design);
  form->addRow(m_designLabel, m_design);
  side->addLayout(form);
  m_line = new QLabel;
  m_line->setObjectName(QStringLiteral("communityLine"));
  m_line->setWordWrap(true);
  m_line->setEnabled(false); // dim
  side->addWidget(m_line);
  split->addWidget(right);
  split->setStretchFactor(0, 2);
  split->setStretchFactor(1, 1);
  layout->addWidget(split, 1);
  showDesignChoice(false);

  m_typing = new QTimer(this);
  m_typing->setSingleShot(true);
  m_typing->setInterval(350);
  connect(m_typing, &QTimer::timeout, this, [this] { search(false); });
  connect(m_search, &QLineEdit::textChanged, this, [this] { m_typing->start(); });
  connect(m_search, &QLineEdit::returnPressed, this, [this] {
    m_typing->stop();
    search(false);
  });
  connect(m_category, &QComboBox::currentIndexChanged, this, [this] { search(false); });
  connect(m_drafts, &QCheckBox::toggled, this, [this](bool on) {
    qInfo().noquote() << QStringLiteral("Insert from Community drafts: %1")
                             .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
    search(false);
  });
  connect(m_more, &QPushButton::clicked, this, [this] { search(true); });
  connect(m_cards, &QListWidget::currentRowChanged, this, [this] { select(); });
  m_details->setText(tr("<p>Choose a part to see its license and details.</p>"));
}

void CommunityPicker::activate() {
  if (m_activated) {
    readOffer();
    return;
  }
  m_activated = true;
  if (m_cloud == nullptr) {
    setStatus(tr("MitCad Cloud is off."), true);
    return;
  }
  QPointer<CommunityPicker> self(this);
  m_cloud->meta([self](const community::Meta& meta, const QString& error) {
    if (self == nullptr) {
      return;
    }
    if (!error.isEmpty()) {
      self->setStatus(error, true);
      return;
    }
    self->m_meta = meta;
    {
      const QSignalBlocker quiet(self->m_category);
      for (const QString& category : meta.categories) {
        self->m_category->addItem(category, category);
      }
    }
    qInfo().noquote() << QStringLiteral("Insert from Community: categories %1")
                             .arg(meta.categories.join(QStringLiteral(" | ")));
    // The licences are known now: the details' offer again.
    self->readOffer();
  });
  search(false);
}

void CommunityPicker::search(bool more) {
  if (m_cloud == nullptr || !m_activated) {
    return;
  }
  community::Query query;
  query.text = m_search->text();
  query.category = m_category->currentData().toString();
  query.includeDrafts = m_drafts->isChecked();
  if (more) {
    query.cursor = m_next;
  }
  const int search = ++m_searches;
  QPointer<CommunityPicker> self(this);
  m_cloud->projects(query, [self, search, more](const community::Page& page, const QString& error) {
    if (self == nullptr || search != self->m_searches) {
      return;
    }
    if (!error.isEmpty()) {
      self->setStatus(error, true);
      return;
    }
    self->showPage(page, more);
  });
}

void CommunityPicker::showPage(const community::Page& page, bool more) {
  if (!more) {
    const QSignalBlocker quiet(m_cards);
    m_cards->clear();
    m_shown.clear();
  }
  m_total = page.total;
  m_next = page.nextCursor;
  for (const community::Card& card : page.cards) {
    m_shown << card;
    QString text = card.title;
    if (card.draft) {
      text += QLatin1Char('\n') + tr("Draft");
    }
    auto* item = new QListWidgetItem(text);
    item->setData(kShortId, card.shortId);
    item->setToolTip(tr("%1 by %2").arg(card.title, card.author));
    QPixmap empty(kThumbnail);
    empty.fill(Qt::transparent);
    item->setIcon(QIcon(empty));
    m_cards->addItem(item);
    if (card.thumbnailOrd >= 0 && m_cloud != nullptr) {
      QPointer<QListWidget> cards(m_cards);
      const QString shortId = card.shortId;
      m_cloud->picture(card.publicationRef, card.thumbnailOrd, [cards, shortId](const QString& path) {
        if (cards == nullptr || path.isEmpty()) {
          return;
        }
        const QPixmap picture(path);
        if (picture.isNull()) {
          return;
        }
        for (int row = 0; row < cards->count(); ++row) {
          QListWidgetItem* each = cards->item(row);
          if (each->data(kShortId).toString() == shortId) {
            each->setIcon(QIcon(picture.scaled(kThumbnail, Qt::KeepAspectRatio, Qt::SmoothTransformation)));
          }
        }
      });
    }
  }
  m_more->setVisible(!m_next.isEmpty());
  qInfo().noquote() << community::insertCardsLine(m_shown, m_total);
  if (m_shown.isEmpty()) {
    setStatus(m_search->text().trimmed().isEmpty() && m_category->currentIndex() <= 0
                  ? tr("Nothing is in the Community yet.")
                  : tr("Nothing found. Try other words, another category or Show drafts."),
              false);
  } else {
    setStatus(tr("%1 of %2").arg(m_shown.size()).arg(m_total), false);
  }
  if (!more) {
    if (m_cards->count() > 0) {
      m_cards->setCurrentRow(0);
    } else {
      select();
    }
  }
}

void CommunityPicker::select() {
  const int row = m_cards->currentRow();
  const int selection = ++m_selections;
  m_publication = community::Publication();
  m_offer = community::ForkOffer();
  m_logged.clear();
  m_design->clear();
  showDesignChoice(false);
  m_line->clear();
  if (row < 0 || row >= m_shown.size() || m_cloud == nullptr) {
    m_details->setText(tr("<p>Choose a part to see its license and details.</p>"));
    m_action = Action::None;
    emit actionChanged();
    return;
  }
  const community::Card card = m_shown.at(row);
  m_details->setText(tr("<h3>%1</h3><p>%2</p>").arg(escaped(card.title), tr("Reading its details…")));
  m_action = Action::None;
  emit actionChanged();
  QPointer<CommunityPicker> self(this);
  const auto shown = [self, selection](const community::Publication& publication, const QString& error) {
    if (self == nullptr || selection != self->m_selections) {
      return;
    }
    if (!error.isEmpty()) {
      self->m_details->setText(QStringLiteral("<p>%1</p>").arg(escaped(error)));
      self->setStatus(error, true);
      return;
    }
    self->m_publication = publication;
    self->showDetails();
  };
  // A published project's details are its current publication's; a
  // draft's its public page's (mitcad-cloud#54: it has no publication).
  if (card.publicationRef.isEmpty()) {
    m_cloud->draft(card.projectId, shown);
  } else {
    m_cloud->publication(card.publicationRef, shown);
  }
}

void CommunityPicker::showDetails() {
  const community::Publication& p = m_publication;
  QStringList html{QStringLiteral("<h3>%1</h3>").arg(escaped(p.title))};
  QString by = tr("by %1").arg(escaped(p.author.isEmpty() ? tr("an unknown maker") : p.author));
  if (p.draft) {
    by += QStringLiteral(" · <b>%1</b>").arg(tr("Draft"));
  }
  html << QStringLiteral("<p>%1</p>").arg(by);
  const community::Licence* licence = m_meta.licence(p.licence);
  html << tr("<p><b>License:</b> %1</p>").arg(escaped(community::licenceName(m_meta, p.licence)));
  if (licence != nullptr && !licence->rule.isEmpty()) {
    html << QStringLiteral("<p>%1</p>").arg(escaped(licence->rule));
  }
  if ((licence == nullptr || licence->attribution) && !p.attributionLine.isEmpty()) {
    html << tr("<p><b>Attribution:</b> %1</p>").arg(escaped(p.attributionLine));
  }
  if (!p.description.isEmpty()) {
    html << QStringLiteral("<p>%1</p>").arg(escaped(p.description));
  }
  if (!p.tags.isEmpty()) {
    html << tr("<p><b>Tags:</b> %1</p>").arg(escaped(p.tags.join(QStringLiteral(", "))));
  }
  if (!p.category.isEmpty()) {
    html << tr("<p><b>Category:</b> %1</p>").arg(escaped(p.category));
  }
  html << tr("<p>Inserted as a linked component; it keeps its license and attribution in the component's "
             "properties.</p>");
  m_details->setText(html.join(QString()));
  // Design: only when the publication has several.
  QStringList designs;
  for (const QString& path : p.designPaths) {
    if (path.endsWith(QLatin1String(".mitcad"), Qt::CaseInsensitive)) {
      designs << path;
    }
  }
  m_design->clear();
  for (const QString& path : designs) {
    m_design->addItem(path, path);
  }
  showDesignChoice(designs.size() > 1);
  readOffer();
}

void CommunityPicker::readOffer() {
  if (m_publication.shortId.isEmpty()) {
    return;
  }
  const bool account = m_cloud != nullptr && m_cloud->hasAccount();
  m_offer = community::forkOffer(m_publication, m_meta, account);
  bool hasDesign = false;
  for (const QString& path : m_publication.designPaths) {
    hasDesign = hasDesign || path.endsWith(QLatin1String(".mitcad"), Qt::CaseInsensitive);
  }
  QString line = m_offer.line;
  Action action = Action::None;
  if (!hasDesign) {
    line = tr("It has no MitCad design to insert.");
  } else if (m_offer.offer == community::Offer::Copy) {
    action = Action::Insert;
    line = line.isEmpty() ? tr("Insert copies it into your MitCad Cloud projects first, as the Community asks.")
                          : line;
  } else if (m_offer.offer == community::Offer::SignIn) {
    action = Action::SignIn;
    line = tr("Inserting it needs a MitCad Cloud account.");
  } else if (!m_meta.read) {
    line = tr("Reading the Community's licenses…");
  }
  m_line->setText(line);
  const QString what = action == Action::Insert   ? QStringLiteral("insert")
                       : action == Action::SignIn ? QStringLiteral("sign in")
                                                  : QStringLiteral("not allowed");
  m_action = action;
  if (m_meta.read) {
    const QString logged = QStringLiteral("Insert from Community details: %1 %2; license %3%4; %5")
                               .arg(m_publication.shortId, m_publication.title,
                                    community::licenceName(m_meta, m_publication.licence),
                                    m_publication.draft ? QStringLiteral(", draft") : QString(), what);
    // Once per change (the window's activation reads the offer again).
    if (logged != m_logged) {
      m_logged = logged;
      qInfo().noquote() << logged;
    }
  }
  emit actionChanged();
}

QString CommunityPicker::design() const { return m_design->count() > 1 ? m_design->currentData().toString() : QString(); }

void CommunityPicker::showDesignChoice(bool shown) {
  m_design->setVisible(shown);
  m_designLabel->setVisible(shown);
}

void CommunityPicker::signIn() {
  if (m_cloud != nullptr) {
    qInfo().noquote() << QStringLiteral("Insert from Community: Sign In");
    m_cloud->signIn();
  }
}

void CommunityPicker::setStatus(const QString& text, bool failure) {
  m_status->setText(text);
  if (failure) {
    qInfo().noquote() << QStringLiteral("Insert from Community failed: %1").arg(text);
  }
}

void CommunityPicker::changeEvent(QEvent* event) {
  QWidget::changeEvent(event);
  // Back from the browser's sign-in: what the account may do now.
  if (event->type() == QEvent::ActivationChange && isActiveWindow() && m_activated) {
    readOffer();
  }
}

} // namespace mitcad
