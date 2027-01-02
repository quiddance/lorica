// Include once in the browser adapter translation unit.
#ifndef LORICA_FINGERPRINT_INC_
#define LORICA_FINGERPRINT_INC_

#include <cstdint>
#include <map>
#include <memory>
#include <string>
#include <variant>

#include "base/memory/weak_ptr.h"
#include "base/scoped_observation.h"
#include "base/supports_user_data.h"
#include "content/public/browser/browser_context.h"
#include "content/public/browser/dedicated_worker_service.h"
#include "content/public/browser/page.h"
#include "content/public/browser/render_frame_host.h"
#include "content/public/browser/storage_partition.h"
#include "content/public/browser/storage_partition_config.h"
#include "content/public/browser/weak_document_ptr.h"
#include "content/public/browser/web_contents.h"
#include "content/public/browser/web_contents_observer.h"
#include "content/public/browser/web_contents_user_data.h"
#include "lorica_sdk.h"
#include "lorica_workers.h"
#include "url/origin.h"

namespace lorica::fingerprint {

// UI sequence only. Keep the closed marker on the context so late callbacks
// during deferred off-the-record destruction cannot start another session.
class Owner final : public base::SupportsUserData::Data {
 public:
  ~Owner() override;
  explicit Owner(bool off_the_record);
  static Owner& Get(content::BrowserContext* context) {
    auto* data = context->GetUserData(&key_);
    if (!data) {
      auto value = std::make_unique<Owner>(context->IsOffTheRecord());
      data = value.get();
      context->SetUserData(&key_, std::move(value));
    }
    return *static_cast<Owner*>(data);
  }
  // A new private window group may reuse a retiring browser context.
  // Replacing user data invalidates weak references held by the old tabs.
  static void BeginPrivate(content::BrowserContext* context) {
    if (context->IsOffTheRecord())
      context->SetUserData(&key_, std::make_unique<Owner>(true));
  }
  static void Close(content::BrowserContext* context) {
    Get(context).session_.reset();
  }
  LoricaSession* session() const { return session_.get(); }
  base::WeakPtr<Owner> weak() { return weak_.GetWeakPtr(); }

