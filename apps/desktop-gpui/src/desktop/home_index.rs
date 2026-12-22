//! Stable off-render projection of saved Home shelf order onto currently present sources.
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Shelf {
    Rail(usize),
    Collection(usize),
}

/// The two supplied iterators retain their real source indices, including empty
/// collection entries. Pinned nonempty collections precede the saved ranks in
/// collection-source order. Each saved key claims at most the first available
/// real item for that key. All other available items (including duplicate real
/// keys) retain their relative source order: rails, then unpinned collections.
/// Empty collections are never rendered. Unknown and duplicate saved keys are
/// ignored without suppressing any available real shelf.
///
/// Run when source keys, collection pin/nonempty state, or saved order changes,
/// not during rendering. Expected O(n + m) time and O(n) memory with HashMap.
pub(super) fn project(
    order: &[String],
    rail_keys: impl IntoIterator<Item = String>,
    collections: impl IntoIterator<Item = (String, bool, bool)>,
) -> Vec<Shelf> {
    let mut ranked: Vec<(String, Shelf)> = rail_keys
        .into_iter()
        .enumerate()
        .map(|(index, key)| (key, Shelf::Rail(index)))
        .collect();
    let mut result = Vec::new();
    for (index, (key, pinned, nonempty)) in collections.into_iter().enumerate() {
        if !nonempty {
            continue;
        }
        if pinned {
            result.push(Shelf::Collection(index));
        } else {
            ranked.push((key, Shelf::Collection(index)));
        }
    }
    result.reserve(ranked.len());
    // The map stores only the first available item for a real key. Removing
    // keys when ranked prevents a repeated saved entry from claiming a duplicate.
    let mut first = HashMap::with_capacity(ranked.len());
    for (index, (key, _)) in ranked.iter().enumerate() {
        first.entry(key.as_str()).or_insert(index);
    }
    let mut used = vec![false; ranked.len()];
    for key in order {
        if let Some(index) = first.remove(key.as_str()) {
            used[index] = true;
            result.push(ranked[index].1);
        }
    }
    result.extend(ranked.iter().zip(used).filter_map(
        |((_, shelf), used)| {
            if used { None } else { Some(*shelf) }
        },
    ));
    result
}

#[cfg(test)]
mod tests {
    use super::{Shelf, project};
    use Shelf::{Collection as C, Rail as R};

    fn p(order: &[&str], rails: &[&str], cs: &[(&str, bool, bool)]) -> Vec<Shelf> {
        let order: Vec<_> = order.iter().map(|s| s.to_string()).collect();
        project(
            &order,
            rails.iter().map(|s| s.to_string()),
            cs.iter()
                .map(|(s, pinned, nonempty)| (s.to_string(), *pinned, *nonempty)),
        )
    }

    #[test]
    fn mixed_saved_ranks_and_pinned_nonempty_first() {
        assert_eq!(
            p(
                &["collection_c", "r2", "collection_b", "r1"],
                &["r1", "r2", "r3"],
                &[
                    ("collection_a", true, true),
                    ("collection_b", false, true),
                    ("collection_c", false, true),
                    ("collection_d", true, true),
                ]
            ),
            vec![C(0), C(3), C(2), R(1), C(1), R(0), R(2)]
        );
    }
    #[test]
    fn stale_missing_and_empty_keys_do_not_drop_rails() {
        assert_eq!(
            p(
                &["stale", "collection_hidden", "r2", "collection_empty"],
                &["r0", "r1", "r2"],
                &[
                    ("collection_hidden", true, false),
                    ("collection_live", false, true),
                    ("collection_empty", false, false),
                ]
            ),
            vec![R(2), R(0), R(1), C(1)]
        );
    }
    #[test]
    fn duplicate_saved_and_real_keys_claim_once_and_append_stably() {
        assert_eq!(
            p(
                &["r", "r", "collection_c", "collection_c", "missing", "s"],
                &["r", "s", "r", "t", "s"],
                &[
                    ("collection_c", false, true),
                    ("collection_c", false, true),
                    ("collection_x", false, true),
                ]
            ),
            vec![R(0), C(0), R(1), R(2), R(3), R(4), C(1), C(2)]
        );
    }
    #[test]
    fn pinned_duplicates_keep_real_indices_even_when_order_matches() {
        assert_eq!(
            p(
                &["collection_x", "collection_y", "r"],
                &["r"],
                &[
                    ("collection_z", true, false),
                    ("collection_x", true, true),
                    ("collection_x", false, true),
                    ("collection_y", true, true),
                    ("collection_x", true, true),
                ]
            ),
            vec![C(1), C(3), C(4), C(2), R(0)]
        );
    }
    #[test]
    fn incremental_rail_arrival_projects_rank_without_reindexing_real_items() {
        let cs = [("collection_c", false, true)];
        let order = ["b", "collection_c", "a", "c"];
        assert_eq!(p(&order, &["a"], &cs), vec![C(0), R(0)]);
        assert_eq!(p(&order, &["a", "c"], &cs), vec![C(0), R(0), R(1)]);
        assert_eq!(
            p(&order, &["a", "c", "b"], &cs),
            vec![R(2), C(0), R(0), R(1)]
        );
    }
    #[test]
    fn empty_order_source_stability_and_no_inputs() {
        assert_eq!(
            p(
                &[],
                &["z", "a", "z"],
                &[
                    ("collection_0", false, true),
                    ("collection_1", true, false),
                    ("collection_2", true, true),
                ]
            ),
            vec![C(2), R(0), R(1), R(2), C(0)]
        );
        assert!(p(&["stale"], &[], &[]).is_empty());
    }
    #[test]
    fn rail_collection_key_collision_retains_both() {
        assert_eq!(
            p(
                &["collection_x", "collection_x"],
                &["collection_x", "r"],
                &[("collection_x", false, true), ("collection_x", false, true),]
            ),
            vec![R(0), R(1), C(0), C(1)]
        );
    }
}
