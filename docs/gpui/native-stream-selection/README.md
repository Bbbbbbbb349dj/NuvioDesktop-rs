# Native stream selection

Playback → Stream selection uses the shipping profile setting keys and
nuvio-core's shared first/regex evaluator. Manual is the default. The first
eligible stream or one matching a quality/language preset can open
automatically after a two-second cancellation window (Choose manually or
Escape). A valid bounded regex already stored by another client is consumed
without displaying the raw expression. If no eligible result matches or all
attempts fail, the normal manual Streams page remains open. Refresh and
manual selection do not restart the automatic timer. A one-shot sequence
cannot survive navigation or a profile change.

Only enabled installed addon rows on their exact configured origin qualify.
The existing binary-only range relay rejects redirects and playlists without
forwarding addon credentials or custom headers. A bounded prefix check rejects
dead sources before libmpv starts. This deliberately leaves
cross-origin CDN, media servers, protected streams, plugins, torrent/Usenet
and external players to their explicit/manual pathways. An optional fallback
tries distinct matching URLs within the saved source count and startup
timeout. After the first decoded video frame the automatic sequence is over.
Failed automatic opens do not write item playback progress.

Not ported here: editing arbitrary custom regexes, full source allowlist UI
(existing saved addon allowlists are respected), last-link cache, binge-group
reuse, provider-response timeouts, automatic Continue Watching or in-player
source drawers, or Fusion imports/image/player badges. The release-equivalent
Settings controls are not claimed to be pixel matched. The generated
loopback fixture exercises manual/default, Escape cancellation, 4K no-match,
and 1080p selection with an invalid first source before actual libmpv frames.
