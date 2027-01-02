// Standalone SDK test. Build with the Chromium and ANGLE include roots.
#define GLES2_IMPL_IMPLEMENTATION
#include "../chromium/lorica_gl_transfer.h"

#include <cassert>
#include <thread>

int main() {
  using lorica::media::Transfer;
  unsigned char first = 0;
  unsigned char second = 0;
  Transfer outer(&first, 2, 3);
  assert(!outer.complete(GL_RGBA8));
  Transfer::Copied(&second, 2, 3, 3);
  std::thread other([&] { Transfer::Copied(&first, 2, 3, 3); });
  other.join();
  assert(!outer.complete(GL_RGBA8));
  Transfer::Copied(&first, 2, 1, 1);
  {
    Transfer partial(&first, 2, 2);
    Transfer::Copied(&first, 2, 1, 2);
    assert(!partial.complete(GL_RGBA8));
  }
  {
    Transfer clipped(&second, 2, 1);
    Transfer::Copied(&second, 1, 1, 1);
    assert(!clipped.complete(GL_RGBA8));
  }
  assert(!outer.complete(GL_RGBA8));
  Transfer::Copied(&first, 2, 2, 2);
  assert(outer.complete(GL_RGB8));
  assert(outer.complete(GL_RGBA8));
  assert(outer.complete(GL_SRGB8_ALPHA8));
  assert(!outer.complete(GL_RGBA16F));
}
