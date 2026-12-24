// SPDX-License-Identifier: MIT
#include "render/RenderDevice.hpp"

#include <algorithm>
#include <string>
#include <vector>

#include <QCoreApplication>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QMutex>
#include <QMutexLocker>
#include <QProcess>
#include <QSettings>

#include "render/RenderDevices.hpp"
#include "render/RenderProtocol.hpp"

namespace mitcad::render {

namespace {
const char* const kDeviceKey = "render/device";
} // namespace

RenderDevice RenderDevice::fromJson(const QJsonObject& device) {
  RenderDevice entry;
  entry.id = device.value(QStringLiteral("id")).toString();
  entry.type = device.value(QStringLiteral("type")).toString();
  entry.name = device.value(QStringLiteral("name")).toString();
  entry.denoisesOnDevice = device.value(QStringLiteral("denoiser")).toString() == QLatin1String("device");
  entry.metalRTAvailable = device.value(QStringLiteral("metalrt_available")).toBool();
  entry.metalRTDefault = device.value(QStringLiteral("metalrt_default")).toBool();
  entry.metalRT = device.value(QStringLiteral("metalrt")).toBool();
  entry.denoiserAvailable = device.value(QStringLiteral("denoiser_available")).toBool();
  const QJsonObject denoiser = device.value(QStringLiteral("denoiser_device")).toObject();
  entry.denoiserType = denoiser.value(QStringLiteral("type")).toString();
  entry.denoiserName = denoiser.value(QStringLiteral("name")).toString();
  entry.denoiserMessage = denoiser.value(QStringLiteral("message")).toString();
  entry.denoiserExecuted = denoiser.value(QStringLiteral("executed")).toBool();
  return entry;
}

QString RenderDevice::label() const {
  if (type == QLatin1String("CPU")) {
    return name.isEmpty() ? QStringLiteral("CPU") : name;
  }
  return QStringLiteral("%1 (%2)").arg(name, type);
}

QString RenderDevice::choiceText() const {
  return type == QLatin1String("CPU") ? QCoreApplication::translate("RenderDevice", "CPU: %1").arg(label()) : label();
}

RenderDeviceList RenderDeviceList::fromJson(const QJsonObject& answer) {
  RenderDeviceList list;
  for (const QJsonValue& device : answer.value(QStringLiteral("devices")).toArray()) {
    list.devices.append(RenderDevice::fromJson(device.toObject()));
  }
  list.gpuTypesKnown = answer.contains(QStringLiteral("gpu_types"));
  for (const QJsonValue& value : answer.value(QStringLiteral("gpu_types")).toArray()) {
    const QJsonObject type = value.toObject();
    list.gpuTypes.append({type.value(QStringLiteral("type")).toString(), type.value(QStringLiteral("missing")).toString()});
  }
  return list;
}

const RenderDevice* RenderDeviceList::automaticDevice() const {
  std::vector<std::string> types;
  types.reserve(static_cast<std::size_t>(devices.size()));
  for (const RenderDevice& device : devices) {
    types.push_back(device.type.toStdString());
  }
  // The order is chooseDevice's (RenderDevices.hpp), not repeated here.
  if (const int gpu = automaticGpuIndex(types); gpu >= 0) {
    return &devices.at(gpu);
  }
  for (const RenderDevice& device : devices) {
    if (device.type == QLatin1String("CPU")) {
      return &device;
    }
  }
  return nullptr;
}

QString RenderDeviceList::automaticText() const {
  const RenderDevice* device = automaticDevice();
  return device == nullptr ? QString()
                           : QCoreApplication::translate("RenderDevice", "Automatic (%1)").arg(device->choiceText());
}

bool RenderDeviceList::hasGpu() const {
  return std::any_of(devices.begin(), devices.end(),
                     [](const RenderDevice& device) { return device.type != QLatin1String("CPU"); });
}

namespace {

// A GPU type in words: whose GPUs and through what.
QString gpuKind(const QString& type) {
  if (type == QLatin1String("CUDA")) {
    return QCoreApplication::translate("RenderDevice", "NVIDIA CUDA GPUs");
  }
  if (type == QLatin1String("OPTIX")) {
    return QCoreApplication::translate("RenderDevice", "NVIDIA OptiX GPUs");
  }
  if (type == QLatin1String("HIP")) {
    return QCoreApplication::translate("RenderDevice", "AMD HIP GPUs");
  }
  if (type == QLatin1String("METAL")) {
    return QCoreApplication::translate("RenderDevice", "Apple Metal GPUs");
  }
  if (type == QLatin1String("ONEAPI")) {
    return QCoreApplication::translate("RenderDevice", "Intel oneAPI GPUs");
  }
  return QCoreApplication::translate("RenderDevice", "%1 GPUs").arg(type);
}

// A GPU type of the build and why none of it was found, in words.
QString missingClause(const RenderGpuType& type) {
  if (type.missing == QLatin1String("driver")) {
    return QCoreApplication::translate("RenderDevice", "%1, but their driver was not found").arg(gpuKind(type.type));
  }
  if (type.missing == QLatin1String("kernels")) {
    return QCoreApplication::translate("RenderDevice", "%1, but this installation lacks the programs that render on them")
        .arg(gpuKind(type.type));
  }
  return QCoreApplication::translate("RenderDevice", "%1, and none was found").arg(gpuKind(type.type));
}

} // namespace

QString RenderDeviceList::noGpuReason() const {
  if (devices.isEmpty()) {
    return QCoreApplication::translate("RenderDevice", "Render devices not listed: %1").arg(error);
  }
  if (hasGpu()) {
    return {};
  }
  if (!gpuTypesKnown) {
    return QCoreApplication::translate("RenderDevice", "No GPU for rendering was found");
  }
  if (gpuTypes.isEmpty()) {
    return QCoreApplication::translate("RenderDevice", "No GPU for rendering: this MitCad renders on the CPU only");
  }
  QStringList clauses;
  for (const RenderGpuType& type : gpuTypes) {
    clauses << missingClause(type);
  }
  return QCoreApplication::translate("RenderDevice", "No GPU for rendering: this MitCad renders on %1")
      .arg(clauses.join(QStringLiteral("; ")));
}

QString RenderDeviceList::noGpuNote() const {
  const QString reason = noGpuReason();
  if (reason.isEmpty()) {
    return {};
  }
  // A build of the CPU only, or devices not known: nothing to add.
  if (devices.isEmpty() || (gpuTypesKnown && gpuTypes.isEmpty())) {
    return reason + QLatin1Char('.');
  }
  return QCoreApplication::translate("RenderDevice", "%1. Rendering uses the CPU.").arg(reason);
}

QString RenderDeviceList::gpuTypesDiagnostics() const {
  if (devices.isEmpty()) {
    return QStringLiteral("devices not listed (%1)").arg(error);
  }
  if (!gpuTypesKnown) {
    return QStringLiteral("build GPU types not told by the worker");
  }
  if (gpuTypes.isEmpty()) {
    return QStringLiteral("build GPU types none (the CPU only)");
  }
  QStringList types;
  for (const RenderGpuType& type : gpuTypes) {
    QString why = QStringLiteral("found");
    if (type.missing == QLatin1String("driver")) {
      why = QStringLiteral("none found: driver not loaded");
    } else if (type.missing == QLatin1String("kernels")) {
      why = QStringLiteral("none found: kernels missing");
    } else if (!type.missing.isEmpty()) {
      why = QStringLiteral("none found");
    }
    types << QStringLiteral("%1 (%2)").arg(type.type, why);
  }
  return QStringLiteral("build GPU types %1").arg(types.join(QStringLiteral(", ")));
}

QString RenderDeviceList::settingDiagnostics(const QString& choice) const {
  const RenderDevice* device = nullptr;
  const QString wanted = choice.trimmed().toLower();
  const auto find = [this](const auto& matches) -> const RenderDevice* {
    for (const RenderDevice& entry : devices) {
      if (matches(entry)) {
        return &entry;
      }
    }
    return nullptr;
  };
  if (wanted.isEmpty() || wanted == QLatin1String("auto")) {
    device = automaticDevice();
  } else if (wanted == QLatin1String("cpu")) {
    device = find([](const RenderDevice& entry) { return entry.type == QLatin1String("CPU"); });
  } else {
    device = find([&choice](const RenderDevice& entry) { return entry.id == choice; });
    if (device == nullptr) {
      device = find([&wanted](const RenderDevice& entry) { return entry.type.toLower() == wanted; });
    }
  }
  if (device == nullptr) {
    return QStringLiteral("%1 (not listed)").arg(choice);
  }
  // In English, not as Preferences shows it.
  const QString text = device->type == QLatin1String("CPU") ? QStringLiteral("CPU: %1").arg(device->label())
                                                             : device->label();
  return QStringLiteral("%1 (%2)").arg(choice, text);
}

QString RenderDevice::diagnostics() const {
  QString text = QStringLiteral("backend %1, MetalRT %2 (available %3, default %4); OIDN %5 %6 (%7)")
      .arg(type, metalRT ? QStringLiteral("on") : QStringLiteral("off"),
           metalRTAvailable ? QStringLiteral("yes") : QStringLiteral("no"),
           metalRTDefault ? QStringLiteral("on") : QStringLiteral("off"),
           denoiserType.isEmpty() ? QStringLiteral("unselected") : denoiserType, denoiserName,
           denoiserExecuted ? QStringLiteral("execution confirmed") : QStringLiteral("execution not confirmed"));
  if (!denoiserMessage.isEmpty()) {
    text += QStringLiteral("; ") + denoiserMessage;
  }
  return text;
}

QString renderDeviceChoice() {
  const QSettings settings;
  const QString choice = settings.value(QLatin1String(kDeviceKey)).toString();
  return choice.isEmpty() ? QStringLiteral("auto") : choice;
}

void setRenderDeviceChoice(const QString& choice) {
  QSettings settings;
  settings.setValue(QLatin1String(kDeviceKey), choice);
}

QList<RenderDevice> renderDevices(const QString& worker, QString& error) {
  RenderDeviceList list = renderDeviceList(worker);
  if (!list.error.isEmpty()) {
    error = list.error;
  }
  return list.devices;
}

RenderDeviceList renderDeviceList(const QString& worker, bool listNow) {
  // Per worker: the list is asked for once. Preferences asks off the UI
  // thread (mitcad#5518), so the lists are guarded; the worker runs
  // unlocked.
  static QHash<QString, RenderDeviceList> known;
  static QMutex knownLock;
  {
    const QMutexLocker locker(&knownLock);
    if (const auto found = known.constFind(worker); found != known.constEnd()) {
      return *found;
    }
  }
  RenderDeviceList list;
  if (worker.isEmpty()) {
    list.error = QCoreApplication::translate("RenderDevice", "there is no render worker");
    return list;
  }
  if (!listNow) {
    list.error = QStringLiteral("not listed in this run");
    return list;
  }
  QProcess process;
  process.start(worker, {QStringLiteral("--list-devices")});
  // Finding the GPUs loads their drivers, which can take a moment.
  if (!process.waitForFinished(20000) || process.exitStatus() != QProcess::NormalExit ||
      process.exitCode() != 0) {
    process.kill();
    list.error = QCoreApplication::translate("RenderDevice", "the render worker did not list its devices");
    return list;
  }
  const QJsonObject answer = QJsonDocument::fromJson(process.readAllStandardOutput().trimmed()).object();
  if (answer.value(QStringLiteral("protocol")).toInt() != static_cast<int>(kProtocolVersion)) {
    list.error = QCoreApplication::translate("RenderDevice", "the render worker does not match this MitCad");
    return list;
  }
  list = RenderDeviceList::fromJson(answer);
  const QMutexLocker locker(&knownLock);
  known.insert(worker, list);
  return list;
}

} // namespace mitcad::render
