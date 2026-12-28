// SPDX-License-Identifier: MIT
#include "CamLibrariesDialog.hpp"

#include "CamCuttingDataPage.hpp"

#include "CamLibraryItems.hpp"
#include "CamLibraryPanel.hpp"
#include "../mcp/LogNames.hpp"
#include "CamMachinesShared.hpp"
#include "CamToolLibraryDialog.hpp"
#include "CamUnitTexts.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/InputTurn.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <exception>
#include <initializer_list>
#include <limits>
#include <utility>
#include <vector>

#include <QComboBox>
#include <QDebug>
#include <QDesktopServices>
#include <QDialogButtonBox>
#include <QDragMoveEvent>
#include <QDropEvent>
#include <QEvent>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QImage>
#include <QLabel>
#include <QPainter>
#include <QPainterPath>
#include <QPushButton>
#include <QScrollArea>
#include <QSignalBlocker>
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
// front right, above), flat shaded in the 3D view's body colour with a depth
// buffer, their outline and creases drawn so that a light face stands out
// from a light page too.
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
  void changeEvent(QEvent* event) override {
    if (event->type() == QEvent::PaletteChange) {
      m_image = QImage(); // the outline's colour is the theme's
    }
    QWidget::changeEvent(event);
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
    const QColor base = themeColor(ColorRole::Body, palette());
    std::vector<double> depth(static_cast<size_t>(w) * static_cast<size_t>(h), -kFar);
    std::vector<Point> normals; // a triangle's, towards the eye
    std::vector<int> face(depth.size(), -1); // the triangle seen in a pixel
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
      const double shade = 0.5 + 0.5 * std::max(0.0, side * dot(n, light) / length);
      const int index = static_cast<int>(normals.size());
      normals.push_back({side * n[0] / length, side * n[1] / length, side * n[2] / length});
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
          const size_t pixel = static_cast<size_t>(y) * static_cast<size_t>(w) + static_cast<size_t>(x);
          if (z > depth[pixel]) {
            depth[pixel] = z;
            face[pixel] = index;
            line[x] = color;
          }
        }
      }
    }
    // The outline, and the creases between faces that turn over some 25
    // degrees (a round face's triangles turn less).
    const QRgb ink = themeColor(ColorRole::TextSecondary, palette()).rgb();
    const auto seenIn = [&face, w, h](int x, int y) {
      return x < 0 || y < 0 || x >= w || y >= h
                 ? -1
                 : face[static_cast<size_t>(y) * static_cast<size_t>(w) + static_cast<size_t>(x)];
    };
    const auto parts = [&normals](int a, int b) {
      return a != b && (b < 0 || dot(normals[static_cast<size_t>(a)], normals[static_cast<size_t>(b)]) < 0.9);
    };
    for (int y = 0; y < h; ++y) {
      auto* line = reinterpret_cast<QRgb*>(m_image.scanLine(y));
      for (int x = 0; x < w; ++x) {
        const int here = seenIn(x, y);
        if (here >= 0 && (parts(here, seenIn(x + 1, y)) || parts(here, seenIn(x, y + 1)) ||
                          seenIn(x - 1, y) < 0 || seenIn(x, y - 1) < 0)) {
          line[x] = ink;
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
  case CamLibrariesDialog::Tab::Templates:
    return QStringLiteral("templates");
  case CamLibrariesDialog::Tab::CuttingData:
    return QStringLiteral("cutting data");
  }
  return QString();
}

} // namespace

