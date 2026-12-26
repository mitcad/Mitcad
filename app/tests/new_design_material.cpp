// SPDX-License-Identifier: MIT
// The default material for new designs (mitcad#6570) from the setting to the
// model, as MainWindow::installEmptyDocument and newDesignDocument take it:
// My library is a folder of the test's own with one PLA that carries its own
// orange. Every preset's new design starts with it as the root's default,
// not modified and without an undo step, and a new body is made of it and
// shows its appearance; with Steel nothing is in the design; one deleted
// from My library is Steel again, the setting too, with its message once.
#include "bundled_test.hpp"
#include "files/NewDesignMaterial.hpp"
#include "framework/AppSettings.hpp"
#include "framework/Json.hpp"
#include "mitcad_bridge/lib.h"

#include <cstdio>
#include <exception>
#include <string>

#include <QByteArray>
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "new_design_material.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const char* const kShopPla = R"({
  "format": "mitcad-print-item", "version": 1,
  "material": {"id": "shop_pla", "name": "Shop PLA", "density": 1.24, "appearance": "shop_orange",
               "filament": {"filament_type": "PLA"}, "version": 3},
  "appearance": {"id": "shop_orange", "name": "Shop orange", "base_color": [1.0, 0.4, 0.0]}
})";

QJsonDocument ask(const Document& document, const QJsonObject& query) {
  const QByteArray text = compactJson(query);
  return parseJson(document.query(rustStr(text)));
}

QJsonArray list(const Document& document, const char* query) {
  return ask(document, {{QStringLiteral("query"), QLatin1String(query)}}).array();
}

// A new design as New makes it with the preferences as they are.
rust::Box<Document> newDesign(const QString& preset) {
  const QByteArray units("mm");
  const QByteArray start = preset.toUtf8();
  const QByteArray display = newDesignSketchDisplayText().toUtf8();
  const QByteArray material = newDesignMaterialKey().toUtf8();
  return new_design_document_with(rustStr(units), rustStr(start), rustStr(display), false, rustStr(material));
}

bool untouched(const Document& document) {
  const QJsonObject state = ask(document, {{QStringLiteral("query"), QStringLiteral("document")}}).object();
  return !state.value(QStringLiteral("modified")).toBool() && state.value(QStringLiteral("undo")).isNull();
}

int run() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("new_design_material"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, folder.path());
  // Read by the model where no library is configured.
  const QString library = folder.path() + QStringLiteral("/print-library");
  qputenv("MITCAD_PRINT_LIBRARY_DIR", library.toUtf8());
  CHECK(QDir().mkpath(library + QStringLiteral("/materials")));
  QFile item(library + QStringLiteral("/materials/shop_pla.json"));
  CHECK(item.open(QIODevice::WriteOnly) && item.write(kShopPla) > 0);
  item.close();

  const QString steel = GeneralSettings::steelMaterial();
  const QString shop = QStringLiteral("user/shop_pla");

  // Steel, the default: as before, nothing in the design.
  CHECK(newDesignMaterialKey() == steel);
  {
    const rust::Box<Document> plain = newDesign(QStringLiteral("hybrid"));
    CHECK(rootMaterialKey(list(*plain, "materials")) == steel);
    CHECK(!QString::fromStdString(std::string(plain->to_json())).contains(QStringLiteral("component_materials")));
  }

  // The user's PLA, for every preset.
  CHECK(saveNewDesignMaterial(shop));
  CHECK(!saveNewDesignMaterial(shop));
  CHECK(savedNewDesignMaterial() == shop);
  for (const QString& preset : {QStringLiteral("hybrid"), QStringLiteral("assembly"), QStringLiteral("part"),
                                QStringLiteral("drawing")}) {
    const rust::Box<Document> design = newDesign(preset);
    CHECK(rootMaterialKey(list(*design, "materials")) == shop);
    CHECK(untouched(*design));
  }

  // A new body is made of it and shows it, without a material of its own.
  {
    rust::Box<Document> design = newDesign(QStringLiteral("hybrid"));
    const QByteArray box = R"({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
      "length": 20, "width": 10, "height": 5, "operation": "new_body"}})";
    design->command(rustStr(box));
    const QJsonArray bodies = list(*design, "bodies");
    CHECK(bodies.size() == 1);
    const QJsonObject body = bodies.at(0).toObject();
    CHECK(!body.contains(QStringLiteral("material")));
    CHECK(body.value(QStringLiteral("component_appearance")).toString() == QStringLiteral("shop_orange"));
    const QJsonObject made = ask(*design, {{QStringLiteral("query"), QStringLiteral("body_material")},
                                           {QStringLiteral("body"), body.value(QStringLiteral("uid"))}})
                                 .object();
    CHECK(made.value(QStringLiteral("name")).toString() == QStringLiteral("Shop PLA"));
    CHECK(made.value(QStringLiteral("source")).toString() == QStringLiteral("component"));
  }
  CHECK(takeNewDesignMaterialNotice().isEmpty());

  // Deleted from My library: Steel from now on, said once.
  CHECK(QFile::remove(item.fileName()));
  CHECK(newDesignMaterialKey() == steel);
  CHECK(savedNewDesignMaterial() == steel);
  CHECK(!takeNewDesignMaterialNotice().isEmpty());
  CHECK(takeNewDesignMaterialNotice().isEmpty());
  CHECK(newDesignMaterialKey() == steel);
  CHECK(takeNewDesignMaterialNotice().isEmpty());
  CHECK(rootMaterialKey(list(*newDesign(QStringLiteral("hybrid")), "materials")) == steel);

  CHECK(usableForNewDesigns(QStringLiteral("mitcad")));
  CHECK(usableForNewDesigns(QStringLiteral("user")));
  CHECK(!usableForNewDesigns(QStringLiteral("project")));
  CHECK(!usableForNewDesigns(QStringLiteral("design")));
  return failures;
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(new_design_material) {
  QCoreApplication app(argc, argv);
  try {
    if (run() == 0) {
      std::puts("new design material ok");
      return 0;
    }
  } catch (const std::exception& e) {
    std::fprintf(stderr, "new_design_material.cpp: %s\n", e.what());
  }
  return 1;
}
