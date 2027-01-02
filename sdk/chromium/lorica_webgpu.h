#ifndef LORICA_WEBGPU_H_
#define LORICA_WEBGPU_H_
#include "lorica_blink.h"
#include "third_party/blink/renderer/modules/webgpu/gpu_adapter_info.h"
#include "third_party/blink/renderer/platform/heap/garbage_collected.h"

namespace lorica::media {
// Used by both GPUAdapter.info and GPUDevice.adapterInfo. Preserve actual
// capabilities, including subgroup configuration and fallback status.
inline blink::GPUAdapterInfo* AdapterInfo(uint32_t minimum, uint32_t maximum,
                                          bool fallback) {
  if (DiscloseAdapter())
    return nullptr;
  return blink::MakeGarbageCollected<blink::GPUAdapterInfo>(
      blink::String(), blink::String(), minimum, maximum, fallback);
}
}  // namespace lorica::media
#endif
