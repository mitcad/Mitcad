// SPDX-License-Identifier: MIT
#include "DependenciesDialog.hpp"

#include <algorithm>
#include <exception>
#include <utility>

#include <QComboBox>
#include <QDialogButtonBox>
#include <QFont>
#include <QFormLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonDocument>
#include <QKeyCombination>
#include <QKeyEvent>
#include <QLabel>
#include <QPushButton>
#include <QScopedValueRollback>
#include <QSet>
#include <QStringList>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QVBoxLayout>
#include <QtLogging>

#include "DependencyRows.hpp"
#include "DocumentSnapshot.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Icons.hpp"
#include "../framework/ModelBusy.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/PanelTree.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

namespace {

constexpr int kKeyRole = Qt::UserRole;
constexpr int kUsedByRole = Qt::UserRole + 1;   // mitcad#7005
constexpr int kGeometryRole = Qt::UserRole + 2; // a QJsonArray

QString text(const QJsonObject& object, const char* key) {
  return object.value(QLatin1String(key)).toString();
}

bool flag(const QJsonObject& object, const char* key) {
  return object.value(QLatin1String(key)).toBool();
}

// The rows a tree's top level shows, for the log.
QString logged(const QJsonArray& branches, const QJsonObject& nodes) {
  QStringList rows;
  for (const QJsonValue& value : branches) {
    const QJsonObject branch = value.toObject();
    const QJsonObject node = nodes.value(text(branch, "node")).toObject();
    QString row = QStringLiteral("%1 (%2").arg(dependencyNodeLog(node), dependencyReasonText(branch));
    const QString state = dependencyStateText(branch, node);
    if (!state.isEmpty()) {
      row += QStringLiteral(", ") + state;
    }
    rows << row + QLatin1Char(')');
  }
  return rows.join(QStringLiteral(" | "));
}

} // namespace

QJsonObject dependencyTarget(const SelectionItem& item, const QString& component) {
  const auto origin = [&](const QString& plane) {
    QJsonObject of{{QStringLiteral("origin"), plane}};
    if (!component.isEmpty()) {
      of.insert(QStringLiteral("component"), component);
    }
    return of;
  };
  const bool feature = item.owner.startsWith(QLatin1Char('F'));
  switch (item.kind) {
  case SelectKind::Face:
  case SelectKind::Edge:
  case SelectKind::Vertex:
  case SelectKind::Body:
    if (item.owner.isEmpty()) {
      return {};
    }
    return {{QStringLiteral("body"), item.owner}};
  case SelectKind::Profile:
  case SelectKind::SketchCurve:
  case SelectKind::SketchPoint:
  case SelectKind::SketchConstraint:
  case SelectKind::SketchDimension:
  case SelectKind::Sketch:
  case SelectKind::Feature:
    if (!feature) {
      return {};
    }
    return {{QStringLiteral("feature"), item.owner}};
  case SelectKind::Plane:
    if (feature) {
      return {{QStringLiteral("feature"), item.owner}};
    }
    if (item.owner == QStringLiteral("xy") || item.owner == QStringLiteral("xz") ||
        item.owner == QStringLiteral("yz")) {
      return origin(item.owner);
    }
    return {};
  case SelectKind::Axis:
  case SelectKind::Point:
    if (feature) {
      return {{QStringLiteral("feature"), item.owner}};
    }
    return {};
  case SelectKind::Component:
    if (!item.occurrence.isEmpty()) {
      return {{QStringLiteral("occurrence"), item.occurrence}};
    }
    if (item.owner.isEmpty()) {
      return {};
    }
    return {{QStringLiteral("component"), item.owner}};
  case SelectKind::None:
    break;
  }
  return {};
}

QString dependencyNodeText(const QJsonObject& node) {
  const QString kind = text(node, "kind");
  const QString name = text(node, "name");
  const QString component = text(node, "component_name");
  if (kind == QStringLiteral("feature")) {
    // A mount frame's joint origin by the frame in words (mitcad#7050).
    QString row = DocumentSnapshot::Feature::shownName(text(node, "type"), name);
    if (!component.isEmpty()) {
      row = DependenciesDialog::tr("%1 in %2").arg(row, component);
    }
    if (flag(node, "suppressed")) {
      row = DependenciesDialog::tr("%1 (suppressed)").arg(row);
    }
    return row;
  }
  if (kind == QStringLiteral("cam_operation")) {
    const QString setup = text(node, "setup_name");
    const QString row = setup.isEmpty() ? name : DependenciesDialog::tr("%1 in %2").arg(name, setup);
    return flag(node, "suppressed") ? DependenciesDialog::tr("%1 (suppressed)").arg(row) : row;
  }
  if (kind == QStringLiteral("parameter")) {
    const QString expression = text(node, "expression");
    return expression.isEmpty() ? name : DependenciesDialog::tr("%1 = %2").arg(name, expression);
  }
  if (kind == QStringLiteral("component") || kind == QStringLiteral("occurrence")) {
    return name;
  }
  if (kind == QStringLiteral("origin")) {
    const QString plane = text(node, "plane");
    const QString row = plane == QStringLiteral("xz")   ? DependenciesDialog::tr("XZ Plane")
                        : plane == QStringLiteral("yz") ? DependenciesDialog::tr("YZ Plane")
                                                        : DependenciesDialog::tr("XY Plane");
    return component.isEmpty() ? row : DependenciesDialog::tr("%1 of %2").arg(row, component);
  }
  if (kind == QStringLiteral("link")) {
    return DependenciesDialog::tr("Linked file %1").arg(text(node, "file"));
  }
  if (kind == QStringLiteral("assembly")) {
    return DependenciesDialog::tr("Assembly around the design (%1)").arg(text(node, "file"));
  }
  if (kind == QStringLiteral("missing")) {
    return DependenciesDialog::tr("A feature the design no longer has");
  }
  return name;
}

