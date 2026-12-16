// SPDX-License-Identifier: MIT
#include "CamLibrariesDialog.hpp"

#include "CamCuttingDataPage.hpp"

#include "CamMachinesShared.hpp"
#include "CamToolLibraryDialog.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/UserText.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <exception>
#include <limits>
#include <utility>
#include <vector>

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
#include <QImage>
#include <QLabel>
#include <QListWidget>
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

// A fixture's bodies seen as the view cube's home shows them (from the
// front right, above), flat shaded with a depth buffer.
class CamFixturePicture : public QWidget {
public:
  explicit CamFixturePicture(QWidget* parent = nullptr) : QWidget(parent) {
    setObjectName(QStringLiteral("camFixturePicture"));
    setMinimumSize(240, 220);
  }
  void setBodies(const QJsonArray& bodies) {
    m_corners.clear();
    for (const QJsonValue& value : bodies) {
      const QJsonObject mesh = value.toObject().value(QStringLiteral("mesh")).toObject();
      const QJsonArray v = mesh.value(QStringLiteral("vertices")).toArray();
      const QJsonArray t = mesh.value(QStringLiteral("triangles")).toArray();
      std::vector<Point> points(static_cast<size_t>(v.size() / 3));
      for (size_t k = 0; k < points.size(); ++k) {
        const auto at = static_cast<qsizetype>(3 * k);
        points[k] = {v.at(at).toDouble(), v.at(at + 1).toDouble(), v.at(at + 2).toDouble()};
      }
      for (qsizetype k = 0; k + 2 < t.size(); k += 3) {
        std::array<size_t, 3> corner{};
        for (size_t c = 0; c < 3; ++c) {
          corner[c] = static_cast<size_t>(t.at(k + static_cast<qsizetype>(c)).toInteger());
        }
        if (std::max({corner[0], corner[1], corner[2]}) < points.size()) {
          for (const size_t c : corner) {
            m_corners.push_back(points[c]);
          }
        }
      }
    }
    m_image = QImage();
    update();
  }

protected:
  void resizeEvent(QResizeEvent* event) override {
    QWidget::resizeEvent(event);
    m_image = QImage();
  }
  void paintEvent(QPaintEvent*) override {
    if (m_corners.empty()) {
      return;
    }
    if (m_image.isNull()) {
      render();
    }
    QPainter(this).drawImage(0, 0, m_image);
  }

private:
  using Point = std::array<double, 3>;
  static double dot(const Point& a, const Point& b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }

  void render() {
    const double ratio = devicePixelRatioF();
    const int w = std::max(1, static_cast<int>(width() * ratio));
    const int h = std::max(1, static_cast<int>(height() * ratio));
    m_image = QImage(w, h, QImage::Format_ARGB32);
    m_image.fill(Qt::transparent);
    // Right, up and towards the eye.
    const Point right{1 / std::sqrt(2.0), 1 / std::sqrt(2.0), 0.0};
    const Point up{-1 / std::sqrt(6.0), 1 / std::sqrt(6.0), 2 / std::sqrt(6.0)};
    const Point eye{1 / std::sqrt(3.0), -1 / std::sqrt(3.0), 1 / std::sqrt(3.0)};
    const Point light{0.25, -0.55, 0.80};
    std::vector<Point> seen;
    seen.reserve(m_corners.size());
    constexpr double kFar = std::numeric_limits<double>::max();
    Point lo{kFar, kFar, 0.0};
    Point hi{-kFar, -kFar, 0.0};
    for (const Point& p : m_corners) {
      seen.push_back({dot(p, right), dot(p, up), dot(p, eye)});
      for (size_t k = 0; k < 2; ++k) {
        lo[k] = std::min(lo[k], seen.back()[k]);
        hi[k] = std::max(hi[k], seen.back()[k]);
      }
    }
    const double margin = 10.0 * ratio;
    const double scale = std::min((w - 2 * margin) / std::max(hi[0] - lo[0], 1e-6),
                                  (h - 2 * margin) / std::max(hi[1] - lo[1], 1e-6));
    for (Point& p : seen) {
      p[0] = w / 2.0 + (p[0] - (lo[0] + hi[0]) / 2) * scale;
      p[1] = h / 2.0 - (p[1] - (lo[1] + hi[1]) / 2) * scale;
    }
    const QColor base = palette().color(QPalette::Mid);
    std::vector<double> depth(static_cast<size_t>(w) * static_cast<size_t>(h), -kFar);
    for (size_t k = 0; k + 2 < seen.size(); k += 3) {
      const Point& a = seen[k];
      const Point& b = seen[k + 1];
      const Point& c = seen[k + 2];
      const double area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
      if (std::abs(area) < 1e-9) {
        continue;
      }
      // Shaded by the face as it is in space, whichever way it is wound.
      const Point& p = m_corners[k];
      const Point& q = m_corners[k + 1];
      const Point& r = m_corners[k + 2];
      const Point u{q[0] - p[0], q[1] - p[1], q[2] - p[2]};
      const Point v{r[0] - p[0], r[1] - p[1], r[2] - p[2]};
      Point n{u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]};
      const double length = std::max(std::sqrt(dot(n, n)), 1e-12);
      const double side = dot(n, eye) < 0.0 ? -1.0 : 1.0;
      const double shade = 0.55 + 0.65 * std::max(0.0, side * dot(n, light) / length);
      const QRgb color = qRgb(std::min(255, static_cast<int>(base.red() * shade)),
                              std::min(255, static_cast<int>(base.green() * shade)),
                              std::min(255, static_cast<int>(base.blue() * shade)));
      const int x0 = std::max(0, static_cast<int>(std::floor(std::min({a[0], b[0], c[0]}))));
      const int x1 = std::min(w - 1, static_cast<int>(std::ceil(std::max({a[0], b[0], c[0]}))));
      const int y0 = std::max(0, static_cast<int>(std::floor(std::min({a[1], b[1], c[1]}))));
      const int y1 = std::min(h - 1, static_cast<int>(std::ceil(std::max({a[1], b[1], c[1]}))));
      for (int y = y0; y <= y1; ++y) {
        auto* line = reinterpret_cast<QRgb*>(m_image.scanLine(y));
        for (int x = x0; x <= x1; ++x) {
          const double px = x + 0.5;
          const double py = y + 0.5;
          const double wb = ((px - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (py - a[1])) / area;
          const double wc = ((b[0] - a[0]) * (py - a[1]) - (px - a[0]) * (b[1] - a[1])) / area;
          if (wb < 0.0 || wc < 0.0 || wb + wc > 1.0) {
            continue;
          }
          const double z = a[2] + wb * (b[2] - a[2]) + wc * (c[2] - a[2]);
          double& nearest = depth[static_cast<size_t>(y) * static_cast<size_t>(w) + static_cast<size_t>(x)];
          if (z > nearest) {
            nearest = z;
            line[x] = color;
          }
        }
      }
    }
    m_image.setDevicePixelRatio(ratio);
  }

  std::vector<Point> m_corners; // three to a triangle
  QImage m_image;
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
  case CamLibrariesDialog::Tab::Fixtures:
    return QStringLiteral("fixtures");
  case CamLibrariesDialog::Tab::CuttingData:
    return QStringLiteral("cutting data");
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

  m_tabs->addTab(fixturesPage(), tr("Fixtures"));
  fillFixtures();

  // Cutting Data: the shop's own speeds and feeds (calculator C1), last so
  // the other tabs keep their places.
  m_cuttingData = new CamCuttingDataPage(m_host);
  m_tabs->addTab(m_cuttingData, tr("Cutting Data"));

  auto* close = new QDialogButtonBox(QDialogButtonBox::Close);
  close->button(QDialogButtonBox::Close)->setAutoDefault(false);
  connect(close, &QDialogButtonBox::rejected, this, &QDialog::reject);
  layout->addWidget(close);