CamLibrariesDialog::CamLibrariesDialog(CamMachinesDialog::Host host, Tab tab, QWidget* parent)
    : QDialog(parent), m_host(std::move(host)) {
  setObjectName(QStringLiteral("camLibrariesDialog"));
  setWindowTitle(tr("CNC Libraries"));
  // What the pages and the tool editor ask about the libraries names the
  // project too: the window may be open without a design, whose file would
  // tell it.
  if (!m_host.projectFolder.isEmpty()) {
    m_host.query = [query = m_host.query, project = m_host.projectFolder](QJsonObject asked) {
      static const QStringList named{QStringLiteral("cam_holders"), QStringLiteral("cam_tool_shape"),
                                     QStringLiteral("cam_cutting_calculate")};
      if (named.contains(text(asked, "query")) && !asked.contains(QStringLiteral("project"))) {
        asked.insert(QStringLiteral("project"), project);
      }
      return query(asked);
    };
  }
  m_opening = m_host.library;
  m_host.library.clear();
  auto* layout = new QVBoxLayout(this);
  m_tabs = new QTabWidget;
  m_tabs->setObjectName(QStringLiteral("camLibrariesTabs"));
  layout->addWidget(m_tabs, 1);

  // The tabs in Tab's order.
  m_tools = new CamToolLibraryDialog(m_host);
  m_tools->embedInLibraries();
  m_tools->setWindowTitle(windowTitle()); // its messages'
  m_tabs->addTab(m_tools, tr("Tools"));
  m_tabs->addTab(machinesTab(), tr("Machines"));
  m_tabs->addTab(holdersTab(), tr("Holders"));
  m_tabs->addTab(fixturesTab(), tr("Fixtures"));
  m_tabs->addTab(templatesTab(), tr("Templates"));
  m_tabs->addTab(cuttingDataTab(), tr("Cutting Data"));

  auto* close = new QDialogButtonBox(QDialogButtonBox::Close);
  close->button(QDialogButtonBox::Close)->setAutoDefault(false);
  connect(close, &QDialogButtonBox::rejected, this, &QDialog::reject);
  layout->addWidget(close);

  {
    const QSignalBlocker blocker(m_tabs);
    m_tabs->setCurrentIndex(static_cast<int>(tab));
  }
  refreshTab(tab);
  connect(m_tabs, &QTabWidget::currentChanged, this, [this](int index) {
    qInfo().noquote() << QStringLiteral("CAM libraries tab: %1").arg(tabName(static_cast<Tab>(index)));
    refreshTab(static_cast<Tab>(index));
  });
  qInfo().noquote() << QStringLiteral("CAM libraries opened on %1").arg(tabName(tab));
  resize(1150, 760);
}

void CamLibrariesDialog::refreshTab(Tab tab) {
  const QStringList nearest{QStringLiteral("design"), QStringLiteral("project"), QStringLiteral("user")};
  switch (tab) {
  case Tab::Tools:
    m_tools->refresh();
    return;
  case Tab::Machines:
    for (CamMachinesDialog* page : {m_designMachines, m_libraryMachines}) {
      if (page != nullptr) {
        page->refresh();
      }
    }
    m_machines->refresh();
    if (m_machines->current() == nullptr) {
      m_machines->selectFirst(m_opening.isEmpty() ? nearest : QStringList{m_opening} + nearest);
    }
    return;
  case Tab::Holders:
    m_holders->refresh();
    if (m_holders->current() == nullptr) {
      m_holders->selectFirst(nearest);
    }
    qInfo().noquote() << QStringLiteral("CAM libraries holders: %1 of your own, %2 common")
                             .arg(std::count_if(m_holders->items().cbegin(), m_holders->items().cend(),
                                                [](const LibraryItem& item) { return !item.readOnly; }))
                             .arg(std::count_if(m_holders->items().cbegin(), m_holders->items().cend(),
                                                [](const LibraryItem& item) { return item.readOnly; }));
    return;
  case Tab::Fixtures:
    m_fixtures->refresh();
    if (m_fixtures->current() == nullptr) {
      m_fixtures->selectFirst(nearest);
    }
    qInfo().noquote() << QStringLiteral("CAM libraries fixtures: %1").arg(m_fixtures->items().size());
    return;
  case Tab::Templates:
    m_templates->refresh();
    if (m_templates->current() == nullptr) {
      m_templates->selectFirst(nearest);
    }
    qInfo().noquote() << QStringLiteral("CAM libraries templates: %1").arg(m_templates->items().size());
    return;
  case Tab::CuttingData:
    m_cutting->refresh();
    if (m_cutting->current() == nullptr) {
      // The project's own numbers come first; My library's otherwise.
      m_cutting->selectFirst(nearest);
    }
    return;
  }
}