QString dependencyNodeLog(const QJsonObject& node) {
  QJsonObject stored = node;
  stored.remove(QStringLiteral("type")); // what names it in words
  return dependencyNodeText(stored);
}

QString dependencyReasonText(const QJsonObject& branch) {
  const QString reason = text(branch, "reason");
  const QString detail = text(branch, "detail");
  QString row;
  if (reason == QStringLiteral("plane")) {
    row = DependenciesDialog::tr("Sketch plane");
  } else if (reason == QStringLiteral("projection")) {
    row = DependenciesDialog::tr("Projection");
  } else if (reason == QStringLiteral("sketch_projection")) {
    row = DependenciesDialog::tr("Projected sketch");
  } else if (reason == QStringLiteral("profile")) {
    row = DependenciesDialog::tr("Profile");
  } else if (reason == QStringLiteral("path")) {
    row = DependenciesDialog::tr("Path");
  } else if (reason == QStringLiteral("parameter")) {
    row = detail.isEmpty() ? DependenciesDialog::tr("Parameter")
                           : DependenciesDialog::tr("Parameter %1").arg(detail);
  } else if (reason == QStringLiteral("formula")) {
    row = detail.isEmpty() ? DependenciesDialog::tr("Formula") : DependenciesDialog::tr("Formula with %1").arg(detail);
  } else if (reason == QStringLiteral("cut_scope")) {
    row = DependenciesDialog::tr("Cut scope");
  } else if (reason == QStringLiteral("used_at")) {
    row = DependenciesDialog::tr("Geometry at a placement");
  } else if (reason == QStringLiteral("positioning")) {
    row = DependenciesDialog::tr("Positions it");
  } else if (reason == QStringLiteral("pattern")) {
    row = DependenciesDialog::tr("Pattern");
  } else if (reason == QStringLiteral("placement")) {
    row = DependenciesDialog::tr("Placement");
  } else if (reason == QStringLiteral("link")) {
    row = DependenciesDialog::tr("Linked file");
  } else if (reason == QStringLiteral("assembly_projection")) {
    row = DependenciesDialog::tr("Linked to the assembly");
  } else if (const QString cam = camDependencyReason(reason); !cam.isEmpty()) {
    row = cam;
  } else {
    row = DependenciesDialog::tr("Input");
  }
  // Another component's geometry: the placement it is used at.
  const QString at = text(branch, "source_name");
  if (!at.isEmpty()) {
    row = DependenciesDialog::tr("%1 at %2").arg(row, at);
  }
  return row;
}

QString dependencyStateText(const QJsonObject& branch, const QJsonObject& node) {
  QStringList states;
  const QString state = text(branch, "state");
  if (state == QStringLiteral("lost")) {
    states << DependenciesDialog::tr("Source is gone");
  } else if (state == QStringLiteral("stale")) {
    states << DependenciesDialog::tr("No longer matches its source");
  } else if (state == QStringLiteral("broken") || flag(node, "broken")) {
    states << DependenciesDialog::tr("Missing");
  }
  if (text(node, "status") == QStringLiteral("error")) {
    const QString message = text(node, "message");
    states << (message.isEmpty() ? DependenciesDialog::tr("Fails")
                                 : DependenciesDialog::tr("Fails: %1").arg(modelMessage(message)));
  }
  if (flag(node, "external")) {
    states << DependenciesDialog::tr("External");
  }
  if (flag(branch, "cycle")) {
    states << DependenciesDialog::tr("Circular: leads back to an object above");
  } else if (flag(branch, "repeat")) {
    states << DependenciesDialog::tr("Also listed above");
  }
  return states.join(QStringLiteral("; "));
}

