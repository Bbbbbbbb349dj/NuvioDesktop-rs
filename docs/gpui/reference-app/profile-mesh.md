# Profile picker mesh and hover

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

These are raw 1024×576 frames from the shipped Nuvio Desktop Linux
0.1.44-beta [LaunchScreen](https://github.com/NuvioMedia/NuvioDesktop/blob/0.1.44-beta/composeApp/src/commonMain/kotlin/com/nuvio/app/LaunchScreen.kt),
[ProfileSelectionScreen](https://github.com/NuvioMedia/NuvioDesktop/blob/0.1.44-beta/composeApp/src/commonMain/kotlin/com/nuvio/app/features/profiles/ProfileSelectionScreen.kt)
and [ProfileMeshBackground](https://github.com/NuvioMedia/NuvioDesktop/blob/0.1.44-beta/composeApp/src/commonMain/kotlin/com/nuvio/app/core/ui/ProfileMeshBackground.kt).
The harness runs the pinned package, supplies the real picker two disposable
initial avatars, and moves a real Compose pointer to the second avatar and
then away. No accounts, remote backgrounds, or production avatar assets are used.

- Idle first active profile (`release-profiles-hover-idle.png`): violet `#A459D1`.
- 256 ms after hover (`release-profiles-hover-256ms.png`): in-transition tint.
- Settled hovered profile (`release-profiles-hover-end.png`): sea green `#41C79F`.
- Settled return (`release-profiles-hover-return.png`): SHA-identical to idle.

The release does not move the radial gradient centers at rest. Its four layers
use fixed viewport-relative positions and radii, interpolate the profile tint
in Oklab and use a 520 ms cubic-bezier (0.4, 0, 0.2, 1) tween. At unoccluded
pixel (140,96), release RGB is violet (53,29,67), intermediate (42,52,58),
green (23,64,51), then exactly (53,29,67) again. The old GPUI background used
the actual layer geometry, but jumped to each new target and mixed tint
derivations in sRGB. Previously verified settled profile widget anchors remain
separate evidence; they did not demonstrate hover cadence.

The live GPUI implementation retains bounded analytic off-thread textures,
uses Oklab and the release easing, samples at 32.5 ms during the transition,
and retains the newest painted texture while awaiting each worker frame.
It stops updating at rest and snaps to the target when GPUI reduced motion is
enabled. Seen between frames, interrupted hover transitions start from the
last intended color rather than jumping back to the start; hover does not
select the other profile. No remote or membership profile artwork handling
was added, and the original Compose card entrance/press animation is not
measured here.

Reference data: [hash-bound release samples](profile-mesh-release.json).
Reproduce originals with `NUVIO_REFERENCE_CASES=profiles-hover bash
apps/desktop-gpui/tools/reference-app/capture-linux.sh OUT`; the harness
writes unmodified labeled phase frames. The native
`real_desktop_profile_mesh_hover_cadence` fixture waits for each painted phase
on the production picker and includes a no-clock-advance reduced-motion case.
Run `compare-profile-mesh.py REFERENCE_DOCS NATIVE_CAPTURE_DIR` to quantify
only uncontaminated background regions.

## Passed native lifecycle and measured comparison

The linked actual app passed `real_desktop_profile_mesh_hover_cadence` on
Linux offscreen. The isolated local fixture exercises the real profile picker
and pointer to a second avatar, advances the controlled render clock, restores
the first tint on pointer exit, and verifies the active profile never changes.
The reduced-motion test reaches the hovered color without advancing that clock.

| Phase at pixel (140,96) | Release RGB | Native RGB | Mesh RGB mean absolute error |
| --- | --- | --- | --- |
| Idle (`native-profiles-hover-idle.png`) | (53,29,67) | (52,28,67) | (0.44,0.40,0.49) |
| 256 ms (`native-profiles-hover-256ms.png`) | (42,52,58) | (38,54,57) | (1.07,0.40,0.79) |
| Settled (`native-profiles-hover-end.png`) | (23,64,51) | (21,63,51) | (0.43,0.48,0.45) |
| Returned (`native-profiles-hover-return.png`) | (53,29,67) | (52,28,67) | (0.44,0.40,0.49) |

The [hash-bound comparison](compare-profile-mesh.json) examines 383,044
pixels per phase outside picker content. Zero pixels in those regions differ
from release by more than 16 in any channel. The fraction differing by more
than 4 is 0.113%, 0.199%, 0.105%, and 0.112%, respectively. The intermediate
frame has the largest measured error, consistent with the stepped worker
cadence and render timing rather than a gross endpoint tint mismatch.
The native idle/return frames are RGB-identical except within the rightmost
two viewport columns. The captured reduced-motion frame (`native-profiles-hover-reduced.png`)
is byte-identical to the settled native hover frame.

This proves the named mesh states and behavior, not pixel-identical rendering
through every instant, full onboarding visual parity, remote member artwork,
or platform-specific compositors.
