// SPDX-License-Identifier: MIT
#pragma once

// What the render worker asks of a renderer (docs/rendering.md): a scene of
// triangle meshes, a view (camera and image size) and a sample count; it
// gets progressive frames back through a FrameSink. Plain C++17: the
// renderer behind it (Cycles, CyclesRenderer.cpp) is compiled on its own,
// so nothing else includes the renderer's headers.

#include <array>
#include <cstdint>
#include <memory>
#include <optional>
#include <string>
#include <vector>

namespace mitcad::render {

// A body's physically based material: its appearance's parameters
// (core/model-base/src/appearance.rs), mapped to Cycles' Principled BSDF.
// Colours are linear RGB.
struct MaterialData {
  std::array<float, 3> baseColor{0.6f, 0.6f, 0.62f};
  float metallic = 0.0f;
  float roughness = 0.4f;
  float specular = 1.0f; // the weight of a dielectric's specular reflection
  float transmission = 0.0f;
  float ior = 1.5f;
  float coat = 0.0f;
  float coatRoughness = 0.03f;
  std::array<float, 3> emissionColor{1.0f, 1.0f, 1.0f};
  float emission = 0.0f; // strength; 0 emits nothing
  float opacity = 1.0f;
  // An image for the base colour (mitcad#53): a file the renderer reads
  // (absolute; empty: none), projected in the body's own coordinates
  // ("Materials" in docs/rendering.md): one repeat of the image is
  // textureSize mm, turned by textureRotation (radians) about the
  // projection's axis; planar along Z, else from the three axes.
  std::string texture;
  std::array<float, 2> textureSize{100.0f, 100.0f};
  float textureRotation = 0.0f;
  bool texturePlanar = false;
  // By the mesh's own texture coordinates (MeshData::uvs, mitcad#1862):
  // the image once over 0 to 1 of each, its size and rotation not used. A
  // mesh without them is projected as box.
  bool textureUv = false;
  // Along the grain (mitcad#2186, GrainProjection.hpp): each face from its
  // own plane, the image's width along its longest side, then turned and
  // scaled as planar and box are.
  bool textureGrain = false;
  // Around an axis (mitcad#8222, RingProjection.hpp): the image's width
  // round it, its height along a cylinder's side and outward on its ends,
  // then turned and scaled as the others are.
  bool textureRings = false;
  // The texture's other maps (mitcad#313, mitcad#314): files as `texture`
  // (empty: none), with its projection, size and rotation, also when the
  // base colour's image is not there. A tangent-space normal map (OpenGL
  // convention, green up), roughness and metalness (grey, they replace
  // the values above) and ambient occlusion (grey, multiplies the base
  // colour).
  std::string normalMap;
  std::string roughnessMap;
  std::string metalnessMap;
  std::string occlusionMap;
  // A grey height map (mitcad#4093): white stands displacementAmount mm
  // above black, shaded as a bump of the surface (the mesh is not moved),
  // with the same projection, size and rotation.
  std::string displacementMap;
  float displacementAmount = 0.5f;
  // The colour channel a grey map's values are in (mitcad#1862: an image
  // that packs several, as glTF's metalness in blue, roughness in green
  // and occlusion in red): 0 red, 1 green, 2 blue; -1 the grey value.
  int roughnessChannel = -1;
  int metalnessChannel = -1;
  int occlusionChannel = -1;
  // The roughness and metalness maps' values multiplied by these
  // (mitcad#1874: glTF's roughness and metalness factors, which scale
  // their image's channels); 1: the maps' values as they are.
  float roughnessFactor = 1.0f;
  float metalnessFactor = 1.0f;
  // The base colour image's colour multiplied by this (mitcad#3712: the
  // texture's tint, glTF's base colour factor), linear; white: the image
  // as it is. Only with an image.
  std::array<float, 3> textureTint{1.0f, 1.0f, 1.0f};
  // The base colour image's alpha times `opacity` is the surface's alpha
  // (a decal, mitcad#2244: the image's transparent pixels show what lies
  // behind); otherwise its alpha is not read.
  bool textureAlpha = false;
  // The appearance's name, for files that keep it (glTF's materials,
  // mitcad#1826); the renderer does not read it.
  std::string name;