QString dependencyEffectText(const QJsonObject& item) {
  const QString trial = text(item, "trial");
  QStringList effects;
  if (trial == QStringLiteral("new_error")) {
    const QString message = text(item, "message");
    effects << (message.isEmpty() ? DependenciesDialog::tr("Fails with the change")
                                  : DependenciesDialog::tr("Fails with the change: %1").arg(modelMessage(message)));
  }
  if (flag(item, "loses_input")) {
    effects << DependenciesDialog::tr("Loses an input");
  }
  if (flag(item, "failing_now")) {
    effects << DependenciesDialog::tr("Fails now");
  }
  if (trial == QStringLiteral("ok")) {
    effects << DependenciesDialog::tr("Built in the preview");
  } else if (trial == QStringLiteral("unevaluated")) {
    effects << DependenciesDialog::tr("Not evaluated in the preview");
  }
  if (effects.isEmpty()) {
    effects << DependenciesDialog::tr("May change");
  }
  return effects.join(QStringLiteral("; "));
}

DependenciesDialog::DependenciesDialog(DependencySource source, const QJsonObject& of, QWidget* parent)
    : QDialog(parent), m_source(std::move(source)), m_of(of) {
  showTitle();
  setObjectName(QStringLiteral("dependencies"));
  setModal(false); // the view is navigated beside it (mitcad#6964)
  auto* layout = new QVBoxLayout(this);
  m_summary = new QLabel;
  m_summary->setObjectName(QStringLiteral("dependenciesSummary"));
  m_summary->setWordWrap(true);
  m_summary->setTextInteractionFlags(Qt::TextSelectableByMouse);
  layout->addWidget(m_summary);
  m_tree = new QTreeWidget;
  panel::setCompactIndentation(m_tree, panel::Indent::Tree);
  m_tree->setObjectName(QStringLiteral("dependenciesTree"));
  m_tree->setAccessibleName(tr("Dependencies"));
  m_tree->setColumnCount(3);
  m_tree->setHeaderLabels({tr("Object"), tr("Dependency"), tr("State")});
  m_tree->setUniformRowHeights(true);
  m_tree->setSelectionMode(QAbstractItemView::SingleSelection);
  m_tree->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_tree->header()->setStretchLastSection(true);
  layout->addWidget(m_tree, 2);
  auto* form = new QFormLayout;
  m_whatIf = new QComboBox;
  m_whatIf->setObjectName(QStringLiteral("dependenciesWhatIf"));
  m_whatIf->setAccessibleName(tr("What If"));
  m_whatIf->setToolTip(tr("What a change of the object may affect, before it is made"));
  m_whatIf->addItems({tr("No Change"), tr("Edit It"), tr("Delete It")});
  form->addRow(tr("What If"), m_whatIf);
  layout->addLayout(form);
  m_impactSummary = new QLabel;
  m_impactSummary->setObjectName(QStringLiteral("dependenciesImpactSummary"));
  m_impactSummary->setWordWrap(true);
  m_impactSummary->hide();
  layout->addWidget(m_impactSummary);
  m_impact = new QTreeWidget;
  panel::setCompactIndentation(m_impact, panel::Indent::Flat);
  m_impact->setObjectName(QStringLiteral("dependenciesImpact"));
  m_impact->setAccessibleName(tr("Affected Objects"));
  m_impact->setColumnCount(3);
  m_impact->setHeaderLabels({tr("Object"), tr("Effect"), tr("Reached Through")});
  m_impact->setRootIsDecorated(false);
  m_impact->setUniformRowHeights(true);
  m_impact->setSelectionMode(QAbstractItemView::SingleSelection);
  m_impact->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_impact->header()->setStretchLastSection(true);
  m_impact->hide();
  layout->addWidget(m_impact, 1);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close);
  m_show = buttons->addButton(tr("Show Dependencies"), QDialogButtonBox::ActionRole);
  // View › Fit on the chosen row's object (mitcad#6964): that command's
  // label, icon and keys.
  m_fit = buttons->addButton(tr("Fit"), QDialogButtonBox::ActionRole);
  m_fit->setObjectName(QStringLiteral("dependenciesFit"));
  m_fit->setIcon(themeIcon(QStringLiteral("fit")));
  m_browser = buttons->addButton(tr("Find in Browser"), QDialogButtonBox::ActionRole);
  m_timeline = buttons->addButton(tr("Find in Timeline"), QDialogButtonBox::ActionRole);
  m_edit = buttons->addButton(tr("Edit"), QDialogButtonBox::ActionRole);
  for (QPushButton* button : {m_show, m_fit, m_browser, m_timeline, m_edit}) {
    button->setAutoDefault(false);
  }
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  connect(m_show, &QPushButton::clicked, this, [this] { showChosen(); });
  connect(m_fit, &QPushButton::clicked, this, [this] { fitChosen(); });
  connect(m_browser, &QPushButton::clicked, this, [this] { findChosenInBrowser(); });
  connect(m_timeline, &QPushButton::clicked, this, [this] { findChosenInTimeline(); });
  connect(m_edit, &QPushButton::clicked, this, [this] { editChosen(); });
  layout->addWidget(buttons);
  connect(m_tree, &QTreeWidget::currentItemChanged, this, [this] { chosenChanged(); });
  connect(m_impact, &QTreeWidget::currentItemChanged, this, [this] {
    if (const QTreeWidgetItem* item = m_impact->currentItem(); item != nullptr) {
      chooseNode(item->data(0, kKeyRole).toString());
    }
  });
  connect(m_tree, &QTreeWidget::itemClicked, this, [this](QTreeWidgetItem* item) { rowClicked(item); });
  connect(m_impact, &QTreeWidget::itemClicked, this, [this](QTreeWidgetItem* item) { rowClicked(item); });
  connect(m_tree, &QTreeWidget::itemDoubleClicked, this, [this] { showChosen(); });
  connect(m_whatIf, &QComboBox::currentIndexChanged, this, [this] { refreshImpact(); });
  refresh();
}

