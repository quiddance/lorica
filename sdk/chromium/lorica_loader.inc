// Include once in the browser adapter translation unit.
#ifndef LORICA_LOADER_INC_
#define LORICA_LOADER_INC_

#include "lorica_sdk.h"
#include "lorica_request.h"
#include <memory>
#include <utility>
#include <array>
#include <map>
#include <limits>
#include <string>
#include "base/no_destructor.h"
#include "content/public/browser/browser_thread.h"
#include "content/public/browser/browser_context.h"
#include "content/public/browser/web_contents.h"
#include "content/public/browser/render_frame_host.h"
#include "content/public/browser/page.h"
#include "content/public/browser/page_user_data.h"
#include "base/functional/bind.h"
#include "base/memory/weak_ptr.h"
#include "mojo/public/cpp/bindings/self_owned_receiver.h"
#include "services/network/public/cpp/self_deleting_url_loader_factory.h"
#include "services/network/public/cpp/url_loader_factory_builder.h"
#include "services/network/public/cpp/url_loader_completion_status.h"
#include "services/network/public/mojom/early_hints.mojom.h"
#include "services/network/public/mojom/url_response_head.mojom.h"
#include "net/base/net_errors.h"
#include "net/url_request/redirect_info.h"
#include "url/origin.h"
#include "services/network/public/cpp/resource_request.h"

#include "third_party/blink/public/mojom/loader/resource_load_info.mojom.h"

namespace lorica::loader {
struct Counts {
  uint64_t ads = 0;
  uint64_t trackers = 0;
  uint64_t requests = 0;
};

class BlockingCounts : public content::PageUserData<BlockingCounts> {
 public:
  ~BlockingCounts() override;
  Counts counts;

  std::map<std::string, Counts> destinations;

  void Add(uint8_t categories, const GURL& url, bool details) {
    const auto host = url.host();
    if (details && page().IsPrimary() &&
        !page().GetMainDocument().GetBrowserContext()->IsOffTheRecord() &&
        !host.empty() && host.size() <= 255 &&
        host.find_first_not_of("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstu"
                               "vwxyz0123456789.-_[]:") ==
            std::string_view::npos &&
        (destinations.size() < 12 ||
         destinations.contains(std::string(host)))) {
      auto& row = destinations[std::string(host)];
      ++row.requests;
      if (categories & 1)
        ++row.ads;
      if (categories & 2)
        ++row.trackers;
    }
    if (counts.requests < std::numeric_limits<uint64_t>::max())
      ++counts.requests;
    if ((categories & 1) && counts.ads < std::numeric_limits<uint64_t>::max())
      ++counts.ads;
    if ((categories & 2) &&
        counts.trackers < std::numeric_limits<uint64_t>::max())
      ++counts.trackers;
    if (details && page().IsPrimary()) {
      content::WebContents::FromRenderFrameHost(&page().GetMainDocument())
          ->NotifyNavigationStateChanged(content::INVALIDATE_TYPE_TAB);
    }
  }

 private:
  explicit BlockingCounts(content::Page& page);
  friend PageUserData;

 public:
  static constexpr int kUserDataKey = 0;
};

BlockingCounts::BlockingCounts(content::Page& page) : PageUserData(page) {}

BlockingCounts::~BlockingCounts() = default;

struct BlockingSettings {
  uint64_t generation = 0;
  bool aliases = false;
  bool hiding = true;
  bool ads = true;
  bool trackers = true;
  std::map<std::string, int> exceptions;
};

inline BlockingSettings& Settings() {
  static base::NoDestructor<BlockingSettings> settings;
  return *settings;
}

// Immutable engine capabilities. Supply native symbols at installation,
// including alias functions only for engines with same-hop DNS metadata.
struct Hooks {
  decltype(&lorica_matches) match;
  decltype(&lorica_site_policy) policy;
  bool (*paused)(content::WebContents*, content::Page*) = nullptr;
  decltype(&lorica_accept_aliases) accept = nullptr;
  decltype(&lorica_aliases) aliases = nullptr;
  bool details = false;
};

struct RequestPolicy {
  ~RequestPolicy();
  RequestPolicy(RequestPolicy&&);
  RequestPolicy(const RequestPolicy&) = delete;
  Hooks hooks;
  bool ads = false;
  bool trackers = false;
  std::string source;
  std::string alias_top;
  uint64_t alias_generation = 0;
  const char* kind = "other";
  base::WeakPtr<content::Page> page;

  RequestPolicy(const network::ResourceRequest& request,
                content::WebContents* contents,
                content::Page* source_page,
                Hooks capabilities);