QPushButton* CamLibrariesDialog::folderButton(const QString& objectName, const QString& text, CamLibraryPanel* panel) {
  auto* button = new QPushButton(text);
  button->setObjectName(objectName);
  button->setToolTip(tr("The folder of the selected item's file"));
  button->setAutoDefault(false);
  connect(button, &QPushButton::clicked, this, [panel] {
    const LibraryItem* item = panel->current();
    const QString path = item != nullptr ? cammachines::text(item->row, "path") : QString();
    if (path.isEmpty()) {
      return;
    }
    const QString folder = QFileInfo(path).absolutePath();
    qInfo().noquote() << QStringLiteral("CAM library folder opened: %1").arg(folder);
    QDesktopServices::openUrl(QUrl::fromLocalFile(folder));
  });
  // A design's or a built-in item has no file of its own.
  connect(panel, &CamLibraryPanel::shown, button, [panel, button] {
    const LibraryItem* item = panel->current();
    button->setVisible(item != nullptr && !cammachines::text(item->row, "path").isEmpty());
  });
  return button;
}

// ---------------------------------------------------------------------------
// Machines

QWidget* CamLibrariesDialog::machinesTab() {
  m_machineStack = new QStackedWidget;
  CamMachinesDialog::Host library = m_host;
  library.library = QStringLiteral("user");
  m_libraryMachines = new CamMachinesDialog(library);
  if (m_host.design) {
    m_designMachines = new CamMachinesDialog(m_host);
  }
  for (CamMachinesDialog* page : {m_designMachines, m_libraryMachines}) {
    if (page == nullptr) {
      continue;
    }
    page->embedAsPage();
    page->setWindowTitle(windowTitle()); // its messages'
    m_machineStack->addWidget(page);
    connect(page, &CamMachinesDialog::toolsWanted, this, &CamLibrariesDialog::showTools);
    connect(page, &CamMachinesDialog::machinesRead, this, [this] {
      // Once for all the reading of one command, after it.
      if (!m_followPending) {
        m_followPending = true;
        TestSync::singleShot(0, this, [this] { followMachines(); });
      }
    });
  }

  CamLibraryKind kind;
  kind.log = QStringLiteral("CNC Machines");
  kind.names = QStringLiteral("camMachines");
  kind.listName = QStringLiteral("camMachineList");
  kind.search = tr("Search machines");
  kind.byPlace = tr("Machines by place");
  kind.nothing = tr("No machine selected");
  kind.newLabel = tr("New Machine…");
  kind.newTip = tr("Makes a milling machine or a lathe");
  m_machines = new CamLibraryPanel(m_host, kind, m_machineStack);
  m_machines->places = camlibrary::placesOf(m_host, true, true);
  m_machines->read = [this] { return camlibrary::machines(m_host); };
  m_machines->targets = [this](const LibraryItem& item) {
    QStringList to = writablePlaces(m_host.design, !m_host.projectFolder.isEmpty());
    to.removeAll(item.place);
    return to;
  };
  m_machines->copyItem = [this](const LibraryItem& item, const QString& place) { return copyMachine(item, place); };
  m_machines->duplicateItem = [this](const LibraryItem& item) {
    if (!item.library.isEmpty()) {
      return false;
    }
    m_designMachines->duplicateShown();
    return true;
  };
  m_machines->renameItem = [this](const LibraryItem& item, const QString& name) {
    machinesOf(item.library)->renameShown(name);
    return true;
  };
  m_machines->deleteItem = [this](const LibraryItem& item) {
    if (!item.library.isEmpty()) {
      m_deleted = item.place == QStringLiteral("user") ? item.id : QString();
      return false;
    }
    m_designMachines->deleteShown(); // undone as any step
    return true;
  };
  m_machines->newItem = [this](QPushButton* anchor) {
    const QString place = m_machines->askWhere(anchor);
    if (!place.isEmpty()) {
      machinesOf(place == QStringLiteral("design") ? QString() : place)->createMachine();
    }
  };
  auto* import = new QPushButton(tr("Import from File…"));
  import->setObjectName(QStringLiteral("camMachinesImport"));
  import->setToolTip(tr("Reads a machine with its tools from a file"));
  connect(import, &QPushButton::clicked, this, [this, import] {
    const QString place = m_machines->askWhere(import);
    if (!place.isEmpty()) {
      machinesOf(place == QStringLiteral("design") ? QString() : place)->importFile();
    }
  });
  m_machines->addButton(import);
  m_machines->list()->setToolTip(tr("Drag tools onto a machine to copy them there; hold Shift to move them"));
  m_machines->list()->setAcceptDrops(true);
  m_machines->list()->viewport()->setAcceptDrops(true);
  m_machines->list()->viewport()->installEventFilter(this);
  connect(m_machines, &CamLibraryPanel::shown, this, [this] { showMachine(); });
  connect(m_machines, &CamLibraryPanel::changed, this, [this] {
    if (!m_deleted.isEmpty()) {
      // The default is gone from your library with it.
      if (CamMachinesDialog::defaultMachine() == m_deleted &&
          findItem(m_machines->items(), QStringLiteral("user/") + m_deleted) == nullptr) {
        CamMachinesDialog::setDefaultMachine(QString());
        qInfo().noquote() << QStringLiteral("CAM default machine: none");
      }
      m_deleted.clear();
    }
    for (CamMachinesDialog* page : {m_designMachines, m_libraryMachines}) {
      if (page != nullptr) {
        page->refresh();
      }
    }
  });
  return m_machines;
}

