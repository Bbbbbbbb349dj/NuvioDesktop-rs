# Home catalog display names

Native Home already resolves each shelf label through the existing `HomeCatalogSettings.items[].customTitle` setting and stable manifest/type/catalog key. Editing that same setting preserves the fallback schema and puts the override in the active profile rather than the addon owner's inherited profile. An empty name restores the catalog's normal label. Neither an uninstalled catalog nor another profile can be changed through this editor. Names are trimmed, limited to 80 Unicode characters, and cannot contain control characters.

The existing `catalog_edits_apply_order_and_visibility_only_for_the_active_profile` synthetic database fixture now covers name validation, persistence, isolation and reset alongside ordering and visibility. Recovery is from published M9 after workspace reset; no provider call or external state is required.
