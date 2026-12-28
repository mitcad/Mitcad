// SPDX-License-Identifier: MIT
#include "render/RenderDevice.hpp"

#include <algorithm>
#include <string>
#include <vector>

#include <QCoreApplication>
#include <QDebug>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QMutex>
#include <QMutexLocker>
#include <QProcess>
#include <QRegularExpression>
#include <QSettings>

#include "framework/WorkerEndText.hpp"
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
    RenderGpuType entry{type.value(QStringLiteral("type")).toString(), type.value(QStringLiteral("missing")).toString()};
    for (const QJsonValue& gpu : type.value(QStringLiteral("gpus")).toArray()) {
      entry.gpus << gpu.toString();
    }
    list.gpuTypes.append(entry);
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
  if (type.missing == QLatin1String("unsupported")) {
    return QCoreApplication::translate("RenderDevice", "%1, but has no programs for this computer's")
        .arg(gpuKind(type.type));
  }
  return QCoreApplication::translate("RenderDevice", "%1, and none was found").arg(gpuKind(type.type));
}

// Whose the GPU is that the 3D view draws on, from its OpenGL renderer's
// name (mitcad#6956). Unknown: no name yet, a software renderer, a virtual
// GPU or one whose maker the name does not tell.
enum class GpuMaker { Unknown, Nvidia, Amd, Intel, Apple, Qualcomm };

GpuMaker gpuMaker(const QString& renderer) {
  const auto has = [&renderer](const char* word) {
    return renderer.contains(QLatin1String(word), Qt::CaseInsensitive);
  };
  // nouveau names a card by its chip: "NV137", "Mesa NV166".
  static const QRegularExpression chip(QStringLiteral("^(Mesa )?NV[0-9A-F]{2,3}\\b"));
  if (has("NVIDIA") || has("GeForce") || has("Quadro") || has("nouveau") || chip.match(renderer).hasMatch()) {
    return GpuMaker::Nvidia;
  }
  if (has("AMD") || has("Radeon") || has("FirePro") || renderer.startsWith(QLatin1String("ATI "))) {
    return GpuMaker::Amd;
  }
  if (has("Intel")) {
    return GpuMaker::Intel;
  }
  if (renderer.startsWith(QLatin1String("Apple "))) {
    return GpuMaker::Apple;
  }
  return has("Adreno") ? GpuMaker::Qualcomm : GpuMaker::Unknown;
}

// Whether GPUs of that maker render through a GPU type. Metal renders on
// every GPU of a Mac.
bool rendersOn(const RenderGpuType& type, GpuMaker maker) {
  if (type.type == QLatin1String("CUDA") || type.type == QLatin1String("OPTIX")) {
    return maker == GpuMaker::Nvidia;
  }
  if (type.type == QLatin1String("HIP")) {
    return maker == GpuMaker::Amd;
  }
  if (type.type == QLatin1String("ONEAPI")) {
    return maker == GpuMaker::Intel;
  }
  return true;
}

// The GPU's name as its driver gives it, without what Mesa adds about
// itself: "AMD Radeon RX 580 Series (radeonsi, polaris10, LLVM 15.0.7, …)"
// and "Mesa Intel(R) UHD Graphics 620 (KBL GT2)" lose their last brackets
// and the "Mesa", "D3D12 (…)" what is round the name.
QString gpuName(const QString& renderer) {
  QString name = renderer.trimmed();
  static const QRegularExpression wrapped(QStringLiteral("^D3D12 \\((.*)\\)$"));
  if (const QRegularExpressionMatch match = wrapped.match(name); match.hasMatch()) {
    name = match.captured(1).trimmed();
  }
  if (name.startsWith(QLatin1String("Mesa "))) {
    name = name.mid(5);
  }
  static const QRegularExpression details(QStringLiteral("\\s+\\([^()]*\\)$"));
  return name.remove(details);
}

// Whether the 3D view's GPU is of the type's maker but older than what the
// type's kernels are for (mitcad#7165, docs/rendering.md "Devices"), as far
// as its name tells: AMD before RDNA, whose current drivers have no HIP for
// it, so that the worker finds no driver or no GPU; Intel before Arc, which
// Cycles leaves out. A name that fits both ("AMD Radeon(TM) Graphics") is
// not taken for an older one, unless Mesa's brackets give the chip.
bool isOlderGpu(const RenderGpuType& type, const QString& renderer) {
  QString name = renderer;
  name.remove(QStringLiteral("(TM)"), Qt::CaseInsensitive).remove(QStringLiteral("(R)"), Qt::CaseInsensitive);
  if (type.type == QLatin1String("HIP") && gpuMaker(renderer) == GpuMaker::Amd) {
    static const QRegularExpression model(
        QStringLiteral("\\b(Vega|VII|FirePro|HD ?\\d{4}[A-Z]?|R[579]|RX [456]\\d\\d[A-Z]?|Pro [45]\\d\\d[A-Z]?|"
                       "WX ?\\d{4}|Radeon (5[2-5]0X?|6[23][05]))\\b"),
        QRegularExpression::CaseInsensitiveOption);
    static const QRegularExpression chip(
        QStringLiteral("\\b(cedar|redwood|juniper|cypress|hemlock|palm|sumo2?|barts|turks|caicos|cayman|aruba|tahiti|"
                       "pitcairn|verde|oland|hainan|bonaire|kaveri|kabini|mullins|hawaii|tonga|iceland|carrizo|fiji|"
                       "stoney|polaris1[0-2]|vegam|vega[12]\\d|raven2?|renoir)\\b"),
        QRegularExpression::CaseInsensitiveOption);
    return model.match(name).hasMatch() || chip.match(name).hasMatch();
  }
  if (type.type == QLatin1String("ONEAPI") && gpuMaker(renderer) == GpuMaker::Intel) {
    static const QRegularExpression model(QStringLiteral("\\b(U?HD|Iris)\\b"), QRegularExpression::CaseInsensitiveOption);
    return model.match(name).hasMatch();
  }
  return false;
}