CamMachinesDialog* CamLibrariesDialog::machinesOf(const QString& library) {
  if (library.isEmpty() && m_designMachines != nullptr) {
    m_machineStack->setCurrentWidget(m_designMachines);
    return m_designMachines;
  }
  m_machineStack->setCurrentWidget(m_libraryMachines);
  m_libraryMachines->showLibrary(library.isEmpty() ? QStringLiteral("user") : library);
  return m_libraryMachines;
}

void CamLibrariesDialog::showMachine() {
  const LibraryItem* item = m_machines->current();
  if (item == nullptr || m_following) {
    return;
  }
  const QString library = item->library;
  const QString id = item->id;
  const QWidget* before = m_machineStack->currentWidget();
  CamMachinesDialog* page = machinesOf(library);
  if (page != before) {
    page->refresh(); // the other page may have copied something here
  }
  page->showListed(library, id);
  qInfo().noquote() << QStringLiteral("CAM libraries machines: %1")
                           .arg(library.isEmpty() ? QStringLiteral("design") : library);
}

void CamLibrariesDialog::followMachines() {
  m_followPending = false;
  auto* page = qobject_cast<CamMachinesDialog*>(m_machineStack->currentWidget());
  if (page == nullptr) {
    return;
  }
  const QString library = page->shownLibrary();
  const QString place = library.isEmpty()                             ? QStringLiteral("design")
                        : library == QStringLiteral("examples") ? QStringLiteral("mitcad")
                                                                      : library;
  const QString id = page->shownMachine();
  const QString key = place + QLatin1Char('/') + id;
  m_following = true;
  if (!id.isEmpty()) {
    m_machines->prefer(key, QStringLiteral("machine"));
  }
  m_machines->refresh();
  m_following = false;
  // Nothing is selected after a Hide, as in the other tabs; the next one
  // when the page's machine is gone.
  const LibraryItem* its = findItem(m_machines->items(), key);
  if (m_machines->current() == nullptr && (its == nullptr || !its->hidden)) {
    m_machines->selectFirst({QStringLiteral("design"), QStringLiteral("project"), QStringLiteral("user")});
  }
}

bool CamLibrariesDialog::copyMachine(const LibraryItem& item, const QString& place) {
  if (place == QStringLiteral("design") && !item.library.isEmpty()) {
    machinesOf(item.library)->addShownToDesign();
    return true;
  }
  if (item.library.isEmpty() && place != QStringLiteral("design")) {
    m_designMachines->saveShown(place);
    return true;
  }
  return false; // a library's file into another library
}

void CamLibrariesDialog::showDesignMachine(const QString& id) {
  m_machines->select(QStringLiteral("design/") + id, QStringLiteral("machine"));
}