  // A tab shows what the others changed (a machine's tools, a crib).
  connect(m_tabs, &QTabWidget::currentChanged, this, [this](int index) {
    qInfo().noquote() << QStringLiteral("CAM libraries tab: %1")
                             .arg(tabName(static_cast<Tab>(index)));
    if (index == 0) {
      m_tools->refresh();
    } else if (index == 1) {
      if (auto* machines = qobject_cast<CamMachinesDialog*>(m_machineStack->currentWidget())) {
        machines->refresh();
      }
    } else if (index == static_cast<int>(Tab::CuttingData)) {
      m_cuttingData->refresh();
    }
  });
  showMachineSource();
  {
    const QSignalBlocker blocker(m_tabs);
    m_tabs->setCurrentIndex(static_cast<int>(tab)); // the tabs are in Tab's order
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

// The fixtures of your own (FX2): a list, the one chosen with its picture
// and size, and the setup it is put under.
QWidget* CamLibrariesDialog::fixturesPage() {
  auto* page = new QWidget;
  auto* layout = new QHBoxLayout(page);
  auto* split = new QSplitter(Qt::Horizontal);
  split->setChildrenCollapsible(false);
  layout->addWidget(split);
  m_fixtures = new QListWidget;
  m_fixtures->setObjectName(QStringLiteral("camFixtureList"));
  split->addWidget(m_fixtures);
  auto* detailsWidget = new QWidget;
  auto* details = new QVBoxLayout(detailsWidget);
  m_fixtureDetails = new QLabel;
  m_fixtureDetails->setObjectName(QStringLiteral("camFixtureDetails"));
  m_fixtureDetails->setWordWrap(true);
  m_fixtureDetails->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  details->addWidget(m_fixtureDetails);
  m_fixturePicture = new CamFixturePicture;
  details->addWidget(m_fixturePicture, 1);
  auto* row = new QHBoxLayout;
  auto* label = new QLabel(tr("Insert for:"));
  row->addWidget(label);
  m_fixtureSetup = new QComboBox;
  m_fixtureSetup->setObjectName(QStringLiteral("camFixtureSetup"));
  m_fixtureSetup->setToolTip(tr("The setup whose stock it holds: it is put under it and joins its Fixtures"));
  label->setBuddy(m_fixtureSetup);
  if (m_host.design) {
    try {
      const QJsonArray setups = m_host.query({{QStringLiteral("query"), QStringLiteral("cam_setups")}})
                                    .toObject()
                                    .value(QStringLiteral("setups"))
                                    .toArray();
      for (const QJsonValue& value : setups) {
        const QJsonObject setup = value.toObject();
        if (!setup.value(QStringLiteral("turning")).toBool()) {
          m_fixtureSetup->addItem(text(setup, "name"), setup.value(QStringLiteral("id")).toInt());
        }
      }
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("CAM libraries: no setups: %1").arg(QString::fromUtf8(e.what()));
    }
    m_fixtureSetup->addItem(tr("No setup (at the design's origin)"), 0);
  }
  row->addWidget(m_fixtureSetup, 1);
  m_insertFixture = new QPushButton(tr("Insert in Design"));
  m_insertFixture->setObjectName(QStringLiteral("camInsertFixture"));
  m_insertFixture->setToolTip(tr("Copies the fixture into this design, as a component of its own"));
  m_insertFixture->setAutoDefault(false);
  connect(m_insertFixture, &QPushButton::clicked, this, [this] { insertFixture(); });
  row->addWidget(m_insertFixture);
  details->addLayout(row);
  auto* hint = new QLabel(tr("To add a fixture of your own, right-click its bodies or its component in a design and "
                             "choose Save as Fixture…. Its file is an ordinary design: open it to change it."));
  hint->setWordWrap(true);
  details->addWidget(hint);
  auto* openFolder = new QPushButton(tr("Open Fixtures Folder"));
  openFolder->setObjectName(QStringLiteral("camOpenFixturesFolder"));
  openFolder->setToolTip(tr("Your fixtures' design files, in your library"));
  openFolder->setAutoDefault(false);
  connect(openFolder, &QPushButton::clicked, this, [this] {
    if (m_fixtureFolder.isEmpty()) {
      return;
    }
    QDir().mkpath(m_fixtureFolder);
    qInfo().noquote() << QStringLiteral("CAM fixtures folder opened: %1").arg(m_fixtureFolder);
    QDesktopServices::openUrl(QUrl::fromLocalFile(m_fixtureFolder));
  });
  details->addWidget(openFolder, 0, Qt::AlignLeft);
  split->addWidget(detailsWidget);
  split->setStretchFactor(0, 1);
  split->setStretchFactor(1, 2);
  connect(m_fixtures, &QListWidget::currentItemChanged, this, [this] { showFixture(); });
  return page;
}

void CamLibrariesDialog::setFixtureSetup(int setup) {
  const int index = m_fixtureSetup->findData(setup);
  if (index >= 0) {
    m_fixtureSetup->setCurrentIndex(index);
  }
}

void CamLibrariesDialog::fillFixtures() {
  {
    const QSignalBlocker blocker(m_fixtures);
    m_fixtures->clear();
    try {
      const QJsonObject library =
          m_host.query({{QStringLiteral("query"), QStringLiteral("cam_fixture_library")}}).toObject();
      m_fixtureFolder = text(library, "folder");
      for (const QJsonValue& value : library.value(QStringLiteral("fixtures")).toArray()) {
        m_fixtures->addItem(text(value.toObject(), "name"));
      }
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("CAM libraries: no fixture library: %1").arg(QString::fromUtf8(e.what()));
    }
    m_fixtures->setCurrentRow(-1);
  }
  qInfo().noquote() << QStringLiteral("CAM libraries fixtures: %1").arg(m_fixtures->count());
  showFixture();
}

void CamLibrariesDialog::showFixture() {
  const QListWidgetItem* item = m_fixtures->currentItem();
  m_insertFixture->setEnabled(false);
  m_fixturePicture->setBodies({});
  if (item == nullptr) {
    m_fixtureDetails->setText(m_fixtures->count() == 0 ? tr("Your fixture library is empty.")
                                                       : tr("Choose a fixture to see it."));
    return;
  }
  const QString name = item->text();
  QJsonObject fixture;
  try {
    fixture = m_host
                  .query({{QStringLiteral("query"), QStringLiteral("cam_fixture_library")},
                          {QStringLiteral("name"), name}})
                  .toObject()
                  .value(QStringLiteral("fixture"))
                  .toObject();
  } catch (const std::exception& e) {
    const QString why = QString::fromUtf8(e.what());
    qWarning().noquote() << QStringLiteral("CAM libraries: fixture %1: %2").arg(name, why);
    m_fixtureDetails->setText(modelMessage(userText(why)));
    return;
  }
  const QJsonArray bodies = fixture.value(QStringLiteral("bodies")).toArray();
  const QJsonArray lo = fixture.value(QStringLiteral("min")).toArray();
  const QJsonArray hi = fixture.value(QStringLiteral("max")).toArray();
  const auto size = [&lo, &hi, this](int axis) {
    return m_host.lengthText(hi.at(axis).toDouble() - lo.at(axis).toDouble());
  };
  m_fixtureDetails->setText(QStringLiteral("<b>%1</b><br>%2<br>%3")
                                .arg(name.toHtmlEscaped(), tr("%n body(ies)", nullptr, static_cast<int>(bodies.size())),
                                     tr("Size: X %1, Y %2, Z %3").arg(size(0), size(1), size(2))));
  m_fixturePicture->setBodies(bodies);
  m_insertFixture->setEnabled(m_host.design);
  qInfo().noquote() << QStringLiteral("CAM libraries fixture shown: %1, %2 bodies").arg(name).arg(bodies.size());
}

void CamLibrariesDialog::insertFixture() {
  const QListWidgetItem* item = m_fixtures->currentItem();
  if (item == nullptr || !m_host.design) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_fixture_insert")},
                      {QStringLiteral("name"), item->text()}};
  const int setup = m_fixtureSetup->currentData().toInt();
  if (setup != 0) {
    command.insert(QStringLiteral("setup"), setup);
  }
  QJsonObject inserted;
  if (!m_host.run(command, &inserted)) {
    sheetWarning(this, tr("Insert Fixture"), modelMessage(userText(m_host.lastError())));
    return;
  }
  qInfo().noquote() << QStringLiteral("CAM fixture inserted: %1 as %2, setup %3")
                           .arg(text(inserted, "name"), text(inserted, "component_name"))
                           .arg(setup);
  QStringList others;
  for (const QJsonValue& name : inserted.value(QStringLiteral("machined_by")).toArray()) {
    others << name.toString();
  }
  if (!others.isEmpty()) {
    sheetWarning(this, tr("Insert Fixture"),
                 tr("%1 names no bodies, so it now machines the fixture too. Edit it and pick its Bodies.")
                     .arg(others.join(QStringLiteral(", "))));
  }
  accept();
}

} // namespace mitcad
