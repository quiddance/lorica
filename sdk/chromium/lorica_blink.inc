// The host supplies CanvasEnabled() and the generated mojom header.
#include "lorica_blink.h"
#include "lorica_sdk.h"
#include "mojo/public/cpp/bindings/remote.h"
#include "third_party/blink/public/platform/browser_interface_broker_proxy.h"
#include "third_party/blink/renderer/core/dom/document.h"
#include "third_party/blink/renderer/core/execution_context/execution_context.h"
#include "third_party/blink/renderer/core/frame/local_dom_window.h"
#include "third_party/blink/renderer/platform/graphics/unaccelerated_static_bitmap_image.h"
#include "third_party/blink/renderer/platform/wtf/casting.h"
#include "third_party/skia/include/core/SkData.h"
#include "third_party/skia/include/core/SkImage.h"
#include "third_party/skia/include/core/SkPixmap.h"

namespace lorica::canvas {
namespace {
uint64_t Choices(blink::ExecutionContext* context) {
  if (!CanvasEnabled() || !context || context->IsContextDestroyed())
    return 0;
  if (auto* window = blink::DynamicTo<blink::LocalDOMWindow>(context)) {
    if (!window->GetFrame() || !window->document() ||
        window->document()->IsPrerendering())
      return 0;
  } else if (!context->IsDedicatedWorkerGlobalScope()) {
    return 0;
  }

  // Re-resolve at the read boundary. A context may survive a partition
  // move or page restore. Never retain a decision across those events.
  mojo::Remote<mojom::CanvasReadback> remote;
  context->GetBrowserInterfaceBroker().GetInterface(
      remote.BindNewPipeAndPassReceiver());
  uint64_t choices = 0;
  return remote->Rounding(&choices) ? choices : 0;
}

bool Apply(uint64_t choices, const SkPixmap& pixels) {
  uint8_t format;
  switch (pixels.colorType()) {
    case kRGBA_8888_SkColorType:
      format = 0;
      break;
    case kBGRA_8888_SkColorType:
      format = 1;
      break;
    case kRGBA_F16_SkColorType:
      format = 2;
      break;
    case kRGBA_F32_SkColorType:
      format = 3;
      break;
    default:
      return false;
  }
  return lorica_canvas_read(choices, static_cast<uint8_t*>(pixels.writable_addr()),
                            pixels.computeByteSize(), pixels.width(),
                            pixels.height(), pixels.rowBytes(), format);
}
}  // namespace

void Read(blink::ExecutionContext* context, const SkPixmap& pixels) {
  if (uint64_t choices = Choices(context))
    Apply(choices, pixels);
}

scoped_refptr<blink::StaticBitmapImage> Export(
    blink::ExecutionContext* context,
    scoped_refptr<blink::StaticBitmapImage> snapshot) {
  if (!snapshot)
    return nullptr;
  uint64_t choices = Choices(context);
  if (!choices)
    return snapshot;
  auto image = snapshot->PaintImageForCurrentFrame();
  if (!image || image.IsPaintWorklet())
    return nullptr;
  const auto info = image.GetSkImageInfo().makeAlphaType(kUnpremul_SkAlphaType);
  const size_t stride = info.minRowBytes();
  const size_t size = info.computeByteSize(stride);
  if (!size || SkImageInfo::ByteSizeOverflowed(size))
    return nullptr;
  // Immutable snapshots can alias the drawing surface. Only write a new
  // encoder buffer and keep it alive through asynchronous blob encoding.
  auto data = SkData::MakeZeroInitialized(size);
  SkPixmap pixels(info, data->writable_data(), stride);
  if (!image.readPixels(info, pixels.writable_addr(), stride, 0, 0))
    return nullptr;
  if (!Apply(choices, pixels))
    return snapshot;
  auto raster = SkImages::RasterFromData(info, std::move(data), stride);
  if (!raster)
    return nullptr;
  return blink::UnacceleratedStaticBitmapImage::Create(
      std::move(raster), snapshot->Orientation(), snapshot->GetHdrMetadata());
}
}  // namespace lorica::canvas