void CamLibrariesDialog::showTools(const QString& library, const QString& machine) {
  if (library.isEmpty()) {
    m_tools->showDesignMachine(machine, false);
  } else {
    m_tools->showCrib(library, machine);
  }
  m_tabs->setCurrentWidget(m_tools);
}

bool CamLibrariesDialog::eventFilter(QObject* watched, QEvent* event) {
  if (m_machines == nullptr || watched != m_machines->list()->viewport() ||
      (event->type() != QEvent::DragEnter && event->type() != QEvent::DragMove && event->type() != QEvent::Drop)) {
    return QDialog::eventFilter(watched, event);
  }
  auto* drag = static_cast<QDropEvent*>(event);
  auto* page = qobject_cast<CamMachinesDialog*>(m_machineStack->currentWidget());
  if (page == nullptr || drag->source() != page->toolTable()) {
    drag->ignore();
    return true;
  }
  const LibraryItem* over = m_machines->itemOf(m_machines->list()->itemAt(drag->position().toPoint()));
  const LibraryItem* shown = m_machines->current();
  const bool takes = over != nullptr && !over->readOnly && (shown == nullptr || over->key() != shown->key());
  // Copied in the drag itself: the table keeps its rows.
  drag->setDropAction(Qt::CopyAction);
  if (event->type() != QEvent::DragEnter && !takes) {
    drag->ignore();
    return true;
  }
  drag->accept();
  if (event->type() == QEvent::Drop) {
    const bool move = drag->modifiers().testFlag(Qt::ShiftModifier);
    // After the drag has ended: asking and refreshing inside it is not safe.
    afterEventWhenReadable(this, [page, library = over->library, id = over->id, move] {
      page->transferTo(library, id, move);
    });
  }
  return true;
}

// ---------------------------------------------------------------------------
// Holders: the design's, the project's, yours, then the common ones by taper.

QWidget* CamLibrariesDialog::holdersTab() {
  auto* page = new QWidget;
  auto* details = new QVBoxLayout(page);
  details->setContentsMargins(0, 0, 0, 0);
  m_holderDetails = new QLabel;
  m_holderDetails->setObjectName(QStringLiteral("camHolderDetails"));
  m_holderDetails->setWordWrap(true);
  m_holderDetails->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  details->addWidget(m_holderDetails);
  m_holderPicture = new CamHolderPicture;
  details->addWidget(m_holderPicture, 1);
  auto* hint = new QLabel(tr("Save as Holder… in the right-click menu of a holder body in a design adds a holder of "
                             "your own. A tool's holder is picked in its Edit Tool."));
  hint->setWordWrap(true);
  details->addWidget(hint);

  CamLibraryKind kind;
  kind.log = QStringLiteral("CNC Holders");
  kind.names = QStringLiteral("camHolders");
  kind.listName = QStringLiteral("camHolderTree");
  kind.search = tr("Search holders");
  kind.byPlace = tr("Holders by place");
  kind.nothing = tr("No holder selected");
  m_holders = new CamLibraryPanel(m_host, kind, page);
  m_holders->places = camlibrary::placesOf(m_host, true, true);
  m_holders->read = [this] { return camlibrary::holders(m_host); };
  // A common holder is made from its name; the design takes a holder with
  // the tool that names it.
  m_holders->duplicable = [](const LibraryItem& item) { return !item.readOnly; };
  m_holders->targets = [this](const LibraryItem& item) {
    QStringList to;
    if (!item.readOnly) {
      to = writablePlaces(false, !m_host.projectFolder.isEmpty());
      to.removeAll(item.place);
    }
    return to;
  };
  m_holders->deleteItem = [this](const LibraryItem& item) {
    if (!item.library.isEmpty()) {
      return false;
    }
    m_holders->say(tr("The design keeps this holder while a tool of it names it: give that tool another holder."), true);
    return true;
  };
  details->addWidget(folderButton(QStringLiteral("camOpenHoldersFolder"), tr("Open Holders Folder"), m_holders), 0,
                     Qt::AlignLeft);
  connect(m_holders, &CamLibraryPanel::shown, this, [this] { showHolder(); });
  return m_holders;
}

