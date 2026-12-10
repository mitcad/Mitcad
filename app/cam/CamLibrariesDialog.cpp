// SPDX-License-Identifier: MIT
#include "CamLibrariesDialog.hpp"

#include "CamMachinesShared.hpp"
#include "CamToolLibraryDialog.hpp"
#include "../framework/PanelTree.hpp"

#include <algorithm>
#include <exception>
#include <utility>

#include <QComboBox>
#include <QDebug>
#include <QDesktopServices>
#include <QDialogButtonBox>
#include <QDir>
#include <QFont>
#include <QHBoxLayout>
#include <QHash>
#include <QHeaderView>
#include <QJsonArray>
#include <QLabel>
#include <QPainter>
#include <QPainterPath>
#include <QPushButton>
#include <QSplitter>
#include <QStackedWidget>
#include <QTabWidget>
#include <QTreeWidget>
#include <QUrl>
#include <QVBoxLayout>

namespace mitcad {

using namespace cammachines;

// A holder's revolved outline (`profile`: `[r, h]` from the nose up to the
// gauge line), drawn as its section, the nose down.
class CamHolderPicture : public QWidget {
public:
  explicit CamHolderPicture(QWidget* parent = nullptr) : QWidget(parent) {
    setObjectName(QStringLiteral("camHolderPicture"));
    setMinimumSize(160, 200);
  }
  void setProfile(const QJsonArray& profile) {
    m_profile = profile;
    update();
  }

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    if (m_profile.size() < 2) {
      return;
    }
    double r = 0.0;
    double h = 0.0;
    for (const QJsonValue& v : m_profile) {
      r = std::max(r, v.toArray().at(0).toDouble());
      h = std::max(h, v.toArray().at(1).toDouble());
    }
    if (r <= 0.0 || h <= 0.0) {
      return;
    }
    const double margin = 10.0;
    const double scale = std::min((width() - 2 * margin) / (2 * r), (height() - 2 * margin) / h);
    const QPointF base(width() / 2.0, height() - margin);
    QPainterPath path;
    // Up the right side, back down the left.
    for (int k = 0; k < m_profile.size(); ++k) {
      const QJsonArray p = m_profile.at(k).toArray();
      const QPointF q = base + QPointF(p.at(0).toDouble() * scale, -p.at(1).toDouble() * scale);
      k == 0 ? path.moveTo(q) : path.lineTo(q);
    }
    for (int k = static_cast<int>(m_profile.size()) - 1; k >= 0; --k) {
      const QJsonArray p = m_profile.at(k).toArray();
      path.lineTo(base + QPointF(-p.at(0).toDouble() * scale, -p.at(1).toDouble() * scale));
    }
    path.closeSubpath();
    painter.setPen(QPen(palette().color(QPalette::WindowText), 1.0));
    painter.setBrush(palette().color(QPalette::Mid));
    painter.drawPath(path);
  }

private:
  QJsonArray m_profile;
};

namespace {

QString tabName(CamLibrariesDialog::Tab tab) {
  switch (tab) {
  case CamLibrariesDialog::Tab::Tools:
    return QStringLiteral("tools");
  case CamLibrariesDialog::Tab::Machines:
    return QStringLiteral("machines");
  case CamLibrariesDialog::Tab::Holders:
    return QStringLiteral("holders");
  }
  return QString();
}

} // namespace

