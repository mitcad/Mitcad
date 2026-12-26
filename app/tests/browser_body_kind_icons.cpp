// SPDX-License-Identifier: MIT
// The Browser's body icons by the body's kind (mitcad#4534, GitHub
// mitcad/Mitcad#1472): a solid keeps the cube (`body`), a surface body
// shows the sheet (`surface-body`) and a mesh body the triangles
// (`mesh-body`), in the Bodies folder, a folder of it, a construction set
// and a selection set; the row's tooltip says a surface or mesh body. A
// body whose kind the model did not give keeps the cube. The three icons
// are drawn apart, also with the colours muted, on both themes.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"
#include "framework/Icons.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <QHash>
#include <QIcon>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QPixmap>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_body_kind_icons.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

DocumentSnapshot::Feature feature(const char* uid, const char* name) {
  DocumentSnapshot::Feature made;
  made.uid = QString::fromLatin1(uid);
  made.name = QString::fromLatin1(name);
  made.type = QStringLiteral("extrude");
  made.component = QStringLiteral("C0");
  made.status = QStringLiteral("ok");
  return made;
}

DocumentSnapshot::Body body(const char* uid, const char* name, const char* kind, const char* folder = "") {
  DocumentSnapshot::Body made;
  made.uid = QString::fromLatin1(uid);
  made.name = QString::fromLatin1(name);
  made.component = QStringLiteral("C0");
  made.visible = true;
  made.kind = QString::fromLatin1(kind);
  made.mesh = made.kind == QStringLiteral("mesh"); // as the query gives it
  made.folder = QString::fromLatin1(folder);
  return made;
}

QJsonObject bodyMember(const char* uid, const char* name) {
  return QJsonObject{{QStringLiteral("kind"), QStringLiteral("body")},
                     {QStringLiteral("body"), QString::fromLatin1(uid)},
                     {QStringLiteral("name"), QString::fromLatin1(name)},
                     {QStringLiteral("component"), QStringLiteral("C0")},
                     {QStringLiteral("exists"), true},
                     {QStringLiteral("active"), true}};
}

// Root (C0): Block (F2.b0, a solid), Skin (F3.b0, a surface body), Scan
// (F4.b0, a mesh body), Sheet (F5.b0, a surface body in the Bodies
// folder's Imported folder), Grid (F6.b0, a mesh body in the construction
// set Guides) and Old (F7.b0, no kind: a model that did not say). The
// selection set Picks holds Block, Skin, Scan and Sheet.
DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  const DocumentSnapshot::Body bodies[] = {body("F2.b0", "Block", "solid"),
                                           body("F3.b0", "Skin", "sheet"),
                                           body("F4.b0", "Scan", "mesh"),
                                           body("F5.b0", "Sheet", "sheet", "Imported"),
                                           body("F6.b0", "Grid", "mesh"),
                                           body("F7.b0", "Old", "")};
  for (const DocumentSnapshot::Body& b : bodies) {
    root.bodies << b.uid;
    snapshot.bodies.insert(b.uid, b);
  }
  snapshot.components.append(root);
  snapshot.features << feature("F2", "Extrude1") << feature("F3", "Extrude2") << feature("F4", "Base1")
                    << feature("F5", "Base2") << feature("F6", "Base3") << feature("F7", "Extrude3");
  snapshot.constructionSets = QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Guides")},
                                                     {QStringLiteral("component"), QStringLiteral("C0")},
                                                     {QStringLiteral("component_name"), QStringLiteral("Root")},
                                                     {QStringLiteral("active"), false},
                                                     {QStringLiteral("members"), QJsonArray{bodyMember("F6.b0", "Grid")}}}};
  snapshot.selectionSets = QJsonArray{QJsonObject{
      {QStringLiteral("name"), QStringLiteral("Picks")},
      {QStringLiteral("members"),
       QJsonArray{bodyMember("F2.b0", "Block"), bodyMember("F3.b0", "Skin"), bodyMember("F4.b0", "Scan"),
                  bodyMember("F5.b0", "Sheet")}}}};
  snapshot.activeComponent = QStringLiteral("C0");
  return snapshot;
}

QImage imageOf(const QIcon& icon) {
  return icon.pixmap(QSize(16, 16), 1.0).toImage().convertToFormat(QImage::Format_ARGB32);
}

// Whether the row draws the icon of this name.
bool draws(const BrowserPanel::PresentationRow& row, const char* name) {
  return !row.icon.isNull() && imageOf(row.icon) == imageOf(themeIcon(QString::fromLatin1(name)));
}

void kindTests() {
  CHECK(body("F1.b0", "A", "solid").icon() == QStringLiteral("body"));
  CHECK(body("F1.b0", "A", "sheet").icon() == QStringLiteral("surface-body"));
  CHECK(body("F1.b0", "A", "mesh").icon() == QStringLiteral("mesh-body"));
  CHECK(body("F1.b0", "A", "empty").icon() == QStringLiteral("body"));
  CHECK(body("F1.b0", "A", "").icon() == QStringLiteral("body"));
  // Only the older `mesh` flag: a mesh body still.
  DocumentSnapshot::Body flagged = body("F1.b0", "A", "");
  flagged.mesh = true;
  CHECK(flagged.icon() == QStringLiteral("mesh-body"));
}

