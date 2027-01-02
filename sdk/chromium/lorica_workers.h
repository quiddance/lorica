#ifndef LORICA_WORKERS_H_
#define LORICA_WORKERS_H_

#include <map>
#include <utility>
#include <vector>

namespace lorica::fingerprint {

// Chromium enumerates existing workers by token, not creation order.
// Walk only trees rooted in a live document belonging to this tab. Missing
// ancestors and cycles cannot end up inheriting a different tab's context.
template <class Token, class Document>
class Workers {
 public:
  void BeginEnumeration() { enumerating_ = true; }

  void EndEnumeration() {
    pending_.clear();
    enumerating_ = false;
  }

  void DocumentCreated(const Token& token, Document document) {
    std::vector<Token> todo{token};
    while (!todo.empty()) {
      Token current = todo.back();
      todo.pop_back();
      if (!owners_.try_emplace(current, document).second)
        continue;
      auto [first, last] = pending_.equal_range(current);
      for (auto it = first; it != last; ++it)
        todo.push_back(it->second);
      pending_.erase(first, last);
    }
  }

  void NestedCreated(const Token& token, const Token& parent) {
    auto it = owners_.find(parent);
    if (it != owners_.end())
      DocumentCreated(token, it->second);
    else if (enumerating_)
      pending_.emplace(parent, token);
  }

  Document Lookup(const Token& token) const {
    auto it = owners_.find(token);
    return it == owners_.end() ? Document{} : it->second;
  }
  void Remove(const Token& token) { owners_.erase(token); }

 private:
  std::map<Token, Document> owners_;
  std::multimap<Token, Token> pending_;
  bool enumerating_ = false;
};
}  // namespace lorica::fingerprint
#endif
