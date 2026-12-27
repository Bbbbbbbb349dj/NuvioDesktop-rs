# Watch Party

The room, the chat, what keeps the players together and what the player's panel says are the release's own
`party.rs`. `apps/desktop-gpui/party` compiles it without changing it, against small stand-ins for the parts
of Tauri it uses. It is a crate of its own because it reaches the account, and the
[tracking services](../native-tracking/README.md) must not.

| File | Role |
| --- | --- |
| `party/src/room.rs` | `Room`: what the native app asks of it, and what it is told |
| `party/src/view.rs` | the parts of its messages that are drawn |
| `src/desktop/party.rs` | opens the room with the profile, passes on what plays and follows the others |
| `src/desktop/party/lobby.rs` | the page: joining, the room, the chat, the chat of the same profile's other device |
| `src/desktop/party/in_player.rs` | the button, the pill, the panel and the questions in the player |
| `src/desktop/party/chat.rs`, `face.rs` | the messages, and the people with what they do |

## What it does

- A party starts in the player. Its code and its link are copied, and a link opens the page with the code in it.
- The room shows its seats and what everybody does: watching, loading, some seconds behind, choosing a source,
  watching something else, away.
- The host may keep the controls for themselves, share the stream they play, remove somebody and end the party.
  A shared stream stands above the list of the guests. Links of this computer, of media servers and of files are
  never shared.
- Who may not control the room pauses and goes back for themselves, is told how far behind they are and catches
  up with a button.
- A seek, a pause and a speed of who may control it reach the others at once. The room goes on to the next episode
  with its host, and a guest's player goes along: to the next episode by itself, to another one through its sources,
  and to another title through the panel. When only the host controls the room, nobody else goes on to an episode.
  Leaving the player pauses the room when nobody else watches. The fallback app does not do these four yet
  ([GPA-100](../../archive/audits/2026-12-22-parity.md)).

The name, the colour and the picture of the profile and the title's own pictures are sent to the room, as the
release does. A picture that only supporters may choose is not.

## Checks

`cargo test party` covers what may be shared, the episode of a room that an addon does not list, the times and what the
others are told. `crates/nuvio-party` has the tests of the room itself.

On 2026-12-23 the Windows app was used against a made-up server with rooms, messages and other people: joining by a link,
seats, a full room, chat with a message that failed, playing at the room's position, the host pausing and seeking,
catching up, starting a party, taking the controls, removing somebody, going on to the next episode as host and as guest,
a shared stream above the list, and the chat of another device. No real room was used. The earlier tests with two windows
on Linux used the service that this one replaced, and were removed with it.
