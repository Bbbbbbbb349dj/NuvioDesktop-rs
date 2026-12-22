# Saved Library filters and sorting

The installed 0.1.44-beta Linux package, rendered through the release reference harness,
shows these actual controls:

- [Saved sort menu](reference-library-sort-menu-1024.png): a 180 px panel anchored
  under the Sort chip, with a check mark and untouched poster layout beneath it.
- [Vertical Saved filters](reference-library-facets-1024.png): equal-width Genre,
  Year and Watched controls when the selected profile has genre and year metadata.
- [Open Genre menu](reference-library-facets-genre-1024.png): original count labels,
  checkmark, and panel over the existing grid rather than moving the posters.

These are unmodified original screenshots with synthetic movie metadata and poster.
Reproduce together with `NUVIO_REFERENCE_CASES=library-sort-menu,library-facets,library-facets-genre`
and `tools/reference-app/capture-linux.sh`; the last mode reuses the release fixture's
vertical layout selected by the preceding one.

Native Saved now builds those optional genre/year choices from actual current-profile
rows. Genre matching ignores case and surrounding spaces, and release year follows the
fallback projection's first four digits. Each facet's counts respect the other chosen
facet, and unavailable selections fall back to All for the current type. The original
type/sort preference format is unchanged; runtime facets reset with the profile view.
There are no provider calls, mock app data, or cross-profile reads. Genre and Year
apply only in vertical layout, as in the original.

The focused fixture `real_desktop_saved_genre_year_and_sort` uses real GPUI pointer and
Escape input, combines case-variant Drama rows with a year, excludes the other
profile's genre, and verifies sort persistence. Its synthetic data are deliberately
different from the single-movie reference above for a stronger functional check, so
the respective raw screenshots are not represented as a paired pixel-parity result.