void DependenciesDialog::done(int result) {
  clearHighlight();
  QDialog::done(result);
}

bool DependenciesDialog::isFitKey(const QKeyEvent* key) const {
  if (!m_source.fitKeys || key->key() == Qt::Key_unknown || key->key() == 0) {
    return false;
  }
  Qt::KeyboardModifiers modifiers = key->modifiers();
  modifiers.setFlag(Qt::KeypadModifier, false);
  const QKeySequence pressed(QKeyCombination(modifiers, static_cast<Qt::Key>(key->key())));
  const QList<QKeySequence> keys = m_source.fitKeys();
  return std::any_of(keys.begin(), keys.end(), [&pressed](const QKeySequence& one) { return one == pressed; });
}

bool DependenciesDialog::event(QEvent* event) {
  // Back from the main window, where the drawing that held Fit back may be
  // closed by now (mitcad#7124).
  if (event->type() == QEvent::WindowActivate && m_fitAsked.isEmpty() && !chosenKey().isEmpty()) {
    chosenChanged();
  }
  // Taken before any shortcut: on macOS the menu bar's Fit would take the
  // key also from this window and frame the selection.
  if (event->type() == QEvent::ShortcutOverride && isFitKey(static_cast<QKeyEvent*>(event))) {
    event->accept();
    return true;
  }
  return QDialog::event(event);
}

void DependenciesDialog::keyPressEvent(QKeyEvent* event) {
  if (isFitKey(event)) {
    fitChosen();
    event->accept();
    return;
  }
  QDialog::keyPressEvent(event);
}

QSize DependenciesDialog::sizeHint() const { return QDialog::sizeHint().expandedTo(QSize(720, 520)); }

QString DependenciesDialog::summary() const { return m_summary->text(); }

void DependenciesDialog::showOf(const QJsonObject& of) {
  m_of = of;
  refresh();
}

void DependenciesDialog::designChanged() {
  if (m_refreshing) {
    return;
  }
  m_refreshing = true;
  qDebug().noquote() << QStringLiteral("Dependencies refreshed: the design changed");
  const QScopedValueRollback<bool> listing(m_listing, true);
  const QString chosen = chosenKey();
  const QStringList path = rowPath(m_tree->currentItem());
  // A copy: refresh clears m_name before it reads what was shown.
  const QString shown = m_name;
  // The branches the user opened stay open (mitcad#6964: the design is
  // worked on beside the window).
  QSet<QString> open;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if ((*it)->isExpanded()) {
      open.insert(rowPath(*it).join(QLatin1Char('\t')));
    }
  }
  refresh(shown);
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if (open.contains(rowPath(*it).join(QLatin1Char('\t')))) {
      (*it)->setExpanded(true);
    }
  }
  // The row chosen before, else the first of its object while it is still
  // listed; else the shown object stays chosen, as refresh chose it.
  if (!chosen.isEmpty() && !chooseRow(path)) {
    chooseNode(chosen);
  }
  m_refreshing = false;
}

void DependenciesDialog::setImpact(int change) { m_whatIf->setCurrentIndex(change); }

QString DependenciesDialog::chosenKey() const {
  const QTreeWidgetItem* item = m_tree->currentItem();
  return item != nullptr ? item->data(0, kKeyRole).toString() : QString();
}

bool DependenciesDialog::chooseNode(const QString& key) {
  if (key.isEmpty()) {
    return false;
  }
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if ((*it)->data(0, kKeyRole).toString() == key) {
      choose(*it);
      return true;
    }
  }
  return false;
}

