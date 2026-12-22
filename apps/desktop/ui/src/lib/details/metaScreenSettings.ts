import type {
  EpisodeRatingsVisibility,
  MetaEpisodeCardStyle,
  MetaScreenBackgroundMode,
  MetaScreenSectionKey,
} from "../api";
import { t } from "../i18n.svelte";

/** `MetaScreenSettingsRepository.definitions`, in their default order. */
export const META_SECTION_DEFINITIONS: readonly MetaScreenSectionKey[] = [
  "ACTIONS",
  "OVERVIEW",
  "EPISODES",
  "PRODUCTION",
  "CAST",
  "COMMENTS",
  "TRAILERS",
  "DETAILS",
  "COLLECTION",
  "MORE_LIKE_THIS",
];

/** `desktopHeroOwnedMetaSectionKeys`: drawn by the desktop hero, never in the section list. */
export const isDesktopHeroOwned = (key: MetaScreenSectionKey) => key === "ACTIONS" || key === "OVERVIEW";

/** `canBeTabbed`. */
export const canBeTabbed = (key: MetaScreenSectionKey) => key !== "ACTIONS" && key !== "OVERVIEW";

/** `MetaSectionRow`'s `titleRes` / `descriptionRes` (`settings_meta_*`). */
export const META_SECTION_LABELS: Record<MetaScreenSectionKey, { title: string; description: string }> = {
  ACTIONS: {
    get title() {
      return t("settings_meta_actions");
    },
    get description() {
      return t("settings_meta_actions_description");
    },
  },
  OVERVIEW: {
    get title() {
      return t("settings_meta_overview");
    },
    get description() {
      return t("settings_meta_overview_description");
    },
  },
  PRODUCTION: {
    get title() {
      return t("settings_meta_production");
    },
    get description() {
      return t("settings_meta_production_description");
    },
  },
  CAST: {
    get title() {
      return t("settings_meta_cast");
    },
    get description() {
      return t("settings_meta_cast_description");
    },
  },
  COMMENTS: {
    get title() {
      return t("settings_meta_comments");
    },
    get description() {
      return t("settings_meta_comments_description");
    },
  },
  TRAILERS: {
    get title() {
      return t("settings_meta_trailers");
    },
    get description() {
      return t("settings_meta_trailers_description");
    },
  },
  EPISODES: {
    get title() {
      return t("settings_meta_episodes");
    },
    get description() {
      return t("settings_meta_episodes_description");
    },
  },
  DETAILS: {
    get title() {
      return t("settings_meta_details");
    },
    get description() {
      return t("settings_meta_details_description");
    },
  },
  COLLECTION: {
    get title() {
      return t("settings_meta_collection");
    },
    get description() {
      return t("settings_meta_collection_description");
    },
  },
  MORE_LIKE_THIS: {
    get title() {
      return t("settings_meta_more_like_this");
    },
    get description() {
      return t("settings_meta_more_like_this_description");
    },
  },
};

/** `MetaScreenBackgroundMode.entries` with `labelRes` / `descriptionRes`. */
export const BACKGROUND_MODES: readonly {
  mode: MetaScreenBackgroundMode;
  label: string;
  description: string;
}[] = [
  {
    mode: "Normal",
    get label() {
      return t("settings_meta_background_mode_normal");
    },
    get description() {
      return t("settings_meta_background_mode_normal_description");
    },
  },
  {
    mode: "Cinematic",
    get label() {
      return t("settings_meta_background_mode_cinematic");
    },
    get description() {
      return t("settings_meta_background_mode_cinematic_description");
    },
  },
  {
    mode: "DominantColor",
    get label() {
      return t("settings_meta_background_mode_dominant");
    },
    get description() {
      return t("settings_meta_background_mode_dominant_description");
    },
  },
];

/** `MetaEpisodeCardStyle.entries` with `labelRes` / `descriptionRes`. */
export const EPISODE_CARD_STYLES: readonly {
  style: MetaEpisodeCardStyle;
  label: string;
  description: string;
}[] = [
  {
    style: "Horizontal",
    get label() {
      return t("settings_meta_episode_style_horizontal");
    },
    get description() {
      return t("settings_meta_episode_style_horizontal_description");
    },
  },
  {
    style: "List",
    get label() {
      return t("settings_meta_episode_style_list");
    },
    get description() {
      return t("settings_meta_episode_style_list_description");
    },
  },
];

/** `EpisodeRatingsVisibility.entries` with the `RatingsSettings` chip labels. */
export const EPISODE_RATINGS_VISIBILITIES: readonly {
  visibility: EpisodeRatingsVisibility;
  label: string;
}[] = [
  {
    visibility: "SHOW_ALL",
    get label() {
      return t("layout_ratings_show");
    },
  },
  {
    visibility: "HIDE_EPISODES",
    get label() {
      return t("layout_ratings_hide");
    },
  },
  {
    visibility: "HIDE_UNWATCHED_EPISODES",
    get label() {
      return t("layout_ratings_hide_unwatched");
    },
  },
];
