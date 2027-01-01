// SPDX-License-Identifier: MIT
#include "PagePanel.hpp"

#include <utility>

#include <QAction>
#include <QFileInfo>
#include <QFocusEvent>
#include <QHBoxLayout>
#include <QLabel>
#include <QLayoutItem>
#include <QMenu>
#include <QPushButton>
#include <QScopedValueRollback>
#include <QToolButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "../agent/PrivateMark.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Icons.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/TestSync.hpp"

namespace mitcad {
namespace {

QToolButton* tool(QWidget* parent, const QString& name, const QString& text, const QString& icon, const QString& tip) {
  auto* button = new QToolButton(parent);
  button->setObjectName(name);
  button->setAutoRaise(true);
  button->setFocusPolicy(Qt::TabFocus); // a click leaves the keyboard in the page
  if (icon.isEmpty()) {
    button->setText(text);
  } else {
    button->setIcon(themeIcon(icon));
  }
  button->setToolTip(tip);
  button->setAccessibleName(tip);
  return button;
}

} // namespace

PagePanel::PagePanel(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("pagePanel"));
  auto* column = new QVBoxLayout(this);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(4);

  auto* head = new QHBoxLayout;
  auto* titles = new QVBoxLayout;
  titles->setSpacing(0);
  m_name = new QLabel(this);
  m_name->setObjectName(QStringLiteral("pageName"));
  m_name->setTextFormat(Qt::PlainText);
  QFont strong = m_name->font();
  strong.setBold(true);
  m_name->setFont(strong);
  m_where = new QLabel(this);
  m_where->setObjectName(QStringLiteral("pageWhere"));
  m_where->setTextFormat(Qt::PlainText);
  m_where->setForegroundRole(QPalette::PlaceholderText);
  for (QLabel* label : {m_name, m_where}) {
    label->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
    titles->addWidget(label);
  }
  head->addLayout(titles, 1);
  m_plan = new QPushButton(tr("Plan"), this);
  m_plan->setObjectName(QStringLiteral("pagePlan"));
  m_run = new QPushButton(tr("Run"), this);
  m_run->setObjectName(QStringLiteral("pageRun"));
  for (QPushButton* button : {m_plan, m_run}) {
    button->setAutoDefault(false);
    agent::markUserOnly(button, tr("Only the user starts Plan and Run."));
    head->addWidget(button);
  }
  connect(m_plan, &QPushButton::clicked, this, [this] { m_host.act(QStringLiteral("plan")); });
  connect(m_run, &QPushButton::clicked, this, [this] { m_host.act(QStringLiteral("run")); });
  column->addLayout(head);

  m_notice = new QWidget(this);
  auto* notice = new QHBoxLayout(m_notice);
  notice->setContentsMargins(0, 0, 0, 0);
  m_noticeText = new QLabel(m_notice);
  m_noticeText->setObjectName(QStringLiteral("pageNotice"));
  m_noticeText->setTextFormat(Qt::PlainText);
  m_noticeText->setWordWrap(true);
  notice->addWidget(m_noticeText, 1);
  m_noticeButton = new QPushButton(m_notice);
  m_noticeButton->setObjectName(QStringLiteral("pageNoticeButton"));
  m_noticeButton->setAutoDefault(false);
  notice->addWidget(m_noticeButton, 0, Qt::AlignTop);
  connect(m_noticeButton, &QPushButton::clicked, this, [this] {
    m_host.act(m_kind == Kind::Linked ? QStringLiteral("open_linked") : QStringLiteral("share"));
  });
  column->addWidget(m_notice);

  m_text = new PageText(this);
  m_text->setAccessibleName(tr("Page"));

