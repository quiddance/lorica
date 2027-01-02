#ifndef LORICA_BLINK_H_
#define LORICA_BLINK_H_
#include <algorithm>
#include "base/containers/heap_array.h"
#include "base/containers/span.h"
#include "base/memory/scoped_refptr.h"
#include "third_party/blink/renderer/core/core_export.h"

class SkPixmap;
namespace blink {
class DOMArrayBufferView;
class ExecutionContext;
class StaticBitmapImage;
}

namespace lorica::canvas {
CORE_EXPORT void Read(blink::ExecutionContext*, const SkPixmap&);
CORE_EXPORT scoped_refptr<blink::StaticBitmapImage> Export(
    blink::ExecutionContext*, scoped_refptr<blink::StaticBitmapImage>);
}  // namespace lorica::canvas

namespace lorica::media {
CORE_EXPORT bool DiscloseRenderer();
CORE_EXPORT bool DiscloseAdapter();
CORE_EXPORT void ReadPixels(
    blink::ExecutionContext*, blink::DOMArrayBufferView*, size_t offset,
    bool transferred, bool default_buffer, bool readable, bool rgba, bool unsigned_byte,
    int x, int y, int width, int height, int surface_width, int surface_height,
    int alignment, int row_length, int skip_rows, int skip_pixels);

CORE_EXPORT uint64_t AudioChoices(blink::ExecutionContext*);
CORE_EXPORT void Audio(uint64_t, base::span<float>);
CORE_EXPORT void Audio(uint64_t, base::span<uint8_t>);

// Resolve once for the whole result, before exposing any typed array.
template <typename Buffer>
void Offline(blink::ExecutionContext* context, Buffer* output) {
  if (auto choices = AudioChoices(context)) {
    for (unsigned i = 0; i < output->numberOfChannels(); ++i)
      Audio(choices, output->getChannelData(i)->AsSpan());
  }
}

template <typename Array>
void Analyse(blink::ExecutionContext* context, Array* output, size_t written) {
  if (auto choices = AudioChoices(context)) {
    auto samples = output->AsSpan();
    auto prefix = samples.first(std::min(samples.size(), written));
    // Even ordinary JS views can share backing with a playing AudioBuffer.
    // Only the private copy may be borrowed exclusively by Rust.
    using Sample = typename decltype(samples)::value_type;
    auto scratch = base::HeapArray<Sample>::CopiedFrom(prefix);
    Audio(choices, scratch.as_span());
    prefix.copy_from(scratch.as_span());
  }
}
}  // namespace lorica::media
#endif
