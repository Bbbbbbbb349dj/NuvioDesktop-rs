/* Independently authored synthetic-file-only client/render smoke.
 * Cross-linking this program proves the public ABI is available, not playback.
 * Future native execution requires an isolated, network-denied runner and the
 * independently verified synthetic MP4+SRT fixture; never run target here. */
#include <windows.h>
#include <malloc.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <mpv/client.h>
#include <mpv/render.h>

enum { WIDTH=160, HEIGHT=90 };
static volatile LONG needs_update;
static void wake_render(void *unused) {
    (void)unused;
    InterlockedExchange(&needs_update, 1);
}
static int red(const unsigned char *p) {
    return p[0] > 170 && p[1] < 85 && p[2] < 85;
}
static int blue(const unsigned char *p) {
    return p[2] > 170 && p[0] < 85 && p[1] < 85;
}
static int phase(const unsigned char *pixels,size_t stride) {
    const unsigned char *l=pixels+stride*30+4*40;
    const unsigned char *r=pixels+stride*30+4*120;
    if(red(l)&&blue(r))return 1;
    if(blue(l)&&red(r))return 2;
    return 0;
}
static int setup(mpv_handle *h,const char *sub) {
    const char *opts[][2]={{"config","no"},{"terminal","no"},{"vo","libmpv"},
        {"ao","null"},{"hwdec","no"},{"osd-level","0"},{"load-scripts","no"},
        {"sub-auto","no"},{"sub-files",sub},{"audio-file-auto","no"},{"cover-art-auto","no"}};
    for(size_t i=0;i<sizeof(opts)/sizeof(opts[0]);i++)
        if(mpv_set_option_string(h,opts[i][0],opts[i][1])<0)return 0;
    return mpv_initialize(h)>=0;
}
int main(int argc,char **argv) {
    if(argc!=3)return 2;
    unsigned long version=mpv_client_api_version();
    if((version>>16)!=2)return 3;
    mpv_handle *h=mpv_create();
    if(!h)return 4;
    mpv_render_context *ctx=NULL;
    int result=5, size[2]={WIDTH,HEIGHT};
    const size_t stride=WIDTH*4;
    unsigned char *pixels=_aligned_malloc(stride*HEIGHT,64);
    if(!pixels||!setup(h,argv[2]))goto done;
    mpv_render_param init[]={{MPV_RENDER_PARAM_API_TYPE,(void*)MPV_RENDER_API_TYPE_SW},{0,NULL}};
    if(mpv_render_context_create(&ctx,h,init)<0)goto done;
    mpv_render_context_set_update_callback(ctx,wake_render,NULL);
    mpv_render_param params[]={{MPV_RENDER_PARAM_SW_SIZE,size},
        {MPV_RENDER_PARAM_SW_FORMAT,(void*)"rgb0"},{MPV_RENDER_PARAM_SW_STRIDE,(void*)&stride},
        {MPV_RENDER_PARAM_SW_POINTER,pixels},{0,NULL}};
    if(mpv_observe_property(h,1,"sub-text",MPV_FORMAT_STRING)<0)goto done;
    const char *command[]={"loadfile",argv[1],NULL};
    if(mpv_command_async(h,77,command)<0)goto done;
    ULONGLONG start=GetTickCount64();
    unsigned frames=0,changes=0,subtitle=0,loaded=0;
    int prev=0;
    while(GetTickCount64()-start<18000) {
        for(;;) {
            mpv_event *e=mpv_wait_event(h,0);
            if(e->event_id==MPV_EVENT_NONE)break;
            if(e->event_id==MPV_EVENT_COMMAND_REPLY && e->reply_userdata==77 && e->error<0)goto done;
            if(e->event_id==MPV_EVENT_FILE_LOADED)loaded=1;
            if(e->event_id==MPV_EVENT_END_FILE || e->event_id==MPV_EVENT_SHUTDOWN)goto done;
            if(e->event_id==MPV_EVENT_PROPERTY_CHANGE && e->reply_userdata==1) {
                mpv_event_property *p=e->data;
                if(p && p->format==MPV_FORMAT_STRING && p->data) {
                    const char *value=*(char **)p->data;
                    if(value && strstr(value,"SYNTHETIC"))subtitle=1;
                }
            }
        }
        if(InterlockedExchange(&needs_update,0)) {
            uint64_t update=mpv_render_context_update(ctx);
            if(update&MPV_RENDER_UPDATE_FRAME) {
                memset(pixels,0,stride*HEIGHT);
                if(mpv_render_context_render(ctx,params)<0)goto done;
                mpv_render_context_report_swap(ctx);
                int p=phase(pixels,stride);
                if(p) {
                    frames++;
                    if(prev && prev!=p)changes++;
                    prev=p;
                }
            }
        }
        if(loaded && frames>=4 && changes>=3 && subtitle) {
            printf("software_render_frames=%u phase_changes=%u subtitle_marker=%u client_abi_major=2\n",
                   frames,changes,subtitle);
            result=0;
            break;
        }
        Sleep(5);
    }
done:
    if(ctx) {
        mpv_render_context_set_update_callback(ctx,NULL,NULL);
        mpv_render_context_free(ctx);
    }
    mpv_terminate_destroy(h);
    _aligned_free(pixels);
    return result;
}