  // The toolbar: what Markdown writes with signs.
  m_tools = new QWidget(this);
  auto* row = new QHBoxLayout(m_tools);
  row->setContentsMargins(0, 0, 0, 0);
  row->setSpacing(1);
  auto* heading = tool(m_tools, QStringLiteral("pageHeading"), tr("Heading"), QString(), tr("Makes the line a heading"));
  heading->setPopupMode(QToolButton::InstantPopup);
  auto* levels = new QMenu(heading);
  const QString names[] = {tr("Text"), tr("Heading 1"), tr("Heading 2"), tr("Heading 3")};
  for (int level = 0; level < 4; ++level) {
    connect(levels->addAction(names[level]), &QAction::triggered, this, [this, level] { m_text->setHeading(level); });
  }
  heading->setMenu(levels);
  row->addWidget(heading);
  const auto add = [this, row](const char* name, const QString& text, const char* icon, const QString& tip,
                               std::function<void()> call) {
    QToolButton* button = tool(m_tools, QString::fromLatin1(name), text, QString::fromLatin1(icon), tip);
    connect(button, &QToolButton::clicked, this, std::move(call));
    row->addWidget(button);
  };
  add("pageBold", tr("Bold"), "text-bold", tr("Bold"), [this] { m_text->wrapSelection(QStringLiteral("**")); });
  add("pageList", tr("List"), "text-list", tr("List"), [this] { m_text->setListSign(QStringLiteral("- ")); });
  add("pageTodo", tr("To-do"), "todos", tr("To-do"), [this] { m_text->setListSign(QStringLiteral("- [ ] ")); });
  add("pageTable", tr("Table"), "drawing-custom-table", tr("Table"), [this] { m_text->insertTable(); });
  add("pageLink", tr("Link"), "link", tr("Link to an item of the design, also by typing [[ or @"),
      [this] { m_text->startLink(); });
  add("pagePicture", tr("Picture"), "image-reference", tr("Puts a PNG or JPEG picture on the page"),
      [this] { m_host.chooseFile(true); });
  add("pageFile", tr("File"), "attach-imported", tr("Attaches a file and links to it"),
      [this] { m_host.chooseFile(false); });
  row->addStretch(1);
  column->addWidget(m_tools);
  column->addWidget(m_text, 1);

  m_offer = new QWidget(this);
  m_offer->setObjectName(QStringLiteral("pageOffer"));
  m_offerRow = new QHBoxLayout(m_offer);
  m_offerRow->setContentsMargins(0, 0, 0, 0);
  m_offerRow->setSpacing(4);
  column->addWidget(m_offer);
  m_offer->hide();
  // For UI tests: a message at the bottom of the window moves them up.
  new PlaceWatcher(m_offer, [this] { logOffers(); });
  setFocusProxy(m_text);

  m_text->edited = [this] {
    m_writing = true;
    showState();
  };
  m_text->leftPage = [this] {
    if (unsaved()) {
      m_host.later([this] { flush(); });
    }
  };
  m_text->todoLeft = [this] { m_host.later([this] { save(true); }); };
  m_text->linkClicked = [this](int link) {
    if (link >= 0 && link < m_text->shown().links.size() && m_host.openLink) {
      m_host.openLink(m_text->shown().links.at(link));
    }
  };
  m_text->boxClicked = [this](int line) {
    if (m_kind != Kind::Page || m_readOnly || !flush() || line >= m_text->shown().lines.size()) {
      return;
    }
    m_host.check(m_text->shown().lines.at(line));
  };
  m_text->pinClicked = [this](int line) {
    if (m_kind != Kind::Page || m_readOnly || !flush() || line >= m_text->shown().lines.size()) {
      return;
    }
    // The line's first link that has a place in the view.
    QJsonObject place;
    for (const PageLink& link : m_text->shown().links) {
      const bool placed = link.target.contains(QStringLiteral("item")) || link.target.contains(QStringLiteral("place")) ||
                          link.target.contains(QStringLiteral("component"));
      if (link.line == line && link.state == QLatin1String("found") && placed) {
        place = link.target;
        break;
      }
    }
    m_host.pinTodo(m_text->shown().lines.at(line), place);
  };
  m_text->pictureGiven = [this](const QByteArray& bytes, const QString& name) { insertPicture(bytes, name); };
  m_text->filesGiven = [this](const QStringList& paths) { insertFiles(paths); };
  showState();
}

