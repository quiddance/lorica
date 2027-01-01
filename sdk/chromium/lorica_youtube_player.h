#ifndef LORICA_YOUTUBE_PLAYER_H_
#define LORICA_YOUTUBE_PLAYER_H_

#include "url/gurl.h"

inline bool LoricaIsYouTubePlayerPage(const GURL& url) {
  const auto host = url.host();
  return url.SchemeIs("https") &&
         (host == "youtube.com" || host == "www.youtube.com" ||
          host == "m.youtube.com");
}

#endif  // LORICA_YOUTUBE_PLAYER_H_