void CamLibrariesDialog::showHolder() {
  const LibraryItem* item = m_holders->current();
  if (item == nullptr) {
    m_holderDetails->clear();
    m_holderPicture->setProfile({});
    return;
  }
  QJsonArray profile = item->row.value(QStringLiteral("profile")).toArray();
  if (profile.isEmpty()) {
    // The design's own copy comes first among the holders of a name.
    profile = camlibrary::ask(m_host, {{QStringLiteral("query"), QStringLiteral("cam_holders")},
                                       {QStringLiteral("name"), item->name}})
                  .value(QStringLiteral("holder"))
                  .toObject()
                  .value(QStringLiteral("profile"))
                  .toArray();
  }
  QString details = item->readOnly ? cam::commonHolderText(item->row, m_host.lengthUnit)
                                   : cam::ownHolderText(item->row, m_host.lengthUnit);
  if (!item->changes.isEmpty()) {
    // One value, its whole outline: the design's copy is what its tools
    // cut with until a tool is given the library's.
    details += QStringLiteral("<br>") +
               tr("Its shape differs from the %1 of %2.").arg(item->changes.name.toHtmlEscaped(),
                                                             placeName(item->changes.place));
  }
  m_holderDetails->setText(details);
  m_holderPicture->setProfile(profile);
  qInfo().noquote() << QStringLiteral("CAM libraries holder shown: %1").arg(item->name);
}

// ---------------------------------------------------------------------------
// Fixtures (FX2): one with its picture and size, and the setup it is put
// under.

QWidget* CamLibrariesDialog::fixturesTab() {
  auto* page = new QWidget;
  auto* details = new QVBoxLayout(page);
  details->setContentsMargins(0, 0, 0, 0);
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
      qWarning().noquote() << QStringLiteral("CAM libraries: no setups: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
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
  // Without a design there is none to insert it into.
  for (QWidget* w : std::initializer_list<QWidget*>{label, m_fixtureSetup, m_insertFixture}) {
    w->setVisible(m_host.design);
  }
  auto* hint = new QLabel(tr("Save as Fixture… in the right-click menu of its bodies or its component in a design adds "
                             "a fixture of your own. Its file is an ordinary design: open it to change it."));
  hint->setWordWrap(true);
  details->addWidget(hint);

  CamLibraryKind kind;
  kind.log = QStringLiteral("CNC Fixtures");
  kind.names = QStringLiteral("camFixtures");
  kind.listName = QStringLiteral("camFixtureList");
  kind.search = tr("Search fixtures");
  kind.byPlace = tr("Fixtures by place");
  kind.nothing = tr("No fixture selected");
  m_fixtures = new CamLibraryPanel(m_host, kind, page);
  m_fixtures->places = camlibrary::placesOf(m_host, false, false);
  m_fixtures->read = [this] { return camlibrary::fixtures(m_host); };
  m_fixtures->targets = [this](const LibraryItem& item) {
    return copyTargets(item, false, !m_host.projectFolder.isEmpty());
  };
  details->addWidget(folderButton(QStringLiteral("camOpenFixturesFolder"), tr("Open Fixtures Folder"), m_fixtures), 0,
                     Qt::AlignLeft);
  connect(m_fixtures, &CamLibraryPanel::shown, this, [this] { showFixture(); });
  return m_fixtures;
}

void CamLibrariesDialog::setFixtureSetup(int setup) {
  const int index = m_fixtureSetup->findData(setup);
  if (index >= 0) {
    m_fixtureSetup->setCurrentIndex(index);
  }
}

void CamLibrariesDialog::showFixture() {
  const LibraryItem* item = m_fixtures->current();
  m_insertFixture->setEnabled(false);
  m_fixturePicture->setBodies({});
  if (item == nullptr) {
    m_fixtureDetails->clear();
    return;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("cam_fixture_library")},
                    {QStringLiteral("name"), item->id},
                    {QStringLiteral("library"), item->library}};
  if (!m_host.projectFolder.isEmpty()) {
    query.insert(QStringLiteral("project"), m_host.projectFolder);
  }
  QJsonObject fixture;
  try {
    fixture = m_host.query(query).toObject().value(QStringLiteral("fixture")).toObject();
  } catch (const std::exception& e) {
    const QString why = QString::fromUtf8(e.what());
    qWarning().noquote() << QStringLiteral("CAM libraries: fixture %1: %2").arg(item->name, logname::text(why));
    m_fixtureDetails->setText(modelMessage(userText(why)));
    return;
  }
  const QJsonArray bodies = fixture.value(QStringLiteral("bodies")).toArray();
  const QJsonArray lo = fixture.value(QStringLiteral("min")).toArray();
  const QJsonArray hi = fixture.value(QStringLiteral("max")).toArray();
  const auto size = [&lo, &hi, this](int axis) {
    return m_host.lengthText(hi.at(axis).toDouble() - lo.at(axis).toDouble());
  };
  m_fixtureDetails->setText(
      QStringLiteral("%1<br>%2").arg(tr("%n body(ies)", nullptr, static_cast<int>(bodies.size())),
                                     tr("Size: X %1, Y %2, Z %3").arg(size(0), size(1), size(2))));
  m_fixturePicture->setBodies(bodies);
  m_insertFixture->setEnabled(m_host.design);
  qInfo().noquote() << QStringLiteral("CAM libraries fixture shown: %1, %2 bodies").arg(item->name).arg(bodies.size());
}