void PagePanel::setHost(Host host) {
  m_host = std::move(host);
  m_text->read = [this](const QString& text) {
    return m_kind == Kind::Linked ? m_text->shown() : m_host.read(m_id, text, m_text->chosenLinks());
  };
  m_text->picture = [this](const QString& name) { return m_host.picture(name); };
  m_text->items = [this](const QString& words) {
    return m_kind == Kind::Page ? m_host.items(words) : QJsonArray();
  };
}

void PagePanel::focusInEvent(QFocusEvent* event) {
  QWidget::focusInEvent(event);
  m_text->setFocus(event->reason());
}

bool PagePanel::open(Kind kind, const QString& id, const QString& name, const QString& where, bool readOnly) {
  if (m_kind == kind && m_id == id) {
    follow(name, where, readOnly);
    return true;
  }
  if (!flush()) {
    return false;
  }
  const PageShown page = m_host.read(id, QString(), {});
  if (page.lines.isEmpty()) {
    return false;
  }
  m_kind = kind;
  m_id = id;
  m_continues = false;
  m_writing = false;
  m_readOnly = readOnly;
  m_saved = page.text;
  clearOffer();
  m_text->clearAgentTouched();
  m_text->setReadOnly(readOnly);
  m_text->setPage(page, false);
  m_name->setText(name);
  m_where->setText(where);
  showState();
  qDebug().noquote() << QStringLiteral("Page opened: %1").arg(id);
  return true;
}

void PagePanel::openLinked(const QString& name, const QString& where, const PageShown& page) {
  if (!flush()) {
    return;
  }
  m_kind = Kind::Linked;
  m_id.clear();
  m_continues = false;
  m_writing = false;
  m_readOnly = true;
  m_saved = page.text;
  clearOffer();
  m_text->setReadOnly(true);
  m_text->setPage(page, false);
  m_name->setText(name);
  m_where->setText(where);
  showState();
  qDebug().noquote() << QStringLiteral("Page of a linked design opened");
}

void PagePanel::follow(const QString& name, const QString& where, bool readOnly) {
  if (m_kind != Kind::Page && m_kind != Kind::Instructions) {
    return;
  }
  m_name->setText(name);
  m_where->setText(where);
  if (m_readOnly != readOnly) {
    m_readOnly = readOnly;
    m_text->setReadOnly(readOnly);
    showState();
  }
  if (m_saving) {
    return; // the save reads it when it is done
  }
  const PageShown now = m_host.read(m_id, QString(), {});
  if (now.lines.isEmpty()) {
    return;
  }
  if (m_text->pageText() == m_saved && m_text->chosenLinks().isEmpty()) {
    if (now.text != m_saved) {
      m_continues = false; // changed by another hand: a new stretch
    }
    m_saved = now.text;
    m_text->setPage(now, true);
  } else {
    // What is written stays; its links and values as they are now.
    const PageShown draft = m_host.read(m_id, m_text->pageText(), m_text->chosenLinks());
    if (!draft.lines.isEmpty()) {
      m_text->setPage(draft, true);
    }
  }
}

void PagePanel::closePage() {
  if (m_kind == Kind::None) {
    return;
  }
  m_kind = Kind::None;
  m_id.clear();
  m_saved.clear();
  m_writing = false;
  clearOffer();
  m_text->setReadOnly(true);
  m_text->setPage(PageShown(), false);
  qDebug().noquote() << QStringLiteral("Page closed");
}

bool PagePanel::unsaved() const {
  return (m_kind == Kind::Page || m_kind == Kind::Instructions) && !m_readOnly &&
         (m_text->pageText() != m_saved || !m_text->chosenLinks().isEmpty());
}

bool PagePanel::flush() {
  return save(false);
}

bool PagePanel::save(bool continues) {
  if (m_saving || !unsaved()) {
    if (!continues) {
      m_continues = false;
    }
    return true;
  }
  const QScopedValueRollback<bool> saving(m_saving, true);
  const QString text = m_text->pageText();
  if (!m_host.save(m_id, text, m_text->chosenLinks(), QJsonArray(), m_continues, m_text->agentTouched())) {
    return false;
  }
  m_text->clearChosen();
  const PageShown now = m_host.read(m_id, QString(), {});
  if (now.lines.isEmpty()) {
    m_saved = text; // read again with the next refresh
  } else {
    m_saved = now.text;
    m_text->setPage(now, true);
  }
  m_continues = continues;
  m_text->clearAgentTouched();
  qDebug().noquote() << QStringLiteral("Page saved: %1").arg(m_id);
  return true;
}

