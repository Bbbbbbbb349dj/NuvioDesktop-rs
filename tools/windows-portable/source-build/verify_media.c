/* Independently authored verification of compiled FFmpeg libraries.
 * Input is an existing self-generated synthetic red/blue + stereo-tone MP4.
 * No external files, networking, audio device, or GUI operations.
 */
#include <libavformat/avformat.h>
#include <libavcodec/avcodec.h>
#include <libavfilter/avfilter.h>
#include <libavutil/avutil.h>
#include <libavutil/imgutils.h>
#include <libswscale/swscale.h>
#include <libswresample/swresample.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr,"local-media-check-failed:%d\n",__LINE__); exit(1); } } while (0)
#define WIDTH 160
#define HEIGHT 90

typedef struct {
    struct SwsContext *sws;
    SwrContext *swr;
    uint8_t *rgb[4];
    int lines[4];
    long video_frames, audio_frames, phases;
    int previous;
    double left2,right2,delta2;
} State;

static AVCodecContext *open_decoder(AVFormatContext *fmt,int index) {
    AVCodecParameters *p=fmt->streams[index]->codecpar;
    const AVCodec *codec=avcodec_find_decoder(p->codec_id);
    CHECK(codec);
    AVCodecContext *ctx=avcodec_alloc_context3(codec);
    CHECK(ctx && avcodec_parameters_to_context(ctx,p)==0);
    CHECK(avcodec_open2(ctx,codec,NULL)==0);
    return ctx;
}
static void video(State *s, AVFrame *f) {
    CHECK(f->width==WIDTH && f->height==HEIGHT);
    if(!s->sws) {
        s->sws=sws_getContext(WIDTH,HEIGHT,f->format,WIDTH,HEIGHT,AV_PIX_FMT_RGB24,SWS_BILINEAR,NULL,NULL,NULL);
        CHECK(s->sws && av_image_alloc(s->rgb,s->lines,WIDTH,HEIGHT,AV_PIX_FMT_RGB24,32)>0);
    }
    CHECK(sws_scale(s->sws,(const uint8_t *const *)f->data,f->linesize,0,HEIGHT,s->rgb,s->lines)==HEIGHT);
    const uint8_t *left=s->rgb[0]+45*s->lines[0]+40*3;
    const uint8_t *right=s->rgb[0]+45*s->lines[0]+120*3;
    int phase=-1;
    if(left[0]>180 && left[1]<55 && left[2]<55 && right[0]<55 && right[1]<55 && right[2]>180)phase=0;
    if(right[0]>180 && right[1]<55 && right[2]<55 && left[0]<55 && left[1]<55 && left[2]>180)phase=1;
    CHECK(phase>=0);
    if(s->previous>=0 && phase!=s->previous)s->phases++;
    s->previous=phase;
    s->video_frames++;
}
static void audio(State *s, AVFrame *f) {
    CHECK(f->ch_layout.nb_channels==2 && f->sample_rate==48000);
    if(!s->swr) {
        AVChannelLayout out=AV_CHANNEL_LAYOUT_STEREO;
        CHECK(swr_alloc_set_opts2(&s->swr,&out,AV_SAMPLE_FMT_S16,48000,
             &f->ch_layout,f->format,f->sample_rate,0,NULL)==0);
        CHECK(s->swr && swr_init(s->swr)==0);
    }
    int16_t pcm[4096*2];
    uint8_t *buf=(uint8_t*)pcm;
    CHECK(f->nb_samples<=4096);
    int n=swr_convert(s->swr,&buf,4096,(const uint8_t**)f->extended_data,f->nb_samples);
    CHECK(n>0 && n<=4096);
    for(int i=0;i<n;i++) {
        double left=pcm[i*2],right=pcm[i*2+1],d=left-right;
        s->left2+=left*left;s->right2+=right*right;s->delta2+=d*d;
    }
    s->audio_frames+=n;
}
static void decode_packet(AVCodecContext *ctx,AVPacket *pkt,State *s,int is_video) {
    AVFrame *f=av_frame_alloc();CHECK(f);
    CHECK(avcodec_send_packet(ctx,pkt)==0);
    int ret;
    while((ret=avcodec_receive_frame(ctx,f))>=0) {
        if(is_video)video(s,f);else audio(s,f);
        av_frame_unref(f);
    }
    CHECK(ret==AVERROR(EAGAIN)||ret==AVERROR_EOF);
    av_frame_free(&f);
}
static void subtitle(const char *path) {
    AVFormatContext *fmt=NULL;
    CHECK(avformat_open_input(&fmt,path,NULL,NULL)==0);
    CHECK(avformat_find_stream_info(fmt,NULL)>=0);
    int index=av_find_best_stream(fmt,AVMEDIA_TYPE_SUBTITLE,-1,-1,NULL,0);CHECK(index>=0);
    CHECK(fmt->streams[index]->codecpar->codec_id==AV_CODEC_ID_SUBRIP);
    AVCodecContext *ctx=open_decoder(fmt,index);
    AVPacket *pkt=av_packet_alloc();CHECK(pkt);
    int marker=0;
    while(av_read_frame(fmt,pkt)>=0) {
        if(pkt->stream_index==index) {
            AVSubtitle sub={0};int got=0;
            CHECK(avcodec_decode_subtitle2(ctx,&sub,&got,pkt)>=0);
            if(got) {
                for(unsigned i=0;i<sub.num_rects;i++) {
                    if((sub.rects[i]->ass && strstr(sub.rects[i]->ass,"SYNTHETIC SUBTITLE")) ||
                       (sub.rects[i]->text && strstr(sub.rects[i]->text,"SYNTHETIC SUBTITLE"))) marker=1;
                }
                avsubtitle_free(&sub);
            }
        }
        av_packet_unref(pkt);
    }
    CHECK(marker);
    av_packet_free(&pkt);avcodec_free_context(&ctx);avformat_close_input(&fmt);
    printf("synthetic SRT subtitle demux and decode marker verified\n");
}
int main(int argc,char **argv) {
    CHECK(argc==3);
    const char *licenses[]={avcodec_license(),avformat_license(),avfilter_license(),avutil_license(),swscale_license(),swresample_license()};
    for(unsigned i=0;i<sizeof(licenses)/sizeof(licenses[0]);i++)CHECK(strstr(licenses[i],"LGPL version 2.1 or later"));
    CHECK(!strcmp(av_version_info(),"8.1.4"));
    AVFormatContext *fmt=NULL;CHECK(avformat_open_input(&fmt,argv[1],NULL,NULL)==0);
    CHECK(avformat_find_stream_info(fmt,NULL)>=0);
    int vi=av_find_best_stream(fmt,AVMEDIA_TYPE_VIDEO,-1,-1,NULL,0);
    int ai=av_find_best_stream(fmt,AVMEDIA_TYPE_AUDIO,-1,-1,NULL,0);
    CHECK(vi>=0 && ai>=0 && vi!=ai);
    CHECK(fmt->streams[vi]->codecpar->codec_id==AV_CODEC_ID_H264);
    CHECK(fmt->streams[ai]->codecpar->codec_id==AV_CODEC_ID_AAC);
    AVCodecContext *v=open_decoder(fmt,vi),*a=open_decoder(fmt,ai);
    State s={.previous=-1};AVPacket *pkt=av_packet_alloc();CHECK(pkt);
    int ret;
    while((ret=av_read_frame(fmt,pkt))>=0) {
        if(pkt->stream_index==vi)decode_packet(v,pkt,&s,1);
        if(pkt->stream_index==ai)decode_packet(a,pkt,&s,0);
        av_packet_unref(pkt);
    }
    CHECK(ret==AVERROR_EOF);
    decode_packet(v,NULL,&s,1);decode_packet(a,NULL,&s,0);
    CHECK(s.video_frames==360 && s.phases==59);
    CHECK(s.audio_frames>2870000 && s.audio_frames<2890000);
    double l=sqrt(s.left2/s.audio_frames),r=sqrt(s.right2/s.audio_frames),d=sqrt(s.delta2/s.audio_frames);
    CHECK(l>500 && r>500 && d>500);
    printf("FFmpeg %s LGPLv2.1+ six libraries; H264 frames=%ld alternating phases=%ld; AAC stereo samples=%ld rms_left=%.2f rms_right=%.2f difference=%.2f\n",av_version_info(),s.video_frames,s.phases,s.audio_frames,l,r,d);
    av_packet_free(&pkt);avcodec_free_context(&v);avcodec_free_context(&a);avformat_close_input(&fmt);
    sws_freeContext(s.sws);swr_free(&s.swr);av_freep(&s.rgb[0]);
    subtitle(argv[2]);
    return 0;
}