void CamLibrariesDialog::insertFixture() {
  const LibraryItem* item = m_fixtures->current();
  if (item == nullptr || !m_host.design) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_fixture_insert")},
                      {QStringLiteral("name"), item->id},
                      {QStringLiteral("library"), item->library}};
  if (!m_host.projectFolder.isEmpty()) {
    command.insert(QStringLiteral("project"), m_host.projectFolder);
  }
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

// ---------------------------------------------------------------------------
// Templates (idea C1): what one brings into a job.

QWidget* CamLibrariesDialog::templatesTab() {
  auto* page = new QWidget;
  auto* details = new QVBoxLayout(page);
  details->setContentsMargins(0, 0, 0, 0);
  m_templateDetails = new QLabel;
  m_templateDetails->setObjectName(QStringLiteral("camTemplateDetails"));
  m_templateDetails->setWordWrap(true);
  m_templateDetails->setTextFormat(Qt::RichText);
  m_templateDetails->setTextInteractionFlags(Qt::TextSelectableByMouse);
  m_templateDetails->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  auto* scroll = new QScrollArea;
  scroll->setWidgetResizable(true);
  scroll->setFrameShape(QFrame::NoFrame);
  scroll->setWidget(m_templateDetails);
  details->addWidget(scroll, 1);
  auto* hint = new QLabel(tr("Save as Template… in the right-click menu of operations or a setup adds a template. "
                             "Insert Template… in a setup's menu or Insert Setup Template… in the CAM folder's menu "
                             "uses one."));
  hint->setWordWrap(true);
  details->addWidget(hint);

  CamLibraryKind kind;
  kind.log = QStringLiteral("CNC Templates");
  kind.names = QStringLiteral("camTemplates");
  kind.listName = QStringLiteral("camTemplateList");
  kind.search = tr("Search templates");
  kind.byPlace = tr("Templates by place");
  kind.nothing = tr("No template selected");
  m_templates = new CamLibraryPanel(m_host, kind, page);
  m_templates->places = camlibrary::placesOf(m_host, false, false);
  m_templates->read = [this] { return camlibrary::templates(m_host); };
  m_templates->targets = [this](const LibraryItem& item) {
    return copyTargets(item, false, !m_host.projectFolder.isEmpty());
  };
  details->addWidget(folderButton(QStringLiteral("camOpenTemplatesFolder"), tr("Open Templates Folder"), m_templates),
                     0, Qt::AlignLeft);
  connect(m_templates, &CamLibraryPanel::shown, this, [this] { showTemplate(); });
  return m_templates;
}