void DependenciesDialog::choose(QTreeWidgetItem* item) {
  for (QTreeWidgetItem* up = item->parent(); up != nullptr; up = up->parent()) {
    up->setExpanded(true);
  }
  m_tree->setCurrentItem(item);
  m_tree->scrollToItem(item);
}

QStringList DependenciesDialog::rowPath(QTreeWidgetItem* item) {
  QStringList path;
  for (QTreeWidgetItem* up = item; up != nullptr; up = up->parent()) {
    path.prepend(up->data(0, kKeyRole).toString() + QLatin1Char('\n') + up->text(1));
    if (up->parent() == nullptr && up->treeWidget() != nullptr) {
      // Made From, the shown object or Used By.
      path.prepend(QString::number(up->treeWidget()->indexOfTopLevelItem(up)));
    }
  }
  return path;
}

bool DependenciesDialog::chooseRow(const QStringList& path) {
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if (rowPath(*it) == path) {
      choose(*it);
      return true;
    }
  }
  return false;
}

DependencyRow DependenciesDialog::chosenRow() const {
  const QTreeWidgetItem* item = m_tree->currentItem();
  if (item == nullptr) {
    return {};
  }
  const QString key = item->data(0, kKeyRole).toString();
  return {key, m_nodes.value(key).toObject(), item->data(0, kUsedByRole).toString(),
          item->data(0, kGeometryRole).toJsonArray()};
}

void DependenciesDialog::setRowIcon(QTreeWidgetItem* item, const QJsonObject& node) const {
  const QString icon = m_source.icon ? m_source.icon(node) : QString();
  if (!icon.isEmpty()) {
    item->setIcon(0, themeIcon(icon));
  }
}

void DependenciesDialog::rowClicked(const QTreeWidgetItem* item) {
  const QString key = item != nullptr ? item->data(0, kKeyRole).toString() : QString();
  const QJsonObject node = m_nodes.value(key).toObject();
  if (isCamDependency(node) && m_source.findInBrowser) {
    m_source.findInBrowser(key, node);
  }
}

QTreeWidgetItem* DependenciesDialog::addBranch(QTreeWidgetItem* under, const QJsonObject& branch) {
  const QString key = text(branch, "node");
  const QJsonObject node = m_nodes.value(key).toObject();
  const QString state = dependencyStateText(branch, node);
  auto* item = new QTreeWidgetItem(under, {dependencyNodeText(node), dependencyReasonText(branch), state});
  item->setData(0, kKeyRole, key);
  item->setData(0, kUsedByRole, text(branch, "used_by"));
  item->setData(0, kGeometryRole, branch.value(QStringLiteral("geometry")).toArray());
  setRowIcon(item, node);
  item->setToolTip(0, item->text(0));
  item->setToolTip(2, state);
  for (const QJsonValue& value : branch.value(QStringLiteral("branches")).toArray()) {
    addBranch(item, value.toObject());
  }
  return item;
}

void DependenciesDialog::showTitle() {
  // The object the window was opened for, never the row chosen in its list.
  setWindowTitle(m_name.isEmpty() ? tr("Dependencies") : tr("Dependencies of %1").arg(m_name));
}