CamLibrariesDialog::CamLibrariesDialog(CamMachinesDialog::Host host, Tab tab, QWidget* parent)
    : QDialog(parent), m_host(std::move(host)) {
  setObjectName(QStringLiteral("camLibrariesDialog"));
  setWindowTitle(tr("Libraries"));
  auto* layout = new QVBoxLayout(this);
  m_tabs = new QTabWidget;
  m_tabs->setObjectName(QStringLiteral("camLibrariesTabs"));
  layout->addWidget(m_tabs, 1);

  // Tools: the Tool Library.
  m_tools = new CamToolLibraryDialog(m_host);
  m_tools->embedInLibraries();
  m_tabs->addTab(m_tools, tr("Tools"));

  // Machines: the design's or a library's, as the source list says.
  auto* machinesPage = new QWidget;
  auto* machines = new QVBoxLayout(machinesPage);
  auto* sourceRow = new QHBoxLayout;
  auto* sourceLabel = new QLabel(tr("Machines in:"));
  m_source = new QComboBox;
  m_source->setObjectName(QStringLiteral("camMachineSource"));
  m_source->setToolTip(tr("Your machine library, the project's, or the machines copied into this design"));
  if (m_host.design) {
    m_source->addItem(tr("This design"), QString());
  }
  m_source->addItem(tr("My library"), QStringLiteral("user"));
  if (!m_host.projectFolder.isEmpty()) {
    m_source->addItem(tr("This project"), QStringLiteral("project"));
  }
  // The library asked for (Machine Library…: yours), else the design's.
  m_source->setCurrentIndex(std::max(0, m_source->findData(m_host.library)));
  m_host.library.clear();
  sourceLabel->setBuddy(m_source);
  sourceRow->addWidget(sourceLabel);
  sourceRow->addWidget(m_source);
  sourceRow->addStretch(1);
  machines->addLayout(sourceRow);
  m_machineStack = new QStackedWidget;
  machines->addWidget(m_machineStack, 1);
  CamMachinesDialog::Host library = m_host;
  library.library = QStringLiteral("user");
  m_libraryMachines = new CamMachinesDialog(library);
  m_libraryMachines->embedInLibraries();
  m_machineStack->addWidget(m_libraryMachines);
  connect(m_libraryMachines, &CamMachinesDialog::toolsWanted, this, &CamLibrariesDialog::showTools);
  if (m_host.design) {
    CamMachinesDialog::Host design = m_host;
    design.library.clear();
    m_designMachines = new CamMachinesDialog(design);
    m_designMachines->embedInLibraries();
    m_machineStack->addWidget(m_designMachines);
    connect(m_designMachines, &CamMachinesDialog::toolsWanted, this, &CamLibrariesDialog::showTools);
  }
  connect(m_source, &QComboBox::currentIndexChanged, this, [this] { showMachineSource(); });
  m_tabs->addTab(machinesPage, tr("Machines"));

  // Holders: yours, then the holder library's by taper.
  auto* holdersPage = new QWidget;
  auto* holders = new QHBoxLayout(holdersPage);
  auto* split = new QSplitter(Qt::Horizontal);
  split->setChildrenCollapsible(false);
  holders->addWidget(split);
  m_holders = new QTreeWidget;
  m_holders->setObjectName(QStringLiteral("camHolderTree"));
  panel::setCompactIndentation(m_holders, panel::Indent::GroupedList);
  m_holders->setHeaderHidden(true);
  split->addWidget(m_holders);
  auto* detailsWidget = new QWidget;
  auto* details = new QVBoxLayout(detailsWidget);
  m_holderDetails = new QLabel;
  m_holderDetails->setObjectName(QStringLiteral("camHolderDetails"));
  m_holderDetails->setWordWrap(true);
  m_holderDetails->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  details->addWidget(m_holderDetails);
  m_holderPicture = new CamHolderPicture;
  details->addWidget(m_holderPicture, 1);
  auto* hint = new QLabel(tr("To add a holder of your own, right-click a holder body in a design and choose Save as "
                             "Holder…. A tool's holder is picked in its Edit Tool."));
  hint->setWordWrap(true);
  details->addWidget(hint);
  auto* openFolder = new QPushButton(tr("Open Holders Folder"));
  openFolder->setObjectName(QStringLiteral("camOpenHoldersFolder"));
  openFolder->setToolTip(tr("Your holders' files, in your library"));
  openFolder->setAutoDefault(false);
  connect(openFolder, &QPushButton::clicked, this, [this] {
    const QString folder = text(m_holderLibrary, "own_folder");
    if (folder.isEmpty()) {
      return;
    }
    QDir().mkpath(folder);
    qInfo().noquote() << QStringLiteral("CAM holders folder opened: %1").arg(folder);
    QDesktopServices::openUrl(QUrl::fromLocalFile(folder));
  });
  details->addWidget(openFolder, 0, Qt::AlignLeft);
  split->addWidget(detailsWidget);
  split->setStretchFactor(0, 1);
  split->setStretchFactor(1, 2);
  connect(m_holders, &QTreeWidget::currentItemChanged, this, [this] { showHolder(); });
  m_tabs->addTab(holdersPage, tr("Holders"));
  fillHolders();
  openFolder->setEnabled(!text(m_holderLibrary, "own_folder").isEmpty());

  auto* close = new QDialogButtonBox(QDialogButtonBox::Close);
  close->button(QDialogButtonBox::Close)->setAutoDefault(false);
  connect(close, &QDialogButtonBox::rejected, this, &QDialog::reject);
  layout->addWidget(close);

  // A tab shows what the others changed (a machine's tools, a crib).
  connect(m_tabs, &QTabWidget::currentChanged, this, [this](int index) {
    qInfo().noquote() << QStringLiteral("CAM libraries tab: %1")
                             .arg(tabName(index == 0 ? Tab::Tools : index == 1 ? Tab::Machines : Tab::Holders));
    if (index == 0) {
      m_tools->refresh();
    } else if (index == 1) {
      if (auto* machines = qobject_cast<CamMachinesDialog*>(m_machineStack->currentWidget())) {
        machines->refresh();
      }
    }
  });
  showMachineSource();
  {
    const QSignalBlocker blocker(m_tabs);
    m_tabs->setCurrentIndex(tab == Tab::Tools ? 0 : tab == Tab::Machines ? 1 : 2);
  }
  qInfo().noquote() << QStringLiteral("CAM libraries opened on %1").arg(tabName(tab));
  resize(1150, 720);
}

void CamLibrariesDialog::showMachineSource() {
  const QString library = m_source->currentData().toString();
  if (library.isEmpty() && m_designMachines != nullptr) {
    m_machineStack->setCurrentWidget(m_designMachines);
    m_designMachines->refresh();
  } else {
    m_machineStack->setCurrentWidget(m_libraryMachines);
    m_libraryMachines->showLibrary(library.isEmpty() ? QStringLiteral("user") : library);
    m_libraryMachines->refresh();
  }
  qInfo().noquote() << QStringLiteral("CAM libraries machines: %1")
                           .arg(library.isEmpty() ? QStringLiteral("design") : library);
}

