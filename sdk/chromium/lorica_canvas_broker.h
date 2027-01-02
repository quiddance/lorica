#ifndef LORICA_CANVAS_BROKER_H_
#define LORICA_CANVAS_BROKER_H_

#include <cstdint>
#include "content/common/content_export.h"
#include "third_party/blink/public/common/tokens/tokens.h"

namespace content {
class RenderFrameHost;
}

namespace lorica::fingerprint {
using Resolve = uint64_t (*)(content::RenderFrameHost*,
                             const blink::DedicatedWorkerToken*, bool audio);
CONTENT_EXPORT void InstallCanvasResolver(Resolve resolve);
}  // namespace lorica::fingerprint
#endif
