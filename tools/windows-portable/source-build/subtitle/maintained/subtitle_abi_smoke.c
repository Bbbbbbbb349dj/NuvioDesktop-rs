/* Developer-only, generated ordinary subtitle smoke. Cross-link here, NEVER run
   on this host. A future separately authorized disposable native Windows test
   may execute it with the exact source-built DLLs and OS-provided Arial via
   DirectWrite; no font files are loaded from private/user/repo paths. */
#include <stdio.h>
#include <string.h>
#include <stdint.h>
#include <ft2build.h>
#include FT_FREETYPE_H
#include <fribidi.h>
#include <hb.h>
#include <ass/ass.h>

int main(void) {
    FT_Library ft = NULL;
    FT_Int major = 0, minor = 0, patch = 0;
    unsigned int hb_major = 0, hb_minor = 0, hb_patch = 0;
    if (FT_Init_FreeType(&ft)) return 1;
    FT_Library_Version(ft, &major, &minor, &patch);
    FT_Done_FreeType(ft);
    if (major != 2 || minor != 15 || patch != 0) return 2;
    if (!fribidi_version_info || !strstr(fribidi_version_info, "1.0.18")) return 3;
    const FriBidiChar logical[] = { 'A', 'B', 'C', ' ', 0x05E9, 0x05DC, 0x05D5, 0x05DD };
    FriBidiChar visual[8] = {0};
    FriBidiParType base = FRIBIDI_PAR_ON;
    if (!fribidi_log2vis(logical, 8, &base, visual, NULL, NULL, NULL) || !visual[0]) return 4;
    hb_version(&hb_major, &hb_minor, &hb_patch);
    if (hb_major != 15 || hb_minor != 2 || hb_patch != 0) return 5;
    hb_buffer_t *buffer = hb_buffer_create();
    if (!buffer) return 6;
    hb_buffer_add_utf8(buffer, "Nuvio synthetic", -1, 0, -1);
    hb_buffer_guess_segment_properties(buffer);
    unsigned int len = hb_buffer_get_length(buffer);
    hb_buffer_destroy(buffer);
    if (!len || ass_library_version() != LIBASS_VERSION) return 7;
    char text[] =
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 640\nPlayResY: 360\n"
        "[V4+ Styles]\n"
        "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n"
        "Style: Default,Arial,30,&H00FFFFFF,&H000000FF,&H00000000,&H64000000,0,0,0,0,100,100,0,0,1,1,0,2,20,20,20,1\n"
        "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
        "Dialogue: 0,0:00:00.00,0:00:02.00,Default,,0,0,0,,Nuvio synthetic subtitle\n";
    ASS_Library *library = ass_library_init();
    if (!library) return 8;
    ASS_Renderer *renderer = ass_renderer_init(library);
    if (!renderer) { ass_library_done(library); return 9; }
    ass_set_frame_size(renderer, 640, 360);
    ass_set_fonts(renderer, NULL, "Arial", ASS_FONTPROVIDER_DIRECTWRITE, NULL, 1);
    ASS_Track *track = ass_read_memory(library, text, strlen(text), NULL);
    if (!track) { ass_renderer_done(renderer); ass_library_done(library); return 10; }
    int changed = 0, images = 0, nonzero = 0;
    for (ASS_Image *image = ass_render_frame(renderer, track, 500, &changed);
         image && images < 64; image = image->next) {
        images++;
        if (!image->bitmap || image->w <= 0 || image->h <= 0 || image->stride < image->w || image->w > 640 || image->h > 360) continue;
        for (int y = 0; y < image->h && !nonzero; ++y)
            for (int x = 0; x < image->w; ++x)
                if (image->bitmap[(size_t)y * (size_t)image->stride + (size_t)x]) { nonzero = 1; break; }
    }
    ass_free_track(track);
    ass_renderer_done(renderer);
    ass_library_done(library);
    if (!images || !nonzero) return 11;
    puts("Ordinary synthetic subtitle: expected library ABI and nonempty raster");
    return 0;
}
