#ifndef LORICA_BLINK_H_
#define LORICA_BLINK_H_
#include "base/memory/scoped_refptr.h"
#include "third_party/blink/renderer/core/core_export.h"

class SkPixmap;
namespace blink {
class ExecutionContext;
class StaticBitmapImage;
}

namespace lorica::canvas {
CORE_EXPORT void Read(blink::ExecutionContext*, const SkPixmap&);
CORE_EXPORT scoped_refptr<blink::StaticBitmapImage> Export(
    blink::ExecutionContext*, scoped_refptr<blink::StaticBitmapImage>);
}  // namespace lorica::canvas
#endif