  bool Blocks(const GURL& url, const std::string& method) const {
    if ((!ads && !trackers) || !url.SchemeIsHTTPOrHTTPS())
      return false;
    const uint8_t categories = hooks.match(url.spec().c_str(), source.c_str(),
                                           kind, method.c_str(), ads, trackers);
    return Record(categories, url);
  }

  // Chromium owns resolution and route isolation. These names arrive after
  // contact. Suppress delivery only, never attach them to a subsequent hop.
  bool BlocksResponse(const GURL& url,
                      const std::string& method,
                      const network::mojom::URLResponseHead& head) const {
    const auto& aliases = head.dns_aliases;
    const LoricaResponse facts{
        !alias_top.empty() && alias_generation == Settings().generation,
        !!page,
        url.SchemeIsHTTPOrHTTPS(),
        head.network_accessed,
        head.was_fetched_via_cache,
        head.was_fetched_via_service_worker,
        head.was_in_prefetch_cache};
    if (!hooks.accept || !hooks.accept(facts, aliases.size()))
      return false;
    std::array<const char*, kLoricaMaxAliases> names;
    if (aliases.size() > names.size())
      return false;
    for (size_t i = 0; i < aliases.size(); ++i) {
      if (aliases[i].size() > 254 || aliases[i].find('\0') != std::string::npos)
        return false;
      names[i] = aliases[i].c_str();
    }
    return Record(hooks.aliases(url.spec().c_str(), alias_top.c_str(),
                                source.c_str(), kind, method.c_str(), ads,
                                trackers, names.data(), aliases.size()),
                  url);
  }

