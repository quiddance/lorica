// Include in Chromium's browser binder map after the generated mojom header.
#include "lorica_canvas_broker.h"
#include "content/public/browser/weak_document_ptr.h"
#include "mojo/public/cpp/bindings/self_owned_receiver.h"

namespace lorica::fingerprint {
namespace {
Resolve resolver = nullptr;

class Readback final : public mojom::CanvasReadback {
 public:
  explicit Readback(content::RenderFrameHost* frame,
                    std::optional<blink::DedicatedWorkerToken> worker = {})
      : document_(frame->GetWeakDocumentPtr()), worker_(worker) {}

  void Rounding(bool audio, RoundingCallback reply) override;

 private:
  const content::WeakDocumentPtr document_;
  const std::optional<blink::DedicatedWorkerToken> worker_;
};

void Readback::Rounding(bool audio, RoundingCallback reply) {
  auto* frame = document_.AsRenderFrameHostIfValid();
  std::move(reply).Run(frame && resolver
                           ? resolver(frame, worker_ ? &*worker_ : nullptr, audio)
                           : 0);
}

void BindFrame(content::RenderFrameHost* frame,
               mojo::PendingReceiver<mojom::CanvasReadback> receiver) {
  mojo::MakeSelfOwnedReceiver(std::make_unique<Readback>(frame),
                              std::move(receiver));
}

void BindWorker(content::DedicatedWorkerHost* worker,
                mojo::PendingReceiver<mojom::CanvasReadback> receiver) {
  if (auto* frame = worker->GetAncestorRenderFrameHost()) {
    mojo::MakeSelfOwnedReceiver(
        std::make_unique<Readback>(frame, worker->GetToken()),
        std::move(receiver));
  }
}
}  // namespace

void InstallCanvasResolver(Resolve resolve) {
  resolver = resolve;
}
}  // namespace lorica::fingerprint