void DependenciesDialog::refresh(const QString& shownBefore) {
  const QScopedValueRollback<bool> listing(m_listing, true);
  clearHighlight();
  m_fitAsked.clear();
  m_tree->clear();
  m_nodes = {};
  m_name.clear();
  if (!m_source.query || m_of.isEmpty()) {
    showTitle();
    return;
  }
  QJsonObject answer;
  try {
    answer = m_source.query(
        {{QStringLiteral("query"), QStringLiteral("dependencies")}, {QStringLiteral("of"), m_of}});
  } catch (const ModelBusy&) {
    m_summary->setText(tr("Could not list the dependencies while the design is computing. Try again when it is done."));
    m_name = shownBefore; // what the next change of the design reads again
    showTitle();
    qDebug().noquote() << QStringLiteral("Dependencies failed: the design is computing");
    refreshImpact();
    chosenChanged();
    return;
  } catch (const std::exception& error) {
    // Listed before the design changed (an Undo took it away,
    // mitcad#5799): it is gone, and so are its rows.
    m_summary->setText(shownBefore.isEmpty()
                           ? tr("Could not list the dependencies: %1").arg(modelMessage(error.what()))
                           : tr("%1 is no longer in the design.").arg(shownBefore));
    m_name = shownBefore;
    showTitle();
    qDebug().noquote() << QStringLiteral("Dependencies failed: %1").arg(logname::text(QString::fromUtf8(error.what())));
    refreshImpact();
    chosenChanged(); // no row: the buttons have nothing to go to
    return;
  }
  m_nodes = answer.value(QStringLiteral("nodes")).toObject();
  // The selection: its object, or the component and its features.
  const QJsonArray of = answer.value(QStringLiteral("of")).toArray();
  QString selectedKey = of.isEmpty() ? QString() : of.first().toString();
  for (const QJsonValue& key : of) {
    if (key.toString().startsWith(QStringLiteral("component:"))) {
      selectedKey = key.toString();
    }
  }
  m_name = dependencyNodeText(m_nodes.value(selectedKey).toObject());
  showTitle();
  const QJsonArray parents = answer.value(QStringLiteral("parents")).toArray();
  const QJsonArray children = answer.value(QStringLiteral("children")).toArray();
  // Made from above the selection, used by below it.
  auto* made = new QTreeWidgetItem(m_tree, {tr("Made From (%1)").arg(parents.size())});
  for (const QJsonValue& value : parents) {
    addBranch(made, value.toObject());
  }
  auto* selected = new QTreeWidgetItem(m_tree, {m_name});
  selected->setData(0, kKeyRole, selectedKey);
  setRowIcon(selected, m_nodes.value(selectedKey).toObject());
  QFont bold = selected->font(0);
  bold.setBold(true);
  selected->setFont(0, bold);
  const QString selectedState = dependencyStateText({}, m_nodes.value(selectedKey).toObject());
  selected->setText(2, selectedState);
  auto* used = new QTreeWidgetItem(m_tree, {tr("Used By (%1)").arg(children.size())});
  for (const QJsonValue& value : children) {
    addBranch(used, value.toObject());
  }
  made->setExpanded(true);
  used->setExpanded(true);
  m_tree->resizeColumnToContents(0);
  m_tree->resizeColumnToContents(1);
  QString summary = tr("%1 is made from %n object(s)", "", static_cast<int>(parents.size())).arg(m_name);
  summary += QLatin1Char(' ') + tr("and used by %n.", "", static_cast<int>(children.size()));
  if (answer.value(QStringLiteral("truncated")).toBool()) {
    summary += QLatin1Char(' ') + tr("Not every path is listed: there are too many.");
  }
  m_summary->setText(summary);
  qDebug().noquote() << QStringLiteral("Dependencies of %1: %2 parent(s), %3 child(ren): parents %4; children %5")
                            .arg(dependencyNodeLog(m_nodes.value(selectedKey).toObject()))
                            .arg(parents.size())
                            .arg(children.size())
                            .arg(logged(parents, m_nodes), logged(children, m_nodes));
  m_tree->setCurrentItem(selected);
  refreshImpact();
  chosenChanged();
}

void DependenciesDialog::refreshImpact() {
  m_impact->clear();
  const int change = m_whatIf->currentIndex();
  const bool shown = change > 0 && m_source.query && !m_of.isEmpty();
  m_impact->setVisible(shown);
  m_impactSummary->setVisible(shown);
  if (!shown) {
    return;
  }
  const QString kind = change == 2 ? QStringLiteral("delete") : QStringLiteral("edit");
  QJsonObject answer;
  try {
    answer = m_source.query({{QStringLiteral("query"), QStringLiteral("dependencies")},
                             {QStringLiteral("of"), m_of},
                             {QStringLiteral("direction"), QStringLiteral("children")},
                             {QStringLiteral("impact"), kind}});
  } catch (const ModelBusy&) {
    m_impactSummary->setText(tr("Could not list what it affects while the design is computing."));
    qDebug().noquote() << QStringLiteral("Dependencies failed: the design is computing");
    return;
  } catch (const std::exception& error) {
    m_impactSummary->setText(tr("Could not list what it affects: %1").arg(modelMessage(error.what())));
    qDebug().noquote() << QStringLiteral("Dependencies failed: %1").arg(logname::text(QString::fromUtf8(error.what())));
    return;
  }
  const QJsonObject nodes = answer.value(QStringLiteral("nodes")).toObject();
  const QJsonObject impact = answer.value(QStringLiteral("impact")).toObject();
  const QJsonArray items = impact.value(QStringLiteral("items")).toArray();
  const QJsonArray components = impact.value(QStringLiteral("components")).toArray();
  QStringList componentNames;
  for (const QJsonValue& value : components) {
    componentNames << text(value.toObject(), "name");
  }
  QStringList rows;
  int failing = 0;
  for (const QJsonValue& value : items) {
    const QJsonObject item = value.toObject();
    const QString key = text(item, "node");
    QStringList via;
    for (const QJsonValue& step : item.value(QStringLiteral("via")).toArray()) {
      via << dependencyNodeText(nodes.value(step.toString()).toObject());
    }
    const QString name = dependencyNodeText(nodes.value(key).toObject());
    const QString effect = dependencyEffectText(item);
    auto* row = new QTreeWidgetItem(
        m_impact, {name, effect, via.isEmpty() ? tr("Directly") : via.join(QStringLiteral(" › "))});
    row->setData(0, kKeyRole, key);
    setRowIcon(row, nodes.value(key).toObject());
    row->setToolTip(1, effect);
    rows << QStringLiteral("%1: %2").arg(dependencyNodeLog(nodes.value(key).toObject()), effect);
    if (text(item, "trial") == QStringLiteral("new_error")) {
      ++failing;
    }
  }
  m_impact->resizeColumnToContents(0);
  m_impact->resizeColumnToContents(1);
  QString summary =
      change == 2 ? tr("Deleting it affects %n object(s)", "", static_cast<int>(items.size()))
                  : tr("Editing it may change %n object(s)", "", static_cast<int>(items.size()));
  if (!componentNames.isEmpty()) {
    summary += QLatin1Char(' ') + tr("in %1.").arg(componentNames.join(QStringLiteral(", ")));
  } else {
    summary += QLatin1Char('.');
  }
  // A path is no result: only a preview's evaluation tells a failure.
  if (impact.value(QStringLiteral("tried")).toBool()) {
    summary += QLatin1Char(' ') + tr("The open preview fails %n of them that build now.", "", failing);
  } else if (!items.isEmpty()) {
    summary += QLatin1Char(' ') + tr("Whether they still build is known only once the change is made.");
  }
  m_impactSummary->setText(summary);
  qDebug().noquote() << QStringLiteral("Dependencies impact %1: %2 item(s) in %3 component(s): %4")
                            .arg(kind)
                            .arg(items.size())
                            .arg(components.size())
                            .arg(rows.join(QStringLiteral("; ")));
}

