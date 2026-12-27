# Packaged release Auth and Profile states

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

These fixtures use the same checksum-verified 0.1.44-beta Linux package and
offscreen Compose scene described in [the reference evidence](README.md).
They render the actual release `AuthScreen`, `ProfileEditScreen`,
startup profile PIN dialog, and Settings Account flow.

| Captured reference state | Original |
|---|---|
| Empty sign-in, wide | 1024×576 (`release-auth-signin.png`) |
| Empty sign-in, compact 700px layout | 700×576 (`release-auth-compact.png`) |
| Sign-up, switched by actual pointer through Sign Up | 1024×576 (`release-auth-signup.png`) |
| Test email and masked test password, entered with AWT pointer/key input | 1024×576 (`release-auth-password.png`) |
| Add Profile, unfilled | 1024×576 (`release-profile-form-create.png`) |
| Edit Profile, synthetic profile `fixture` | 1024×576 (`release-profile-form-edit.png`) |
| Startup profile PIN, zero entered digits | 1024×576 (`release-profile-pin.png`) |
| Settings Sign Out confirmation (synthetic anonymous session) | 1024×576 (`release-account-signout.png`) |

No credential, account or PIN was submitted. Test values are not real passwords
or addresses. The sign-out fixture clicks the first Sign Out action to show the
confirmation, but does not press the destructive confirmation button in the
reference app. The local native counterpart exercises confirmation against a
disposable anonymous account and validates that its prior scoped database handle
is no longer readable.

```bash
ref=apps/desktop-gpui/tools/reference-app
NUVIO_REFERENCE_CASES=auth-signin,auth-compact,auth-signup,auth-password,profile-form-create,profile-form-edit,profile-pin,account-signout \
  bash "$ref/capture-linux.sh" /tmp/nuvio-auth-reference
python3 "$ref/compare-auth.py" auth-signin RELEASE_SIGNIN.png GPUI_SIGNIN.png
```

The account form is a protected native control. Visible placeholder and form
strings use shipping resource keys; password/PIN ranges supplied to the platform
remain masked, and copy/cut is not enabled for these fields. A native device-link
sign-in uses the same server-advertised capability and origin-validated shared
account operation, with cancelable progress and account-owned credentials. The
native screen displays the device code and an explicit verification link. These
fixtures do not certify live login, production avatar membership data, custom
server switching, external device authentication, or physical compositor behavior.

## Device-link Waiting: manual code, not QR

The checksum-verified 0.1.44-beta Linux package's
`composeApp-desktop-ad5b3bc64e7eefdb5accb6dd64444b6.jar` contains
`com/nuvio/app/core/auth/DeviceLinkAuthState$Waiting.class`, whose state is
`code`, `verificationUrl` and `isCompleting`. Its
`com/nuvio/app/features/auth/DeviceLinkAuthSectionKt.class` Waiting branch reads
that verification URL for `UriHandler.openUri` and uses the shipping
`compose_auth_link_open`, `compose_auth_link_waiting` and
`compose_auth_link_cancel` resources. It displays the manual code, a button
labelled **Open nuvio.tv/link** in English, approval status and Cancel.
There is no QR image in this release's Waiting component. A QR renderer is not
a parity gap, and no QR encoder is shipped by this migration.

The untouched 1024×576 reference capture (`release-auth-device-link-waiting.png`)
mounts the actual shipped `DeviceLinkAuthSection` around a synthetic Waiting state;
the solid backdrop is the capture harness, not a reconstruction of the full Auth
screen. Reproduce with `NUVIO_REFERENCE_CASES=auth-link-waiting-component` and the
capture script above. The capture did not call an authentication service, open a
link, or submit a code.

GPUI follows the component's order: boxed manual code, light primary Open button,
approval status, and compact Cancel. The official URL gets the shipping button
label; a configured server gets a neutral **Open verification link** label so
the button never misrepresents a custom destination. Browser opening remains an
explicit user click on the shared service's origin-validated URL. Expiration now
uses the shipping distinct error message. GPUI's platform `open_url` returns no
result, so the app cannot report launch failure reliably and does not claim to.
The reference capture does not establish native Waiting geometry or live linking
behavior. The separate `real_desktop_device_link_waiting_cancel_and_expiry` fixture
uses a loopback-only fake backend and never opens its synthetic verification URL.

## Native runtime and measured paired states

The native sign-in test passed with real GPUI mouse/IME input, Tab from email to password, masked platform password ranges, F11 toggle and held-key handling, and pointer navigation into Sign Up. It did not submit credentials.

The native guest lifecycle test passed in an isolated GPUI window. It created a
real disposable guest profile by typing and editing the name, opened and backed
out of the existing-profile editor, switched profiles, opened the protected keypad, entered/deleted two local digits (no PIN
submission), canceled with Escape, and signed out via the actual confirmation.
The old scoped database handle could no longer read library data.

The native raw images and matching-release comparisons below are from the
1024×576, 1× Linux offscreen renderer. Raw changed fraction counts pixels with
any RGB channel differing by over 16; the edge budget refers only to the named
anchors, not the entire screen.

| State | Native raw PNG | Comparison | Farthest edge | Raw changed |
|---|---|---|---:|---:|
| Sign-in | PNG (`native-auth-signin.png`) | [JSON](compare-auth-signin.json) | 2 px | 4.29% |
| Masked password | PNG (`native-auth-password.png`) | [JSON](compare-auth-password.json) | 2 px | 4.23% |
| Sign-up | PNG (`native-auth-signup.png`) | [JSON](compare-auth-signup.json) | 2 px | 3.99% |
| Profile create | PNG (`native-profile-form-create.png`) | [JSON](compare-profile-form-create.json) | 1 px | 4.75% |
| Profile edit | PNG (`native-profile-form-edit.png`) | [JSON](compare-profile-form-edit.json) | 1 px | 4.53% |
| Profile PIN | PNG (`native-profile-pin.png`) | [JSON](compare-profile-pin.json) | 2 px | 0.88% |
| Sign-out dialog | PNG (`native-account-signout.png`) | [JSON](compare-account-signout.json) | 2 px | 2.92% |

All named anchors in these seven paired states meet the 2 px budget. Profile
creation/edit have exact identity-card and input fill bounds; the heading
edges are within 1 px. The signup primary control fill is exact. This does
not certify full-screen visual parity: background paint and typography still
have pixel differences, the profile avatar choices differ, and Auth doesn't
offer the release's server-switching menu.
The selected profile in the native fixture is stored locally rather than a live
cloud profile; backdrop contents and form options are not all identical.

**Integrated native Waiting evidence:** the raw native waiting screen (`native-auth-device-link-waiting.png`) came from the native GPUI device-link test using a disposable server, local generated code, and isolated account database. It verified the returned URL is preserved and guarded, cancellation stops the pending challenge, and a distinct expired status reaches the native form. It did not open a browser, log in to a live account, or measure every Waiting glyph against the release. The released screen uses a code, not a QR image.