  bool Record(uint8_t categories, const GURL& url) const {
    if (!categories)
      return false;
    // Keep late redirects attached to their original document, not a new page.
    if (page) {
      if (auto* data = BlockingCounts::GetOrCreateForPage(*page))
        data->Add(categories, url, hooks.details);
    }
    return true;
  }
};

RequestPolicy::RequestPolicy(const network::ResourceRequest& request,
                             content::WebContents* contents,
                             content::Page* source_page,
                             Hooks capabilities)
    : hooks(capabilities),
      page(source_page ? source_page->GetWeakPtr()
                       : base::WeakPtr<content::Page>()) {
  // Exceptions belong to the visited page, including for cross-site frames.
  const GURL top = source_page
                       ? source_page->GetMainDocument().GetLastCommittedURL()
                       : contents->GetLastCommittedURL();
  // The outermost-frame flag also marks that frame's subresources.
  const bool main_navigation =
      request.is_outermost_main_frame &&
      request.mode == network::mojom::RequestMode::kNavigate;
  if (main_navigation || !top.SchemeIsHTTPOrHTTPS())
    return;
  const auto& settings = Settings();
  if (!hooks.match || !hooks.policy)
    return;
  const bool paused = hooks.paused && source_page && source_page->IsPrimary() &&
                      hooks.paused(contents, source_page);
  const auto policy =
      hooks.policy(settings.ads, settings.trackers,
                   AllowedCategories(top, settings.exceptions), paused);
  ads = policy.ads;
  trackers = policy.trackers;
  source = request.request_initiator && !request.request_initiator->opaque()
               ? request.request_initiator->GetURL().spec()
               : top.spec();
  if (source_page && request.request_initiator &&
      !request.request_initiator->opaque() && settings.aliases &&
      hooks.accept && hooks.aliases) {
    alias_generation = settings.generation;
    alias_top = url::Origin::Create(top).GetURL().spec();
  }
  const auto type =
      static_cast<blink::mojom::ResourceType>(request.resource_type);
  kind = type == blink::mojom::ResourceType::kPing ? "ping"
         : type == blink::mojom::ResourceType::kCspReport
             ? "csp_report"
             : RequestType(request.destination);
}

RequestPolicy::RequestPolicy(RequestPolicy&&) = default;

RequestPolicy::~RequestPolicy() = default;

class BlockingRequest : public network::mojom::URLLoader,
                        public network::mojom::URLLoaderClient {
 public:
  ~BlockingRequest() override;
  BlockingRequest(mojo::PendingRemote<network::mojom::URLLoaderClient> client,
                  RequestPolicy policy,
                  std::string method);

  void Start(network::mojom::URLLoaderFactory* factory,
             mojo::PendingReceiver<network::mojom::URLLoader> loader,
             int32_t request_id,
             uint32_t options,
             const network::ResourceRequest& request,
             const net::MutableNetworkTrafficAnnotationTag& annotation,
             std::unique_ptr<BlockingRequest> self) {
    if (!policy_.alias_top.empty())
      current_url_ = request.url;
    owner_ = mojo::MakeSelfOwnedReceiver(std::move(self), std::move(loader));
    auto client = receiver_.BindNewPipeAndPassRemote();
    receiver_.set_disconnect_handler(
        base::BindOnce(&BlockingRequest::OnComplete, base::Unretained(this),
                       network::URLLoaderCompletionStatus(net::ERR_ABORTED)));
    factory->CreateLoaderAndStart(loader_.BindNewPipeAndPassReceiver(),
                                  request_id, options, request,
                                  std::move(client), annotation);
  }

  void FollowRedirect(network::HttpRequestHeadersUpdateParams headers,
                      const std::optional<GURL>& new_url) override;
  void SetPriority(net::RequestPriority priority,
                   int32_t intra_priority) override;
  void OnReceiveEarlyHints(network::mojom::EarlyHintsPtr hints) override;
  void OnReceiveResponse(network::mojom::URLResponseHeadPtr head,
                         mojo::ScopedDataPipeConsumerHandle body,
                         std::optional<mojo_base::BigBuffer> metadata) override;
  void OnReceiveRedirect(const net::RedirectInfo& redirect,
                         network::mojom::URLResponseHeadPtr head) override;
  void OnUploadProgress(int64_t current,
                        int64_t total,
                        OnUploadProgressCallback callback) override;
  void OnTransferSizeUpdated(int32_t difference) override;
  void OnComplete(const network::URLLoaderCompletionStatus& status) override;

 private:
  void Close() {
    if (owner_)
      owner_->Close();
  }
  mojo::Remote<network::mojom::URLLoaderClient> client_;
  mojo::Remote<network::mojom::URLLoader> loader_;
  mojo::Receiver<network::mojom::URLLoaderClient> receiver_{this};
  mojo::SelfOwnedReceiverRef<network::mojom::URLLoader> owner_;
  RequestPolicy policy_;
  GURL current_url_;
  std::string method_;
};

BlockingRequest::BlockingRequest(
    mojo::PendingRemote<network::mojom::URLLoaderClient> client,
    RequestPolicy policy,
    std::string method)
    : client_(std::move(client)),
      policy_(std::move(policy)),
      method_(std::move(method)) {
  client_.set_disconnect_handler(
      base::BindOnce(&BlockingRequest::Close, base::Unretained(this)));
}

void BlockingRequest::FollowRedirect(
    network::HttpRequestHeadersUpdateParams headers,
    const std::optional<GURL>& new_url) {
  if (new_url && policy_.Blocks(*new_url, method_)) {
    OnComplete(network::URLLoaderCompletionStatus(net::ERR_BLOCKED_BY_CLIENT));
    return;
  }
  if (new_url && !policy_.alias_top.empty())
    current_url_ = *new_url;
  loader_->FollowRedirect(std::move(headers), new_url);
}

void BlockingRequest::SetPriority(net::RequestPriority priority,
                                  int32_t intra_priority) {
  loader_->SetPriority(priority, intra_priority);
}

void BlockingRequest::OnReceiveEarlyHints(network::mojom::EarlyHintsPtr hints) {
  client_->OnReceiveEarlyHints(std::move(hints));
}

void BlockingRequest::OnReceiveResponse(
    network::mojom::URLResponseHeadPtr head,
    mojo::ScopedDataPipeConsumerHandle body,
    std::optional<mojo_base::BigBuffer> metadata) {
  if (policy_.BlocksResponse(current_url_, method_, *head)) {
    OnComplete(network::URLLoaderCompletionStatus(net::ERR_BLOCKED_BY_CLIENT));
    return;
  }
  client_->OnReceiveResponse(std::move(head), std::move(body),
                             std::move(metadata));
}

void BlockingRequest::OnReceiveRedirect(
    const net::RedirectInfo& redirect,
    network::mojom::URLResponseHeadPtr head) {
  if (policy_.BlocksResponse(current_url_, method_, *head)) {
    OnComplete(network::URLLoaderCompletionStatus(net::ERR_BLOCKED_BY_CLIENT));
    return;
  }
  if (!policy_.alias_top.empty())
    current_url_ = redirect.new_url;
  method_ = redirect.new_method;
  if (policy_.Blocks(redirect.new_url, method_)) {
    OnComplete(network::URLLoaderCompletionStatus(net::ERR_BLOCKED_BY_CLIENT));
    return;
  }
  client_->OnReceiveRedirect(redirect, std::move(head));
}

void BlockingRequest::OnUploadProgress(int64_t current,
                                       int64_t total,
                                       OnUploadProgressCallback callback) {
  client_->OnUploadProgress(current, total, std::move(callback));
}

void BlockingRequest::OnTransferSizeUpdated(int32_t difference) {
  client_->OnTransferSizeUpdated(difference);
}

void BlockingRequest::OnComplete(
    const network::URLLoaderCompletionStatus& status) {
  client_->OnComplete(status);
  Close();
}

BlockingRequest::~BlockingRequest() = default;

class BlockingFactory : public network::SelfDeletingURLLoaderFactory {
 public:
  BlockingFactory(
      mojo::PendingReceiver<network::mojom::URLLoaderFactory> receiver,
      mojo::PendingRemote<network::mojom::URLLoaderFactory> target,
      base::WeakPtr<content::WebContents> contents,
      content::GlobalRenderFrameHostId frame,
      Hooks hooks,
      base::SelfDeletingPassKey key);

