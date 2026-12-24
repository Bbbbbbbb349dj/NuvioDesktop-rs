# Two Windows development builds

A complete installer is made another way: [packaging](native-packaging/README.md).

The normal build has **no account backend** and opens the local profile directly. No sign-in UI can be enabled in that binary by changing an environment variable or deleting local data.

The separately named `nuvio-gpui-account-enabled.exe` is a private development build **configured for Nuvio’s documented public client API**; it is not an official Nuvio distribution. The [operator’s published server API](https://nuvio.tv/docs/server-api) supports email/password sign-in with a client publishable key. This workflow pins the [operator’s public example](https://github.com/NuvioMedia/self-host/blob/30f156807ae77b2aec80b091b0d513841a25ab91/.env.example), independently checks its blob identity, selects only the two explicit public fields and refuses any other origin or key class. Public client values are visible to anyone holding the binary. Never use a secret/service-role key, user token or password as build input.

A fresh account-enabled install has an email/password login; a restorable account session can instead lead to the profile gate. The workflow never submits a login or accesses a real account: it verifies compiled config, x64 GUI-subsystem header, CLI, native shaders and tests a positively identified window under a scoped outbound block with fresh isolated runner data. A second Linux fake-only loopback job tests the login UI independently. The artifact is retained when the binary/header gates pass even if a GUI observation later fails; report each scope separately. A verified window or login form does not establish a successful production sign-in, service endorsement, or an installer. All hosted-app usage remains subject to the operator’s rules.

### What the downloadable Windows artifact actually verified

The private [ce63899 account-enabled development ZIP](https://github.com/haaihond/nuvio-gpui/actions/runs/51036577051/artifacts/17539736829) contains `nuvio-gpui-account-enabled.exe` (EXE SHA-256 `2b2bd64f1e6b5576ae09175e4ef98ddfef09dc66626f1adaa63dccaabd3b543d`; ZIP SHA-256 `3ae426897914d4c952e6ec92db758de6e647d47837eb9b14fc49cf3fd4ed8ecb`). The Actions artifact is temporary; the original server expiration is 2026-12-29 11:02 UTC. Extract it before double-clicking. This is a private development build, not an installer or an official Nuvio distribution.

[Actual Windows x64 result](https://github.com/haaihond/nuvio-gpui/actions/runs/51036577051/job/157573807093): 16 native shaders, GUI-subsystem PE, redirected help and invalid-option handling passed. Fresh no-argument startup under an application-specific network block opened a stable 1024×705 window. An independent native process verified the exact live app had **no associated console**. UI Automation identified one Sign In button, but not the heading/email/password fields, and the optional client-only OCR observer failed to compile: **the complete login screen and an actual account login were not verified**. No real credentials, sign-in or account mutation were used.

GPUI uses the same application data root as the retired desktop client. A compatible prior session may be restored, so a different Windows user or disposable Windows Sandbox is safer for a clean test than deleting application data. Starting the app needs no video DLL. Opening a video needs a trusted x64 libmpv 2 runtime with its dependencies; standalone `mpv.exe` is not that library. An existing standard [MSYS2 UCRT64 mpv installation](https://packages.msys2.org/packages/mingw-w64-ucrt-x86_64-mpv) is recognized without a release environment override.

For a **future owner-requested** check, manual `replay-existing` uses that exact prior EXE and one Windows host with an eight-minute ceiling; it makes no application rebuild and never sends credentials. The separate `build-new` option requires selecting it explicitly. Nothing is scheduled on push.


### Self-contained package acceptance

The ZIP above contains only a development EXE and does **not** meet the Windows delivery requirement. A normal app package must launch, sign into the configured public service if desired, and play supported media after extraction, without a separate MSYS2 install, PATH edit, or copying DLLs. The prior 9/9 real Windows decoder fixtures used an already installed runtime, not the contents of that ZIP. The [Home and Windows checkpoint](dedicated-home-and-portable.md) documents what is and is not verified. Do not call a new package portable until the actual extracted ZIP passes native playback with its adjacent x64 runtime and notices/source obligations are met.