void CamLibrariesDialog::showTemplate() {
  const LibraryItem* item = m_templates->current();
  if (item == nullptr) {
    m_templateDetails->clear();
    return;
  }
  const QJsonObject read = camlibrary::ask(m_host, {{QStringLiteral("query"), QStringLiteral("cam_templates")},
                                                    {QStringLiteral("template"), item->id},
                                                    {QStringLiteral("library"), item->library}})
                               .value(QStringLiteral("template"))
                               .toObject();
  QStringList lines;
  lines << (text(read, "kind") == QStringLiteral("setup")
                ? tr("A whole setup, %1, with its operations.").arg(text(read, "setup").toHtmlEscaped())
                : tr("Operations for any setup."));
  if (!text(read, "description").isEmpty()) {
    lines << text(read, "description").toHtmlEscaped();
  }
  if (!text(read, "made_on").isEmpty()) {
    lines << tr("Made on %1.").arg(text(read, "made_on").toHtmlEscaped());
  }
  QStringList operations;
  for (const QJsonValue& value : read.value(QStringLiteral("operations")).toArray()) {
    const QJsonObject op = value.toObject();
    const QString line = tr("%1, with T%2").arg(text(op, "name").toHtmlEscaped()).arg(op.value(QStringLiteral("tool")).toInt());
    operations << QStringLiteral("• ") + (text(op, "picks") == QStringLiteral("needs_picks")
                                              ? tr("%1; its geometry is picked again").arg(line)
                                              : line);
  }
  QStringList tools;
  for (const QJsonValue& value : read.value(QStringLiteral("tools")).toArray()) {
    const QJsonObject tool = value.toObject();
    tools << QStringLiteral("• %1: %2").arg(toolLabel(tool.value(QStringLiteral("number")).toInt(), text(tool, "name"))
                                                .toHtmlEscaped(),
                                            modelMessage(userText(text(tool, "words"))).toHtmlEscaped());
  }
  if (!operations.isEmpty()) {
    lines << QStringLiteral("<br><b>%1</b>").arg(tr("Operations")) << operations;
  }
  if (!tools.isEmpty()) {
    lines << QStringLiteral("<br><b>%1</b>").arg(tr("Tools")) << tools;
  }
  m_templateDetails->setText(lines.join(QStringLiteral("<br>")));
  qInfo().noquote() << QStringLiteral("CAM libraries template shown: %1, %2 operations, %3 tools")
                           .arg(item->name)
                           .arg(operations.size())
                           .arg(tools.size());
}

// ---------------------------------------------------------------------------
// Cutting Data (calculator C1).

QWidget* CamLibrariesDialog::cuttingDataTab() {
  m_cuttingData = new CamCuttingDataPage(m_host);
  CamLibraryKind kind;
  kind.log = QStringLiteral("CNC Cutting Data");
  kind.names = QStringLiteral("camCuttingData");
  kind.listName = QStringLiteral("camCuttingDataTree");
  kind.search = tr("Search cutting data");
  kind.byPlace = tr("Cutting data by place");
  kind.nothing = tr("No cutting data selected");
  // One of each a place: copied over, not duplicated, named or deleted.
  kind.renames = false;
  kind.duplicates = false;
  kind.deletes = false;
  kind.hides = false;
  m_cutting = new CamLibraryPanel(m_host, kind, m_cuttingData);
  m_cutting->places = camlibrary::placesOf(m_host, false, true);
  m_cutting->read = [this] { return m_cuttingData->items(); };
  m_cutting->targets = [this](const LibraryItem& item) {
    return copyTargets(item, false, !m_host.projectFolder.isEmpty());
  };
  m_cutting->copyItem = [this](const LibraryItem& item, const QString& place) {
    if (m_cuttingData->copyTo(item, place)) {
      m_cutting->refresh();
      m_cutting->select(place + QLatin1Char('/') + item.id);
      m_cutting->say(tr("Copied %1 to %2.").arg(item.name, placeName(place)));
    }
    return true;
  };
  connect(m_cutting, &CamLibraryPanel::shown, this, [this] {
    if (const LibraryItem* item = m_cutting->current()) {
      m_cuttingData->showItem(*item);
    }
  });
  return m_cutting;
}

} // namespace mitcad