void PagePanel::goToLine(int line) { m_text->goToLine(line); }

// ---------------------------------------------------------------------------
// Links from the view, pictures and files

void PagePanel::clearOffer() {
  while (QLayoutItem* item = m_offerRow->takeAt(0)) {
    if (item->widget() != nullptr) {
      item->widget()->hide();
      item->widget()->deleteLater();
    }
    delete item;
  }
  m_offer->hide();
}

void PagePanel::offer(const QJsonArray& items, bool canName) {
  clearOffer();
  if (!writing() || m_readOnly || (items.isEmpty() && !canName)) {
    return;
  }
  auto* says = new QLabel(tr("Link to:"), m_offer);
  m_offerRow->addWidget(says);
  QList<QToolButton*> buttons;
  for (const QJsonValue& value : items) {
    if (buttons.size() == 4) {
      break; // the feature, its body and its component, not a list
    }
    const QJsonObject item = value.toObject();
    const QString link = item.value(QStringLiteral("link")).toString();
    auto* button = tool(m_offer, QStringLiteral("pageOffer%1").arg(buttons.size() + 1), link, QString(),
                        tr("Writes a link to it where the cursor is"));
    connect(button, &QToolButton::clicked, this,
            [this, link, target = item.value(QStringLiteral("target")).toObject()] {
              insertLink(link, target, false);
              clearOffer();
            });
    m_offerRow->addWidget(button);
    buttons << button;
  }
  if (canName) {
    auto* button = tool(m_offer, QStringLiteral("pageOfferPlace"), tr("New Named Place…"), QString(),
                        tr("Gives this place a name and links to it"));
    connect(button, &QToolButton::clicked, this, [this] { m_host.namePlace(); });
    m_offerRow->addWidget(button);
    buttons << button;
  }
  m_offerRow->addStretch(1);
  m_offer->show();
  qDebug().noquote() << QStringLiteral("Page offers: %1 item(s)").arg(items.size());
  m_loggedOffers.clear();
  TestSync::singleShot(0, m_offer, [this] { logOffers(); });
}

void PagePanel::logOffers() {
  if (!uiPlacesLogged() || !m_offer->isVisible()) {
    return;
  }
  QStringList places;
  const QList<QToolButton*> shown = m_offer->findChildren<QToolButton*>(QString(), Qt::FindDirectChildrenOnly);
  for (const QToolButton* button : shown) {
    if (button->isVisible()) {
      const QPoint at = button->mapTo(window(), button->rect().center());
      places << QStringLiteral("Page offer %1 at %2,%3").arg(button->objectName()).arg(at.x()).arg(at.y());
    }
  }
  if (places == m_loggedOffers) {
    return;
  }
  m_loggedOffers = places;
  for (const QString& place : std::as_const(places)) {
    qDebug().noquote() << place;
  }
}

void PagePanel::insertLink(const QString& name, const QJsonObject& target, bool embed) {
  if (m_kind == Kind::Page && !m_readOnly) {
    m_text->insertLink(name, target, embed);
  }
}

bool PagePanel::insertFile(const QByteArray& bytes, const QString& name, bool picture) {
  if (m_kind != Kind::Page || m_readOnly || bytes.isEmpty()) {
    return false;
  }
  // The page as it is, then the file with its link: in one undo step with
  // what is written.
  const QString own = m_host.freeName(name);
  const QString before = m_text->pageText();
  if (picture) {
    m_text->insertParagraph(QStringLiteral("![[%1]]").arg(own));
  } else {
    m_text->insertAtCursor(QStringLiteral("[[%1]]").arg(own));
  }
  const QJsonArray files{QJsonObject{{QStringLiteral("name"), own},
                                     {QStringLiteral("data"), QString::fromLatin1(bytes.toBase64())}}};
  const QScopedValueRollback<bool> saving(m_saving, true);
  if (!m_host.save(m_id, m_text->pageText(), m_text->chosenLinks(), files, m_continues, m_text->agentTouched())) {
    m_text->undo();
    if (m_text->pageText() != before) {
      m_text->refresh();
    }
    return false;
  }
  m_text->clearChosen();
  m_continues = true;
  m_text->clearAgentTouched();
  const PageShown now = m_host.read(m_id, QString(), {});
  m_saved = now.lines.isEmpty() ? m_text->pageText() : now.text;
  if (!now.lines.isEmpty()) {
    m_text->setPage(now, true);
  }
  return true;
}