void DependenciesDialog::chosenChanged() {
  const DependencyRow row = chosenRow();
  const QString& key = row.key;
  const QJsonObject& node = row.node;
  const QString kind = text(node, "kind");
  const bool feature = kind == QStringLiteral("feature");
  const bool cam = isCamDependency(node);
  m_show->setEnabled(!key.isEmpty());
  // Asked once for a chosen node: the answer makes its shape.
  if (key.isEmpty()) {
    m_fit->setEnabled(false);
  } else if (key != m_fitAsked) {
    m_fit->setEnabled(m_source.fit && m_source.canFit && m_source.canFit(key, node));
  }
  // Held back by an open drawing: asked again once that may be closed.
  m_fitAsked = !m_fit->isEnabledTo(this) && drawingOpen() ? QString() : key;
  m_browser->setEnabled(static_cast<bool>(m_source.findInBrowser) &&
                        (feature || cam || kind == QStringLiteral("component") ||
                         kind == QStringLiteral("occurrence")));
  m_timeline->setEnabled(static_cast<bool>(m_source.findInTimeline) && feature);
  m_edit->setEnabled(static_cast<bool>(m_source.edit) && (feature || cam));
  explainButtons(key, kind);
  // The same object can be used for different geometry in two rows
  // (mitcad#7005): two highlights.
  const QString highlighted =
      row.geometry.isEmpty()
          ? key
          : key + QLatin1Char('\n') + row.usedBy + QLatin1Char('\n') +
                QString::fromUtf8(QJsonDocument(row.geometry).toJson(QJsonDocument::Compact));
  if (highlighted == m_highlighted) {
    return;
  }
  clearHighlight();
  if (key.isEmpty() || !m_source.highlight) {
    return;
  }
  m_highlighted = highlighted;
  const ShownGeometry shown = m_source.highlight(row);
  qDebug().noquote() << QStringLiteral("Dependencies highlight %1: %2 faces, %3 edges")
                            .arg(dependencyNodeLog(node))
                            .arg(shown.faces)
                            .arg(shown.edges);
  if (!m_listing && m_source.frame) {
    const QString moved = m_source.frame();
    qDebug().noquote() << QStringLiteral("Dependencies view %1: %2").arg(dependencyNodeLog(node), moved);
  }
}

bool DependenciesDialog::drawingOpen() const { return m_source.drawingOpen && m_source.drawingOpen(); }

