#ifndef LORICA_REQUEST_H_
#define LORICA_REQUEST_H_

#include <cstdint>
#include <string>

namespace lorica {
// Use the browser's canonical host. Only a single root dot is optional.
// Exceptions are exact and apply to the top-level host, never its suffixes.
template <typename Url>
std::string Host(const Url& url) {
  std::string host(url.host());
  if (host.ends_with('.'))
    host.pop_back();
  return host;
}

template <typename Url, typename Exceptions>
uint8_t AllowedCategories(const Url& url, const Exceptions& exceptions) {
  const auto exception = exceptions.find(Host(url));
  return exception == exceptions.end() ? 0 : exception->second;
}

template <typename Destination>
const char* RequestType(Destination destination) {
  switch (destination) {
    case Destination::kScript:
    case Destination::kWorker:
    case Destination::kSharedWorker:
    case Destination::kServiceWorker:
      return "script";
    case Destination::kStyle:
      return "stylesheet";
    case Destination::kImage:
      return "image";
    case Destination::kFont:
      return "font";
    case Destination::kAudio:
    case Destination::kVideo:
      return "media";
    case Destination::kFrame:
    case Destination::kIframe:
      return "subdocument";
    case Destination::kObject:
    case Destination::kEmbed:
      return "object";
    case Destination::kEmpty:
      return "xmlhttprequest";
    default:
      return "other";
  }
}

}  // namespace lorica

#endif  // LORICA_REQUEST_H_