void PagePanel::insertPicture(const QByteArray& bytes, const QString& name) {
  QString own = name;
  const QByteArray fitted = m_host.fitPicture(bytes, own);
  insertFile(fitted, own, true);
}

void PagePanel::insertFiles(const QStringList& paths) {
  for (const QString& path : paths) {
    const QByteArray bytes = m_host.readFile(path);
    if (bytes.isEmpty()) {
      return; // it said why
    }
    const QString name = QFileInfo(path).fileName();
    const QString suffix = QFileInfo(path).suffix().toLower();
    if (suffix == QLatin1String("png") || suffix == QLatin1String("jpg") || suffix == QLatin1String("jpeg")) {
      insertPicture(bytes, name);
    } else {
      insertFile(bytes, name, false);
    }
  }
}

void PagePanel::setAssistant(bool ready, const QString& why) {
  m_assistant = ready;
  m_plan->setToolTip(ready ? tr("The assistant reads the page and what it links to, and writes a to-do list under Plan")
                           : why);
  m_run->setToolTip(ready ? tr("The assistant works through the page's open to-dos in order") : why);
  showState();
}

void PagePanel::showState() {
  const bool page = m_kind == Kind::Page;
  m_plan->setVisible(page);
  m_run->setVisible(page);
  m_plan->setEnabled(m_assistant && !m_readOnly);
  m_run->setEnabled(m_assistant && !m_readOnly);
  m_tools->setVisible((page || m_kind == Kind::Instructions) && !m_readOnly);
  // Instructions have no links, files or to-dos: they are text alone.
  for (const char* name : {"pageTodo", "pageLink", "pagePicture", "pageFile"}) {
    if (auto* button = m_tools->findChild<QToolButton*>(QLatin1String(name))) {
      button->setVisible(page);
    }
  }
  m_notice->setVisible(m_kind == Kind::Linked || m_kind == Kind::Instructions);
  if (m_kind == Kind::Linked) {
    m_noticeText->setText(tr("A page of a linked design, to be read here. It is changed in that design."));
    m_noticeButton->setText(tr("Open Design"));
    m_noticeButton->setToolTip(tr("Opens the linked design, where its Notebook can be changed"));
  } else if (m_kind == Kind::Instructions) {
    m_noticeText->setText(tr("The only page that tells AI assistants how to work in this design. They read it after you "
                             "approve it on this computer; it never grants them a permission."));
    m_noticeButton->setText(tr("Share with AI"));
    m_noticeButton->setToolTip(tr("Approves the text as it is for the AI assistants on this computer"));
  }
  agent::markUserOnly(m_noticeButton, m_kind == Kind::Instructions
                                          ? tr("Only the user shares the Design Instructions with AI assistants.")
                                          : QString());
  // For UI tests: where Plan and Run are in the window.
  TestSync::singleShot(0, this, [this] {
    if (!uiPlacesLogged() || !isVisible()) {
      return;
    }
    for (const QPushButton* button : {m_plan, m_run}) {
      if (button->isVisible()) {
        const QPoint at = button->mapTo(window(), button->rect().center());
        qDebug().noquote() << QStringLiteral("Page button %1 at %2,%3%4")
                                  .arg(button->objectName())
                                  .arg(at.x())
                                  .arg(at.y())
                                  .arg(button->isEnabled() ? QString() : QStringLiteral(" (disabled)"));
      }
    }
  });
}

} // namespace mitcad