void CamLibrariesDialog::showTools(const QString& library, const QString& machine) {
  if (library.isEmpty()) {
    m_tools->showDesignMachine(machine, false);
  } else {
    m_tools->showCrib(library, machine);
  }
  m_tabs->setCurrentWidget(m_tools);
}

void CamLibrariesDialog::fillHolders() {
  m_holders->clear();
  try {
    m_holderLibrary = m_host.query({{QStringLiteral("query"), QStringLiteral("cam_holders")}}).toObject();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM libraries: no holder library: %1").arg(QString::fromUtf8(e.what()));
    m_holderDetails->setText(tr("The holder library cannot be read."));
    return;
  }
  const auto heading = [this](const QString& label) {
    auto* item = new QTreeWidgetItem(m_holders, {label});
    QFont font = item->font(0);
    font.setBold(true);
    item->setFont(0, font);
    item->setExpanded(true);
    return item;
  };
  QTreeWidgetItem* mine = heading(tr("My Holders"));
  const QJsonArray own = m_holderLibrary.value(QStringLiteral("own")).toArray();
  for (const QJsonValue& entry : own) {
    const QJsonObject h = entry.toObject();
    auto* item = new QTreeWidgetItem(mine, {text(h, "name")});
    item->setData(0, Qt::UserRole, h);
  }
  if (own.isEmpty()) {
    auto* none = new QTreeWidgetItem(mine, {tr("None yet")});
    none->setFlags(Qt::ItemIsEnabled);
  }
  mine->setExpanded(true);
  QHash<QString, QTreeWidgetItem*> byTaper;
  int common = 0;
  for (const QJsonValue& entry : m_holderLibrary.value(QStringLiteral("holders")).toArray()) {
    const QJsonObject h = entry.toObject();
    const QString taper = text(h, "taper");
    QTreeWidgetItem*& group = byTaper[taper];
    if (group == nullptr) {
      group = heading(taper);
      group->setExpanded(false);
    }
    auto* item = new QTreeWidgetItem(group, {text(h, "name")});
    item->setData(0, Qt::UserRole, h);
    ++common;
  }
  qInfo().noquote() << QStringLiteral("CAM libraries holders: %1 of your own, %2 common")
                           .arg(own.size())
                           .arg(common);
}

void CamLibrariesDialog::showHolder() {
  QTreeWidgetItem* item = m_holders->currentItem();
  QJsonObject h = item != nullptr ? item->data(0, Qt::UserRole).toJsonObject() : QJsonObject();
  if (h.isEmpty()) {
    m_holderDetails->setText(tr("Choose a holder to see its sizes."));
    m_holderPicture->setProfile({});
    return;
  }
  const QString name = text(h, "name");
  QJsonArray profile = h.value(QStringLiteral("profile")).toArray();
  if (h.contains(QStringLiteral("id"))) {
    // One of your own: its outline from the library.
    try {
      const QJsonObject full = m_host
                                   .query({{QStringLiteral("query"), QStringLiteral("cam_holders")},
                                           {QStringLiteral("name"), name}})
                                   .toObject()
                                   .value(QStringLiteral("holder"))
                                   .toObject();
      profile = full.value(QStringLiteral("profile")).toArray();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("CAM libraries: holder %1: %2").arg(name, QString::fromUtf8(e.what()));
    }
    m_holderDetails->setText(tr("<b>%1</b><br>Your own holder (%2), saved from a body.<br>Gauge length %3 mm, "
                                "diameter %4 mm.")
                                 .arg(name.toHtmlEscaped(),
                                      text(h, "library") == QStringLiteral("design") ? tr("in this design")
                                                                                       : tr("in your library"),
                                      plain(h.value(QStringLiteral("gauge_length")).toDouble()),
                                      plain(h.value(QStringLiteral("diameter")).toDouble())));
  } else {
    const QJsonArray grips = h.value(QStringLiteral("grips")).toArray();
    m_holderDetails->setText(tr("<b>%1</b><br>Taper %2, %3 (%4).<br>Gauge length %5 mm; grips %6 to %7 mm; nose "
                                "%8 mm long.")
                                 .arg(name.toHtmlEscaped(), text(h, "taper").toHtmlEscaped(),
                                      text(h, "system").toHtmlEscaped(),
                                      text(h, "kind") == QStringLiteral("drill_chuck") ? tr("drill chuck")
                                                                                         : tr("collet chuck"),
                                      plain(h.value(QStringLiteral("gauge_length")).toDouble()),
                                      plain(grips.at(0).toDouble()), plain(grips.at(1).toDouble()),
                                      plain(h.value(QStringLiteral("nose_length")).toDouble())));
  }
  m_holderPicture->setProfile(profile);
  qInfo().noquote() << QStringLiteral("CAM libraries holder shown: %1").arg(name);
}

} // namespace mitcad