  bool hasMaps() const {
    return !normalMap.empty() || !roughnessMap.empty() || !metalnessMap.empty() || !occlusionMap.empty() ||
           !displacementMap.empty();
  }
};

// A body's triangles in its own coordinates (mm), with smooth normals per
// vertex (faces keep their own vertices, so their edges stay sharp).
struct MeshData {
  std::string name;
  std::vector<float> positions; // x, y, z per vertex
  std::vector<float> normals;   // per vertex, as positions
  std::vector<std::uint32_t> indices; // three per triangle, counter-clockwise seen from outside
  // Texture coordinates per vertex (u, v: u to the image's right, v up
  // it), where the shape's mesh body faces have them (mitcad#1862: an
  // imported mesh's); zeros for faces without. Empty: none.
  std::vector<float> uvs;
  // How many triangles each face of the shape has, in the order of its
  // faces (mitcad#53; the triangles come face by face): faces with a
  // material of their own are named by their index here. Empty: one face.
  std::vector<std::uint32_t> faceTriangles;
  // How many triangles meshOf turned round to face out of the solid
  // (mitcad#319: a triangulation wound the other way); for the log, not sent.
  std::uint32_t turned = 0;
};

// Faces of a body with a material of their own (mitcad#53: appearances of
// faces), which overrides the body's.
struct FaceMaterial {
  std::vector<std::uint32_t> faces; // indices into the mesh's faceTriangles
  MaterialData material;
  std::string materialKey;
};

// A body in the scene: one of its meshes, placed and with a material.
// Bodies that show the same mesh (occurrences of a component) share it.
struct BodyData {
  std::string id;   // the body's uid, with "@<occurrence>" when placed by one
  std::string mesh; // the key of a mesh the renderer holds (its content hash)
  // Where the body is placed: a row-major 3 x 4 matrix (rotation and
  // translation, mm). Double precision, for a body far from the design's
  // origin: the scene is given to the worker about a place near what is
  // rendered (render::Origin, mitcad#7853), and the renderer takes floats.
  std::array<double, 12> transform{1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0};
  MaterialData material;
  // Identifies the material: bodies with the same key share a shader (the
  // worker uses the material's JSON text).
  std::string materialKey;
  // Faces with materials of their own.
  std::vector<FaceMaterial> faces;
  // The way the body's own wood grain runs, in its coordinates (a Build
  // panel whose Grain is set, mitcad#2604; GrainProjection.hpp, rule 7.);
  // none: each face's longest side. The axis of images laid around one too
  // (RingProjection.hpp; none: Z).
  std::optional<std::array<double, 3>> grain;