// This computer's GPUs of the type that the build has no kernels for, by
// name: the worker's "unsupported" ones, else the 3D view's when it is an
// older one. Empty: none known.
QString gpusWithoutKernels(const RenderGpuType& type, const QString& renderer) {
  if (type.missing == QLatin1String("unsupported")) {
    return type.gpus.join(QStringLiteral(", "));
  }
  const bool none = type.missing == QLatin1String("driver") || type.missing == QLatin1String("device");
  return none && isOlderGpu(type, renderer) ? gpuName(renderer) : QString();
}

} // namespace

bool RenderDeviceList::rendersOnOthersOnly(const QString& renderer) const {
  const GpuMaker maker = gpuMaker(renderer);
  return maker != GpuMaker::Unknown && !gpuTypes.isEmpty() &&
         std::none_of(gpuTypes.begin(), gpuTypes.end(),
                      [maker](const RenderGpuType& type) { return rendersOn(type, maker); });
}

QString RenderDeviceList::noGpuReason(const QString& renderer) const {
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
  const GpuMaker maker = gpuMaker(renderer);
  if (rendersOnOthersOnly(renderer)) {
    // Not a missing driver: the computer's GPU is another maker's
    // (mitcad#6956).
    QStringList kinds;
    for (const RenderGpuType& type : gpuTypes) {
      kinds << gpuKind(type.type);
    }
    return QCoreApplication::translate("RenderDevice",
                                       "The Rendered view and Render Image use the CPU: this MitCad renders on %1 "
                                       "only, and this computer's GPU (%2) is not one")
        .arg(kinds.join(QStringLiteral(", ")), gpuName(renderer));
  }
  QStringList clauses;
  for (const RenderGpuType& type : gpuTypes) {
    // Of another maker's GPUs nothing is missing here.
    if (maker != GpuMaker::Unknown && !rendersOn(type, maker)) {
      continue;
    }
    // No driver to look for: the GPU is there, without kernels for it
    // (mitcad#7165).
    if (const QString gpus = gpusWithoutKernels(type, renderer); !gpus.isEmpty()) {
      return QCoreApplication::translate("RenderDevice",
                                         "The Rendered view and Render Image use the CPU: this MitCad renders on %1, "
                                         "but has no programs for this computer's GPU (%2)")
          .arg(gpuKind(type.type), gpus);
    }
    clauses << missingClause(type);
  }
  return QCoreApplication::translate("RenderDevice", "No GPU for rendering: this MitCad renders on %1")
      .arg(clauses.join(QStringLiteral("; ")));
}

QString RenderDeviceList::noGpuNote(const QString& renderer) const {
  const QString reason = noGpuReason(renderer);
  if (reason.isEmpty()) {
    return {};
  }
  // A build of the CPU only, or devices not known: nothing to add.
  if (devices.isEmpty() || (gpuTypesKnown && gpuTypes.isEmpty())) {
    return reason + QLatin1Char('.');
  }
  const GpuMaker maker = gpuMaker(renderer);
  const bool withoutKernels =
      gpuTypesKnown && std::any_of(gpuTypes.begin(), gpuTypes.end(), [&renderer, maker](const RenderGpuType& type) {
        return (maker == GpuMaker::Unknown || rendersOn(type, maker)) && !gpusWithoutKernels(type, renderer).isEmpty();
      });
  if (gpuTypesKnown && (rendersOnOthersOnly(renderer) || (withoutKernels && maker != GpuMaker::Unknown))) {
    return QCoreApplication::translate("RenderDevice", "%1. The 3D view still draws on it.").arg(reason);
  }
  if (withoutKernels) {
    // The worker names the GPU; what the 3D view draws on is not known.
    return reason + QLatin1Char('.');
  }
  return QCoreApplication::translate("RenderDevice", "%1. Rendering uses the CPU.").arg(reason);
}

QString RenderDeviceList::gpuTypesDiagnostics(const QString& renderer) const {
  if (devices.isEmpty()) {
    return QStringLiteral("devices not listed (%1)").arg(error);
  }
  if (!gpuTypesKnown) {
    return QStringLiteral("build GPU types not told by the worker");
  }
  if (gpuTypes.isEmpty()) {
    return QStringLiteral("build GPU types none (the CPU only)");
  }
  const GpuMaker maker = gpuMaker(renderer);
  QStringList types;
  for (const RenderGpuType& type : gpuTypes) {
    QString why = QStringLiteral("found");
    if (!type.missing.isEmpty() && maker != GpuMaker::Unknown && !rendersOn(type, maker)) {
      why = QStringLiteral("not for this computer's GPU, %1").arg(gpuName(renderer));
    } else if (const QString gpus = gpusWithoutKernels(type, renderer); !gpus.isEmpty()) {
      why = QStringLiteral("no kernels for this computer's GPU, %1").arg(gpus);
    } else if (type.missing == QLatin1String("driver")) {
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
    const bool started = process.error() != QProcess::FailedToStart;
    qWarning().noquote() << QStringLiteral("Render worker's device list: %1")
                                .arg(process.state() != QProcess::NotRunning ? QStringLiteral("no answer in 20 s")
                                     : started ? workerEndText(process.exitCode(),
                                                               process.exitStatus() == QProcess::CrashExit)
                                               : QStringLiteral("not started: %1").arg(process.errorString()));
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
