# Personal ratings on Details

The installed 0.1.44-beta Linux package contains `features/details/components/RatingSheetKt`. The fallback mounts `DetailRating` in the Details hero and chooses Simkl or MDBList in `tracking_ratings.rs`. This is separate from public IMDb ratings.

Native Details can display an existing MDBList personal movie rating from a selected profile's cache. The existing connection must have a known, unexpired provider account matching the initialized snapshot; the Ratings bucket cannot be invalidated; one exact IMDb/movie match must exist. The display is explicitly cached and makes no live-state claim. No network request or write occurs.

The authenticated provider update/remove lifecycle is not yet attached to GPUI. The original fallback verifies account/profile scope, handles provider auth and reconciles the provider snapshot. This slice does not implement its rating sheet or render edits as provider results.

Recovered from the published M9 baseline after workspace reset. The synthetic test `cached_movie_rating_requires_unexpired_same_profile_exact_movie` checks profile, owner, type, conflicting identity and expiry; passed in the M10 native suite.

Native render fixture `real_desktop_details_cached_movie_rating_render` uses protected in-memory SQLite, a disposable fixture auth/cache payload and only an isolated localhost addon for the synthetic movie. It observes the actual GPUI paint of the two separate rows (IMDb 7.2 and cached MDBList 8.5/10), then checks the public score remains while the personal row is absent when only another profile is populated, the provider account mismatches, or the synthetic credential has expired. The fixture passed with the complete native window suite on Linux software Vulkan. No tracker API was contacted.