  // Identifies the materials of the body and its faces: bodies of the same
  // mesh with the same look share a Cycles mesh. One laid along the grain
  // carries its body's grain offset in its mesh (GrainProjection.hpp,
  // grainOffset, mitcad#2605), so its key names the body too, and its own
  // grain's direction (mitcad#2604), as one laid around an axis does
  // (mitcad#8222).
  std::string lookKey() const {
    std::string key = materialKey;
    bool textureGrain = material.textureGrain;
    bool textureRings = material.textureRings;
    for (const FaceMaterial& group : faces) {
      key += '|';
      for (const std::uint32_t face : group.faces) {
        key += std::to_string(face) + ',';
      }
      key += group.materialKey;
      textureGrain = textureGrain || group.material.textureGrain;
      textureRings = textureRings || group.material.textureRings;
    }
    if (textureGrain) {
      key += "|grain of " + id;
    }
    if ((textureGrain || textureRings) && grain) {
      key += " along " + std::to_string((*grain)[0]) + ',' + std::to_string((*grain)[1]) + ',' +
             std::to_string((*grain)[2]);
    }
    return key;
  }
};

// A change of the scene (docs/rendering.md, "Scene updates"): the meshes
// the renderer does not hold yet, the meshes it may forget, and every body
// of the scene. The renderer keeps the meshes it holds and the bodies that
// did not change, and touches only what did.
struct SceneUpdate {
  std::vector<std::pair<std::string, MeshData>> meshes; // new ones, by key
  std::vector<std::string> released;                    // keys no body uses any more
  std::vector<BodyData> bodies;
  // A floor under the bodies that only catches their shadows.
  bool ground = true;
};

// What an update changed, by body id.
struct SceneChanges {
  std::vector<std::string> added;   // new bodies
  std::vector<std::string> changed; // another mesh or material
  std::vector<std::string> moved;   // only another placement
  std::vector<std::string> removed;
  int kept = 0;          // bodies left as they were
  int meshes = 0;        // meshes the renderer holds
  int instanced = 0;     // bodies that share their mesh with another body
  bool restarted = false; // something changed: the render started again
  // What could not be as asked (a texture image the renderer cannot read:
  // the base colour instead; a map it cannot read is left out).
  std::vector<std::string> warnings;
};

// A light of the user's own (the render settings' `lights`, mitcad#54):
// where it is, where it shines, its colour and power. Lengths in mm, Z up;
// with `camera` the position and direction are relative to the camera (x
// to the right, y up, z toward the viewer, from the eye) and follow the
// view.
struct LightData {
  enum class Kind { Point, Spot, Area, Sun };
  Kind kind = Kind::Point;
  bool camera = false;
  std::array<double, 3> position{0, 0, 200};
  std::array<double, 3> direction{0, 0, -1}; // where it shines
  std::array<float, 3> color{1, 1, 1};       // linear RGB
  // Watts (point, spot, area: a 5 W light 300 mm away gives 4.4 W/m²), or
  // W/m² (sun).
  float power = 5.0f;
  float size = 20.0f;  // the ball's diameter, the area's width or diameter (mm)
  float sizeY = 20.0f; // the rectangle's height (mm)
  bool disc = false;   // an area light's shape
  float spotAngle = 0.7853982f; // the cone's full angle
  float spotBlend = 0.15f;
  float angle = 0.02f; // a sun's angular diameter
};

// The light around the bodies, what the camera sees behind them and the
// ground (the document's render settings, mitcad#47,
// core/model-base/src/render_settings.rs; exposure and the view transform are
// the display's, RenderImage.hpp). Angles in radians, lengths in mm, Z up.
struct EnvironmentData {
  enum class Preset { Studio, StudioWhite, StudioDark, Outdoor, Image };
  Preset preset = Preset::Studio;
  float strength = 1.0f;
  float rotation = 0.0f; // the studio's lights or the image, about Z
  float sunElevation = 0.7853982f;
  float sunAzimuth = 3.9269908f; // counter-clockwise from X
  std::string image; // an equirectangular .hdr or .exr, absolute
  // The camera sees the environment; otherwise the film is transparent and
  // the display composites the bodies over its own background.
  bool background = false;
  bool groundShadows = true;
  bool groundReflections = false;
  bool groundAtHeight = false; // else under the lowest body
  double groundHeight = 0.0;
  // The user's lights that are on (mitcad#54).
  std::vector<LightData> lights;
};

// A box in the scene (mm): its least and its greatest corner.
struct ViewBounds {
  std::array<double, 3> low{};
  std::array<double, 3> high{};
};

// The camera of the 3D view and the image size.
struct ViewData {
  std::uint64_t sequence = 0; // frames say which view they show
  bool perspective = false;
  std::array<double, 3> eye{0, -1, 0};
  std::array<double, 3> target{0, 0, 0};
  std::array<double, 3> up{0, 0, 1};
  // Half the height of the view at the target (mm): with the eye's
  // distance the field of view of a perspective camera, the scale of an
  // orthographic one.
  double halfHeight = 100.0;
  int width = 0; // pixels
  int height = 0;
  // The box of the bodies the picture frames, when it leaves out others
  // absurdly far away (mitcad#7847): the camera of an orthographic view
  // stands behind the bodies that reach into it, and the ground lies under
  // them. Behind bodies 26 000 km away single precision could not tell the
  // framed ones apart. None: all bodies.
  std::optional<ViewBounds> bounds;
};

// A frame's buffers (FrameSink::beginFrame), each width x height RGBA half
// floats, rows from the bottom up as the renderer writes them:
// - `light`: the render's light, premultiplied, linear: the bodies (and the
//   environment when the camera sees it) over a transparent ground;
// - `catcher` (mitcad#54), when the frame has a ground over a background
//   the display composites: per pixel the factor the ground changes the
//   light behind it by (Cycles' shadow catcher pass: the ground's light
//   with the bodies divided by its light without them; RGB, A unused):
//   below 1 in shadows, coloured in the bodies' reflections. The display
//   shows light + (1 - alpha) * catcher * background.
struct FrameBuffers {
  std::uint16_t* light = nullptr;
  std::uint16_t* catcher = nullptr;
};

// An optional transport-owned display buffer. Cycles can fill this allocation
// directly, then publish it once the batch's sample/denoising metadata is known.
// Destruction without publication discards the write and releases its locks.
class DirectFrame {
public:
  virtual ~DirectFrame() = default;
  virtual FrameBuffers buffers() const = 0;
  virtual void publish(std::uint64_t view, int samples, bool denoised, bool catcher) = 0;
  virtual void discard() {}
  virtual void* nativeMetalBuffer() const { return nullptr; }
  virtual std::size_t nativeMetalBufferSize() const { return 0; }
  virtual void* nativeCatcherMetalBuffer() const { return nullptr; }
  virtual std::size_t nativeCatcherMetalBufferSize() const { return 0; }
};

struct DeviceInfo;

// Where the renderer's frames go. Called from the renderer's own thread.
class FrameSink {
public:
  virtual ~FrameSink() = default;
  // The buffers for a frame (null `light` to skip it; `catcher` only when
  // asked for with `withCatcher`). `full` is the size the view asked for;
  // a frame is smaller while it refines from a lower resolution.
  virtual FrameBuffers beginFrame(int width, int height, int fullWidth, int fullHeight, bool withCatcher) = 0;
  // The frame is complete; `denoised` when it is a denoised image (a
  // preview or the final one).
  virtual void endFrame(std::uint64_t view, int samples, bool denoised) = 0;
  // All samples of the view are rendered.
  virtual void finished(std::uint64_t view, int samples, double seconds) = 0;
  // The actual denoising device, after its first successful frame.
  virtual void denoisingDevice(const DeviceInfo&) {}
  virtual bool directDisplayBuffers() const { return false; }
  virtual std::shared_ptr<DirectFrame> beginDisplayFrame(int, int, int, int) { return {}; }
  virtual bool metalDisplayBuffers() const { return false; }
  virtual void displayInteropUsed() {}
  // Evidence from the completed native auxiliary conversion, not a capability.
  virtual void auxiliaryNativeUsed(bool, bool) {}
  virtual void auxiliaryNativeCompared(unsigned, bool) {}
};

struct DenoiserInfo {
  std::string id;
  std::string type;
  std::string name;
  bool executed = false;
  std::string message;
};

// A device the renderer can render on (mitcad#50, docs/rendering.md
// "Devices").
struct DeviceInfo {
  std::string id;   // unique on the machine: "CPU", or Cycles' id of a GPU ("CUDA_<name>_<bus id>")
  std::string type; // CPU, CUDA, OPTIX, HIP, METAL or ONEAPI
  std::string name; // as its vendor names it
  // A completed denoise ran on the rendering GPU (not mere capability).
  bool denoisesOnDevice = false;
  // Metal diagnostics: enumeration reports the automatic policy; a running
  // renderer reports the actual device state (including Cycles overrides).
  bool metalRTAvailable = false;
  bool metalRTDefault = false;
  bool metalRT = false;
  bool denoiserAvailable = false; // Cycles reports OIDN support on this GPU.
  DenoiserInfo denoiser{}; // Selected at startup; confirmed after a successful denoise.
};

class Renderer {
public:
  virtual ~Renderer() = default;
  // Name, version and device, for the log.
  virtual std::string description() const = 0;
  // Each call changes the scene, the view or the samples and restarts the
  // render (from a lower resolution while the view changes); a scene
  // update that changes nothing does not.
  virtual SceneChanges updateScene(const SceneUpdate& update) = 0;
  virtual void setView(const ViewData& view) = 0;
  // Retains the scene and accumulated samples while a document is hidden.
  virtual void setPaused(bool paused) = 0;
  // Acknowledged by the render thread, rather than the requested pause flag.
  virtual bool isPaused() const { return false; }
  virtual void setSamples(int samples) = 0;
  // Sample counts at which the render also shows a denoised preview at
  // full resolution (besides its first frame and the last one); none by
  // default: each costs a denoise of the full image (docs/rendering.md,
  // "Previews").
  virtual void setPreviews(const std::vector<int>& samples) = 0;
  // The environment, background and ground; empty, or why it is not quite
  // as asked (an image that cannot be read: the studio instead).
  virtual std::string setEnvironment(const EnvironmentData& environment) = 0;
  // Blocks until the current view's samples are done (benchmarks, the
  // final render).
  virtual void wait() = 0;

