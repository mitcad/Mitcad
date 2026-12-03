// SPDX-License-Identifier: MIT
#include "GroupPicker.hpp"

#include <algorithm>
#include <functional>
#include <utility>

#include <QDialogButtonBox>
#include <QHash>
#include <QFormLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QPointer>
#include <QPushButton>
#include <QTimer>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include "../cloud/CloudCommunity.hpp"
#include "../cloud/CommunityData.hpp"
#include "../files/Libraries.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/PanelTree.hpp"
#include "../platform/MacDialogs.hpp"

namespace mitcad {
namespace {

// The place's names, trimmed, empty ones left out.
QStringList namesOf(const QString& path) {
  QStringList names;
  for (const QString& name : path.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
    if (!name.trimmed().isEmpty()) {
      names << name.trimmed();
    }
  }
  return names;
}

QString keyOf(const QString& path) { return namesOf(path).join(QLatin1Char('/')).toLower(); }

constexpr int kPathRole = Qt::UserRole + 1;

} // namespace

CommunityGroupsQuery communityGroupsQuery(CloudCommunity* cloud) {
  if (cloud == nullptr || !cloud->enabled()) {
    return {};
  }
  const QPointer<CloudCommunity> host = cloud;
  return [host](const QString& q,
                     std::function<void(const QList<cloudlibrary::Group>&, const QString&)> done) {
    if (host == nullptr) {
      done({}, cloudlibrary::errorText(mitcad::community::offAnswer()));
      return;
    }
    host->command(cloudlibrary::groupsCommand(host->service(), q),
                       [q, done = std::move(done)](const QJsonObject& answer) {
                         const QList<cloudlibrary::Group> groups = cloudlibrary::readGroups(answer);
                         const QString error = cloudlibrary::errorText(answer);
                         if (q.isEmpty()) {
                           qInfo().noquote() << QStringLiteral("Community groups: %1").arg(groups.size());
                         } else {
                           qInfo().noquote()
                               << QStringLiteral("Community groups \"%1\": %2").arg(q).arg(groups.size());
                         }
                         done(groups, error);
                       });
  };
}

bool isCommunityPlace(const QString& path, const QList<cloudlibrary::Group>& groups) {
  const QString key = keyOf(path);
  for (const cloudlibrary::Group& group : groups) {
    if (keyOf(group.path) == key) {
      return true;
    }
  }
  return false;
}

QStringList installedGroupPaths() {
  QStringList paths;
  QStringList keys;
  const QJsonObject answer =
      libraryCommand({{QStringLiteral("cmd"), QStringLiteral("library_search")}, {QStringLiteral("text"), QString()}});
  for (const QJsonValue& component : answer.value(QStringLiteral("components")).toArray()) {
    for (const QJsonValue& group : component.toObject().value(QStringLiteral("groups")).toArray()) {
      QStringList names;
      for (const QJsonValue& name : group.toObject().value(QStringLiteral("path")).toArray()) {
        names << name.toString();
      }
      const QString path = names.join(QLatin1Char('/'));
      if (!path.isEmpty() && !keys.contains(keyOf(path))) {
        keys << keyOf(path);
        paths << path;
      }
    }
  }
  return paths;
}

GroupPicker::GroupPicker(const QStringList& local, CommunityGroupsQuery community, const QString& current,
                         QWidget* parent)
    : QDialog(parent), m_community(std::move(community)), m_current(current) {
  setWindowTitle(tr("Choose Group"));
  resize(520, 560);
  auto* layout = new QVBoxLayout(this);
  auto* intro = new QLabel(tr("Where the component is listed in the tree of groups. The tree joins the groups of "
                              "your libraries and the installed ones with the Community tree of MitCad Cloud."));
  intro->setWordWrap(true);
  layout->addWidget(intro);
  m_search = new QLineEdit;
  m_search->setObjectName(QStringLiteral("groupPickerSearch"));
  m_search->setPlaceholderText(tr("Search groups"));
  mac::styleSearchField(m_search, m_search->placeholderText());
  layout->addWidget(m_search);
  m_tree = new QTreeWidget;
  m_tree->setObjectName(QStringLiteral("groupPickerTree"));
  panel::setCompactIndentation(m_tree, panel::Indent::Tree);
  m_tree->setColumnCount(2);
  m_tree->setHeaderLabels({tr("Group"), tr("Where from")});
  m_tree->header()->setStretchLastSection(false);
  m_tree->header()->setSectionResizeMode(0, QHeaderView::Stretch);
  m_tree->header()->setSectionResizeMode(1, QHeaderView::ResizeToContents);
  layout->addWidget(m_tree, 1);
  m_note = new QLabel;
  m_note->setObjectName(QStringLiteral("groupPickerNote"));
  m_note->setWordWrap(true);
  layout->addWidget(m_note);
  auto* buttons = new QDialogButtonBox;
  auto* add = new QPushButton(tr("&New Group…"));
  add->setObjectName(QStringLiteral("groupPickerNew"));
  add->setToolTip(tr("Proposes a new group under the chosen one"));
  m_choose = new QPushButton(tr("&Choose"));
  m_choose->setObjectName(QStringLiteral("groupPickerChoose"));
  auto* cancel = new QPushButton(tr("Cancel"));
  buttons->addButton(add, QDialogButtonBox::ActionRole);
  buttons->addButton(m_choose, QDialogButtonBox::AcceptRole);
  buttons->addButton(cancel, QDialogButtonBox::RejectRole);
  mac::styleDialogButtons(buttons, m_choose);
  layout->addWidget(buttons);
  for (const QString& path : local) {
    addPath(path, true, false, false);
  }
  connect(m_search, &QLineEdit::textChanged, this, &GroupPicker::filter);
  connect(add, &QPushButton::clicked, this, &GroupPicker::newGroup);
  connect(m_choose, &QPushButton::clicked, this, &GroupPicker::choose);
  connect(cancel, &QPushButton::clicked, this, &QDialog::reject);
  connect(m_tree, &QTreeWidget::itemActivated, this, &GroupPicker::choose);
  connect(m_tree, &QTreeWidget::currentItemChanged, this, [this] {
    m_choose->setEnabled(!selectedPath().isEmpty());
    const QString path = selectedPath();
    bool proposal = false;
    for (const Node& node : m_nodes) {
      if (keyOf(node.path) == keyOf(path)) {
        proposal = node.proposal;
      }
    }
    m_note->setText(proposal ? tr("A new group: it is proposed to the curators with the library's next version, "
                                  "and marked as proposed until they approve it.")
                             : QString());
  });
  mac::styleDialog(this);
  rebuild();
  if (m_community) {
    const QPointer<GroupPicker> self = this;
    m_note->setText(tr("Getting the Community tree from MitCad Cloud…"));
    m_community(QString(), [self](const QList<cloudlibrary::Group>& groups, const QString& error) {
      if (self == nullptr) {
        return;
      }
      self->m_note->setText(error.isEmpty() ? QString() : tr("The Community tree is not here: %1").arg(error));
      if (!error.isEmpty()) {
        return;
      }
      self->m_groups = groups;
      self->m_communityKnown = true;
      for (const cloudlibrary::Group& group : groups) {
        self->addPath(group.path, false, true, false);
      }
      self->rebuild();
    });
  } else {
    m_note->setText(tr("Turn on MitCad Cloud to see the Community tree beside your groups."));
  }
  m_search->setFocus();
}

void GroupPicker::addPath(const QString& path, bool local, bool community, bool proposal) {
  const QStringList names = namesOf(path);
  // Each level is a group of its own; the first spelling shown wins.
  for (int i = 1; i <= names.size(); ++i) {
    const QString level = names.mid(0, i).join(QLatin1Char('/'));
    bool found = false;
    for (Node& node : m_nodes) {
      if (keyOf(node.path) == keyOf(level)) {
        node.local = node.local || local;
        node.community = node.community || community;
        node.proposal = node.proposal && proposal;
        found = true;
      }
    }
    if (!found) {
      m_nodes.append(Node{level, local, community, proposal});
    }
  }
}

void GroupPicker::rebuild() {
  const QString keep = selectedPath().isEmpty() ? m_current : selectedPath();
  m_tree->clear();
  QList<Node> sorted = m_nodes;
  std::sort(sorted.begin(), sorted.end(),
            [](const Node& a, const Node& b) { return a.path.toLower() < b.path.toLower(); });
  QHash<QString, QTreeWidgetItem*> items;
  int fromCommunity = 0;
  for (const Node& node : sorted) {
    const QStringList names = namesOf(node.path);
    auto* item = new QTreeWidgetItem;
    item->setText(0, names.isEmpty() ? node.path : names.last());
    QStringList from;
    if (node.proposal) {
      from << tr("Proposed");
    } else {
      if (node.community) {
        from << tr("Community");
        ++fromCommunity;
      }
      if (node.local) {
        from << tr("Your libraries");
      }
    }
    item->setText(1, from.join(QStringLiteral(", ")));
    item->setData(0, kPathRole, node.path);
    const QString parentKey = keyOf(names.mid(0, names.size() - 1).join(QLatin1Char('/')));
    if (QTreeWidgetItem* parentItem = items.value(parentKey)) {
      parentItem->addChild(item);
    } else {
      m_tree->addTopLevelItem(item);
    }
    items.insert(keyOf(node.path), item);
  }
  m_tree->expandAll();
  if (QTreeWidgetItem* item = items.value(keyOf(keep))) {
    m_tree->setCurrentItem(item);
  }
  m_choose->setEnabled(!selectedPath().isEmpty());
  qInfo().noquote() << QStringLiteral("Group picker: %1 groups (%2 from the Community)")
                           .arg(sorted.size())
                           .arg(fromCommunity);
  filter();
}

void GroupPicker::filter() {
  const QString text = m_search->text().trimmed().toLower();
  // A group shows when its path holds the text, with its parents.
  std::function<bool(QTreeWidgetItem*)> show = [&](QTreeWidgetItem* item) {
    bool any = text.isEmpty() || item->data(0, kPathRole).toString().toLower().contains(text);
    for (int i = 0; i < item->childCount(); ++i) {
      any = show(item->child(i)) || any;
    }
    item->setHidden(!any);
    return any;
  };
  for (int i = 0; i < m_tree->topLevelItemCount(); ++i) {
    show(m_tree->topLevelItem(i));
  }
}

QString GroupPicker::selectedPath() const {
  const QTreeWidgetItem* item = m_tree->currentItem();
  return item == nullptr ? QString() : item->data(0, kPathRole).toString();
}

bool GroupPicker::proposed() const { return m_communityKnown && !isCommunityPlace(m_chosen, m_groups); }

void GroupPicker::choose() {
  const QString path = selectedPath();
  if (path.isEmpty()) {
    return;
  }
  m_chosen = path;
  qInfo().noquote() << QStringLiteral("Group picker: chose %1%2")
                           .arg(path, proposed() ? QStringLiteral(" (proposed)") : QString());
  accept();
}

void GroupPicker::newGroup() {
  const QString parentPath = selectedPath();
  QDialog dialog(this);
  dialog.setWindowTitle(tr("New Group"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* form = new QFormLayout;
  auto* under = new QLabel(parentPath.isEmpty() ? tr("The top of the tree") : parentPath);
  form->addRow(tr("Under:"), under);
  auto* name = new QLineEdit;
  name->setObjectName(QStringLiteral("groupPickerNewName"));
  form->addRow(tr("&Name:"), name);
  layout->addLayout(form);
  auto* similarLabel = new QLabel(tr("Similar groups that exist already; choose one instead of a new group when it fits:"));
  similarLabel->setWordWrap(true);
  layout->addWidget(similarLabel);
  auto* similar = new QListWidget;
  similar->setObjectName(QStringLiteral("groupPickerSimilar"));
  layout->addWidget(similar, 1);
  auto* buttons = new QDialogButtonBox;
  auto* propose = new QPushButton(tr("&Propose Group"));
  propose->setObjectName(QStringLiteral("groupPickerPropose"));
  auto* useSimilar = new QPushButton(tr("&Use Similar Group"));
  useSimilar->setObjectName(QStringLiteral("groupPickerUseSimilar"));
  auto* cancel = new QPushButton(tr("Cancel"));
  buttons->addButton(propose, QDialogButtonBox::AcceptRole);
  buttons->addButton(useSimilar, QDialogButtonBox::ActionRole);
  buttons->addButton(cancel, QDialogButtonBox::RejectRole);
  mac::styleDialogButtons(buttons, propose);
  layout->addWidget(buttons);
  propose->setEnabled(false);
  useSimilar->setEnabled(false);
  QString usedSimilar;
  auto* timer = new QTimer(&dialog);
  timer->setSingleShot(true);
  timer->setInterval(250);
  const QPointer<QDialog> guard = &dialog;
  // While the name is typed: the Community tree's groups by name and
  // synonyms first, then the local groups whose names hold it.
  connect(timer, &QTimer::timeout, &dialog, [this, name, similar, guard] {
    const QString text = name->text().trimmed();
    similar->clear();
    if (text.isEmpty()) {
      return;
    }
    const auto addLocal = [this, similar, text] {
      for (const Node& node : m_nodes) {
        if (!node.community && namesOf(node.path).last().contains(text, Qt::CaseInsensitive) &&
            similar->findItems(node.path, Qt::MatchExactly).isEmpty()) {
          similar->addItem(node.path);
        }
      }
    };
    if (!m_community) {
      addLocal();
      return;
    }
    m_community(text, [guard, similar, text, addLocal](const QList<cloudlibrary::Group>& groups, const QString&) {
      if (guard == nullptr) {
        return;
      }
      QStringList paths;
      for (const cloudlibrary::Group& group : groups) {
        if (similar->findItems(group.path, Qt::MatchExactly).isEmpty()) {
          similar->addItem(group.path);
          paths << group.path;
        }
      }
      addLocal();
      qInfo().noquote() << QStringLiteral("Group picker: similar to \"%1\": %2")
                               .arg(text, paths.isEmpty() ? QStringLiteral("none") : paths.join(QStringLiteral(", ")));
    });
  });
  connect(name, &QLineEdit::textChanged, &dialog, [name, propose, timer] {
    const QString text = name->text().trimmed();
    propose->setEnabled(!text.isEmpty() && !text.contains(QLatin1Char('/')));
    timer->start();
  });
  connect(similar, &QListWidget::currentItemChanged, &dialog,
          [similar, useSimilar] { useSimilar->setEnabled(similar->currentItem() != nullptr); });
  connect(useSimilar, &QPushButton::clicked, &dialog, [&dialog, similar, &usedSimilar] {
    if (similar->currentItem() != nullptr) {
      usedSimilar = similar->currentItem()->text();
      dialog.accept();
    }
  });
  connect(similar, &QListWidget::itemActivated, &dialog, [&dialog, &usedSimilar](QListWidgetItem* item) {
    usedSimilar = item->text();
    dialog.accept();
  });
  connect(propose, &QPushButton::clicked, &dialog, &QDialog::accept);
  connect(cancel, &QPushButton::clicked, &dialog, &QDialog::reject);
  mac::styleDialog(&dialog);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  QString path = usedSimilar;
  if (path.isEmpty()) {
    path = parentPath.isEmpty() ? name->text().trimmed() : parentPath + QLatin1Char('/') + name->text().trimmed();
    addPath(path, true, false, true);
  }
  m_current = path;
  m_search->clear();
  m_tree->setCurrentItem(nullptr);
  rebuild();
}

} // namespace mitcad