void iconsDrawnApart() {
  // Each exists and is drawn otherwise than the others.
  const char* const names[] = {"body", "surface-body", "mesh-body"};
  for (const char* name : names) {
    CHECK(!themeIcon(QString::fromLatin1(name)).isNull());
  }
  for (std::size_t i = 0; i < 3; ++i) {
    for (std::size_t j = i + 1; j < 3; ++j) {
      CHECK(imageOf(themeIcon(QString::fromLatin1(names[i]))) != imageOf(themeIcon(QString::fromLatin1(names[j]))));
    }
  }
  // With the colours muted (the disabled drawing) the outlines stay apart
  // on both themes at the rows' 16: less than 0.7 of them in common.
  const auto mask = [](const char* name, IconBackdrop backdrop) {
    const QImage image = themeIcon(QString::fromLatin1(name), backdrop)
                             .pixmap(QSize(16, 16), 1.0, QIcon::Disabled)
                             .toImage()
                             .convertToFormat(QImage::Format_ARGB32);
    int most = 0;
    for (int y = 0; y < image.height(); ++y) {
      for (int x = 0; x < image.width(); ++x) {
        most = std::max(most, image.pixelColor(x, y).alpha());
      }
    }
    std::vector<bool> drawn;
    for (int y = 0; y < image.height(); ++y) {
      for (int x = 0; x < image.width(); ++x) {
        const int alpha = image.pixelColor(x, y).alpha();
        drawn.push_back(alpha > 0 && 2 * alpha >= most);
      }
    }
    return drawn;
  };
  for (const IconBackdrop backdrop : {IconBackdrop::Light, IconBackdrop::Dark}) {
    for (std::size_t i = 0; i < 3; ++i) {
      for (std::size_t j = i + 1; j < 3; ++j) {
        const std::vector<bool> a = mask(names[i], backdrop);
        const std::vector<bool> b = mask(names[j], backdrop);
        int both = 0;
        int either = 0;
        for (std::size_t k = 0; k < a.size() && k < b.size(); ++k) {
          both += (a[k] && b[k]) ? 1 : 0;
          either += (a[k] || b[k]) ? 1 : 0;
        }
        const double same = either == 0 ? 1.0 : double(both) / double(either);
        if (same >= 0.7) {
          std::fprintf(stderr, "%s and %s (%s): %.2f of their outlines in common\n", names[i], names[j],
                       backdrop == IconBackdrop::Dark ? "dark" : "light", same);
          CHECK(false);
        }
      }
    }
  }
}

void rowTests() {
  BrowserPanel panel;
  panel.rebuild(design(), false);
  QHash<QString, BrowserPanel::PresentationRow> rows;
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    rows.insert(row.node.path, row);
  }
  const auto row = [&](const char* path) {
    const BrowserPanel::PresentationRow found = rows.value(QString::fromLatin1(path));
    if (found.node.path.isEmpty()) {
      std::fprintf(stderr, "no row %s\n", path);
    }
    return found;
  };
  // The Bodies folder: the cube for the solid and a body of unknown kind.
  CHECK(draws(row("Root/Bodies/Block"), "body"));
  CHECK(draws(row("Root/Bodies/Skin"), "surface-body"));
  CHECK(draws(row("Root/Bodies/Scan"), "mesh-body"));
  CHECK(draws(row("Root/Bodies/Old"), "body"));
  // A folder of it, a construction set.
  CHECK(draws(row("Root/Bodies/Imported/Sheet"), "surface-body"));
  CHECK(draws(row("Root/Guides/Grid"), "mesh-body"));
  // A selection set's members, as their Bodies folder rows under the link
  // badge: the solid's, the surfaces' and the mesh's apart, the two
  // surfaces' the same.
  const auto member = [&](const char* name) {
    return imageOf(row((QStringLiteral("Root/Selection Sets/Picks/") + QString::fromLatin1(name)).toUtf8().constData())
                       .icon);
  };
  CHECK(!member("Block").isNull());
  CHECK(member("Block") != member("Skin"));
  CHECK(member("Block") != member("Scan"));
  CHECK(member("Skin") != member("Scan"));
  CHECK(member("Skin") == member("Sheet"));
  // The tooltip says a surface or mesh body; a solid's is as before.
  CHECK(row("Root/Bodies/Block").tooltip.startsWith(QStringLiteral("Block, made by Extrude1")));
  CHECK(row("Root/Bodies/Skin").tooltip.startsWith(QStringLiteral("Skin, a surface body, made by Extrude2")));
  CHECK(row("Root/Bodies/Scan").tooltip.startsWith(QStringLiteral("Scan, a mesh body, made by Base1")));

  // The surface thickened or stitched into a solid: the cube on the next
  // refresh, and the sheet again after undo.
  DocumentSnapshot closed = design();
  closed.bodies[QStringLiteral("F3.b0")].kind = QStringLiteral("solid");
  panel.rebuild(closed, false);
  bool found = false;
  for (const BrowserPanel::PresentationRow& again : panel.presentationRows()) {
    if (again.node.path == QStringLiteral("Root/Bodies/Skin")) {
      found = true;
      CHECK(draws(again, "body"));
      CHECK(again.tooltip.startsWith(QStringLiteral("Skin, made by Extrude2")));
    }
  }
  CHECK(found);
  panel.rebuild(design(), false);
  found = false;
  for (const BrowserPanel::PresentationRow& again : panel.presentationRows()) {
    if (again.node.path == QStringLiteral("Root/Bodies/Skin")) {
      found = true;
      CHECK(draws(again, "surface-body"));
    }
  }
  CHECK(found);
}

} // namespace

int browserBodyKindIconTests() {
  failures = 0;
  kindTests();
  iconsDrawnApart();
  rowTests();
  return failures;
}
MITCAD_UNIT_TEST(browserBodyKindIconTests);