  // The final render (mitcad#48): whether the image is denoised once its
  // samples are done (the default), and a time limit in seconds that ends
  // the render before them (0: none).
  virtual void setFinal(bool denoise, double timeLimit) = 0;
  // The samples rendered so far of the current view.
  virtual int currentSample() const = 0;

  // The device it renders on (mitcad#50).
  virtual DeviceInfo device() const = 0;
  // Why the device stopped rendering (empty while it works): the render
  // stops, and only another renderer helps.
  virtual std::string deviceError() const = 0;
};

// How the renderer starts.
struct RendererOptions {
  bool interactive = false;
  // The device (one of cyclesDevices()); an empty id is the CPU.
  DeviceInfo device;
  // Cycles' runtime resource root: lib/kernel_*.cubin.zst for CUDA and
  // source/{kernel,util} for Metal; empty: next to the executable.
  std::string kernelFolder;
  // Test-only, independent of the render device: empty/auto, cpu or metal.
  std::string denoisingDevice;
  std::string testDenoisingFailure;
  bool testNativePassComparison = false;
  bool cpuDenoisingFallback = false; // Retries ignore GPU overrides and test failures.
  // Test-only (mitcad#2686, the worker's MITCAD_RENDER_TEST_THREAD_EXCEPTION):
  // the renderer's first progress callback on Cycles' session thread throws
  // an exception that escapes that thread, as Cycles' own std::bad_alloc did
  // when a device's working memory could not be allocated: "bad_alloc"
  // throws std::bad_alloc, other text a std::runtime_error with it.
  std::string testThreadException;
};

// The devices of this build of Cycles on this machine: the CPU, then those
// of these GPU types ("CUDA", ...) in Cycles' order. Only these types'
// runtimes are initialised, in this process, which a broken driver can end
// (mitcad#8167): the worker lists them in children (DeviceProbe.hpp).
// Initialises Cycles' paths (with `kernelFolder`) the first time.
std::vector<DeviceInfo> cyclesDevices(const std::string& kernelFolder, const std::vector<std::string>& gpuTypes);

// Called with a GPU type just before Cycles initialises its runtime (tests:
// DeviceProbe.hpp testGpuListing).
void setGpuListingHook(void (*hook)(const char* type));

// Open Image Denoise's own view of the GPUs (mitcad#202, the worker's
// --probe-denoiser): a line with the physical devices it finds, then a line
// per GPU of these types (cyclesDevices()) saying whether OIDN creates and commits its
// device there with the arguments Cycles' GPU denoiser uses, or OIDN's
// error (which Cycles does not read).
std::vector<std::string> probeDenoisers(const std::string& kernelFolder, const std::vector<std::string>& gpuTypes);

// Why a GPU type of the build has no device on this machine (mitcad#5527):
// none of its kind was found; its driver's library did not load; this
// installation lacks its kernels; the driver has GPUs of the type, but there
// are no kernels for any of them (mitcad#7165: an older AMD GPU).
constexpr const char* kGpuMissingDevice = "device";
constexpr const char* kGpuMissingDriver = "driver";
constexpr const char* kGpuMissingKernels = "kernels";
constexpr const char* kGpuMissingSupport = "unsupported";
// The type was skipped (mitcad#8167, DeviceProbe.hpp): the process that
// listed it crashed, did not answer in time, or could not be started.
constexpr const char* kGpuMissingCrashed = "crashed";
constexpr const char* kGpuMissingTimeout = "timeout";
constexpr const char* kGpuMissingProbe = "probe";

// A GPU type this build of Cycles renders on (CUDA, OPTIX, HIP, METAL or
// ONEAPI) and, when cyclesDevices() has no device of it, why (one of
// kGpuMissing*; empty when it has one).
struct GpuTypeInfo {
  std::string type;
  std::string missing;
  std::vector<std::string> unsupported; // with kGpuMissingSupport: those GPUs' names
};

// The GPU types of this build, in the automatic choice's order; empty for a
// build with the CPU only. Initialises nothing.
std::vector<std::string> cyclesGpuTypes();

// One of them on this machine (the worker's --list-devices "gpu_types",
// mitcad#5527). Initialises that type's runtime as cyclesDevices() does.
GpuTypeInfo cyclesGpuType(const std::string& kernelFolder, const std::string& type);

// Cycles on the options' device; null with the reason in `error` when it
// cannot start. Interactive: each change restarts from a lower resolution,
// and its first frame is denoised as a preview (Open Image Denoise's fast
// quality), as are the full-resolution previews asked for, and the last
// frame (its high quality); once such a preview is shown, noisy frames are
// not. Otherwise (benchmarks, the final render) all samples are rendered at
// full size, the image as it is so far comes every second or two, and it
// is denoised once at the end; on a GPU that supports it, on the GPU. A device
// that fails later (its kernels cannot load, its memory runs out) stops
// the render; deviceError() then says why (RenderDevices.hpp falls back to
// the CPU).
std::unique_ptr<Renderer> makeCyclesRenderer(FrameSink& sink, const RendererOptions& options, std::string& error);

} // namespace mitcad::render