void DependenciesDialog::explainButtons(const QString& key, const QString& kind) {
  // "Edit: the chosen object is not a feature", as a command's tooltip
  // gives its own reason (CommandRegistry::updateEnabled).
  const auto explain = [this](QPushButton* button, const QString& name, const QString& tip, const QString& reason) {
    button->setToolTip(button->isEnabledTo(this) ? tip : QStringLiteral("%1: %2").arg(name, reason));
  };
  const QString noObject = tr("no object is chosen"); // no row, or a group's (Made From)
  // The window was opened without what the button calls.
  const QString unavailable = QCoreApplication::translate("mitcad::MainWindow", "not available now");
  // Why the chosen object is not what a button takes; a missing feature's
  // row calls it a feature, so it is not told that it is none.
  const auto notTaken = [&](bool offered, const QString& other) -> QString {
    if (key.isEmpty()) {
      return noObject;
    }
    if (!offered) {
      return unavailable;
    }
    return kind == QStringLiteral("missing") ? tr("the design no longer has the chosen feature") : other;
  };
  explain(m_show, tr("Show Dependencies"), tr("Show what the chosen object is made from and what is made from it"),
          noObject);
  const QList<QKeySequence> fitKeys = m_source.fitKeys ? m_source.fitKeys() : QList<QKeySequence>();
  const QString fitKey = fitKeys.isEmpty() ? QString() : fitKeys.first().toString(QKeySequence::NativeText);
  explain(m_fit, tr("Fit"),
          fitKey.isEmpty() ? tr("Fit the view to the chosen object")
                           : tr("Fit the view to the chosen object (%1)").arg(fitKey),
          notTaken(m_source.fit && m_source.canFit, drawingOpen() ? tr("a drawing covers the 3D view")
                                                                  : tr("the chosen object has nothing in the view")));
  explain(m_browser, tr("Find in Browser"), QString(),
          notTaken(static_cast<bool>(m_source.findInBrowser),
                   tr("the chosen object is not a feature or a component")));
  const QString noFeature = tr("the chosen object is not a feature");
  explain(m_timeline, tr("Find in Timeline"), QString(),
          notTaken(static_cast<bool>(m_source.findInTimeline), noFeature));
  explain(m_edit, tr("Edit"),
          kind == QStringLiteral("cam_setup")       ? tr("Close this window and edit the chosen setup")
          : kind == QStringLiteral("cam_operation") ? tr("Close this window and edit the chosen operation")
                                                    : tr("Close this window and edit the chosen feature"),
          notTaken(static_cast<bool>(m_source.edit), noFeature));
}

void DependenciesDialog::clearHighlight() {
  if (m_highlighted.isEmpty()) {
    return;
  }
  m_highlighted.clear();
  if (m_source.highlight) {
    m_source.highlight(DependencyRow());
  }
  qDebug().noquote() << QStringLiteral("Dependencies highlight cleared");
}

void DependenciesDialog::findChosenInBrowser() {
  const QString key = chosenKey();
  if (key.isEmpty() || !m_source.findInBrowser) {
    return;
  }
  const QJsonObject node = m_nodes.value(key).toObject();
  if (!m_source.findInBrowser(key, node)) {
    m_summary->setText(tr("%1 has nothing in the Browser.").arg(dependencyNodeText(node)));
  }
}

void DependenciesDialog::findChosenInTimeline() {
  const QString key = chosenKey();
  if (key.isEmpty() || !m_source.findInTimeline) {
    return;
  }
  const QJsonObject node = m_nodes.value(key).toObject();
  if (!m_source.findInTimeline(key, node)) {
    m_summary->setText(tr("%1 has nothing in the Timeline.").arg(dependencyNodeText(node)));
  }
}

void DependenciesDialog::fitChosen() {
  if (!m_fit->isEnabled()) {
    return;
  }
  const QString key = chosenKey();
  const QJsonObject node = m_nodes.value(key).toObject();
  const QString name = dependencyNodeText(node);
  if (m_source.fit(key, node)) {
    qDebug().noquote() << QStringLiteral("Dependencies fit %1").arg(name);
    return;
  }
  // Gone from the view since the row was chosen.
  qDebug().noquote() << QStringLiteral("Dependencies fit %1: nothing to show").arg(name);
  m_summary->setText(tr("%1 has nothing in the view.").arg(name));
}

void DependenciesDialog::editChosen() {
  const QString key = chosenKey();
  const QJsonObject node = m_nodes.value(key).toObject();
  const bool editable = text(node, "kind") == QStringLiteral("feature") || isCamDependency(node);
  if (key.isEmpty() || !m_source.edit || !editable) {
    return;
  }
  m_editKey = key;
  accept();
}

void DependenciesDialog::showChosen() {
  const QString key = chosenKey();
  if (key.isEmpty()) {
    return;
  }
  showOf({{QStringLiteral("node"), key}});
}

DependenciesDialog* openDependencies(QWidget* parent, const DependencySource& source, const QJsonObject& of) {
  if (!source.query || of.isEmpty()) {
    return nullptr;
  }
  qDebug().noquote() << QStringLiteral("Dependencies opened");
  auto* dialog = new DependenciesDialog(source, of, parent);
  dialog->setAttribute(Qt::WA_DeleteOnClose);
  QObject::connect(dialog, &QDialog::finished, dialog, [dialog, edit = source.edit] {
    qDebug().noquote() << QStringLiteral("Dependencies closed");
    if (!dialog->editKey().isEmpty() && edit) {
      edit(dialog->editKey(), dialog->editNode());
    }
  });
  showDialog(dialog);
  return dialog;
}

} // namespace mitcad