 private:
  inline static constexpr int key_ = 0;
  std::unique_ptr<LoricaSession, decltype(&lorica_session_close)> session_;
  base::WeakPtrFactory<Owner> weak_{this};
};

Owner::Owner(bool off_the_record)
    : session_(lorica_session_open(off_the_record), lorica_session_close) {}

Owner::~Owner() = default;

// A document is a trusted source only while it belongs to this active
// outermost page. Shared and service workers have no single document owner.
// They deliberately have no binding, even when only one client is connected.
class Tab final : public content::WebContentsObserver,
                  public content::WebContentsUserData<Tab>,
                  public content::DedicatedWorkerService::Observer {
 public:
  static constexpr int kUserDataKey = 0;
  using Space = std::string (*)(content::RenderFrameHost*);
  using Bound = void (*)(bool private_context, bool worker, bool child);

  Tab(content::WebContents* contents, Space space, Bound observed);
  ~Tab() override;

  static uint64_t CanvasChoices(content::RenderFrameHost* frame,
                                const blink::DedicatedWorkerToken* worker,
                                bool audio) {
    auto* contents = content::WebContents::FromRenderFrameHost(frame);
    auto* tab = contents ? FromWebContents(contents) : nullptr;
    if (!tab || !tab->ForFrame(frame))
      return 0;
    uint64_t binding = worker ? tab->ForWorker(*worker) : tab->ForFrame(frame);
    if (!binding)
      return 0;
    auto* session = tab->owner_->session();
    return audio ? lorica_audio_choices(session, binding)
                 : lorica_canvas_choices(session, binding);
  }

  static void PartitionChanged(content::WebContents* contents) {
    if (auto* tab = FromWebContents(contents))
      tab->Refresh();
  }

  uint64_t ForFrame(content::RenderFrameHost* frame) const {
    auto* top = document_.AsRenderFrameHostIfValid();
    if (!frame || !top || !top->IsRenderFrameLive() ||
        !frame->IsRenderFrameLive() || !frame->IsActive() ||
        !top->GetPage().IsPrimary() || frame->GetOutermostMainFrame() != top ||
        frame->GetStoragePartition() != top->GetStoragePartition() || !owner_ ||
        !owner_->session())
      return 0;
    return binding_;
  }

  uint64_t ForWorker(const blink::DedicatedWorkerToken& token) const {
    return ForFrame(workers_.Lookup(token).AsRenderFrameHostIfValid());
  }

 private:
  void PrimaryPageChanged(content::Page&) override;
  void WebContentsDestroyed() override;
  void PrimaryMainFrameRenderProcessGone(base::TerminationStatus) override;

  void Detach() {
    observation_.Reset();
    workers_ = {};
    document_ = {};
    if (binding_ && owner_ && owner_->session())
      lorica_retire_binding(owner_->session(), binding_);
    binding_ = 0;
  }

  void Refresh() {
    Detach();
    if (!owner_ || !owner_->session() || !web_contents() ||
        web_contents()->IsBeingDestroyed())
      return;
    auto* top = web_contents()->GetPrimaryMainFrame();
    if (!top || !top->IsRenderFrameLive() || !top->IsActive() ||
        top->GetOutermostMainFrame() != top ||
        top->GetLastCommittedOrigin().opaque() ||
        !top->GetLastCommittedURL().SchemeIsHTTPOrHTTPS())
      return;
    auto* partition = top->GetStoragePartition();
    auto* service = partition->GetDedicatedWorkerService();
    const std::string space = space_(top);
    if (!service || space.empty())
      return;
    const auto& config = partition->GetConfig();
    // Length delimiters avoid collisions even for arbitrary partition names.
    std::string key = config.in_memory() ? "m" : "d";
    key += std::to_string(static_cast<int>(
               config.fallback_to_partition_domain_for_blob_urls())) +
           ":";
    for (const auto* field :
         {&config.partition_domain(), &config.partition_name(), &space})
      key += std::to_string(field->size()) + ":" + *field;
    bool otr = top->GetBrowserContext()->IsOffTheRecord();
    binding_ = lorica_bind_graphics(
        owner_->session(), otr, reinterpret_cast<const uint8_t*>(key.data()),
        key.size(), top->GetLastCommittedOrigin().GetURL().spec().c_str(),
        {true, false, true, true});
    if (!binding_)
      return;
    document_ = top->GetWeakDocumentPtr();
    observation_.Observe(service);
    workers_.BeginEnumeration();
    service->EnumerateDedicatedWorkers(this);
    workers_.EndEnumeration();
    if (observed_ && ForFrame(top))
      observed_(otr, false, false);
  }

  void OnWorkerCreated(const blink::DedicatedWorkerToken& token,
                       content::ChildProcessId,
                       const url::Origin&,
                       content::DedicatedWorkerCreator creator) override;

  void OnBeforeWorkerDestroyed(const blink::DedicatedWorkerToken& token,
                               content::DedicatedWorkerCreator) override;
  void OnFinalResponseURLDetermined(const blink::DedicatedWorkerToken&,
                                    const GURL&) override;

  base::WeakPtr<Owner> owner_;
  Space space_;
  Bound observed_;
  uint64_t binding_ = 0;
  content::WeakDocumentPtr document_;
  Workers<blink::DedicatedWorkerToken, content::WeakDocumentPtr> workers_;
  base::ScopedObservation<content::DedicatedWorkerService,
                          content::DedicatedWorkerService::Observer>
      observation_{this};
};

Tab::Tab(content::WebContents* contents, Space space, Bound observed)
    : WebContentsObserver(contents),
      content::WebContentsUserData<Tab>(*contents),
      owner_(Owner::Get(contents->GetBrowserContext()).weak()),
      space_(space),
      observed_(observed) {
  Refresh();
}

Tab::~Tab() {
  Detach();
}

void Tab::PrimaryPageChanged(content::Page&) {
  Refresh();
}

void Tab::PrimaryMainFrameRenderProcessGone(base::TerminationStatus) {
  Detach();
}

void Tab::WebContentsDestroyed() {
  Detach();
}

void Tab::OnWorkerCreated(const blink::DedicatedWorkerToken& token,
                          content::ChildProcessId,
                          const url::Origin&,
                          content::DedicatedWorkerCreator creator) {
  if (auto* id = std::get_if<content::GlobalRenderFrameHostId>(&creator)) {
    auto* creator_frame = content::RenderFrameHost::FromID(*id);
    if (!ForFrame(creator_frame))
      return;
    workers_.DocumentCreated(token, creator_frame->GetWeakDocumentPtr());
  } else {
    workers_.NestedCreated(token,
                           std::get<blink::DedicatedWorkerToken>(creator));
  }
  if (observed_ && ForWorker(token)) {
    auto* frame = workers_.Lookup(token).AsRenderFrameHostIfValid();
    observed_(frame->GetBrowserContext()->IsOffTheRecord(), true,
              frame != frame->GetOutermostMainFrame());
  }
}

void Tab::OnBeforeWorkerDestroyed(const blink::DedicatedWorkerToken& token,
                                  content::DedicatedWorkerCreator) {
  workers_.Remove(token);
}

void Tab::OnFinalResponseURLDetermined(const blink::DedicatedWorkerToken&,
                                       const GURL&) {}

}  // namespace lorica::fingerprint
#endif
