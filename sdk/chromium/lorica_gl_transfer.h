#ifndef LORICA_GL_TRANSFER_H_
#define LORICA_GL_TRANSFER_H_

#include <GLES3/gl3.h>
#include "base/memory/stack_allocated.h"
#include "gpu/command_buffer/client/gles2_impl_export.h"

namespace lorica::media {
// GLES2Interface::ReadPixels returns void. Scope a receipt strictly around
// that synchronous call. A missing, short or failed transfer cannot authorize
// touching the caller's existing bytes. Never drain the GL error queue.
class GLES2_IMPL_EXPORT Transfer {
  STACK_ALLOCATED();

 public:
  Transfer(const void* target, int width, int height);
  ~Transfer();
  Transfer(const Transfer&) = delete;
  Transfer& operator=(const Transfer&) = delete;

  static void Copied(const void* target, int width, int rows, int requested);
  bool complete(GLenum storage) const {
    return remaining_ == 0 && (storage == GL_RGB8 || storage == GL_RGBA8 ||
                               storage == GL_SRGB8_ALPHA8);
  }

 private:
  Transfer* const previous_;
  const void* const target_;
  const int width_;
  int remaining_;
};

#if defined(GLES2_IMPL_IMPLEMENTATION)
// Include this header in the GLES2 client implementation translation unit.
namespace {
thread_local Transfer* active_transfer = nullptr;
}

Transfer::Transfer(const void* target, int width, int height)
    : previous_(active_transfer), target_(target), width_(width), remaining_(height) {
  active_transfer = this;
}

Transfer::~Transfer() {
  active_transfer = previous_;
}

void Transfer::Copied(const void* target, int width, int rows, int requested) {
  auto* transfer = active_transfer;
  if (!transfer || transfer->target_ != target)
    return;
  if (width != transfer->width_ || rows <= 0 || rows != requested ||
      rows > transfer->remaining_) {
    transfer->remaining_ = -1;
    return;
  }
  transfer->remaining_ -= rows;
}
#endif
}  // namespace lorica::media
#endif