  void CreateLoaderAndStart(
      mojo::PendingReceiver<network::mojom::URLLoader> loader,
      int32_t request_id,
      uint32_t options,
      const network::ResourceRequest& request,
      mojo::PendingRemote<network::mojom::URLLoaderClient> client,
      const net::MutableNetworkTrafficAnnotationTag& annotation) override;

 private:
  ~BlockingFactory() override;
  mojo::Remote<network::mojom::URLLoaderFactory> target_;
  base::WeakPtr<content::WebContents> contents_;
  content::GlobalRenderFrameHostId frame_;
  Hooks hooks_;
};

BlockingFactory::BlockingFactory(
    mojo::PendingReceiver<network::mojom::URLLoaderFactory> receiver,
    mojo::PendingRemote<network::mojom::URLLoaderFactory> target,
    base::WeakPtr<content::WebContents> contents,
    content::GlobalRenderFrameHostId frame,
    Hooks hooks,
    base::SelfDeletingPassKey key)
    : network::SelfDeletingURLLoaderFactory(std::move(receiver), key),
      target_(std::move(target)),
      contents_(std::move(contents)),
      frame_(frame),
      hooks_(hooks) {
  target_.set_disconnect_handler(base::BindOnce(
      &BlockingFactory::DisconnectReceiversAndDestroy, base::Unretained(this)));
}

void BlockingFactory::CreateLoaderAndStart(
    mojo::PendingReceiver<network::mojom::URLLoader> loader,
    int32_t request_id,
    uint32_t options,
    const network::ResourceRequest& request,
    mojo::PendingRemote<network::mojom::URLLoaderClient> client,
    const net::MutableNetworkTrafficAnnotationTag& annotation) {
  DCHECK_CURRENTLY_ON(content::BrowserThread::UI);
  if (!contents_) {
    mojo::Remote<network::mojom::URLLoaderClient>(std::move(client))
        ->OnComplete(network::URLLoaderCompletionStatus(net::ERR_ABORTED));
    return;
  }
  auto* frame = content::RenderFrameHost::FromID(frame_);
  auto* source_page = frame && content::WebContents::FromRenderFrameHost(
                                   frame) == contents_.get()
                          ? &frame->GetOutermostMainFrame()->GetPage()
                          : nullptr;
  // Attribution may expire while a browser-owned factory remains usable.
  RequestPolicy policy(request, contents_.get(), source_page, hooks_);
  if (policy.Blocks(request.url, request.method)) {
    mojo::Remote<network::mojom::URLLoaderClient>(std::move(client))
        ->OnComplete(
            network::URLLoaderCompletionStatus(net::ERR_BLOCKED_BY_CLIENT));
    return;
  }
  if (!policy.ads && !policy.trackers) {
    target_->CreateLoaderAndStart(std::move(loader), request_id, options,
                                  request, std::move(client), annotation);
    return;
  }
  auto proxy = std::make_unique<BlockingRequest>(
      std::move(client), std::move(policy), request.method);
  auto* request_proxy = proxy.get();
  request_proxy->Start(target_.get(), std::move(loader), request_id, options,
                       request, annotation, std::move(proxy));
}

BlockingFactory::~BlockingFactory() = default;

inline void Attach(content::RenderFrameHost* frame,
                   network::URLLoaderFactoryBuilder& builder,
                   Hooks hooks) {
  auto* contents = content::WebContents::FromRenderFrameHost(frame);
  auto [receiver, target] = builder.Append();
  base::MakeSelfDeleting<BlockingFactory>(
      std::move(receiver), std::move(target), contents->GetWeakPtr(),
      frame->GetGlobalId(), hooks);
}
}  // namespace lorica::loader
#endif
